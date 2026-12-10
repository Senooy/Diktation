//! Détection d'activité vocale (VAD) légère, 100 % locale et adaptative :
//!
//! - **Dictée courte (`trim_silence`)** : retire les silences de début (dont les
//!   ~170 ms de silence matériel du micro intégré) et de fin tout en gardant une
//!   marge douce de contexte, pour accélérer l'encodeur et éviter toute
//!   hallucination sur du silence pur.
//! - **Réunion / long audio (`segment_for_meeting`)** : saute les longs blancs
//!   (> 1,2 s) et découpe aux frontières naturelles de parole (≤ `max_chunk_secs`),
//!   en conservant les décalages exacts pour l'horodatage mot à mot.
//! - **Streaming en arrière-plan (`find_pause_split`)** : trouve une pause
//!   naturelle pendant une longue dictée mains libres ou réunion pour déjà
//!   transcrire les segments terminés pendant que l'utilisateur continue de parler.

use cohere_mlx::model::AudioChunk;

const FRAME_MS: usize = 20;
const ONSET_MARGIN_DB: f32 = 10.0;
const HANGOVER_MARGIN_DB: f32 = 6.5;
const ABS_MIN_SPEECH_DB: f32 = -48.0;
const HANGOVER_FRAMES: usize = 12; // 240 ms de maintien après la fin d'un mot
const MIN_SPEECH_FRAMES: usize = 4; // 80 ms minimum (écarte les clics isolés)

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Span {
    pub start: usize,
    pub end: usize,
}

fn frame_energies_db(samples: &[f32], frame_len: usize) -> Vec<f32> {
    let n_frames = samples.len() / frame_len;
    let mut energies = Vec::with_capacity(n_frames);
    for chunk in samples.chunks_exact(frame_len) {
        let sum_sq: f32 = chunk.iter().map(|&x| x * x).sum();
        let rms = (sum_sq / frame_len as f32).sqrt();
        energies.push(20.0 * rms.max(1e-7).log10());
    }
    energies
}

/// Détecte les segments contenant de la voix (indices d'échantillons).
pub fn detect_speech(samples: &[f32], sample_rate: u32) -> Vec<Span> {
    let frame_len = (sample_rate as usize * FRAME_MS / 1000).max(1);
    let energies = frame_energies_db(samples, frame_len);
    if energies.is_empty() {
        return Vec::new();
    }

    // Plancher de bruit adaptatif : 15e percentile des trames, borné.
    let mut sorted = energies.clone();
    sorted.sort_by(|a, b| a.total_cmp(b));
    let noise_floor = sorted[sorted.len() * 15 / 100].clamp(-75.0, -35.0);
    let peak = *sorted.last().unwrap_or(&-140.0);
    if peak < ABS_MIN_SPEECH_DB {
        return Vec::new();
    }

    let onset_db = (noise_floor + ONSET_MARGIN_DB).max(ABS_MIN_SPEECH_DB);
    let hold_db = (noise_floor + HANGOVER_MARGIN_DB).max(ABS_MIN_SPEECH_DB - 4.0);

    let mut spans = Vec::new();
    let mut in_speech = false;
    let mut start_frame = 0usize;
    let mut last_voiced_frame = 0usize;
    let mut quiet_run = 0usize;

    for (i, &db) in energies.iter().enumerate() {
        if !in_speech {
            if db >= onset_db {
                in_speech = true;
                start_frame = i;
                last_voiced_frame = i;
                quiet_run = 0;
            }
        } else if db >= hold_db {
            last_voiced_frame = i;
            quiet_run = 0;
        } else {
            quiet_run += 1;
            if quiet_run >= HANGOVER_FRAMES {
                if last_voiced_frame + 1 - start_frame >= MIN_SPEECH_FRAMES {
                    spans.push(Span {
                        start: start_frame * frame_len,
                        end: ((last_voiced_frame + 1) * frame_len).min(samples.len()),
                    });
                }
                in_speech = false;
                quiet_run = 0;
            }
        }
    }
    if in_speech && last_voiced_frame + 1 - start_frame >= MIN_SPEECH_FRAMES {
        spans.push(Span {
            start: start_frame * frame_len,
            end: ((last_voiced_frame + 1) * frame_len).min(samples.len()),
        });
    }
    spans
}

/// Coupe les silences de début et fin sur une dictée courte (avec marge douce).
/// Retourne `&[]` si aucun son vocal n'est détecté.
pub fn trim_silence(samples: &[f32], sample_rate: u32) -> &[f32] {
    let spans = detect_speech(samples, sample_rate);
    let (Some(first), Some(last)) = (spans.first(), spans.last()) else {
        return &[];
    };
    let pad_before = (sample_rate as usize * 160) / 1000;
    let pad_after = (sample_rate as usize * 200) / 1000;
    let start = first.start.saturating_sub(pad_before);
    let end = (last.end + pad_after).min(samples.len());
    // Ne rogne pas si le gain est négligeable (< 150 ms au total).
    if start + (samples.len() - end) < (sample_rate as usize * 150) / 1000 {
        return samples;
    }
    &samples[start..end]
}

/// Découpe un enregistrement long (réunion ou longue dictée) en tronçons
/// d'au plus `max_chunk_secs` :
/// - saute les blancs purs > 1,2 s ;
/// - regroupe les prises de parole proches jusqu'à `max_chunk_secs` ;
/// - coupe toute prise de parole continue > `max_chunk_secs` sur le point le
///   plus calme des 5 dernières secondes ;
/// - conserve `offset_secs` exact pour l'horodatage mot à mot.
pub fn segment_for_meeting(samples: &[f32], sample_rate: u32, max_chunk_secs: f64) -> Vec<AudioChunk> {
    let sr = sample_rate as f64;
    let max_samples = ((max_chunk_secs * sr).round() as usize).max(sample_rate as usize * 4);
    let pad = (sample_rate as usize * 180) / 1000;
    let max_gap = (sample_rate as usize * 1200) / 1000;

    let spans = detect_speech(samples, sample_rate);
    if spans.is_empty() {
        return Vec::new();
    }

    // 1. Étend chaque segment avec sa marge douce et fusionne les gaps <= 1,2 s.
    let mut merged: Vec<Span> = Vec::with_capacity(spans.len());
    for sp in spans {
        let s = sp.start.saturating_sub(pad);
        let e = (sp.end + pad).min(samples.len());
        if let Some(prev) = merged.last_mut()
            && s <= prev.end + max_gap
            && e - prev.start <= max_samples
        {
            prev.end = e;
            continue;
        }
        merged.push(Span { start: s, end: e });
    }

    // 2. Redécoupe tout segment continu dépassant `max_samples` sur le point le plus calme.
    let search_window = (sample_rate as usize * 5).min(max_samples / 2);
    let mut chunks = Vec::with_capacity(merged.len());
    for sp in merged {
        let mut idx = sp.start;
        while idx < sp.end {
            if sp.end - idx <= max_samples {
                chunks.push(AudioChunk {
                    start: idx,
                    end: sp.end,
                    offset_secs: idx as f64 / sr,
                });
                break;
            }
            let hard_end = idx + max_samples;
            let search_start = hard_end.saturating_sub(search_window).max(idx + sample_rate as usize);
            let split = quietest_point(samples, search_start, hard_end);
            chunks.push(AudioChunk {
                start: idx,
                end: split,
                offset_secs: idx as f64 / sr,
            });
            idx = split;
        }
    }
    chunks
}

/// Pour le traitement incrémental en direct (mains libres / réunion) :
/// cherche dans `samples[from..]` un point de coupure sûr après au moins
/// `min_secs` secondes : soit une pause naturelle de ≥ 400 ms, soit un point
/// calme si l'audio non traité dépasse `max_secs`.
pub fn find_live_split(samples: &[f32], from: usize, sample_rate: u32, min_secs: f32, max_secs: f32) -> Option<usize> {
    let available = samples.len().saturating_sub(from);
    let min_samples = (sample_rate as f32 * min_secs) as usize;
    let max_samples = (sample_rate as f32 * max_secs) as usize;
    if available < min_samples {
        return None;
    }

    let frame_len = (sample_rate as usize * FRAME_MS / 1000).max(1);
    let slice = &samples[from..];
    let energies = frame_energies_db(slice, frame_len);
    if energies.len() < 25 {
        return None;
    }

    let mut sorted = energies.clone();
    sorted.sort_by(|a, b| a.total_cmp(b));
    let noise_floor = sorted[sorted.len() * 15 / 100].clamp(-75.0, -35.0);
    let quiet_db = (noise_floor + 5.0).max(-50.0);

    let min_frame = min_samples / frame_len;
    let pause_frames = 20; // 400 ms de silence
    let mut run = 0usize;
    // Cherche la dernière pause naturelle (garde au moins 200 ms de queue non coupée).
    let limit = energies.len().saturating_sub(10);
    let mut best_pause: Option<usize> = None;
    for (i, &db) in energies.iter().enumerate().take(limit) {
        if db <= quiet_db {
            run += 1;
            if i >= min_frame && run >= pause_frames {
                // Coupe au milieu de la pause pour préserver début/fin de phrase.
                best_pause = Some(from + (i - pause_frames / 2) * frame_len);
            }
        } else {
            run = 0;
        }
    }
    if best_pause.is_some() {
        return best_pause;
    }

    if available >= max_samples {
        let hard_end = from + max_samples;
        let search_start = hard_end.saturating_sub(sample_rate as usize * 5).max(from + min_samples);
        return Some(quietest_point(samples, search_start, hard_end));
    }
    None
}

fn quietest_point(samples: &[f32], start: usize, end: usize) -> usize {
    let win = 1600usize; // 100 ms à 16 kHz
    if end <= start + win {
        return (start + end) / 2;
    }
    let mut best_e = f64::INFINITY;
    let mut best_i = start;
    for i in (start..=end - win).step_by(win / 2) {
        let e: f64 = samples[i..i + win].iter().map(|&x| (x as f64) * (x as f64)).sum();
        if e < best_e {
            best_e = e;
            best_i = i + win / 2;
        }
    }
    best_i.clamp(start + 1, end)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(secs: f32, amp: f32) -> Vec<f32> {
        let n = (secs * 16_000.0) as usize;
        (0..n).map(|i| (i as f32 * 0.08).sin() * amp).collect()
    }

    #[test]
    fn trims_leading_and_trailing_silence() {
        let mut audio = vec![0.0f32; 16_000]; // 1 s silence
        audio.extend(tone(2.0, 0.2));
        audio.extend(vec![0.0f32; 16_000]); // 1 s silence
        let trimmed = trim_silence(&audio, 16_000);
        // Environ 2.0 s + 0.36 s de marges (bien moins que 4.0 s).
        assert!(trimmed.len() > 30_000 && trimmed.len() < 42_000, "len={}", trimmed.len());
    }

    #[test]
    fn pure_silence_returns_empty() {
        let audio = vec![0.0001f32; 32_000];
        assert!(trim_silence(&audio, 16_000).is_empty());
        assert!(segment_for_meeting(&audio, 16_000, 28.0).is_empty());
    }

    #[test]
    fn meeting_skips_long_pauses_and_preserves_offsets() {
        let mut audio = tone(3.0, 0.2);
        audio.extend(vec![0.0f32; 16_000 * 4]); // 4 s de silence (sauté)
        audio.extend(tone(3.0, 0.2));
        let chunks = segment_for_meeting(&audio, 16_000, 28.0);
        assert_eq!(chunks.len(), 2);
        assert!(chunks[0].offset_secs < 0.2);
        assert!((chunks[1].offset_secs - 6.82).abs() < 0.35, "offset={}", chunks[1].offset_secs);
    }

    #[test]
    fn live_split_finds_natural_pause() {
        let mut audio = tone(12.5, 0.2);
        audio.extend(vec![0.0f32; 16_000]); // 1 s de pause
        audio.extend(tone(2.0, 0.2));
        let split = find_live_split(&audio, 0, 16_000, 10.0, 26.0);
        assert!(split.is_some());
        let s = split.unwrap();
        assert!((16_000 * 12..=16_000 * 14).contains(&s), "split={s}");
    }
}
