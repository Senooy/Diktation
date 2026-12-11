//! Exécution ONNX Runtime de Cohere Transcribe 2.0 / 2.0 Nano :
//! `encoder/model.onnx` → `cache_init/model.onnx` → boucle autorégressive `decoder/model.onnx`.

use std::collections::HashMap;
use std::path::Path;
use std::sync::{Mutex, OnceLock};

use anyhow::{Context, Result, bail};
use ndarray::{Array2, Array4, ArrayD, IxDyn};
use ort::environment::Environment;
use ort::session::{Session, builder::GraphOptimizationLevel};
use ort::value::{DynValue, Tensor};
use serde::Deserialize;
use tokenizers::Tokenizer;

use crate::features::FrontendTables;

/// Un mot avec son horodatage début / fin (en secondes).
#[derive(Debug, Clone, PartialEq)]
pub struct Word {
    pub text: String,
    pub start: f64,
    pub end: f64,
}

/// Options de décodage (signature identique à `cohere-mlx`).
pub struct TranscribeOptions<'a> {
    pub language: &'a str,
    pub transcript_mode: Option<&'a str>,
    pub max_tokens: usize,
    pub word_timestamps: bool,
}

impl Default for TranscribeOptions<'_> {
    fn default() -> Self {
        Self {
            language: "auto",
            transcript_mode: Some("clean"),
            max_tokens: 448,
            word_timestamps: false,
        }
    }
}

#[derive(Debug, Clone)]
pub struct Transcription {
    pub text: String,
    pub words: Option<Vec<Word>>,
    pub alignment_error: Option<String>,
}

#[derive(Debug, Clone, Copy)]
pub struct AudioChunk {
    pub start: usize,
    pub end: usize,
    pub offset_secs: f64,
}

#[derive(Deserialize)]
struct ConfigRoot {
    onnx_bundle: OnnxBundleConfig,
}

#[derive(Deserialize)]
struct OnnxBundleConfig {
    feature_bins: usize,
    fft_size: usize,
    window_size: usize,
    hop_size: usize,
    preemphasis: f32,
    eos_token_id: i64,
    max_length: usize,
    prompts: HashMap<String, HashMap<String, Vec<i64>>>,
}

struct Sessions {
    encoder: Session,
    cache_init: Session,
    decoder: Session,
    merged_decoder: bool,
    past_kv_shapes: Vec<(String, usize, usize)>,
}

pub struct Model {
    frontend: FrontendTables,
    tokenizer: Tokenizer,
    config: OnnxBundleConfig,
    sessions: Mutex<Sessions>,
}

fn canonical(name: &str) -> &str {
    name.strip_prefix("input.")
        .or_else(|| name.strip_prefix("output."))
        .unwrap_or(name)
}

static ORT_ENV: OnceLock<Environment> = OnceLock::new();

fn ort_env() -> Result<&'static Environment> {
    if let Some(env) = ORT_ENV.get() {
        return Ok(env);
    }
    let env = ort::init()
        .with_name("diktation")
        .with_telemetry(false)
        .build()
        .map_err(|e| anyhow::anyhow!("initialisation ONNX Runtime : {e}"))?;
    Ok(ORT_ENV.get_or_init(|| env))
}

fn build_session(onnx_path: &Path) -> Result<Session> {
    let env = ort_env()?;
    let threads = std::thread::available_parallelism()
        .map(|n| n.get().min(8))
        .unwrap_or(4);
    let mut builder = Session::builder(env)
        .map_err(|e| anyhow::anyhow!("{e}"))?
        .with_optimization_level(GraphOptimizationLevel::Level3)
        .map_err(|e| anyhow::anyhow!("{e}"))?
        .with_intra_threads(threads)
        .map_err(|e| anyhow::anyhow!("{e}"))?;

    // Active l'accélération GPU si compilée (CUDA / DirectML / CoreML) avec
    // repli CPU automatique.
    #[cfg(feature = "cuda")]
    {
        builder = builder
            .with_execution_providers([
                ort::execution_providers::CUDAExecutionProvider::default().build(),
                ort::execution_providers::CPUExecutionProvider::default().build(),
            ])
            .map_err(|e| anyhow::anyhow!("{e}"))?;
    }
    #[cfg(all(not(feature = "cuda"), feature = "directml"))]
    {
        builder = builder
            .with_execution_providers([
                ort::execution_providers::DirectMLExecutionProvider::default().build(),
                ort::execution_providers::CPUExecutionProvider::default().build(),
            ])
            .map_err(|e| anyhow::anyhow!("{e}"))?;
    }
    #[cfg(all(not(feature = "cuda"), not(feature = "directml"), feature = "coreml"))]
    {
        builder = builder
            .with_execution_providers([
                ort::execution_providers::CoreMLExecutionProvider::default().build(),
                ort::execution_providers::CPUExecutionProvider::default().build(),
            ])
            .map_err(|e| anyhow::anyhow!("{e}"))?;
    }

    builder
        .commit_from_file(onnx_path)
        .map_err(|e| anyhow::anyhow!("échec chargement ONNX {} : {e}", onnx_path.display()))
}

impl Model {
    pub fn load(model_dir: &Path) -> Result<Self> {
        let cfg_raw = std::fs::read_to_string(model_dir.join("config.json"))
            .context("config.json manquant dans le modèle ONNX")?;
        let root: ConfigRoot = serde_json::from_str(&cfg_raw)
            .context("config.json ONNX invalide")?;
        let config = root.onnx_bundle;

        let frontend = FrontendTables::load(
            &model_dir.join("frontend.f32"),
            config.fft_size,
            config.hop_size,
            config.window_size,
            config.feature_bins,
            config.preemphasis,
        )?;

        let tokenizer = Tokenizer::from_file(model_dir.join("tokenizer.json"))
            .map_err(|e| anyhow::anyhow!("tokenizer.json : {e}"))?;

        let encoder = build_session(&model_dir.join("encoder/model.onnx"))?;
        let cache_init = build_session(&model_dir.join("cache_init/model.onnx"))?;
        let decoder = build_session(&model_dir.join("decoder/model.onnx"))?;

        let merged_decoder = decoder.inputs().iter().any(|i| i.name() == "position_ids");
        let mut past_kv_shapes = Vec::new();
        for inp in decoder.inputs() {
            let name = inp.name();
            if (name.starts_with("past_key_values.") || name.contains("self_attention_cache"))
                && let Some(shape) = inp.dtype().tensor_shape()
            {
                let h = shape.get(1).copied().unwrap_or(8).max(1) as usize;
                let d = shape.get(3).copied().unwrap_or(64).max(1) as usize;
                past_kv_shapes.push((canonical(name).to_string(), h, d));
            }
        }

        Ok(Self {
            frontend,
            tokenizer,
            config,
            sessions: Mutex::new(Sessions {
                encoder,
                cache_init,
                decoder,
                merged_decoder,
                past_kv_shapes,
            }),
        })
    }

    pub fn warmup(&self) {
        // Les graphes ONNX sont déjà optimisés lors de `commit_from_file`.
    }

    pub fn supports_word_timestamps(&self) -> bool {
        false
    }

    pub fn transcribe(&self, samples: &[f32], opts: &TranscribeOptions) -> Result<String> {
        let lang = if self.config.prompts.contains_key(opts.language) {
            opts.language
        } else {
            "auto"
        };
        let mode = opts.transcript_mode.unwrap_or("clean");
        let prompt = self
            .config
            .prompts
            .get(lang)
            .and_then(|m| m.get(mode).or_else(|| m.values().next()))
            .context("prompt introuvable pour la langue demandée")?;

        let (feats, mask) = self.frontend.extract(samples)?;
        let mut sess = self.sessions.lock().unwrap_or_else(|e| e.into_inner());

        // 1. Encodeur Conformer
        let feats_val: DynValue = Tensor::from_array(feats)?.into_dyn();
        let mask_val: DynValue = Tensor::from_array(mask)?.into_dyn();
        let enc_inputs = vec![
            ("input_features".to_string(), feats_val),
            ("attention_mask".to_string(), mask_val),
        ];
        let enc_outputs = run_named(&mut sess.encoder, enc_inputs)?;

        let hidden = enc_outputs
            .get("last_hidden_state")
            .context("sortie encodeur last_hidden_state manquante")?
            .clone();
        let enc_mask_bool = enc_outputs
            .get("attention_mask")
            .context("sortie encodeur attention_mask manquante")?
            .clone();

        // 2. Initialisation du cache cross-attention
        let init_inputs = vec![
            (
                "encoder_outputs.last_hidden_state".to_string(),
                hidden.to_dyn_value()?,
            ),
            (
                "encoder_outputs.attention_mask".to_string(),
                enc_mask_bool.to_dyn_value()?,
            ),
        ];
        let mut state_map = run_named(&mut sess.cache_init, init_inputs)?;

        // 3. Décodeur autorégressif
        let max_new = opts
            .max_tokens
            .min(self.config.max_length.saturating_sub(prompt.len()));
        let s = &mut *sess;
        let generated = if s.merged_decoder {
            decode_merged(
                &mut s.decoder,
                &s.past_kv_shapes,
                &mut state_map,
                &enc_mask_bool,
                prompt,
                self.config.eos_token_id,
                max_new,
            )?
        } else {
            decode_single_token(
                &mut s.decoder,
                &s.past_kv_shapes,
                &mut state_map,
                &enc_mask_bool,
                prompt,
                self.config.eos_token_id,
                max_new,
            )?
        };

        let ids: Vec<u32> = generated.into_iter().map(|t| t as u32).collect();
        let text = self
            .tokenizer
            .decode(&ids, true)
            .map_err(|e| anyhow::anyhow!("décodage tokenizer : {e}"))?;
        Ok(text.trim().to_string())
    }

    pub fn transcribe_chunks(
        &self,
        samples: &[f32],
        chunks: &[AudioChunk],
        opts: &TranscribeOptions,
    ) -> Result<Transcription> {
        let texts = self.transcribe_chunks_individual(samples, chunks, opts)?;
        let joined = texts
            .into_iter()
            .filter(|t| !t.trim().is_empty())
            .collect::<Vec<_>>()
            .join(" ");
        Ok(Transcription {
            text: joined,
            words: None,
            alignment_error: None,
        })
    }

    pub fn transcribe_chunks_individual(
        &self,
        samples: &[f32],
        chunks: &[AudioChunk],
        opts: &TranscribeOptions,
    ) -> Result<Vec<String>> {
        let mut out = Vec::with_capacity(chunks.len());
        for c in chunks {
            let slice = &samples[c.start..c.end.min(samples.len())];
            if slice.len() < 400 {
                out.push(String::new());
                continue;
            }
            out.push(self.transcribe(slice, opts)?);
        }
        Ok(out)
    }
}

#[derive(Clone)]
enum OwnedTensor {
    F32(ArrayD<f32>),
    Bool(ArrayD<bool>),
    I64(ArrayD<i64>),
}

impl OwnedTensor {
    fn to_dyn_value(&self) -> Result<DynValue> {
        Ok(match self {
            OwnedTensor::F32(a) => Tensor::from_array(a.clone())?.into_dyn(),
            OwnedTensor::Bool(a) => Tensor::from_array(a.clone())?.into_dyn(),
            OwnedTensor::I64(a) => Tensor::from_array(a.clone())?.into_dyn(),
        })
    }
}

fn run_named(
    session: &mut Session,
    provided: Vec<(String, DynValue)>,
) -> Result<HashMap<String, OwnedTensor>> {
    let mut map: HashMap<String, DynValue> = provided.into_iter().collect();
    let input_names: Vec<String> = session.inputs().iter().map(|i| i.name().to_string()).collect();
    let mut ordered: Vec<(String, DynValue)> = Vec::with_capacity(input_names.len());
    for name in input_names {
        let key = canonical(&name).to_string();
        let val = map
            .remove(&name)
            .or_else(|| map.remove(&key))
            .with_context(|| format!("entrée ONNX manquante : {name}"))?;
        ordered.push((name, val));
    }

    let outputs = session.run(ordered)?;
    let mut result = HashMap::new();
    for (name, val) in outputs.iter() {
        let key = canonical(name).to_string();
        if let Ok(arr) = val.try_extract_array::<f32>() {
            result.insert(key, OwnedTensor::F32(arr.to_owned()));
        } else if let Ok(arr) = val.try_extract_array::<bool>() {
            result.insert(key, OwnedTensor::Bool(arr.to_owned()));
        } else if let Ok(arr) = val.try_extract_array::<i64>() {
            result.insert(key, OwnedTensor::I64(arr.to_owned()));
        }
    }
    Ok(result)
}

fn decode_merged(
    decoder: &mut Session,
    past_kv_shapes: &[(String, usize, usize)],
    state: &mut HashMap<String, OwnedTensor>,
    enc_mask: &OwnedTensor,
    prompt: &[i64],
    eos_id: i64,
    max_new: usize,
) -> Result<Vec<i64>> {
    let OwnedTensor::Bool(mask_arr) = enc_mask else {
        bail!("attention_mask booléen attendu");
    };
    let seq_len = mask_arr.shape()[1];
    let mut cross_bias = Array4::<f32>::zeros((1, 1, 1, seq_len));
    for i in 0..seq_len {
        cross_bias[[0, 0, 0, i]] = if mask_arr[[0, i]] { 0.0 } else { -1e4 };
    }
    state.insert("cross_bias".into(), OwnedTensor::F32(cross_bias.into_dyn()));

    for (name, h, d) in past_kv_shapes {
        state.insert(
            name.clone(),
            OwnedTensor::F32(Array4::<f32>::zeros((1, *h, 0, *d)).into_dyn()),
        );
    }

    let mut tokens: Vec<i64> = prompt.to_vec();
    let mut position: i64 = 0;
    let mut generated = Vec::new();

    for _ in 0..max_new {
        let tlen = tokens.len();
        let input_ids = Array2::from_shape_vec((1, tlen), tokens.clone())?;
        let pos_ids = Array2::from_shape_vec(
            (1, tlen),
            (position..position + tlen as i64).collect(),
        )?;

        let mut step_inputs: Vec<(String, DynValue)> = Vec::with_capacity(state.len() + 2);
        for (k, v) in state.iter() {
            step_inputs.push((k.clone(), v.to_dyn_value()?));
        }
        step_inputs.push(("input_ids".into(), Tensor::from_array(input_ids)?.into_dyn()));
        step_inputs.push(("position_ids".into(), Tensor::from_array(pos_ids)?.into_dyn()));

        let outputs = run_named(decoder, step_inputs)?;
        let token = argmax_last_logits(
            outputs
                .get("logits")
                .context("sortie décodeur logits manquante")?,
        )?;
        if token == eos_id {
            break;
        }
        generated.push(token);
        position += tlen as i64;
        tokens = vec![token];

        for (k, v) in outputs {
            if let Some(rest) = k.strip_prefix("present.") {
                state.insert(format!("past_key_values.{rest}"), v);
            }
        }
    }

    Ok(generated)
}

fn decode_single_token(
    decoder: &mut Session,
    past_kv_shapes: &[(String, usize, usize)],
    state: &mut HashMap<String, OwnedTensor>,
    enc_mask: &OwnedTensor,
    prompt: &[i64],
    eos_id: i64,
    max_new: usize,
) -> Result<Vec<i64>> {
    state.insert("encoder_outputs.attention_mask".into(), enc_mask.clone());
    for (name, h, d) in past_kv_shapes {
        state.insert(
            name.clone(),
            OwnedTensor::F32(Array4::<f32>::zeros((1, *h, 0, *d)).into_dyn()),
        );
    }

    let mut step = |tok: i64| -> Result<i64> {
        let input_ids = Array2::from_shape_vec((1, 1), vec![tok])?;
        let mut step_inputs: Vec<(String, DynValue)> = Vec::with_capacity(state.len() + 1);
        for (k, v) in state.iter() {
            step_inputs.push((k.clone(), v.to_dyn_value()?));
        }
        step_inputs.push((
            "decoder_input_ids".into(),
            Tensor::from_array(input_ids)?.into_dyn(),
        ));
        let outputs = run_named(decoder, step_inputs)?;
        let next = argmax_last_logits(
            outputs
                .get("logits")
                .context("sortie décodeur logits manquante")?,
        )?;
        for (k, v) in outputs {
            if k.starts_with("cache.") {
                state.insert(k, v);
            }
        }
        Ok(next)
    };

    let mut next_token = eos_id;
    for &tok in prompt {
        next_token = step(tok)?;
    }
    let mut generated = Vec::new();
    for _ in 0..max_new {
        if next_token == eos_id {
            break;
        }
        generated.push(next_token);
        next_token = step(next_token)?;
    }
    Ok(generated)
}

fn argmax_last_logits(tensor: &OwnedTensor) -> Result<i64> {
    let OwnedTensor::F32(arr) = tensor else {
        bail!("logits f32 attendus");
    };
    let shape = arr.shape();
    let vocab = *shape.last().context("forme logits vide")?;
    let slice = arr
        .as_slice()
        .context("logits non contigus en mémoire")?;
    let start = slice.len().saturating_sub(vocab);
    let last = &slice[start..];
    let mut best_i = 0usize;
    let mut best_v = f32::NEG_INFINITY;
    for (i, &v) in last.iter().enumerate() {
        if v > best_v {
            best_v = v;
            best_i = i;
        }
    }
    Ok(best_i as i64)
}

impl Default for AudioChunk {
    fn default() -> Self {
        Self {
            start: 0,
            end: 0,
            offset_secs: 0.0,
        }
    }
}

#[allow(dead_code)]
fn _assert_dyn_shape(_: IxDyn) {}
