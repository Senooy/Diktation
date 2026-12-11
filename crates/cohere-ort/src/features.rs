//! Extraction des caractéristiques log-Mel (16 kHz, 128 bandes, STFT 512, hop 160,
//! fenêtre 400) compatible bit-à-bit avec `frontend.f32` des bundles ONNX
//! Cohere Transcribe 2.0 et 2.0 Nano.

use std::path::Path;

use anyhow::{Context, Result, bail};
use ndarray::{Array2, Array3};
use num_complex::Complex;
use rustfft::FftPlanner;

pub struct FrontendTables {
    pub window: Vec<f32>,
    pub mel_filterbank: Vec<f32>, // row-major [feature_bins, n_freqs]
    pub feature_bins: usize,
    pub n_freqs: usize,
    pub fft_size: usize,
    pub hop_size: usize,
    pub window_size: usize,
    pub preemphasis: f32,
}

impl FrontendTables {
    pub fn load(
        path: &Path,
        fft_size: usize,
        hop_size: usize,
        window_size: usize,
        feature_bins: usize,
        preemphasis: f32,
    ) -> Result<Self> {
        let bytes = std::fs::read(path)
            .with_context(|| format!("impossible de lire {}", path.display()))?;
        if bytes.len() % 4 != 0 {
            bail!("frontend.f32 tronqué ({} octets)", bytes.len());
        }
        let floats: Vec<f32> = bytes
            .as_chunks::<4>()
            .0
            .iter()
            .map(|c| f32::from_le_bytes(*c))
            .collect();
        let n_freqs = fft_size / 2 + 1;
        let expected = window_size + feature_bins * n_freqs;
        if floats.len() < expected {
            bail!(
                "frontend.f32 trop court : {} valeurs au lieu de {}",
                floats.len(),
                expected
            );
        }
        Ok(Self {
            window: floats[..window_size].to_vec(),
            mel_filterbank: floats[window_size..expected].to_vec(),
            feature_bins,
            n_freqs,
            fft_size,
            hop_size,
            window_size,
            preemphasis,
        })
    }

    /// Calcule `(input_features [1, frames, bins], attention_mask [1, frames])`.
    pub fn extract(&self, audio: &[f32]) -> Result<(Array3<f32>, Array2<bool>)> {
        let count = audio.len();
        let valid_frames = count / self.hop_size;
        if valid_frames < 2 {
            bail!("L'audio doit contenir au moins 20 ms de signal.");
        }

        // Pré-accentuation identique à PyTorch (`x[t] - preemphasis * x[t-1]`).
        let mut wave = Vec::with_capacity(count);
        wave.push(audio[0]);
        for i in 1..count {
            wave.push(audio[i] - self.preemphasis * audio[i - 1]);
        }

        // Padding centré (`torch.stft(..., center=True, pad_mode="constant")`).
        let pad = self.fft_size / 2;
        let padded_len = count + 2 * pad;
        let mut padded = vec![0.0f32; padded_len];
        padded[pad..pad + count].copy_from_slice(&wave);

        let n_frames = (padded_len - self.fft_size) / self.hop_size + 1;
        let mut planner = FftPlanner::<f32>::new();
        let fft = planner.plan_fft_forward(self.fft_size);
        let win_pad = (self.fft_size - self.window_size) / 2;

        let mut buf = vec![Complex::new(0.0f32, 0.0f32); self.fft_size];
        let mut power = vec![0.0f32; self.n_freqs];
        let mut features = Array3::<f32>::zeros((1, n_frames, self.feature_bins));
        let mut mask = Array2::<bool>::from_elem((1, n_frames), false);

        for frame in 0..n_frames {
            let start = frame * self.hop_size;
            for c in &mut buf {
                *c = Complex::new(0.0, 0.0);
            }
            for i in 0..self.window_size {
                buf[win_pad + i] = Complex::new(padded[start + win_pad + i] * self.window[i], 0.0);
            }
            fft.process(&mut buf);

            for (k, p) in power.iter_mut().enumerate() {
                let c = buf[k];
                *p = c.re * c.re + c.im * c.im;
            }

            let is_valid = frame < valid_frames;
            mask[[0, frame]] = is_valid;
            for b in 0..self.feature_bins {
                let row = &self.mel_filterbank[b * self.n_freqs..(b + 1) * self.n_freqs];
                let mut sum = 0.0f32;
                for (m, p) in row.iter().zip(&power) {
                    sum += m * p;
                }
                features[[0, frame, b]] = (sum + 2.0f32.powi(-24)).ln();
            }
        }

        // Normalisation moyenne / écart-type par bande Mel sur les trames valides.
        let vf = valid_frames as f32;
        let denom = (valid_frames - 1) as f32;
        for b in 0..self.feature_bins {
            let mut mean = 0.0f32;
            for f in 0..valid_frames {
                mean += features[[0, f, b]];
            }
            mean /= vf;

            let mut var = 0.0f32;
            for f in 0..valid_frames {
                let d = features[[0, f, b]] - mean;
                var += d * d;
            }
            let std = (var / denom).sqrt() + 1e-5;

            for f in 0..n_frames {
                if f < valid_frames {
                    features[[0, f, b]] = (features[[0, f, b]] - mean) / std;
                } else {
                    features[[0, f, b]] = 0.0;
                }
            }
        }

        Ok((features, mask))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_normalized_mel_features() {
        let fft_size = 512;
        let n_freqs = fft_size / 2 + 1;
        let window_size = 400;
        let feature_bins = 128;
        let tables = FrontendTables {
            window: vec![1.0; window_size],
            mel_filterbank: vec![0.01; feature_bins * n_freqs],
            feature_bins,
            n_freqs,
            fft_size,
            hop_size: 160,
            window_size,
            preemphasis: 0.97,
        };
        let audio: Vec<f32> = (0..16000)
            .map(|i| (2.0 * std::f32::consts::PI * 440.0 * i as f32 / 16000.0).sin() * 0.2)
            .collect();
        let (feats, mask) = tables.extract(&audio).unwrap();
        assert_eq!(feats.shape()[0], 1);
        assert_eq!(feats.shape()[2], 128);
        assert!(mask[[0, 0]]);
        assert!(feats.iter().all(|v| v.is_finite()));
    }
}
