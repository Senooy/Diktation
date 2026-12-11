//! Réglages, enregistrés en JSON dans
//! `~/Library/Application Support/Diktation/prefs.json`.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::assist::Tones;
use crate::engine::DEFAULT_MODEL;
use crate::hotkey::{Chord, Key};

pub fn data_dir() -> PathBuf {
    crate::platform::data_dir()
}

fn path() -> PathBuf {
    data_dir().join("prefs.json")
}

/// Raccourci vocal : dire `trigger` insère `text`.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Snippet {
    pub trigger: String,
    pub text: String,
}

/// Raccourcis clavier configurables (partagés macOS, Windows et Linux).
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Shortcuts {
    /// Raccourci global de dictée (Windows / Linux, ex. `Alt+Space`, `Ctrl+Shift+Space`).
    pub dictate_global: String,
    /// Recherche rapide (ex. `Mod+K`).
    pub quick_search: String,
    /// Nouvelle note (ex. `Mod+N`).
    pub new_note: String,
    /// Ouvrir les réglages (ex. `Mod+,`).
    pub settings: String,
    /// Afficher / masquer la barre latérale (ex. `Mod+\`).
    pub toggle_sidebar: String,
    /// Démarrer / arrêter l'écoute de la note ouverte (ex. `Mod+Shift+R`).
    pub toggle_recording: String,
}

impl Default for Shortcuts {
    fn default() -> Self {
        Self {
            dictate_global: "Alt+Space".into(),
            quick_search: "Mod+K".into(),
            new_note: "Mod+N".into(),
            settings: "Mod+,".into(),
            toggle_sidebar: "Mod+\\".into(),
            toggle_recording: "Mod+Shift+R".into(),
        }
    }
}

/// Correction systématique : `from` (ce que le moteur écrit) devient `to`.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Replacement {
    pub from: String,
    pub to: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Prefs {
    /// Combinaison de modificateurs à maintenir pour dicter. Deux appuis
    /// rapides passent en mains libres.
    pub chord: Chord,
    /// Code langue Cohere Transcribe 2 (`fr`, `en`, `auto`…).
    pub language: String,
    /// Identifiant du modèle (`cohere-transcribe-2.0-nano` ou `cohere-transcribe-2.0`).
    pub model: String,
    /// Mots à bien orthographier (transmis à la reformulation Apple Intelligence).
    pub dictionary: Vec<String>,
    pub replacements: Vec<Replacement>,
    pub snippets: Vec<Snippet>,
    /// Retire « euh », « heu », « hum »…
    pub remove_fillers: bool,
    /// Commandes vocales « à la ligne », « nouveau paragraphe ».
    pub voice_commands: bool,
    pub sounds: bool,
    /// Garde l'audio de chaque dictée (pour re-transcrire).
    pub keep_audio: bool,
    /// Efface l'historique de plus de 24 h.
    pub auto_delete: bool,
    /// Remet le presse-papiers d'avant après le collage.
    pub restore_clipboard: bool,
    /// Arrêt automatique du mode mains libres / réunion (minutes).
    pub hands_free_max_minutes: u32,
    /// Reformule la dictée selon l'app active (Apple Intelligence, local).
    pub rewrite: bool,
    /// Ton par catégorie d'app.
    pub tones: Tones,
    /// Mode commande : une consigne dictée appliquée au texte sélectionné.
    pub command: bool,
    /// Combinaison à maintenir pour le mode commande.
    pub command_chord: Chord,
    /// Micro choisi (nom CoreAudio) ; vide : micro du système.
    pub microphone: String,
    /// Thème visuel : `"dark"` (par défaut), `"light"` ou `"system"`.
    pub theme: String,
    /// Moteur IA pour Enhance / Recettes / Chat : `"auto"`, `"apple"`,
    /// `"claude_cli"`, `"agy_cli"`, `"codex_cli"`, `"ollama"`, `"anthropic_api"`, `"openai_api"`.
    pub ai_provider: String,
    /// Modèle IA optionnel (ex. `claude-sonnet-4-5`, `gpt-5`, `llama3.2`).
    pub ai_model: String,
    /// URL d'endpoint pour Ollama ou API compatible OpenAI.
    pub ai_endpoint: String,
    /// Synchroniser Apple Calendar localement (EventKit).
    pub apple_calendar_enabled: bool,
    /// Adresse(s) iCal secrète(s) Google Agenda (`.ics`, une par ligne).
    pub google_calendar_ics: String,
    /// Afficher la pastille flottante discrète (Nub) pendant une réunion.
    pub show_nub: bool,
    /// Raccourcis clavier configurables (global + interface).
    pub shortcuts: Shortcuts,
}

impl Default for Prefs {
    fn default() -> Self {
        Self {
            chord: Chord::default(),
            language: if crate::i18n::is_french() { "fr" } else { "en" }.into(),
            model: DEFAULT_MODEL.into(),
            dictionary: vec!["Diktation".into()],
            replacements: Vec::new(),
            snippets: Vec::new(),
            remove_fillers: true,
            voice_commands: true,
            sounds: true,
            keep_audio: true,
            auto_delete: false,
            restore_clipboard: true,
            hands_free_max_minutes: 60,
            rewrite: true,
            tones: Tones::default(),
            command: true,
            command_chord: Chord { keys: vec![Key::Fn, Key::Control] },
            microphone: String::new(),
            theme: "dark".into(),
            ai_provider: "auto".into(),
            ai_model: String::new(),
            ai_endpoint: "http://127.0.0.1:11434".into(),
            apple_calendar_enabled: cfg!(target_os = "macos"),
            google_calendar_ics: String::new(),
            show_nub: true,
            shortcuts: Shortcuts::default(),
        }
    }
}

impl Prefs {
    pub fn load() -> Self {
        Self::load_from(&path())
    }

    pub fn load_from(file: &Path) -> Self {
        let mut p: Self = std::fs::read_to_string(file)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();
        // Migration douce d'anciens réglages (Whisper / sherpa-onnx → Cohere 2 Nano).
        if crate::engine::spec(&p.model).is_none() {
            p.model = DEFAULT_MODEL.into();
        }
        p
    }

    pub fn save(&self) {
        self.save_to(&path());
    }

    pub fn save_to(&self, file: &Path) {
        if let Some(dir) = file.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        if let Ok(json) = serde_json::to_string_pretty(self) {
            let tmp = file.with_extension("json.tmp");
            if std::fs::write(&tmp, json).is_ok() {
                let _ = std::fs::rename(tmp, file);
            }
        }
    }
}

/// Les 14 langues prises en charge par Cohere Transcribe 2 + détection automatique.
pub const LANGUAGES: [(&str, &str); 15] = [
    ("fr", "Français"),
    ("en", "English"),
    ("auto", "Auto"),
    ("es", "Español"),
    ("de", "Deutsch"),
    ("it", "Italiano"),
    ("pt", "Português"),
    ("nl", "Nederlands"),
    ("pl", "Polski"),
    ("el", "Ελληνικά"),
    ("ar", "العربية"),
    ("ja", "日本語"),
    ("zh", "中文"),
    ("ko", "한국어"),
    ("vi", "Tiếng Việt"),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_and_migrates_legacy_model() {
        let dir = std::env::temp_dir().join(format!("diktation-prefs-test-{}", std::process::id()));
        let file = dir.join("prefs.json");
        let _ = std::fs::create_dir_all(&dir);

        // Ancien fichier prefs.json pointant vers Whisper.
        std::fs::write(&file, r#"{"model":"ggml-large-v3-turbo.bin","language":"fr","sounds":false,"fast_transcription":true}"#).unwrap();
        let loaded = Prefs::load_from(&file);
        assert_eq!(loaded.model, DEFAULT_MODEL);
        assert_eq!(loaded.language, "fr");
        assert!(!loaded.sounds);
        assert!(loaded.restore_clipboard);

        let mut updated = loaded;
        updated.model = "cohere-transcribe-2.0".into();
        updated.save_to(&file);
        let reloaded = Prefs::load_from(&file);
        assert_eq!(reloaded.model, "cohere-transcribe-2.0");

        let _ = std::fs::remove_dir_all(&dir);
    }
}
