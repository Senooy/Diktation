//! Moteur ONNX Runtime multiplateforme (Windows / Linux / x86_64) pour
//! **Cohere Transcribe 2.0** et **Cohere Transcribe 2.0 Nano**.
//!
//! Expose exactement la même interface `model::{Model, TranscribeOptions, AudioChunk, Word}`
//! que `cohere-mlx` afin que `diktation` partage 100 % de sa logique de transcription
//! sur macOS, Windows et Linux.

pub mod features;
pub mod model;
