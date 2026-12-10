//! End-to-end FP16 MLX Transformer decoder for `cohere_asr_v2`.
//!
//! Optimizations vs baseline:
//! - End-to-end FP16 residual stream, projections, norms, and KV cache (zero per-layer casts)
//! - Single-pass causal prompt prefill (1 decoder pass instead of P sequential passes)
//! - Pre-allocated KV cache grown in 64-token blocks with `mlx_slice_update`
//! - Fused `mlx_fast_rope` Metal kernel
//! - GPU-native `step_gpu(&Array)` returning an unevaluated `Array` for `mlx_async_eval` pipelining
//! - Single batched `eval_all` for cross-attention K/V across all layers

use anyhow::Result;

use super::array::{async_eval_all, eval_all, Array};
use super::ops;
use super::weights::{eval_batched, MlxWeights};
use crate::config::V2Config;

const KV_CACHE_BLOCK: i32 = 64;

// ---------------------------------------------------------------------------
// DecoderFfn (FP16)
// ---------------------------------------------------------------------------
struct DecoderFfn {
    gate_w: Array,
    up_w: Array,
    down_w: Array,
}

impl DecoderFfn {
    fn load(weights: &MlxWeights, prefix: &str) -> Result<Self> {
        Ok(Self {
            gate_w: weights.get_f16(&format!("{prefix}gate_proj.weight"))?,
            up_w: weights.get_f16(&format!("{prefix}up_proj.weight"))?,
            down_w: weights.get_f16(&format!("{prefix}down_proj.weight"))?,
        })
    }

    fn collect_arrays<'a>(&'a self, out: &mut Vec<&'a Array>) {
        out.extend([&self.gate_w, &self.up_w, &self.down_w]);
    }

    fn forward(&self, x: &Array) -> Array {
        let gate = ops::silu(&ops::linear_no_bias(x, &self.gate_w));
        let up = ops::linear_no_bias(x, &self.up_w);
        ops::linear_no_bias(&ops::mul(&gate, &up), &self.down_w)
    }
}

// ---------------------------------------------------------------------------
// DecoderAttn (FP16, GQA-native)
// ---------------------------------------------------------------------------
struct DecoderAttn {
    q_w: Array,
    k_w: Array,
    v_w: Array,
    out_w: Array,
    q_norm_w: Array,
    k_norm_w: Array,
    n_heads: i32,
    n_kv_heads: i32,
    head_dim: i32,
    scale: f32,
}

impl DecoderAttn {
    fn load(weights: &MlxWeights, prefix: &str, n_heads: i32, head_dim: i32) -> Result<Self> {
        let get = |n: &str| weights.get_f16(&format!("{prefix}{n}"));
        let k_w = get("k_proj.weight")?;
        let n_kv_heads = k_w.dim(0) / head_dim;
        Ok(Self {
            q_w: get("q_proj.weight")?,
            k_w,
            v_w: get("v_proj.weight")?,
            out_w: get("o_proj.weight")?,
            q_norm_w: get("q_norm.weight")?,
            k_norm_w: get("k_norm.weight")?,
            n_heads,
            n_kv_heads,
            head_dim,
            scale: (head_dim as f32).powf(-0.5),
        })
    }

    fn collect_arrays<'a>(&'a self, out: &mut Vec<&'a Array>) {
        out.extend([
            &self.q_w, &self.k_w, &self.v_w, &self.out_w, &self.q_norm_w, &self.k_norm_w,
        ]);
    }

    /// Queries for sequence length `s`: `(B, s, hidden)` → `(B, H, s, head_dim)`.
    fn project_q(&self, hidden: &Array, eps: f32) -> Array {
        let b = hidden.dim(0);
        let s = hidden.dim(1);
        let q = ops::linear_no_bias(hidden, &self.q_w);
        let q = ops::reshape(&q, &[b, s, self.n_heads, self.head_dim]);
        let q = ops::transpose(&q, &[0, 2, 1, 3]);
        ops::rms_norm(&q, &self.q_norm_w, eps)
    }

    /// Keys and values: `(B, s, hidden)` → `(B, H_kv, s, head_dim)`.
    fn project_kv(&self, source: &Array, eps: f32) -> (Array, Array) {
        let b = source.dim(0);
        let s = source.dim(1);
        let split = |z: &Array| -> Array {
            let r = ops::reshape(z, &[b, s, self.n_kv_heads, self.head_dim]);
            ops::transpose(&r, &[0, 2, 1, 3])
        };
        let k = ops::rms_norm(&split(&ops::linear_no_bias(source, &self.k_w)), &self.k_norm_w, eps);
        let v = ops::contiguous(&split(&ops::linear_no_bias(source, &self.v_w)));
        (k, v)
    }

    /// Attend `(B, H, s_q, D)` over `(B, H_kv, s_kv, D)` → `(B, s_q, hidden)`.
    fn attend(&self, q: &Array, k: &Array, v: &Array, mask: Option<&Array>, causal: bool) -> Array {
        let b = q.dim(0);
        let s_q = q.dim(2);
        let out = if causal {
            ops::scaled_dot_product_attention_causal(q, k, v, self.scale)
        } else {
            ops::scaled_dot_product_attention(q, k, v, self.scale, mask)
        };
        let out = ops::transpose(&out, &[0, 2, 1, 3]);
        let out = ops::reshape(&out, &[b, s_q, self.n_heads * self.head_dim]);
        ops::linear_no_bias(&out, &self.out_w)
    }
}

// ---------------------------------------------------------------------------
// Pre-allocated KV Cache (grows in 64-token blocks via slice_update)
// ---------------------------------------------------------------------------
struct LayerKvCache {
    k: Array,
    v: Array,
    len: i32,
    cap: i32,
}

impl LayerKvCache {
    fn new(batch: i32, n_kv_heads: i32, head_dim: i32, initial_cap: i32) -> Self {
        let cap = ((initial_cap + KV_CACHE_BLOCK - 1) / KV_CACHE_BLOCK).max(1) * KV_CACHE_BLOCK;
        Self {
            k: ops::zeros_f16(&[batch, n_kv_heads, cap, head_dim]),
            v: ops::zeros_f16(&[batch, n_kv_heads, cap, head_dim]),
            len: 0,
            cap,
        }
    }

    /// Append `(B, H_kv, s, D)` into the cache and return `(k_view, v_view)` covering `0..len+s`.
    fn append(&mut self, k_new: &Array, v_new: &Array) -> (Array, Array) {
        let b = k_new.dim(0);
        let h_kv = k_new.dim(1);
        let s = k_new.dim(2);
        let d = k_new.dim(3);
        let next_len = self.len + s;

        if next_len > self.cap {
            let new_cap = ((next_len + KV_CACHE_BLOCK - 1) / KV_CACHE_BLOCK) * KV_CACHE_BLOCK;
            let grow = new_cap - self.cap;
            let pad = ops::zeros_f16(&[b, h_kv, grow, d]);
            self.k = ops::cat(&[&self.k, &pad], 2);
            self.v = ops::cat(&[&self.v, &pad], 2);
            self.cap = new_cap;
        }

        let start = [0, 0, self.len, 0];
        let stop = [b, h_kv, next_len, d];
        self.k = ops::slice_update(&self.k, k_new, &start, &stop);
        self.v = ops::slice_update(&self.v, v_new, &start, &stop);
        self.len = next_len;

        let view_stop = [b, h_kv, self.len, d];
        (
            ops::slice(&self.k, &[0, 0, 0, 0], &view_stop),
            ops::slice(&self.v, &[0, 0, 0, 0], &view_stop),
        )
    }

    fn retain(&mut self, idx: &Array) {
        self.k = ops::take(&self.k, idx, 0);
        self.v = ops::take(&self.v, idx, 0);
    }
}

// ---------------------------------------------------------------------------
// DecoderLayer
// ---------------------------------------------------------------------------
pub struct DecoderLayer {
    self_norm: Array,
    self_attn: DecoderAttn,
    cross_norm: Array,
    cross_attn: DecoderAttn,
    ffn_norm: Array,
    ffn: DecoderFfn,
}

impl DecoderLayer {
    fn load(weights: &MlxWeights, prefix: &str, n_heads: i32, head_dim: i32) -> Result<Self> {
        let norm = |n: &str| weights.get_f16(&format!("{prefix}{n}.weight"));
        Ok(Self {
            self_norm: norm("self_norm")?,
            self_attn: DecoderAttn::load(weights, &format!("{prefix}self_attention."), n_heads, head_dim)?,
            cross_norm: norm("cross_norm")?,
            cross_attn: DecoderAttn::load(weights, &format!("{prefix}cross_attention."), n_heads, head_dim)?,
            ffn_norm: norm("ffn_norm")?,
            ffn: DecoderFfn::load(weights, &format!("{prefix}ffn."))?,
        })
    }

    fn collect_arrays<'a>(&'a self, out: &mut Vec<&'a Array>) {
        out.extend([&self.self_norm, &self.cross_norm, &self.ffn_norm]);
        self.self_attn.collect_arrays(out);
        self.cross_attn.collect_arrays(out);
        self.ffn.collect_arrays(out);
    }

    /// Forward pass for `s >= 1` tokens (handles both multi-token causal prefill and single-token step).
    #[allow(clippy::too_many_arguments)]
    fn forward(
        &self,
        hidden: &Array,
        kv_cache: &mut LayerKvCache,
        cross_kv: &(Array, Array),
        cross_mask: Option<&Array>,
        offset: i32,
        rope_theta: f64,
        eps: f32,
    ) -> Array {
        let causal = hidden.dim(1) > 1;
        let normed = ops::rms_norm(hidden, &self.self_norm, eps);
        let q = ops::fast_rope(
            &self.self_attn.project_q(&normed, eps),
            self.self_attn.head_dim,
            rope_theta,
            offset,
        );
        let (k_new, v_new) = self.self_attn.project_kv(&normed, eps);
        let k_new = ops::fast_rope(&k_new, self.self_attn.head_dim, rope_theta, offset);
        let (k_view, v_view) = kv_cache.append(&k_new, &v_new);

        let self_out = self.self_attn.attend(&q, &k_view, &v_view, None, causal);
        let hidden = ops::add(hidden, &self_out);

        let normed = ops::rms_norm(&hidden, &self.cross_norm, eps);
        let q = self.cross_attn.project_q(&normed, eps);
        let cross_out = self
            .cross_attn
            .attend(&q, &cross_kv.0, &cross_kv.1, cross_mask, false);
        let hidden = ops::add(&hidden, &cross_out);

        let ffn_out = self.ffn.forward(&ops::rms_norm(&hidden, &self.ffn_norm, eps));
        ops::add(&hidden, &ffn_out)
    }
}

// ---------------------------------------------------------------------------
// DecodeState & TransformerDecoderV2
// ---------------------------------------------------------------------------
pub struct DecodeState {
    self_kv: Vec<LayerKvCache>,
    cross_kv: Vec<(Array, Array)>,
    /// Contiguous `(B, H, 1, max_len)` boolean mask for single-token `step_gpu`.
    cross_mask: Option<Array>,
    /// Per-utterance valid encoder lengths (used to build exact `(B, H, P, max_len)` prefill mask).
    encoder_lens: Vec<i32>,
    max_enc_len: i32,
}

impl DecodeState {
    /// Schedule asynchronous evaluation of the next-token array + updated KV cache
    /// so the GPU starts executing immediately while the CPU prepares the next step.
    pub fn async_eval_with(&self, token_arr: &Array) {
        let mut refs: Vec<&Array> = Vec::with_capacity(self.self_kv.len() * 2 + 1);
        refs.push(token_arr);
        for kv in &self.self_kv {
            refs.push(&kv.k);
            refs.push(&kv.v);
        }
        async_eval_all(&refs);
    }

    /// Keep only active batch rows (`keep`) and materialize them in one batched eval.
    pub fn retain(&mut self, keep: &[i32]) {
        let idx = Array::from_slice_i32(keep);
        for kv in &mut self.self_kv {
            kv.retain(&idx);
        }
        for kv in &mut self.cross_kv {
            *kv = (ops::take(&kv.0, &idx, 0), ops::take(&kv.1, &idx, 0));
        }
        if let Some(mask) = &self.cross_mask {
            self.cross_mask = Some(ops::take(mask, &idx, 0));
        }
        let mut refs: Vec<&Array> = Vec::with_capacity(self.self_kv.len() * 2 + self.cross_kv.len() * 2 + 1);
        for kv in &self.self_kv {
            refs.push(&kv.k);
            refs.push(&kv.v);
        }
        for kv in &self.cross_kv {
            refs.push(&kv.0);
            refs.push(&kv.1);
        }
        if let Some(mask) = &self.cross_mask {
            refs.push(mask);
        }
        eval_all(&refs);
    }
}

pub struct TransformerDecoderV2 {
    token_emb: Array, // (vocab, hidden) FP16 — tied output head
    bridge_w: Array,  // (hidden, enc_hidden) FP16
    pub layers: Vec<DecoderLayer>,
    final_norm: Array,
    hidden: i32,
    n_heads: i32,
    head_dim: i32,
    n_kv_heads: i32,
    rope_theta: f64,
    eps: f32,
}

impl TransformerDecoderV2 {
    pub fn load(weights: &MlxWeights, cfg: &V2Config) -> Result<Self> {
        let dec = &cfg.decoder_config;
        let n_heads = dec.num_attention_heads as i32;
        let head_dim = dec.head_dim as i32;
        let prefix = "transf_decoder._decoder.";

        let token_emb = weights.get_f16(&format!("{prefix}embedding.token_embedding.weight"))?;
        let bridge_w = weights.get_f16(&format!("{prefix}encoder_bridge.weight"))?;
        let final_norm = weights.get_f16(&format!("{prefix}final_norm.weight"))?;

        let mut layers = Vec::with_capacity(dec.num_hidden_layers);
        for i in 0..dec.num_hidden_layers {
            let layer_prefix = format!("{prefix}layers.{i}.");
            layers.push(DecoderLayer::load(weights, &layer_prefix, n_heads, head_dim)?);
        }
        let n_kv_heads = layers.first().map_or(n_heads, |l| l.self_attn.n_kv_heads);

        let decoder = Self {
            token_emb,
            bridge_w,
            layers,
            final_norm,
            hidden: dec.hidden_size as i32,
            n_heads,
            head_dim,
            n_kv_heads,
            rope_theta: dec.rope_parameters.rope_theta,
            eps: dec.rms_norm_eps as f32,
        };

        let mut all = Vec::with_capacity(decoder.layers.len() * 18 + 4);
        all.extend([&decoder.token_emb, &decoder.bridge_w, &decoder.final_norm]);
        for l in &decoder.layers {
            l.collect_arrays(&mut all);
        }
        eval_batched(&all);

        Ok(decoder)
    }

    /// Pre-compute cross-attention K/V for all layers in one batched GPU evaluation.
    pub fn start(&self, encoder_hs: &[Array], initial_kv_cap: i32) -> DecodeState {
        let batch = encoder_hs.len() as i32;
        let lens: Vec<i32> = encoder_hs.iter().map(|h| h.dim(1)).collect();
        let max_len = lens.iter().copied().max().unwrap_or(0);

        let memory = if encoder_hs.len() == 1 {
            ops::linear_no_bias(&encoder_hs[0], &self.bridge_w)
        } else {
            let padded: Vec<Array> = encoder_hs
                .iter()
                .map(|h| {
                    let pad = max_len - h.dim(1);
                    if pad == 0 {
                        h.shallow_clone()
                    } else {
                        ops::cat(&[h, &ops::zeros_f16(&[1, pad, h.dim(2)])], 1)
                    }
                })
                .collect();
            let refs: Vec<&Array> = padded.iter().collect();
            ops::linear_no_bias(&ops::cat(&refs, 0), &self.bridge_w)
        };

        let cross_mask = if lens.iter().all(|&l| l == max_len) {
            None
        } else {
            Some(Self::build_cross_mask(&lens, self.n_heads, 1, max_len))
        };

        let cross_kv: Vec<(Array, Array)> = self
            .layers
            .iter()
            .map(|layer| layer.cross_attn.project_kv(&memory, self.eps))
            .collect();

        // Evaluate all cross-KV tensors in one pass instead of 2 syncs per layer.
        let mut to_eval: Vec<&Array> = Vec::with_capacity(cross_kv.len() * 2 + 1);
        for (k, v) in &cross_kv {
            to_eval.push(k);
            to_eval.push(v);
        }
        if let Some(mask) = &cross_mask {
            to_eval.push(mask);
        }
        eval_all(&to_eval);

        let self_kv = (0..self.layers.len())
            .map(|_| LayerKvCache::new(batch, self.n_kv_heads, self.head_dim, initial_kv_cap))
            .collect();

        DecodeState {
            self_kv,
            cross_kv,
            cross_mask,
            encoder_lens: lens,
            max_enc_len: max_len,
        }
    }

    /// Build a contiguous boolean mask `(B, H, q_len, max_len)` (`1` = attend, `0` = padded).
    fn build_cross_mask(lens: &[i32], n_heads: i32, q_len: i32, max_len: i32) -> Array {
        let b_n = lens.len();
        let h_n = n_heads as usize;
        let q_n = q_len as usize;
        let s_n = max_len as usize;
        let mut m = vec![1u8; b_n * h_n * q_n * s_n];
        for (b, &len) in lens.iter().enumerate() {
            let valid = (len as usize).min(s_n);
            if valid == s_n {
                continue;
            }
            for h in 0..h_n {
                for q in 0..q_n {
                    let row = ((b * h_n + h) * q_n + q) * s_n;
                    m[row + valid..row + s_n].fill(0);
                }
            }
        }
        Array::from_bytes(
            &m,
            &[b_n as i32, n_heads, q_len, max_len],
            super::ffi::mlx_dtype::MLX_BOOL,
        )
    }

    /// Single-pass causal prefill of the entire prompt `[p0, p1, ..., p_{P-1}]`
    /// for all `batch` utterances simultaneously. Returns the unevaluated
    /// `(batch,)` u32 argmax array for the first generated token.
    pub fn prefill(&self, state: &mut DecodeState, prompt: &[i64], batch: i32) -> Array {
        let p_len = prompt.len() as i32;
        let mut ids = Vec::with_capacity((batch * p_len) as usize);
        for _ in 0..batch {
            for &t in prompt {
                ids.push(t as i32);
            }
        }
        let idx = Array::from_data_i32(&ids, &[batch, p_len]);
        let mut hidden = ops::take(&self.token_emb, &idx, 0); // (B, P, hidden) FP16
        let prefill_mask = state
            .cross_mask
            .as_ref()
            .map(|_| Self::build_cross_mask(&state.encoder_lens, self.n_heads, p_len, state.max_enc_len));

        for (i, layer) in self.layers.iter().enumerate() {
            hidden = layer.forward(
                &hidden,
                &mut state.self_kv[i],
                &state.cross_kv[i],
                prefill_mask.as_ref(),
                0,
                self.rope_theta,
                self.eps,
            );
        }

        // Only the last prompt position predicts the first transcript token.
        let last = ops::slice(&hidden, &[0, p_len - 1, 0], &[batch, p_len, self.hidden]);
        self.project_argmax(&last, batch)
    }

    /// Single-token decode step accepting the previous token IDs directly as a
    /// GPU `Array` of shape `(B,)` — zero CPU round-trip between steps!
    pub fn step_gpu(&self, state: &mut DecodeState, token_ids: &Array, position: i32) -> Array {
        let batch = token_ids.dim(0);
        let emb = ops::take(&self.token_emb, token_ids, 0); // (B, hidden) FP16
        let mut hidden = ops::reshape(&emb, &[batch, 1, self.hidden]);

        for (i, layer) in self.layers.iter().enumerate() {
            hidden = layer.forward(
                &hidden,
                &mut state.self_kv[i],
                &state.cross_kv[i],
                state.cross_mask.as_ref(),
                position,
                self.rope_theta,
                self.eps,
            );
        }

        self.project_argmax(&hidden, batch)
    }

    /// Final RMSNorm + tied-embedding matmul + GPU argmax → `(B,)` u32 `Array`.
    fn project_argmax(&self, hidden: &Array, batch: i32) -> Array {
        let hidden = ops::rms_norm(hidden, &self.final_norm, self.eps);
        let hidden_t = ops::transpose(&ops::reshape(&hidden, &[batch, self.hidden]), &[1, 0]);
        let logits = ops::matmul(&self.token_emb, &hidden_t); // (vocab, B) FP16
        ops::argmax(&logits, 0, false)
    }
}
