//! Cohere Transcribe 2.0 / 2.0 Nano model wrapper over the optimized MLX GPU backend.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use anyhow::{Context, Result};

pub use crate::align::Word;
use crate::align::{self, AlignSettings, Aligner, ChunkLogits};
use crate::audio::{MelConfig, MelExtractor};
use crate::config::{self, ProcessorConfig, V2Config};
use crate::mlx::array::Array;
use crate::mlx::decoder_v2::TransformerDecoderV2;
use crate::mlx::encoder_v2::ConformerEncoderV2;
use crate::mlx::inference::{decode_v2, encode_v2};
use crate::mlx::ops;
use crate::mlx::stream;
use crate::mlx::timestamps_v2::TimestampHeads;
use crate::mlx::weights::MlxWeights;
use crate::tokenizer::Tokenizer;

const NO_SPACE_LANGS: &[&str] = &["ja", "zh"];
const MIN_ENERGY_WINDOW_SAMPLES: usize = 1600;
const MAX_DECODE_BATCH: usize = 16;

/// Per-request decoding options.
pub struct TranscribeOptions<'a> {
    /// Language code, or `"auto"` to let Cohere 2 detect it among its 14 languages.
    pub language: &'a str,
    /// `"verbatim"` or `"clean"`. `None` uses the model default.
    pub transcript_mode: Option<&'a str>,
    /// Maximum tokens generated per chunk.
    pub max_tokens: usize,
    /// Compute word-level timestamps using the checkpoint's alignment heads.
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

/// Result of `Model::transcribe_detailed` / `Model::transcribe_segments`.
#[derive(Debug, Clone)]
pub struct Transcription {
    pub text: String,
    pub words: Option<Vec<Word>>,
    pub alignment_error: Option<String>,
}

/// One pre-segmented speech chunk with its timeline offset (in seconds).
#[derive(Debug, Clone, Copy)]
pub struct AudioChunk {
    pub start: usize,
    pub end: usize,
    pub offset_secs: f64,
}

pub struct Model {
    mel_extractor: MelExtractor,
    pub tokenizer: Tokenizer,
    pub supported_languages: Vec<String>,
    pub max_audio_clip_s: f64,
    pub overlap_chunk_second: f64,
    encoder: ConformerEncoderV2,
    decoder: TransformerDecoderV2,
    processor: ProcessorConfig,
    eos_id: i64,
    heads: Option<TimestampHeads>,
    model_dir: PathBuf,
    aligner: OnceLock<Aligner>,
}

impl Model {
    /// Load a `cohere_asr_v2` model (`cohere-transcribe-2.0` or `cohere-transcribe-2.0-nano`).
    pub fn load(model_dir: &Path) -> Result<Self> {
        anyhow::ensure!(
            model_dir.exists(),
            "Model directory does not exist: {:?}",
            model_dir
        );
        for required in &[
            "config.json",
            "model.safetensors",
            "tokenizer.json",
            "processor_config.json",
        ] {
            anyhow::ensure!(
                model_dir.join(required).exists(),
                "Missing required file '{}' in {:?}.",
                required,
                model_dir,
            );
        }
        anyhow::ensure!(
            config::is_v2(model_dir)?,
            "Only cohere_asr_v2 checkpoints are supported: {:?}",
            model_dir
        );

        let cfg = V2Config::load(model_dir)?;
        let processor = ProcessorConfig::load(model_dir)?;
        let tokenizer = Tokenizer::load(model_dir)?;
        let fe = &processor.feature_extractor;
        let mel_extractor = MelExtractor::new(MelConfig::from_feature_extractor(fe));

        stream::init_mlx(true);
        let weights = MlxWeights::load_native(model_dir.join("model.safetensors"))?;
        let encoder = ConformerEncoderV2::load(&weights, &cfg)
            .context("Failed to load ConformerEncoderV2")?;
        let decoder = TransformerDecoderV2::load(&weights, &cfg)
            .context("Failed to load TransformerDecoderV2")?;
        let heads = TimestampHeads::load(&weights, &cfg)
            .context("Failed to load word timestamp heads")?;
        drop(weights);

        Ok(Self {
            mel_extractor,
            tokenizer,
            supported_languages: processor.prompt_slots.language.values.clone(),
            max_audio_clip_s: fe.max_audio_clip_s,
            overlap_chunk_second: fe.overlap_chunk_second,
            encoder,
            decoder,
            processor,
            eos_id: cfg.eos_token_id,
            heads,
            model_dir: model_dir.to_path_buf(),
            aligner: OnceLock::new(),
        })
    }

    /// Run a tiny silent forward pass to pre-compile all Metal kernels and warm
    /// MLX's allocator so the very first dictation has zero cold-start latency.
    pub fn warmup(&self) {
        let dummy = vec![0.0f32; 8_000]; // 0.5 s of silence
        let opts = TranscribeOptions {
            language: "en",
            transcript_mode: Some("clean"),
            max_tokens: 4,
            word_timestamps: false,
        };
        let _ = self.transcribe(&dummy, &opts);
        stream::synchronize();
    }

    pub fn supports_word_timestamps(&self) -> bool {
        self.heads.is_some()
    }

    fn aligner(&self) -> Result<&Aligner> {
        if let Some(aligner) = self.aligner.get() {
            return Ok(aligner);
        }
        let aligner = Aligner::load(&self.model_dir)?;
        Ok(self.aligner.get_or_init(|| aligner))
    }

    /// Transcribe 16 kHz mono samples (automatically chunks long audio at quiet points).
    pub fn transcribe(&self, samples: &[f32], opts: &TranscribeOptions) -> Result<String> {
        Ok(self.transcribe_detailed(samples, opts)?.text)
    }

    /// Transcribe 16 kHz mono samples with optional word timestamps.
    pub fn transcribe_detailed(
        &self,
        samples: &[f32],
        opts: &TranscribeOptions,
    ) -> Result<Transcription> {
        if samples.is_empty() {
            return Ok(Transcription {
                text: String::new(),
                words: opts.word_timestamps.then(Vec::new),
                alignment_error: None,
            });
        }
        let sr = self.mel_extractor.cfg.sample_rate as f64;
        let chunks: Vec<AudioChunk> = self
            .split_audio_chunks(samples)
            .into_iter()
            .map(|(start, end)| AudioChunk {
                start,
                end,
                offset_secs: start as f64 / sr,
            })
            .collect();
        self.transcribe_chunks(samples, &chunks, opts)
    }

    /// Transcribe pre-segmented chunks (e.g. from VAD silence skipping in meetings)
    /// while preserving exact original timeline offsets for word timestamps.
    pub fn transcribe_chunks(
        &self,
        samples: &[f32],
        chunks: &[AudioChunk],
        opts: &TranscribeOptions,
    ) -> Result<Transcription> {
        if opts.word_timestamps {
            anyhow::ensure!(
                self.supports_word_timestamps(),
                "Word timestamps require a checkpoint with alignment heads."
            );
        }
        if samples.is_empty() || chunks.is_empty() {
            return Ok(Transcription {
                text: String::new(),
                words: opts.word_timestamps.then(Vec::new),
                alignment_error: None,
            });
        }

        let slots = &self.processor.prompt_slots;
        let language = match (opts.language, &slots.language.auto) {
            ("auto", Some(auto_token)) => auto_token.as_str(),
            (lang, _) => lang,
        };
        let mode = opts
            .transcript_mode
            .unwrap_or(&slots.transcript_mode.default);
        let prompt =
            self.tokenizer
                .build_prompt_v2(&self.processor.prompt_template, language, mode)?;
        let heads = self.heads.as_ref().filter(|_| opts.word_timestamps);

        let mut transcripts: Vec<String> = Vec::with_capacity(chunks.len());
        let mut chunk_logits: Vec<ChunkLogits> = Vec::new();

        for group in chunks.chunks(MAX_DECODE_BATCH) {
            let mels = self.mel_features_parallel(samples, group);
            let mut encoder_hs = Vec::with_capacity(mels.len());
            for (flat, shape) in &mels {
                let mel = ops::to_f16(&Array::from_data_f32(flat, shape));
                let (hs, logits) = encode_v2(&mel, &self.encoder, heads);
                encoder_hs.push(hs);
                chunk_logits.extend(logits);
            }
            transcripts.extend(decode_v2(
                &encoder_hs,
                &self.decoder,
                &self.tokenizer,
                &prompt,
                self.eos_id,
                opts.max_tokens,
            )?);
        }

        let parts: Vec<&str> = transcripts
            .iter()
            .map(|t| t.trim())
            .filter(|t| !t.is_empty())
            .collect();
        let no_space = NO_SPACE_LANGS.contains(&opts.language)
            || (opts.language == "auto" && align::is_chinese_or_japanese_script(&parts.concat()));
        let text = parts.join(if no_space { "" } else { " " });

        let (mut words, mut alignment_error) = (None, None);
        if opts.word_timestamps {
            let aligner = self.aligner()?;
            let settings = AlignSettings::from_processor(&self.processor);
            let aligned = align_chunks(aligner, &settings, &transcripts, &chunk_logits, no_space)?;

            let mut all_words = Vec::new();
            let mut errors: Vec<String> = Vec::new();
            for ((chunk_words, error), chunk) in aligned.into_iter().zip(chunks) {
                all_words.extend(align::offset_words(chunk_words, chunk.offset_secs));
                errors.extend(error);
            }
            words = Some(all_words);
            alignment_error = (!errors.is_empty()).then(|| errors.join(" "));
        }

        Ok(Transcription {
            text,
            words,
            alignment_error,
        })
    }

    /// Transcribe independent pre-segmented chunks in GPU batches (e.g. speaker
    /// turns from diarization), returning one trimmed transcript per chunk.
    pub fn transcribe_chunks_individual(
        &self,
        samples: &[f32],
        chunks: &[AudioChunk],
        opts: &TranscribeOptions,
    ) -> Result<Vec<String>> {
        if samples.is_empty() || chunks.is_empty() {
            return Ok(vec![String::new(); chunks.len()]);
        }

        let slots = &self.processor.prompt_slots;
        let language = match (opts.language, &slots.language.auto) {
            ("auto", Some(auto_token)) => auto_token.as_str(),
            (lang, _) => lang,
        };
        let mode = opts
            .transcript_mode
            .unwrap_or(&slots.transcript_mode.default);
        let prompt =
            self.tokenizer
                .build_prompt_v2(&self.processor.prompt_template, language, mode)?;

        let mut transcripts: Vec<String> = Vec::with_capacity(chunks.len());
        for group in chunks.chunks(MAX_DECODE_BATCH) {
            let mels = self.mel_features_parallel(samples, group);
            let mut encoder_hs = Vec::with_capacity(mels.len());
            for (flat, shape) in &mels {
                let mel = ops::to_f16(&Array::from_data_f32(flat, shape));
                let (hs, _) = encode_v2(&mel, &self.encoder, None);
                encoder_hs.push(hs);
            }
            let decoded = decode_v2(
                &encoder_hs,
                &self.decoder,
                &self.tokenizer,
                &prompt,
                self.eos_id,
                opts.max_tokens,
            )?;
            transcripts.extend(decoded.into_iter().map(|t| t.trim().to_string()));
        }
        Ok(transcripts)
    }

    fn split_audio_chunks(&self, samples: &[f32]) -> Vec<(usize, usize)> {
        let sr = self.mel_extractor.cfg.sample_rate as f64;
        let chunk_size = ((self.max_audio_clip_s * sr).round() as usize).max(1);
        let boundary_context = ((self.overlap_chunk_second * sr).round() as usize).max(1);
        let total = samples.len();

        if total <= chunk_size {
            return vec![(0, total)];
        }

        let mut chunks = Vec::new();
        let mut idx = 0;
        while idx < total {
            if idx + chunk_size >= total {
                chunks.push((idx, total));
                break;
            }
            let search_end = idx + chunk_size;
            let search_start = search_end.saturating_sub(boundary_context).max(idx);
            let split_point = if search_end <= search_start {
                search_end
            } else {
                find_split_point_energy(samples, search_start, search_end)
            };
            let split_point = split_point.min(total).max(idx + 1);
            chunks.push((idx, split_point));
            idx = split_point;
        }
        chunks
    }

    fn mel_features_parallel(
        &self,
        samples: &[f32],
        chunks: &[AudioChunk],
    ) -> Vec<(Vec<f32>, [i32; 3])> {
        let dither = self.mel_extractor.cfg.dither as f32;
        if chunks.len() == 1 {
            let c = chunks[0];
            let dithered = crate::dither::add_dither(&samples[c.start..c.end], dither);
            return vec![self.mel_extractor.compute_flat(&dithered)];
        }
        std::thread::scope(|scope| {
            let handles: Vec<_> = chunks
                .iter()
                .map(|&c| {
                    scope.spawn(move || {
                        let dithered = crate::dither::add_dither(&samples[c.start..c.end], dither);
                        self.mel_extractor.compute_flat(&dithered)
                    })
                })
                .collect();
            handles
                .into_iter()
                .map(|h| h.join().expect("mel feature thread panicked"))
                .collect()
        })
    }
}

fn align_chunks(
    aligner: &Aligner,
    settings: &AlignSettings,
    transcripts: &[String],
    chunk_logits: &[ChunkLogits],
    no_space: bool,
) -> Result<Vec<(Vec<Word>, Option<String>)>> {
    let align_one = |text: &String, logits: &ChunkLogits| {
        aligner.align_chunk(text.trim(), no_space, logits, settings)
    };
    if transcripts.len() == 1 {
        return Ok(vec![align_one(&transcripts[0], &chunk_logits[0])?]);
    }
    std::thread::scope(|scope| {
        let handles: Vec<_> = transcripts
            .iter()
            .zip(chunk_logits)
            .map(|(text, logits)| scope.spawn(move || align_one(text, logits)))
            .collect();
        handles
            .into_iter()
            .map(|h| h.join().expect("alignment thread panicked"))
            .collect()
    })
}

fn find_split_point_energy(samples: &[f32], start: usize, end: usize) -> usize {
    let segment = &samples[start..end];
    if segment.len() <= MIN_ENERGY_WINDOW_SAMPLES {
        return (start + end) / 2;
    }
    let mut min_energy = f64::INFINITY;
    let mut quietest = start;
    let upper = segment.len() - MIN_ENERGY_WINDOW_SAMPLES;
    for i in (0..upper).step_by(MIN_ENERGY_WINDOW_SAMPLES) {
        let window = &segment[i..i + MIN_ENERGY_WINDOW_SAMPLES];
        let energy = (window.iter().map(|&x| (x as f64) * (x as f64)).sum::<f64>()
            / window.len() as f64)
            .sqrt();
        if energy < min_energy {
            min_energy = energy;
            quietest = start + i;
        }
    }
    quietest
}
