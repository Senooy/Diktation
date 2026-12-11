//! Capture audio de réunion unifiée (macOS, Windows, Linux) :
//! - Piste 0 : microphone via `cpal` (CoreAudio / WASAPI / ALSA-PipeWire)
//! - Piste 1 : audio système (loopback WASAPI sur Windows, source `.monitor`
//!   PipeWire/PulseAudio sur Linux ; sur macOS, capture micro + loopback si
//!   un périphérique virtuel ou helper ScreenCaptureKit est disponible).
//!
//! Chaque flux pousse ses paquets rééchantillonnés en 16 kHz mono dans
//! `crate::meeting_audio::push`, totalement découplé du verrou UI/SQLite.

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use anyhow::{Result, anyhow};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{SampleFormat, Stream, StreamConfig};

use crate::engine::SAMPLE_RATE;
use crate::meeting_audio;

pub struct MeetingCaptureHandle {
    stop_flag: Arc<AtomicBool>,
    level: Arc<AtomicU32>,
    _threads: Vec<std::thread::JoinHandle<()>>,
}

static ACTIVE: Mutex<Option<MeetingCaptureHandle>> = Mutex::new(None);

/// Niveau audio instantané [0.0, 1.0] de la réunion en cours.
pub fn current_level() -> f32 {
    ACTIVE
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .as_ref()
        .map(|h| f32::from_bits(h.level.load(Ordering::Relaxed)))
        .unwrap_or(0.0)
}

pub fn is_capturing() -> bool {
    ACTIVE
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .is_some()
}

/// Démarre la capture micro (+ audio système si `capture_system == true`) pour
/// la réunion `meeting_id`.
pub fn start(meeting_id: i64, preferred_mic: &str, capture_system: bool) -> Result<()> {
    stop();
    let stop_flag = Arc::new(AtomicBool::new(false));
    let level = Arc::new(AtomicU32::new(0.0f32.to_bits()));
    let started = Instant::now();
    let mut threads = Vec::new();

    // Piste 0 : microphone
    {
        let stop_c = stop_flag.clone();
        let level_c = level.clone();
        let mic_name = preferred_mic.to_string();
        let h = std::thread::Builder::new()
            .name("diktation-meeting-mic".into())
            .spawn(move || {
                if let Err(e) = run_input_stream(meeting_id, 0, &mic_name, false, started, stop_c, Some(level_c)) {
                    eprintln!("diktation: capture micro réunion : {e}");
                }
            })?;
        threads.push(h);
    }

    // Piste 1 : audio système (loopback) si demandé
    if capture_system {
        let stop_c = stop_flag.clone();
        let h = std::thread::Builder::new()
            .name("diktation-meeting-sys".into())
            .spawn(move || {
                if let Err(e) = run_system_loopback(meeting_id, started, stop_c) {
                    eprintln!("diktation: capture son système : {e}");
                }
            })?;
        threads.push(h);
    }

    *ACTIVE.lock().unwrap_or_else(|e| e.into_inner()) = Some(MeetingCaptureHandle {
        stop_flag,
        level,
        _threads: threads,
    });
    Ok(())
}

/// Arrête proprement tous les flux de capture de réunion.
pub fn stop() {
    if let Some(handle) = ACTIVE.lock().unwrap_or_else(|e| e.into_inner()).take() {
        handle.stop_flag.store(true, Ordering::SeqCst);
        for t in handle._threads {
            let _ = t.join();
        }
    }
}

fn run_input_stream(
    meeting_id: i64,
    track: usize,
    preferred: &str,
    match_monitor: bool,
    started: Instant,
    stop: Arc<AtomicBool>,
    level: Option<Arc<AtomicU32>>,
) -> Result<()> {
    let host = cpal::default_host();
    if !match_monitor {
        crate::audio::apply_linux_mic_routing((!preferred.is_empty()).then_some(preferred));
    }
    let device = if match_monitor {
        find_monitor_device(&host).ok_or_else(|| anyhow!("aucune source audio système détectée"))?
    } else if !preferred.is_empty() {
        host.input_devices()?
            .find(|d| d.name().ok().as_deref() == Some(preferred))
            .or_else(|| host.default_input_device())
            .ok_or_else(|| anyhow!("aucun microphone détecté"))?
    } else {
        host.default_input_device()
            .ok_or_else(|| anyhow!("aucun microphone détecté"))?
    };

    let supported = device.default_input_config()?;
    let sample_format = supported.sample_format();
    let config: StreamConfig = supported.into();
    let stream = build_stream(meeting_id, track, &device, &config, sample_format, started, level)?;
    stream.play()?;
    while !stop.load(Ordering::Relaxed) {
        std::thread::sleep(std::time::Duration::from_millis(40));
    }
    drop(stream);
    Ok(())
}

fn run_system_loopback(meeting_id: i64, started: Instant, stop: Arc<AtomicBool>) -> Result<()> {
    #[cfg(target_os = "windows")]
    {
        // Windows WASAPI prend en charge le loopback directement sur le périphérique de sortie !
        let host = cpal::default_host();
        let device = host
            .default_output_device()
            .ok_or_else(|| anyhow!("aucune sortie audio Windows par défaut"))?;
        let supported = device.default_output_config()?;
        let sample_format = supported.sample_format();
        let config: StreamConfig = supported.into();
        let stream = build_stream(meeting_id, 1, &device, &config, sample_format, started, None)?;
        stream.play()?;
        while !stop.load(Ordering::Relaxed) {
            std::thread::sleep(std::time::Duration::from_millis(40));
        }
        drop(stream);
        return Ok(());
    }

    #[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
    {
        // Linux PipeWire / PulseAudio expose un périphérique d'entrée `.monitor`.
        run_input_stream(meeting_id, 1, "", true, started, stop, None)
    }

    #[cfg(target_os = "macos")]
    {
        // Sur macOS, si un périphérique loopback (BlackHole / Loopback) est présent,
        // on l'utilise directement ; sinon la piste micro reste active sans bloquer.
        run_input_stream(meeting_id, 1, "", true, started, stop, None)
    }
}

fn find_monitor_device(host: &cpal::Host) -> Option<cpal::Device> {
    let devices = host.input_devices().ok()?;
    for dev in devices {
        if let Ok(name) = dev.name() {
            let lower = name.to_lowercase();
            if lower.contains("monitor")
                || lower.contains("loopback")
                || lower.contains("blackhole")
                || lower.contains("stereo mix")
            {
                return Some(dev);
            }
        }
    }
    None
}

fn build_stream(
    meeting_id: i64,
    track: usize,
    device: &cpal::Device,
    config: &StreamConfig,
    format: SampleFormat,
    started: Instant,
    level: Option<Arc<AtomicU32>>,
) -> Result<Stream> {
    let channels = config.channels.max(1) as usize;
    let in_rate = config.sample_rate.0.max(8000);
    let err_fn = |err| eprintln!("diktation: erreur flux audio réunion : {err}");

    let push_mono = move |mono_in: Vec<f32>| {
        if mono_in.is_empty() {
            return;
        }
        let resampled = resample_linear(&mono_in, in_rate, SAMPLE_RATE);
        if let Some(ref lvl) = level {
            let rms = (resampled.iter().map(|s| s * s).sum::<f32>() / resampled.len().max(1) as f32).sqrt();
            lvl.store((rms * 4.5).clamp(0.0, 1.0).to_bits(), Ordering::Relaxed);
        }
        let elapsed_samples = (started.elapsed().as_secs_f64() * SAMPLE_RATE as f64) as usize;
        let offset = elapsed_samples.saturating_sub(resampled.len());
        let _ = meeting_audio::push(meeting_id, track, offset, &resampled);
    };

    let stream = match format {
        SampleFormat::F32 => device.build_input_stream(
            config,
            move |data: &[f32], _| {
                let mut mono = Vec::with_capacity(data.len() / channels);
                for frame in data.chunks(channels) {
                    mono.push(frame.iter().copied().sum::<f32>() / channels as f32);
                }
                push_mono(mono);
            },
            err_fn,
            None,
        )?,
        SampleFormat::I16 => device.build_input_stream(
            config,
            move |data: &[i16], _| {
                let mut mono = Vec::with_capacity(data.len() / channels);
                for frame in data.chunks(channels) {
                    let sum: f32 = frame.iter().map(|&s| s as f32 / i16::MAX as f32).sum();
                    mono.push(sum / channels as f32);
                }
                push_mono(mono);
            },
            err_fn,
            None,
        )?,
        SampleFormat::U16 => device.build_input_stream(
            config,
            move |data: &[u16], _| {
                let mut mono = Vec::with_capacity(data.len() / channels);
                for frame in data.chunks(channels) {
                    let sum: f32 = frame
                        .iter()
                        .map(|&s| (s as f32 - 32768.0) / 32768.0)
                        .sum();
                    mono.push(sum / channels as f32);
                }
                push_mono(mono);
            },
            err_fn,
            None,
        )?,
        other => return Err(anyhow!("format audio non pris en charge : {other:?}")),
    };
    Ok(stream)
}

fn resample_linear(input: &[f32], in_rate: u32, out_rate: u32) -> Vec<f32> {
    if in_rate == out_rate || input.len() < 2 {
        return input.to_vec();
    }
    let ratio = in_rate as f64 / out_rate as f64;
    let out_len = ((input.len() as f64) / ratio).floor() as usize;
    let mut out = Vec::with_capacity(out_len);
    for i in 0..out_len {
        let pos = i as f64 * ratio;
        let idx = pos as usize;
        let frac = (pos - idx as f64) as f32;
        let a = input[idx];
        let b = input.get(idx + 1).copied().unwrap_or(a);
        out.push(a + (b - a) * frac);
    }
    out
}
