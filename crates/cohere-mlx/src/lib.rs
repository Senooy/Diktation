//! Slim, Apple-Silicon-optimized MLX inference engine for Cohere Transcribe 2.0
//! and 2.0 Nano (`cohere_asr_v2`).
//!
//! Derived from `second-state/cohere_transcribe_rs` (Apache-2.0) with:
//! - Zero HTTP/CLI/codec dependencies (pure in-memory 16 kHz f32 pipeline)
//! - End-to-end FP16 GPU inference (encoder + decoder + KV cache)
//! - Batched weight materialization at load time
//! - Fused `mlx_fast_rope`, `mlx_fast_rms_norm`, and `mlx_fast_scaled_dot_product_attention`
//! - Single-pass causal prompt prefill
//! - Pre-allocated KV cache with `mlx_slice_update`
//! - `mlx_async_eval` GPU/CPU token pipelining
//! - Precomputed FFT plan, Hann window, and sparse Mel filterbank

pub mod align;
pub mod audio;
pub mod config;
pub mod dither;
pub mod mlx;
pub mod model;
pub mod tokenizer;
