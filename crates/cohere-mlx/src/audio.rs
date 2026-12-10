//! Fast, allocation-light Mel log-filterbank extractor for Cohere Transcribe 2.0.
//!
//! Precomputes the Hann window, FFT plan, and sparse Slaney Mel filterbank once
//! at model load time so every transcription pays only the STFT + dot products.

use std::sync::Arc;

use rustfft::num_complex::Complex;
use rustfft::{Fft, FftPlanner};

/// Mel filterbank parameters matching `processor_config.json`.
#[derive(Clone, Debug)]
pub struct MelConfig {
    pub sample_rate: usize,
    pub n_mels: usize,
    pub n_fft: usize,
    pub win_length: usize,
    pub hop_length: usize,
    pub fmin: f64,
    pub fmax: f64,
    pub preemph: f64,
    pub dither: f64,
    pub log_zero_guard: f64,
}

impl Default for MelConfig {
    fn default() -> Self {
        Self {
            sample_rate: 16000,
            n_mels: 128,
            n_fft: 512,
            win_length: 400,
            hop_length: 160,
            fmin: 0.0,
            fmax: 8000.0,
            preemph: 0.97,
            dither: 1e-5,
            log_zero_guard: 2.0f64.powi(-24),
        }
    }
}

impl MelConfig {
    pub fn from_feature_extractor(fe: &crate::config::FeatureExtractorConfig) -> Self {
        Self {
            sample_rate: fe.sampling_rate,
            n_mels: fe.feature_size,
            n_fft: fe.n_fft,
            win_length: fe.win_length,
            hop_length: fe.hop_length,
            fmin: 0.0,
            fmax: fe.sampling_rate as f64 / 2.0,
            preemph: fe.preemphasis,
            dither: fe.dither,
            log_zero_guard: 2.0f64.powi(-24),
        }
    }
}

/// Precomputed Mel filterbank + FFT plan, reusable across all transcriptions.
pub struct MelExtractor {
    pub cfg: MelConfig,
    hann: Vec<f32>,
    fft: Arc<dyn Fft<f32>>,
    /// Per mel bin: `(start_freq_bin, non-zero weights)`.
    sparse_fb: Vec<(usize, Vec<f32>)>,
}

/// Inputs with at least this many frames (~5 s) are processed on several threads.
const PARALLEL_MIN_FRAMES: usize = 512;

impl MelExtractor {
    pub fn new(cfg: MelConfig) -> Self {
        let win_length = cfg.win_length;
        let hann: Vec<f32> = (0..win_length)
            .map(|i| {
                let pi = std::f32::consts::PI;
                0.5 * (1.0 - (2.0 * pi * i as f32 / (win_length - 1) as f32).cos())
            })
            .collect();

        let fft = FftPlanner::<f32>::new().plan_fft_forward(cfg.n_fft);
        let fb = mel_filterbank(cfg.sample_rate, cfg.n_fft, cfg.n_mels, cfg.fmin, cfg.fmax);
        let n_freqs = cfg.n_fft / 2 + 1;
        let sparse_fb = (0..cfg.n_mels)
            .map(|m| {
                let row = &fb[m * n_freqs..(m + 1) * n_freqs];
                let lo = row.iter().position(|&v| v != 0.0).unwrap_or(n_freqs);
                let hi = row.iter().rposition(|&v| v != 0.0).map_or(lo, |k| k + 1);
                (lo, row[lo..hi].to_vec())
            })
            .collect();

        Self {
            cfg,
            hann,
            fft,
            sparse_fb,
        }
    }

    /// Compute normalized log-Mel features directly into a flat row-major buffer
    /// of shape `(1, n_mels, T_valid)`.
    pub fn compute_flat(&self, audio: &[f32]) -> (Vec<f32>, [i32; 3]) {
        let cfg = &self.cfg;
        let n = audio.len();
        if n == 0 {
            return (Vec::new(), [1, cfg.n_mels as i32, 0]);
        }

        // 1. Pre-emphasis + center padding in a single allocation.
        let pad = cfg.n_fft / 2;
        let mut padded = vec![0.0f32; n + 2 * pad];
        let preemph = cfg.preemph as f32;
        padded[pad] = audio[0];
        for i in 1..n {
            padded[pad + i] = audio[i] - preemph * audio[i - 1];
        }

        let padded_n = padded.len();
        let n_frames = 1 + (padded_n.saturating_sub(cfg.n_fft)) / cfg.hop_length;
        let valid = (n / cfg.hop_length).clamp(1, n_frames);
        let n_freqs = cfg.n_fft / 2 + 1;

        let threads = if valid >= PARALLEL_MIN_FRAMES {
            std::thread::available_parallelism()
                .map(|t| t.get().min(8))
                .unwrap_or(1)
        } else {
            1
        };

        // 2. Power spectrum for the `valid` frames only (trailing pad frame is dropped).
        let mut power = vec![0.0f32; valid * n_freqs];
        let offset = (cfg.n_fft - cfg.win_length) / 2;
        let frames_per_thread = valid.div_ceil(threads).max(1);
        let win_length = cfg.win_length;
        let n_fft = cfg.n_fft;
        let hop = cfg.hop_length;

        let compute_power = |part: usize, out: &mut [f32]| {
            let mut buf = vec![Complex::<f32>::default(); n_fft];
            let mut scratch = vec![Complex::<f32>::default(); self.fft.get_inplace_scratch_len()];
            for (i, frame_power) in out.chunks_mut(n_freqs).enumerate() {
                let start = (part * frames_per_thread + i) * hop;
                buf.fill(Complex::default());
                let sig_start = start + offset;
                let avail = padded_n.saturating_sub(sig_start).min(win_length);
                let src = &padded[sig_start..sig_start + avail];
                let hann = &self.hann[..avail];
                for j in 0..avail {
                    buf[offset + j].re = src[j] * hann[j];
                }
                self.fft.process_with_scratch(&mut buf, &mut scratch);
                for (k, p) in frame_power.iter_mut().enumerate() {
                    let c = buf[k];
                    *p = c.re * c.re + c.im * c.im;
                }
            }
        };

        if threads == 1 {
            compute_power(0, &mut power);
        } else {
            std::thread::scope(|scope| {
                for (part, out) in power.chunks_mut(frames_per_thread * n_freqs).enumerate() {
                    scope.spawn(move || compute_power(part, out));
                }
            });
        }

        // 3. Sparse Mel filterbank + log + per-feature normalization directly into flat output.
        let log_guard = cfg.log_zero_guard as f32;
        let eps = 1e-5f32;
        let n_t = valid as f32;
        let denom_var = (n_t - 1.0).max(1.0);
        let mut flat = vec![0.0f32; cfg.n_mels * valid];
        let rows_per_thread = cfg.n_mels.div_ceil(threads).max(1);

        let compute_mels = |part: usize, chunk: &mut [f32]| {
            for (i, mel_row) in chunk.chunks_mut(valid).enumerate() {
                let m = part * rows_per_thread + i;
                let (lo, weights) = &self.sparse_fb[m];
                let mut sum = 0.0f32;
                for (t, out) in mel_row.iter_mut().enumerate() {
                    let frame_power = &power[t * n_freqs + *lo..t * n_freqs + *lo + weights.len()];
                    let mut acc = 0.0f32;
                    for (&w, &p) in weights.iter().zip(frame_power.iter()) {
                        acc += w * p;
                    }
                    let val = (acc + log_guard).ln();
                    *out = val;
                    sum += val;
                }
                let mean = sum / n_t;
                let mut var_sum = 0.0f32;
                for &v in mel_row.iter() {
                    let d = v - mean;
                    var_sum += d * d;
                }
                let inv_std = 1.0 / ((var_sum / denom_var).sqrt() + eps);
                for v in mel_row.iter_mut() {
                    *v = (*v - mean) * inv_std;
                }
            }
        };

        if threads == 1 {
            compute_mels(0, &mut flat);
        } else {
            std::thread::scope(|scope| {
                for (part, chunk) in flat.chunks_mut(rows_per_thread * valid).enumerate() {
                    scope.spawn(move || compute_mels(part, chunk));
                }
            });
        }

        (flat, [1, cfg.n_mels as i32, valid as i32])
    }
}

/// Compute mel filterbank matrix: `(n_mels, n_fft/2+1)` (Slaney scale & norm).
pub fn mel_filterbank(
    sample_rate: usize,
    n_fft: usize,
    n_mels: usize,
    fmin: f64,
    fmax: f64,
) -> Vec<f32> {
    let n_freqs = n_fft / 2 + 1;
    const F_SP: f64 = 200.0 / 3.0;
    const MIN_LOG_HZ: f64 = 1000.0;
    const MIN_LOG_MEL: f64 = MIN_LOG_HZ / F_SP;
    let logstep = 6.4f64.ln() / 27.0;
    let hz_to_mel = |f: f64| -> f64 {
        if f >= MIN_LOG_HZ {
            MIN_LOG_MEL + (f / MIN_LOG_HZ).ln() / logstep
        } else {
            f / F_SP
        }
    };
    let mel_to_hz = |m: f64| -> f64 {
        if m >= MIN_LOG_MEL {
            MIN_LOG_HZ * (logstep * (m - MIN_LOG_MEL)).exp()
        } else {
            m * F_SP
        }
    };

    let mel_min = hz_to_mel(fmin);
    let mel_max = hz_to_mel(fmax);
    let mel_pts: Vec<f64> = (0..=n_mels + 1)
        .map(|i| mel_min + (mel_max - mel_min) * i as f64 / (n_mels + 1) as f64)
        .collect();
    let hz_pts: Vec<f64> = mel_pts.iter().map(|&m| mel_to_hz(m)).collect();
    let fft_freqs: Vec<f64> = (0..n_freqs)
        .map(|k| k as f64 * sample_rate as f64 / n_fft as f64)
        .collect();

    let mut fb = vec![0.0f32; n_mels * n_freqs];
    for m in 0..n_mels {
        let f_lower = hz_pts[m];
        let f_center = hz_pts[m + 1];
        let f_upper = hz_pts[m + 2];
        let norm = 2.0 / (f_upper - f_lower);
        for k in 0..n_freqs {
            let f = fft_freqs[k];
            let w = if f >= f_lower && f <= f_center {
                (f - f_lower) / (f_center - f_lower)
            } else if f > f_center && f <= f_upper {
                (f_upper - f) / (f_upper - f_center)
            } else {
                0.0
            };
            fb[m * n_freqs + k] = (w * norm) as f32;
        }
    }
    fb
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mel_filterbank_matches_model_filterbank() {
        let n_freqs = 257;
        let fb = mel_filterbank(16000, 512, 128, 0.0, 8000.0);
        let expected = [
            (0usize, 1usize, 0.0283203125f32),
            (10, 8, 0.029541015625),
            (40, 31, 0.0244140625),
            (64, 55, 0.018798828125),
            (100, 130, 0.0091552734375),
            (127, 250, 0.005218505859375),
        ];
        for (m, k, want) in expected {
            let got = fb[m * n_freqs + k];
            assert!((got - want).abs() < 2e-4, "fb[{m}][{k}] = {got}, expected {want}");
        }
    }

    #[test]
    fn mel_extractor_normalizes_valid_frames() {
        let ext = MelExtractor::new(MelConfig::default());
        let audio: Vec<f32> = (0..16000).map(|i| (i as f32 * 0.05).sin() * 0.1).collect();
        let (flat, shape) = ext.compute_flat(&audio);
        assert_eq!(shape, [1, 128, 100]);
        assert_eq!(flat.len(), 128 * 100);
        let row5 = &flat[5 * 100..6 * 100];
        let mean: f32 = row5.iter().sum::<f32>() / 100.0;
        assert!(mean.abs() < 1e-3);
    }
}
