//! Diktation : dictée vocale et prise de notes de réunion locales pour
//! macOS, Windows et Linux. Cœur unifié en Rust (raccourcis, micro, audio
//! système, Cohere Transcribe 2 MLX/ONNX, diarisation, IA multi-fournisseurs,
//! calendrier, SQLite) partagé par l'interface Tauri v2 unifiée.

pub mod ai_provider;
pub mod assist;
pub mod audio;
pub mod calendar;
pub mod core;
pub mod downloader;
pub mod engine;
pub mod ffi;
pub mod hotkey;
pub mod i18n;
pub mod llm;
pub mod meeting_audio;
pub mod meetings;
pub mod platform;
pub mod prefs;
pub mod speakers;
pub mod store;
pub mod system_audio;
pub mod text;
pub mod vad;
