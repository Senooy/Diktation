//! Moteur de transcription local dédié à **Cohere Transcribe 2.0** et
//! **Cohere Transcribe 2.0 Nano** sur GPU Apple Silicon (MLX FP16).
//!
//! Deux profils optimisés :
//! - **Dictée (`transcribe`)** : rognage VAD des silences de début/fin,
//!   pré-compilation Metal au chargement (`warmup`), mode `clean`.
//! - **Réunion (`transcribe_meeting` & `transcribe_turn_chunks`)** : suppression
//!   VAD des longs blancs (> 1,2 s), découpage aux pauses naturelles, décodage
//!   GPU par lots (jusqu'à 16 tronçons en parallèle), et horodatage mot à mot
//!   natif recalé sur la chronologie d'origine.

use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use anyhow::{Context as _, Result, bail};
#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
pub use cohere_mlx::model::AudioChunk;
#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
use cohere_mlx::model::{Model, TranscribeOptions, Word};
#[cfg(not(all(target_os = "macos", target_arch = "aarch64")))]
pub use cohere_ort::model::AudioChunk;
#[cfg(not(all(target_os = "macos", target_arch = "aarch64")))]
use cohere_ort::model::{Model, TranscribeOptions, Word};

pub fn backend_name() -> &'static str {
    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    {
        "mlx"
    }
    #[cfg(not(all(target_os = "macos", target_arch = "aarch64")))]
    {
        "onnx"
    }
}

use crate::i18n::tr;
use crate::vad;

/// Échantillonnage attendu par Cohere Transcribe 2.0.
pub const SAMPLE_RATE: u32 = 16_000;

/// Écrit dans le dossier d'un modèle une fois tous ses fichiers vérifiés.
pub const COMPLETE_MARKER: &str = ".diktation-complete";

/// Identifiant du modèle par défaut (recommandé : rapide, léger, précis).
pub const DEFAULT_MODEL: &str = "cohere-transcribe-2.0-nano";

/// Fichier d'un modèle Hugging Face : nom, taille exacte et empreinte SHA-256.
#[derive(Clone, Copy, Debug)]
pub struct ModelFileSpec {
    pub name: &'static str,
    pub bytes: u64,
    pub sha256: &'static str,
}

/// Modèle du catalogue Cohere Transcribe 2.
pub struct ModelSpec {
    pub file: &'static str,
    title_fr: &'static str,
    title_en: &'static str,
    subtitle_fr: &'static str,
    subtitle_en: &'static str,
    pub bytes: u64,
    pub recommended: bool,
    pub languages: &'static [&'static str],
    hf_repo: &'static str,
    hf_rev: &'static str,
    pub files: &'static [ModelFileSpec],
}

impl ModelSpec {
    pub fn title(&self) -> &'static str {
        tr(self.title_fr, self.title_en)
    }

    pub fn subtitle(&self) -> &'static str {
        tr(self.subtitle_fr, self.subtitle_en)
    }

    pub fn label(&self) -> String {
        format!("{} · {}", self.title(), self.subtitle())
    }

    pub fn downloads(&self) -> Vec<(String, String, u64, &'static str)> {
        self.files
            .iter()
            .map(|f| {
                (
                    f.name.to_string(),
                    format!("https://huggingface.co/{}/resolve/{}/{}", self.hf_repo, self.hf_rev, f.name),
                    f.bytes,
                    f.sha256,
                )
            })
            .collect()
    }

    pub fn installed_in(&self, dir: &Path) -> Option<PathBuf> {
        let root = dir.join(self.file);
        if !root.join(COMPLETE_MARKER).exists() {
            return None;
        }
        #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
        let sizes_ok = self
            .files
            .iter()
            .all(|f| std::fs::metadata(root.join(f.name)).is_ok_and(|md| md.len() == f.bytes));
        #[cfg(not(all(target_os = "macos", target_arch = "aarch64")))]
        let sizes_ok = root.join("encoder/model.onnx").is_file()
            && root.join("encoder/model.onnx.data").is_file()
            && root.join("cache_init/model.onnx").is_file()
            && root.join("decoder/model.onnx").is_file()
            && root.join("tokenizer.json").is_file();
        sizes_ok.then_some(root)
    }

    pub fn supports(&self, language: &str) -> bool {
        language == "auto" || self.languages.contains(&language)
    }
}

/// Les 14 langues prises en charge par Cohere Transcribe 2 (avec détection auto).
pub const COHERE_LANGUAGES: &[&str] = &[
    "en", "fr", "de", "es", "it", "pt", "nl", "pl", "el", "ar", "ja", "zh", "ko", "vi",
];

#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
const COHERE2_NANO_FILES: &[ModelFileSpec] = &[
    ModelFileSpec {
        name: "config.json",
        bytes: 1_936,
        sha256: "257e3681520efc671c34dc065cb04efdb93cb0688ace7654ea2662e5ee506d95",
    },
    ModelFileSpec {
        name: "processor_config.json",
        bytes: 1_187,
        sha256: "c6b8badb39b4621af0348edf9c2fca088ff178d8b6e664933c5023ced493b773",
    },
    ModelFileSpec {
        name: "tokenizer.json",
        bytes: 1_816_684,
        sha256: "e1d0e811976d86979b8d4320d26b52c626b45588b1d9bb39846613bdb054fee5",
    },
    ModelFileSpec {
        name: "model.safetensors",
        bytes: 912_147_414,
        sha256: "4b59b6cec716eb988ac7e2e519293d42c5ddd6c615f58914849508f6d2bedc14",
    },
];
#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
const COHERE2_NANO_BYTES: u64 = 1_936 + 1_187 + 1_816_684 + 912_147_414;

#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
const COHERE2_FILES: &[ModelFileSpec] = &[
    ModelFileSpec {
        name: "config.json",
        bytes: 1_938,
        sha256: "ef82fbeab78cb16d616784ca68a0b718c1fefde75bb22de1703fb7a9fa006a68",
    },
    ModelFileSpec {
        name: "processor_config.json",
        bytes: 1_187,
        sha256: "c6b8badb39b4621af0348edf9c2fca088ff178d8b6e664933c5023ced493b773",
    },
    ModelFileSpec {
        name: "tokenizer.json",
        bytes: 1_816_684,
        sha256: "e1d0e811976d86979b8d4320d26b52c626b45588b1d9bb39846613bdb054fee5",
    },
    ModelFileSpec {
        name: "model.safetensors",
        bytes: 4_294_823_566,
        sha256: "fa297096a0ca09110b7d21c89a8987ed5e8bfbd377809221dd45f0da11319e30",
    },
];
#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
const COHERE2_BYTES: u64 = 1_938 + 1_187 + 1_816_684 + 4_294_823_566;

#[cfg(not(all(target_os = "macos", target_arch = "aarch64")))]
const COHERE2_NANO_FILES: &[ModelFileSpec] = &[
    ModelFileSpec {
        name: "config.json",
        bytes: 11_722,
        sha256: "116dbc63cec3d0e1b0400ae0cc97e834b6e8367229179e69c83798c566786a4f",
    },
    ModelFileSpec {
        name: "frontend.f32",
        bytes: 133_184,
        sha256: "9146ac7cbdcc9daa9d28e4ef7ee9959b44a6990a30e8af2698ead4ab49176f9f",
    },
    ModelFileSpec {
        name: "tokenizer.json",
        bytes: 1_816_684,
        sha256: "e1d0e811976d86979b8d4320d26b52c626b45588b1d9bb39846613bdb054fee5",
    },
    ModelFileSpec {
        name: "encoder/model.onnx",
        bytes: 524_810,
        sha256: "b691c5c0c0c446a8fd6b44de428eff7041c0f49ca06c86ccb7fd0f9b5effaa33",
    },
    ModelFileSpec {
        name: "encoder/model.onnx.data.bsgz",
        bytes: 205_877_976,
        sha256: "c1bbe19608d61f0296c2c3e54b7423e68ead2a347bef7350dd688d5f434d4ea9",
    },
    ModelFileSpec {
        name: "cache_init/model.onnx",
        bytes: 11_955,
        sha256: "a890b3b7f34edc7a721852155380418f3cc95c8f88204c07a4005aa8756b7888",
    },
    ModelFileSpec {
        name: "cache_init/model.onnx.data.bsgz",
        bytes: 4_206_269,
        sha256: "95a43b7152f665fe9616e9fa5886bed9f3ed9b69bb99b214d4b811c4d2213cc6",
    },
    ModelFileSpec {
        name: "decoder/model.onnx",
        bytes: 235_381,
        sha256: "29a52b7c228dce41c68e9ca404449d29de05280aa237fe48c3ce655a6de3a8fa",
    },
    ModelFileSpec {
        name: "decoder/model.onnx.data.bsgz",
        bytes: 70_880_047,
        sha256: "eedfd7c657c4ac80c3d81348776754c6d99d62d7480e07b7f0394064800c6225",
    },
];
#[cfg(not(all(target_os = "macos", target_arch = "aarch64")))]
const COHERE2_NANO_BYTES: u64 = 11_722
    + 133_184
    + 1_816_684
    + 524_810
    + 205_877_976
    + 11_955
    + 4_206_269
    + 235_381
    + 70_880_047;

#[cfg(not(all(target_os = "macos", target_arch = "aarch64")))]
const COHERE2_FILES: &[ModelFileSpec] = &[
    ModelFileSpec {
        name: "config.json",
        bytes: 9_996,
        sha256: "621e79bf763d438eb635d3500311f520db256026bdcf7e30226867ba5f7671f0",
    },
    ModelFileSpec {
        name: "frontend.f32",
        bytes: 133_184,
        sha256: "9146ac7cbdcc9daa9d28e4ef7ee9959b44a6990a30e8af2698ead4ab49176f9f",
    },
    ModelFileSpec {
        name: "tokenizer.json",
        bytes: 1_816_684,
        sha256: "e1d0e811976d86979b8d4320d26b52c626b45588b1d9bb39846613bdb054fee5",
    },
    ModelFileSpec {
        name: "encoder/model.onnx",
        bytes: 1_065_220,
        sha256: "c10103215289de448e5bcc4d8c0d371826fb36eda7bddaba1756f7c4c9e2e48f",
    },
    ModelFileSpec {
        name: "encoder/model.onnx.data.bsgz",
        bytes: 2_082_920_773,
        sha256: "8d911d4e0f3553a25173154fa03e779a14738f64688489cc3c678195b215ad36",
    },
    ModelFileSpec {
        name: "cache_init/model.onnx",
        bytes: 24_550,
        sha256: "8785008f1b03c6d632af4ed87287da80c00d69681d1014402199fea658625abd",
    },
    ModelFileSpec {
        name: "cache_init/model.onnx.data.bsgz",
        bytes: 18_190_937,
        sha256: "997e596a9d1cad9154647ceba27007818c151686523dd4a6a7077034252e98cd",
    },
    ModelFileSpec {
        name: "decoder/model.onnx",
        bytes: 140_068,
        sha256: "4eca4ff99b1a297979de0a49c16dab2ada6272beb6a92f7d2f07533358ea55d1",
    },
    ModelFileSpec {
        name: "decoder/model.onnx.data.bsgz",
        bytes: 191_270_406,
        sha256: "bae3e55df20c24d468f29d68cd841cabd6d9b8a0966b77455ecb7dda969a22d0",
    },
];
#[cfg(not(all(target_os = "macos", target_arch = "aarch64")))]
const COHERE2_BYTES: u64 = 9_996
    + 133_184
    + 1_816_684
    + 1_065_220
    + 2_082_920_773
    + 24_550
    + 18_190_937
    + 140_068
    + 191_270_406;

/// Catalogue exclusif Cohere Transcribe 2 (MLX FP16 sur Apple Silicon, ONNX sur Windows/Linux).
#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
pub const MODELS: [ModelSpec; 2] = [
    ModelSpec {
        file: "cohere-transcribe-2.0-nano",
        title_fr: "Cohere Transcribe 2 Nano",
        title_en: "Cohere Transcribe 2 Nano",
        subtitle_fr: "instantané et précis, ~1 Go RAM · 14 langues",
        subtitle_en: "instant and accurate, ~1 GB RAM · 14 languages",
        bytes: COHERE2_NANO_BYTES,
        recommended: true,
        languages: COHERE_LANGUAGES,
        hf_repo: "CohereLabs/cohere-transcribe-2.0-nano",
        hf_rev: "5c711e69110b7a9759876fe2e1ad4d831ab7bdc8",
        files: COHERE2_NANO_FILES,
    },
    ModelSpec {
        file: "cohere-transcribe-2.0",
        title_fr: "Cohere Transcribe 2",
        title_en: "Cohere Transcribe 2",
        subtitle_fr: "précision maximale, ~4,5 Go RAM · 14 langues",
        subtitle_en: "maximum accuracy, ~4.5 GB RAM · 14 languages",
        bytes: COHERE2_BYTES,
        recommended: false,
        languages: COHERE_LANGUAGES,
        hf_repo: "CohereLabs/cohere-transcribe-2.0",
        hf_rev: "48365bd792a8542f8a833ee468c261106a9dc80d",
        files: COHERE2_FILES,
    },
];

#[cfg(not(all(target_os = "macos", target_arch = "aarch64")))]
pub const MODELS: [ModelSpec; 2] = [
    ModelSpec {
        file: "cohere-transcribe-2.0-nano",
        title_fr: "Cohere Transcribe 2 Nano",
        title_en: "Cohere Transcribe 2 Nano",
        subtitle_fr: "instantané et léger (~280 Mo ONNX) · 14 langues",
        subtitle_en: "instant and lightweight (~280 MB ONNX) · 14 languages",
        bytes: COHERE2_NANO_BYTES,
        recommended: true,
        languages: COHERE_LANGUAGES,
        hf_repo: "whisperian/cohere-transcribe-2.0-nano-onnx",
        hf_rev: "0f160e8363f4febc59b4d8524a12239995f25b5f",
        files: COHERE2_NANO_FILES,
    },
    ModelSpec {
        file: "cohere-transcribe-2.0",
        title_fr: "Cohere Transcribe 2",
        title_en: "Cohere Transcribe 2",
        subtitle_fr: "précision maximale (~2,3 Go ONNX) · 14 langues",
        subtitle_en: "maximum accuracy (~2.3 GB ONNX) · 14 languages",
        bytes: COHERE2_BYTES,
        recommended: false,
        languages: COHERE_LANGUAGES,
        hf_repo: "whisperian/cohere-transcribe-2.0-onnx",
        hf_rev: "071338ee1b32442cd2d9b2af49a00eed86765284",
        files: COHERE2_FILES,
    },
];

pub const CATALOG: &[ModelSpec] = &MODELS;

pub fn spec(file: &str) -> Option<&'static ModelSpec> {
    MODELS.iter().find(|m| m.file == file)
}

pub fn install_dir() -> PathBuf {
    crate::prefs::data_dir().join("models")
}

pub fn model_dirs() -> Vec<PathBuf> {
    vec![install_dir()]
}

pub fn available_models() -> Vec<PathBuf> {
    let dirs = model_dirs();
    MODELS
        .iter()
        .filter_map(|m| dirs.iter().find_map(|d| m.installed_in(d)))
        .collect()
}

pub fn id_of(path: &Path) -> String {
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    spec(&name).map_or(name, |m| m.file.to_string())
}

pub fn resolve_model(pref: &str) -> Option<PathBuf> {
    let models = available_models();
    models
        .iter()
        .find(|p| id_of(p) == pref)
        .or_else(|| models.first())
        .cloned()
}

/// Résultat d'une transcription de dictée.
pub struct Output {
    pub text: String,
    pub millis: u128,
}

/// Segment horodaté d'une réunion.
#[derive(Clone, Debug)]
pub struct MeetingSegment {
    pub start: f64,
    pub end: f64,
    pub text: String,
}

/// Résultat complet d'une transcription de réunion.
pub struct MeetingOutput {
    pub text: String,
    pub segments: Vec<MeetingSegment>,
    pub words: Vec<Word>,
    pub millis: u128,
    pub audio_secs: f64,
    pub speech_secs: f64,
}

pub struct Engine {
    /// Sérialise l'accès au GPU MLX (empêche qu'une re-transcription, une
    /// réunion ou une tâche de fond n'entre en conflit avec une dictée).
    model: Mutex<Box<Model>>,
    pub model_path: PathBuf,
}

impl Engine {
    pub fn load(model_dir: &Path) -> Result<Self> {
        let model = Model::load(model_dir)
            .with_context(|| format!("chargement de {}", model_dir.display()))?;
        // Pré-compile les shaders Metal une fois au chargement pour que la
        // toute première dictée bénéficie de la latence à chaud.
        model.warmup();
        Ok(Self {
            model: Mutex::new(Box::new(model)),
            model_path: model_dir.to_path_buf(),
        })
    }

    fn resolve_lang<'a>(&self, language: &'a str) -> &'a str {
        if COHERE_LANGUAGES.contains(&language) {
            language
        } else {
            "auto"
        }
    }

    /// Transcrit une dictée (16 kHz mono f32) avec rognage VAD des silences.
    /// Pour les dictées longues (> 30 s), saute automatiquement les longs
    /// blancs et décode les tronçons par lots sur le GPU.
    pub fn transcribe(&self, samples: &[f32], language: &str) -> Result<Output> {
        let started = std::time::Instant::now();
        if samples.iter().any(|x| !x.is_finite()) {
            bail!("audio contains non-finite samples");
        }
        if samples.len() < (SAMPLE_RATE as usize) / 4 {
            bail!(tr("enregistrement trop court", "recording too short"));
        }
        // Un silence numérique pur ne doit jamais produire de texte.
        if samples.iter().all(|x| x.abs() < 1e-5) {
            return Ok(Output {
                text: String::new(),
                millis: started.elapsed().as_millis(),
            });
        }

        let lang = self.resolve_lang(language);
        let opts = TranscribeOptions {
            language: lang,
            transcript_mode: Some("clean"),
            max_tokens: 448,
            word_timestamps: false,
        };

        let text = if samples.len() <= SAMPLE_RATE as usize * 30 {
            let trimmed = vad::trim_silence(samples, SAMPLE_RATE);
            if trimmed.len() < (SAMPLE_RATE as usize) / 8 {
                String::new()
            } else {
                let guard = self.model.lock().unwrap_or_else(|e| e.into_inner());
                guard.transcribe(trimmed, &opts).context("transcription")?
            }
        } else {
            let chunks = vad::segment_for_meeting(samples, SAMPLE_RATE, 28.0);
            if chunks.is_empty() {
                String::new()
            } else {
                let guard = self.model.lock().unwrap_or_else(|e| e.into_inner());
                guard.transcribe_chunks(samples, &chunks, &opts).context("transcription")?.text
            }
        };

        Ok(Output {
            text: text.trim().to_string(),
            millis: started.elapsed().as_millis(),
        })
    }

    /// Transcrit plusieurs intervalles indépendants (ex. tours de parole
    /// diarisés d'une réunion) en lots GPU (jusqu'à 16 en parallèle) sans
    /// aucun débordement audio entre intervenants.
    pub fn transcribe_ranges(&self, samples: &[f32], ranges: &[Range<usize>], language: &str) -> Result<Vec<String>> {
        if samples.iter().any(|x| !x.is_finite()) {
            bail!("audio contains non-finite samples");
        }
        let mut results = vec![String::new(); ranges.len()];
        let mut active_indices = Vec::new();
        let mut active_chunks = Vec::new();

        for (i, r) in ranges.iter().enumerate() {
            let end = r.end.min(samples.len());
            if r.start >= end {
                continue;
            }
            let slice = &samples[r.start..end];
            if slice.len() < (SAMPLE_RATE as usize) / 4 || slice.iter().all(|x| x.abs() < 1e-5) {
                continue;
            }
            active_indices.push(i);
            active_chunks.push(AudioChunk {
                start: r.start,
                end,
                offset_secs: r.start as f64 / SAMPLE_RATE as f64,
            });
        }

        if active_chunks.is_empty() {
            return Ok(results);
        }

        let lang = self.resolve_lang(language);
        let opts = TranscribeOptions {
            language: lang,
            transcript_mode: Some("clean"),
            max_tokens: 448,
            word_timestamps: false,
        };
        let guard = self.model.lock().unwrap_or_else(|e| e.into_inner());
        let decoded = guard
            .transcribe_chunks_individual(samples, &active_chunks, &opts)
            .context("transcription par lots")?;
        for (idx, text) in active_indices.into_iter().zip(decoded) {
            results[idx] = text;
        }
        Ok(results)
    }

    /// Transcrit un enregistrement de réunion complet :
    /// VAD (saut des blancs > 1,2 s) + découpage naturel (≤ 28 s) + décodage
    /// GPU par lots + horodatage mot à mot regroupé en phrases/segments.
    pub fn transcribe_meeting(&self, samples: &[f32], language: &str) -> Result<MeetingOutput> {
        let started = std::time::Instant::now();
        if samples.iter().any(|x| !x.is_finite()) {
            bail!("audio contains non-finite samples");
        }
        let audio_secs = samples.len() as f64 / SAMPLE_RATE as f64;
        let chunks = vad::segment_for_meeting(samples, SAMPLE_RATE, 28.0);
        if chunks.is_empty() {
            return Ok(MeetingOutput {
                text: String::new(),
                segments: Vec::new(),
                words: Vec::new(),
                millis: started.elapsed().as_millis(),
                audio_secs,
                speech_secs: 0.0,
            });
        }
        let speech_secs: f64 = chunks.iter().map(|c| (c.end - c.start) as f64 / SAMPLE_RATE as f64).sum();
        let lang = self.resolve_lang(language);
        let guard = self.model.lock().unwrap_or_else(|e| e.into_inner());
        let opts = TranscribeOptions {
            language: lang,
            transcript_mode: Some("clean"),
            max_tokens: 448,
            word_timestamps: guard.supports_word_timestamps(),
        };
        let res = guard
            .transcribe_chunks(samples, &chunks, &opts)
            .context("transcription réunion")?;
        drop(guard);

        let words = res.words.unwrap_or_default();
        let segments = group_words_into_segments(&words, &res.text, audio_secs);

        Ok(MeetingOutput {
            text: res.text.trim().to_string(),
            segments,
            words,
            millis: started.elapsed().as_millis(),
            audio_secs,
            speech_secs,
        })
    }
}

/// Découpe un tour de parole long en tronçons ≤ `max` échantillons en
/// privilégiant une pause de 100 ms dans les 5 dernières secondes, sans jamais
/// perdre ni dupliquer d'échantillon.
pub(crate) fn chunk_ranges(samples: &[f32], max: usize) -> Vec<Range<usize>> {
    let minimum = SAMPLE_RATE as usize / 4;
    let window = SAMPLE_RATE as usize / 10;
    assert!(max > minimum + window);
    let mut ranges = Vec::new();
    let mut start = 0;
    while samples.len() - start > max {
        let limit = (start + max).min(samples.len() - minimum);
        let search = (limit.saturating_sub(SAMPLE_RATE as usize * 5)).max(start + minimum);
        let cut = (search..=limit.saturating_sub(window))
            .step_by(window)
            .min_by(|a, b| {
                let energy = |i: usize| samples[i..i + window].iter().map(|x| x * x).sum::<f32>();
                energy(*a).total_cmp(&energy(*b))
            })
            .map(|i| i + window / 2)
            .unwrap_or(limit);
        ranges.push(start..cut);
        start = cut;
    }
    if start < samples.len() {
        ranges.push(start..samples.len());
    }
    ranges
}

/// Regroupe les mots horodatés en segments lisibles (coupure sur pause ≥ 1,0 s
/// ou fin de phrase après ≥ 8 mots / ≥ 10 s).
pub fn group_words_into_segments(words: &[Word], fallback_text: &str, total_secs: f64) -> Vec<MeetingSegment> {
    if words.is_empty() {
        let t = fallback_text.trim();
        return if t.is_empty() {
            Vec::new()
        } else {
            vec![MeetingSegment { start: 0.0, end: total_secs, text: t.to_string() }]
        };
    }

    let mut segments = Vec::new();
    let mut start = words[0].start;
    let mut end = words[0].end;
    let mut buf = Vec::new();

    for (i, w) in words.iter().enumerate() {
        let gap = if i > 0 { w.start - end } else { 0.0 };
        let prev_ended_sentence = buf
            .last()
            .is_some_and(|last: &String| last.ends_with(['.', '!', '?', '…']));
        let should_break = !buf.is_empty()
            && (gap >= 1.0
                || (prev_ended_sentence && (buf.len() >= 8 || end - start >= 10.0))
                || end - start >= 20.0);

        if should_break {
            segments.push(MeetingSegment {
                start,
                end,
                text: buf.join(" "),
            });
            buf.clear();
            start = w.start;
        }
        buf.push(w.text.clone());
        end = w.end;
    }

    if !buf.is_empty() {
        segments.push(MeetingSegment {
            start,
            end,
            text: buf.join(" "),
        });
    }
    segments
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalog_only_cohere2_models() {
        assert_eq!(MODELS.len(), 2);
        assert_eq!(MODELS[0].file, "cohere-transcribe-2.0-nano");
        assert!(MODELS[0].recommended);
        assert_eq!(MODELS[1].file, "cohere-transcribe-2.0");
        assert!(MODELS[0].supports("fr"));
        assert!(MODELS[0].supports("en"));
        assert!(MODELS[0].supports("auto"));
        assert!(!MODELS[0].supports("ru"));
    }

    #[test]
    fn spec_lookup_and_sha256_present() {
        for m in &MODELS {
            assert!(spec(m.file).is_some());
            assert!(m.files.len() >= 4);
            for f in m.files {
                assert_eq!(f.sha256.len(), 64);
                assert!(f.bytes > 0);
            }
        }
    }

    #[test]
    fn chunks_cover_audio_and_prefer_a_pause() {
        let rate = SAMPLE_RATE as usize;
        let mut audio = vec![0.2; rate * 51 + 10];
        audio[rate * 23..rate * 24].fill(0.);
        let ranges = chunk_ranges(&audio, rate * 25);
        assert!(ranges[0].end >= rate * 23 && ranges[0].end < rate * 24);
        assert_eq!(ranges.first().unwrap().start, 0);
        assert_eq!(ranges.last().unwrap().end, audio.len());
        for pair in ranges.windows(2) {
            assert_eq!(pair[0].end, pair[1].start);
        }
        for range in ranges {
            assert!(range.len() <= rate * 25 && range.len() >= rate / 4);
        }
        let ranges = chunk_ranges(&vec![0.2; rate * 25 + 1], rate * 25);
        assert!(ranges.last().unwrap().len() >= rate / 4);
    }

    #[test]
    fn groups_words_on_pauses() {
        let words = vec![
            Word { text: "Bonjour".into(), start: 0.0, end: 0.5 },
            Word { text: "Marc.".into(), start: 0.55, end: 0.9 },
            Word { text: "Voici".into(), start: 2.5, end: 2.9 },
            Word { text: "le".into(), start: 2.95, end: 3.1 },
            Word { text: "bilan.".into(), start: 3.15, end: 3.6 },
        ];
        let segs = group_words_into_segments(&words, "", 4.0);
        assert_eq!(segs.len(), 2);
        assert_eq!(segs[0].text, "Bonjour Marc.");
        assert_eq!(segs[1].text, "Voici le bilan.");
    }
}
