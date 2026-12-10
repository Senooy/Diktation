//! SOTA MLX inference loop for `cohere_asr_v2`:
//! - Single-pass causal prompt prefill
//! - `mlx_async_eval` double-buffered GPU/CPU token pipelining

use anyhow::Result;

use super::array::Array;
use super::decoder_v2::TransformerDecoderV2;
use super::encoder_v2::ConformerEncoderV2;
use super::timestamps_v2::TimestampHeads;
use crate::align::ChunkLogits;
use crate::tokenizer::Tokenizer;

/// Encode one utterance: `(1, n_mels, T)` FP16 → `(1, T', enc_hidden)` FP16.
pub fn encode_v2(
    mel: &Array,
    encoder: &ConformerEncoderV2,
    heads: Option<&TimestampHeads>,
) -> (Array, Option<ChunkLogits>) {
    let tap_layers = heads.map(TimestampHeads::tap_layers).unwrap_or_default();
    let (encoder_hs, taps) = encoder.forward_with_taps(mel, &tap_layers);
    encoder_hs.eval();
    let logits = heads.map(|h| h.logits(&taps, mel));
    drop(taps);
    (encoder_hs, logits)
}

/// Pipelined greedy decoding for `cohere_asr_v2`, batched over utterances.
///
/// Uses `mlx_async_eval` double-buffering so step `t+1` is already queued on
/// the Metal GPU while the CPU inspects step `t`'s token for EOS.
pub fn decode_v2(
    encoder_hs: &[Array],
    decoder: &TransformerDecoderV2,
    tokenizer: &Tokenizer,
    prompt: &[i64],
    eos_id: i64,
    max_new_tokens: usize,
) -> Result<Vec<String>> {
    let batch = encoder_hs.len();
    if batch == 0 || max_new_tokens == 0 {
        return Ok(vec![String::new(); batch]);
    }
    let eos_u32 = eos_id as u32;
    let initial_cap = (prompt.len() + 64).min(prompt.len() + max_new_tokens) as i32;
    let mut state = decoder.start(encoder_hs, initial_cap);

    // 1. Single-pass causal prompt prefill.
    let mut pending = decoder.prefill(&mut state, prompt, batch as i32);
    state.async_eval_with(&pending);

    let mut generated: Vec<Vec<i64>> = vec![Vec::with_capacity(64); batch];
    let mut position = prompt.len() as i32;

    if batch == 1 {
        // Fast single-utterance path (all normal dictations): full double-buffering.
        for step in 0..max_new_tokens {
            let next_pending = if step + 1 < max_new_tokens {
                let next = decoder.step_gpu(&mut state, &pending, position);
                state.async_eval_with(&next);
                Some(next)
            } else {
                None
            };
            let tok = pending.to_vec_u32()[0];
            if tok == eos_u32 {
                break;
            }
            generated[0].push(tok as i64);
            position += 1;
            if let Some(next) = next_pending {
                pending = next;
            }
        }
    } else {
        // Batched path (meetings / long recordings): double-buffered with lazy row compaction.
        let mut active: Vec<usize> = (0..batch).collect();
        let mut finished = vec![false; batch];
        let mut finished_count = 0usize;

        let mut step = 0usize;
        while step < max_new_tokens {
            // Queue the next step speculatively while GPU computes `pending`.
            let next_pending = if step + 1 < max_new_tokens {
                let next = decoder.step_gpu(&mut state, &pending, position);
                state.async_eval_with(&next);
                Some(next)
            } else {
                None
            };

            let toks = pending.to_vec_u32();
            for (row, &utt) in active.iter().enumerate() {
                if finished[row] {
                    continue;
                }
                if toks[row] == eos_u32 {
                    finished[row] = true;
                    finished_count += 1;
                } else {
                    generated[utt].push(toks[row] as i64);
                }
            }
            if finished_count == active.len() {
                break;
            }
            position += 1;
            step += 1;

            let Some(mut next_toks_arr) = next_pending else {
                break;
            };

            // Compact finished rows once at least 25% of the batch is done,
            // saving GPU work on the remaining long chunks without thrashing.
            if finished_count * 4 >= active.len() && active.len() > 2 {
                let keep: Vec<i32> = (0..active.len())
                    .filter(|&r| !finished[r])
                    .map(|r| r as i32)
                    .collect();
                let next_vals = next_toks_arr.to_vec_u32();
                let mut next_active = Vec::with_capacity(keep.len());
                let mut compact_toks = Vec::with_capacity(keep.len());
                for &r in &keep {
                    let r = r as usize;
                    let utt = active[r];
                    let tok = next_vals[r];
                    if tok != eos_u32 {
                        generated[utt].push(tok as i64);
                        next_active.push(utt);
                        compact_toks.push(tok as i32);
                    }
                }
                if next_active.is_empty() {
                    break;
                }
                let keep_for_state: Vec<i32> = keep
                    .iter()
                    .copied()
                    .filter(|&r| next_vals[r as usize] != eos_u32)
                    .collect();
                state.retain(&keep_for_state);
                active = next_active;
                finished = vec![false; active.len()];
                finished_count = 0;
                position += 1;
                step += 1;
                if step >= max_new_tokens {
                    break;
                }
                let tok_arr = Array::from_slice_i32(&compact_toks);
                next_toks_arr = decoder.step_gpu(&mut state, &tok_arr, position - 1);
                state.async_eval_with(&next_toks_arr);
            }

            pending = next_toks_arr;
        }
    }

    Ok(generated.iter().map(|g| tokenizer.decode(g)).collect())
}
