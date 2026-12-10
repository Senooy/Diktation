//! Diktation : dictée vocale et réunions locales pour macOS. Cœur en Rust
//! (raccourci global, micro, Cohere Transcribe 2 MLX FP16, diarisation locale,
//! collage, Apple Intelligence), interface en Swift (`app/`) par l'API C de `ffi.rs`.

pub mod assist;
pub mod audio;
pub mod core;
pub mod engine;
pub mod ffi;
pub mod hotkey;
pub mod i18n;
pub mod llm;
pub mod macos;
pub mod meeting_audio;
pub mod meetings;
pub mod prefs;
pub mod speakers;
pub mod store;
pub mod text;
pub mod vad;
