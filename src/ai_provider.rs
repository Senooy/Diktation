//! Moteur IA multi-fournisseurs unifié (macOS, Windows, Linux) :
//! - Apple Intelligence local (`diktation-llm`, macOS) avec map-reduce auto
//! - CLIs locaux par abonnement : Claude Code (`claude`), Antigravity (`agy`), Codex (`codex`)
//! - Ollama local (`http://127.0.0.1:11434`)
//! - API officielles Anthropic & OpenAI (clés stockées dans le trousseau système)

use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::Duration;

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::llm;
use crate::prefs::Prefs;

const KEYRING_SERVICE: &str = "app.diktation.desktop";

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ProviderStatus {
    pub id: String,
    pub label: String,
    pub subtitle: String,
    pub available: bool,
    pub detail: String,
    pub needs_api_key: bool,
    pub has_api_key: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ChatTurn {
    pub role: String,
    pub content: String,
}

pub fn save_api_key(provider: &str, key: &str) -> Result<()> {
    let trimmed = key.trim();
    let entry = keyring::Entry::new(KEYRING_SERVICE, provider)
        .context("impossible d'ouvrir le trousseau système")?;
    if trimmed.is_empty() {
        let _ = entry.delete_credential();
        return Ok(());
    }
    entry
        .set_password(trimmed)
        .context("impossible d'enregistrer la clé dans le trousseau")
}

pub fn get_api_key(provider: &str) -> Option<String> {
    let entry = keyring::Entry::new(KEYRING_SERVICE, provider).ok()?;
    entry
        .get_password()
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

pub fn has_api_key(provider: &str) -> bool {
    get_api_key(provider).is_some()
}

fn find_cli(name: &str) -> Option<PathBuf> {
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Some(path_var) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path_var) {
            candidates.push(dir.join(name));
            #[cfg(target_os = "windows")]
            {
                candidates.push(dir.join(format!("{name}.exe")));
                candidates.push(dir.join(format!("{name}.cmd")));
            }
        }
    }
    if let Some(home) = std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
    {
        for rel in [
            ".local/bin",
            ".hermes/node/bin",
            ".nvm/versions/node",
            ".npm-global/bin",
            ".cargo/bin",
            "AppData/Roaming/npm",
        ] {
            let base = home.join(rel);
            candidates.push(base.join(name));
            #[cfg(target_os = "windows")]
            {
                candidates.push(base.join(format!("{name}.exe")));
                candidates.push(base.join(format!("{name}.cmd")));
            }
        }
    }
    #[cfg(not(target_os = "windows"))]
    for sys in ["/opt/homebrew/bin", "/usr/local/bin", "/usr/bin"] {
        candidates.push(PathBuf::from(sys).join(name));
    }

    candidates.into_iter().find(|p| p.is_file())
}

fn ollama_available(endpoint: &str) -> bool {
    let base = if endpoint.trim().is_empty() {
        "http://127.0.0.1:11434"
    } else {
        endpoint.trim_end_matches('/')
    };
    let agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_millis(700)))
        .build()
        .new_agent();
    agent.get(&format!("{base}/api/tags")).call().is_ok()
}

pub fn list_providers(prefs: &Prefs, apple_ready: bool) -> Vec<ProviderStatus> {
    let claude_path = find_cli("claude");
    let agy_path = find_cli("agy");
    let codex_path = find_cli("codex");
    let ollama_ok = ollama_available(&prefs.ai_endpoint);
    let has_anthropic = has_api_key("anthropic_api");
    let has_openai = has_api_key("openai_api");

    let mut out = vec![ProviderStatus {
        id: "auto".into(),
        label: "Automatique".into(),
        subtitle: "Choisit le meilleur moteur disponible".into(),
        available: true,
        detail: resolve_auto_label(
            claude_path.is_some(),
            agy_path.is_some(),
            codex_path.is_some(),
            has_anthropic,
            has_openai,
            ollama_ok,
            apple_ready,
        ),
        needs_api_key: false,
        has_api_key: false,
    }];

    #[cfg(target_os = "macos")]
    out.push(ProviderStatus {
        id: "apple".into(),
        label: "Apple Intelligence".into(),
        subtitle: "100 % local sur macOS (FoundationModels)".into(),
        available: apple_ready,
        detail: if apple_ready {
            "Prêt en local".into()
        } else {
            "Indisponible sur ce Mac".into()
        },
        needs_api_key: false,
        has_api_key: false,
    });

    out.push(ProviderStatus {
        id: "claude_cli".into(),
        label: "Claude Code CLI".into(),
        subtitle: "Utilise votre abonnement Claude local (`claude`)".into(),
        available: claude_path.is_some(),
        detail: claude_path
            .as_ref()
            .map(|p| p.display().to_string())
            .unwrap_or_else(|| "Binaire `claude` introuvable".into()),
        needs_api_key: false,
        has_api_key: false,
    });

    out.push(ProviderStatus {
        id: "agy_cli".into(),
        label: "Antigravity CLI".into(),
        subtitle: "Utilise votre session locale (`agy`)".into(),
        available: agy_path.is_some(),
        detail: agy_path
            .as_ref()
            .map(|p| p.display().to_string())
            .unwrap_or_else(|| "Binaire `agy` introuvable".into()),
        needs_api_key: false,
        has_api_key: false,
    });

    out.push(ProviderStatus {
        id: "codex_cli".into(),
        label: "Codex CLI".into(),
        subtitle: "Utilise votre abonnement OpenAI local (`codex`)".into(),
        available: codex_path.is_some(),
        detail: codex_path
            .as_ref()
            .map(|p| p.display().to_string())
            .unwrap_or_else(|| "Binaire `codex` introuvable".into()),
        needs_api_key: false,
        has_api_key: false,
    });

    out.push(ProviderStatus {
        id: "ollama".into(),
        label: "Ollama (local)".into(),
        subtitle: "Modèles open-source 100 % locaux".into(),
        available: ollama_ok,
        detail: if ollama_ok {
            format!("Connecté à {}", prefs.ai_endpoint)
        } else {
            "Ollama non démarré".into()
        },
        needs_api_key: false,
        has_api_key: false,
    });

    out.push(ProviderStatus {
        id: "anthropic_api".into(),
        label: "Anthropic API".into(),
        subtitle: "Clé API stockée dans le trousseau système".into(),
        available: has_anthropic,
        detail: if has_anthropic {
            "Clé enregistrée".into()
        } else {
            "Clé requise".into()
        },
        needs_api_key: true,
        has_api_key: has_anthropic,
    });

    out.push(ProviderStatus {
        id: "openai_api".into(),
        label: "OpenAI API".into(),
        subtitle: "Clé API stockée dans le trousseau système".into(),
        available: has_openai,
        detail: if has_openai {
            "Clé enregistrée".into()
        } else {
            "Clé requise".into()
        },
        needs_api_key: true,
        has_api_key: has_openai,
    });

    out
}

fn resolve_auto_label(
    claude: bool,
    agy: bool,
    codex: bool,
    anthropic: bool,
    openai: bool,
    ollama: bool,
    apple: bool,
) -> String {
    if claude {
        "Claude Code CLI".into()
    } else if agy {
        "Antigravity CLI".into()
    } else if codex {
        "Codex CLI".into()
    } else if anthropic {
        "Anthropic API".into()
    } else if openai {
        "OpenAI API".into()
    } else if ollama {
        "Ollama".into()
    } else if apple {
        "Apple Intelligence".into()
    } else {
        "Aucun moteur configuré".into()
    }
}

pub fn resolve_provider(prefs: &Prefs, apple_ready: bool) -> String {
    if prefs.ai_provider != "auto" && !prefs.ai_provider.is_empty() {
        return prefs.ai_provider.clone();
    }
    if find_cli("claude").is_some() {
        "claude_cli".into()
    } else if find_cli("agy").is_some() {
        "agy_cli".into()
    } else if find_cli("codex").is_some() {
        "codex_cli".into()
    } else if has_api_key("anthropic_api") {
        "anthropic_api".into()
    } else if has_api_key("openai_api") {
        "openai_api".into()
    } else if ollama_available(&prefs.ai_endpoint) {
        "ollama".into()
    } else if apple_ready {
        "apple".into()
    } else {
        "ollama".into()
    }
}

pub fn complete(
    prefs: &Prefs,
    apple_llm: Option<&llm::Llm>,
    system: &str,
    prompt: &str,
) -> Result<String> {
    let apple_ready = apple_llm.is_some_and(|l| matches!(l.status(), llm::Status::Ready));
    let provider = resolve_provider(prefs, apple_ready);
    match provider.as_str() {
        "apple" => {
            let l = apple_llm.context("Apple Intelligence indisponible sur cette plateforme")?;
            complete_apple_map_reduce(l, system, prompt)
        }
        "claude_cli" => run_claude_cli(system, prompt, &prefs.ai_model),
        "agy_cli" => run_agy_cli(system, prompt),
        "codex_cli" => run_codex_cli(system, prompt, &prefs.ai_model),
        "ollama" => call_ollama(&prefs.ai_endpoint, &prefs.ai_model, system, prompt),
        "anthropic_api" => call_anthropic(&prefs.ai_model, system, prompt),
        "openai_api" => call_openai(&prefs.ai_model, system, prompt),
        other => bail!("Fournisseur IA inconnu : {other}"),
    }
}

fn complete_apple_map_reduce(l: &llm::Llm, system: &str, prompt: &str) -> Result<String> {
    const MAX_CHARS: usize = 6500;
    if prompt.chars().count() <= MAX_CHARS {
        return l.respond(system, prompt, 1800, Duration::from_secs(90));
    }
    // Map-reduce automatique pour les longs transcripts (contexte local 4k tokens).
    let chars: Vec<char> = prompt.chars().collect();
    let mut partials = Vec::new();
    for (idx, chunk) in chars.chunks(5000).enumerate() {
        let part: String = chunk.iter().collect();
        let mini = l.respond(
            "Résume fidèlement les faits clés, décisions, actions et horodatages [MM:SS] de cet extrait en Markdown concis.",
            &format!("Extrait {} :\n\n{}", idx + 1, part),
            700,
            Duration::from_secs(60),
        )?;
        partials.push(mini);
    }
    let merged = partials.join("\n\n---\n\n");
    l.respond(
        system,
        &format!("Synthèse des extraits de la réunion :\n\n{merged}"),
        1800,
        Duration::from_secs(90),
    )
}

fn run_claude_cli(system: &str, prompt: &str, model: &str) -> Result<String> {
    let bin = find_cli("claude").context("CLI `claude` introuvable dans le PATH")?;
    let mut cmd = Command::new(bin);
    cmd.args(["-p", "--output-format", "text", "--system-prompt", system]);
    if !model.trim().is_empty() {
        cmd.args(["--model", model.trim()]);
    }
    cmd.arg(prompt)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let out = cmd.output().context("échec du lancement de `claude`")?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr);
        bail!("Claude CLI : {}", err.trim());
    }
    let text = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if text.is_empty() {
        bail!("Claude CLI a renvoyé une réponse vide");
    }
    Ok(text)
}

fn run_agy_cli(system: &str, prompt: &str) -> Result<String> {
    let bin = find_cli("agy").context("CLI `agy` introuvable dans le PATH")?;
    let combined = format!("{system}\n\n---\n\n{prompt}");
    let out = Command::new(bin)
        .args(["-p", &combined])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()
        .context("échec du lancement de `agy`")?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr);
        bail!("Antigravity CLI : {}", err.trim());
    }
    let text = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if text.is_empty() {
        bail!("Antigravity CLI a renvoyé une réponse vide");
    }
    Ok(text)
}

fn run_codex_cli(system: &str, prompt: &str, model: &str) -> Result<String> {
    let bin = find_cli("codex").context("CLI `codex` introuvable dans le PATH")?;
    let combined = format!("{system}\n\n---\n\n{prompt}");
    let mut cmd = Command::new(bin);
    cmd.arg("exec");
    if !model.trim().is_empty() {
        cmd.args(["-m", model.trim()]);
    }
    cmd.arg(combined)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let out = cmd.output().context("échec du lancement de `codex`")?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr);
        bail!("Codex CLI : {}", err.trim());
    }
    let text = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if text.is_empty() {
        bail!("Codex CLI a renvoyé une réponse vide");
    }
    Ok(text)
}

fn call_ollama(endpoint: &str, model: &str, system: &str, prompt: &str) -> Result<String> {
    let base = if endpoint.trim().is_empty() {
        "http://127.0.0.1:11434"
    } else {
        endpoint.trim_end_matches('/')
    };
    let agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(120)))
        .build()
        .new_agent();

    let chosen_model = if !model.trim().is_empty() {
        model.trim().to_string()
    } else {
        let tags: Value = agent
            .get(&format!("{base}/api/tags"))
            .call()
            .context("Ollama injoignable — lancez `ollama serve`")?
            .body_mut()
            .read_json()
            .context("réponse Ollama /api/tags invalide")?;
        tags["models"]
            .as_array()
            .and_then(|arr| arr.first())
            .and_then(|m| m["name"].as_str())
            .map(String::from)
            .context("aucun modèle Ollama installé (`ollama pull llama3.2`)")?
    };

    let body = json!({
        "model": chosen_model,
        "stream": false,
        "messages": [
            { "role": "system", "content": system },
            { "role": "user", "content": prompt }
        ]
    });
    let resp: Value = agent
        .post(&format!("{base}/api/chat"))
        .send_json(body)
        .context("erreur de communication avec Ollama")?
        .body_mut()
        .read_json()
        .context("réponse Ollama invalide")?;
    let text = resp["message"]["content"]
        .as_str()
        .unwrap_or_default()
        .trim()
        .to_string();
    if text.is_empty() {
        bail!("Ollama a renvoyé une réponse vide");
    }
    Ok(text)
}

fn call_anthropic(model: &str, system: &str, prompt: &str) -> Result<String> {
    let key = get_api_key("anthropic_api")
        .context("Clé Anthropic API manquante — configurez-la dans Réglages › IA")?;
    let model_id = if model.trim().is_empty() {
        "claude-sonnet-4-5"
    } else {
        model.trim()
    };
    let agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(120)))
        .build()
        .new_agent();
    let resp: Value = agent
        .post("https://api.anthropic.com/v1/messages")
        .header("x-api-key", &key)
        .header("anthropic-version", "2023-06-01")
        .send_json(json!({
            "model": model_id,
            "max_tokens": 4096,
            "system": system,
            "messages": [{ "role": "user", "content": prompt }]
        }))
        .context("erreur API Anthropic")?
        .body_mut()
        .read_json()
        .context("réponse Anthropic invalide")?;
    let text = resp["content"]
        .as_array()
        .and_then(|arr| arr.iter().find_map(|c| c["text"].as_str()))
        .unwrap_or_default()
        .trim()
        .to_string();
    if text.is_empty() {
        bail!("Anthropic API a renvoyé une réponse vide");
    }
    Ok(text)
}

fn call_openai(model: &str, system: &str, prompt: &str) -> Result<String> {
    let key = get_api_key("openai_api")
        .context("Clé OpenAI API manquante — configurez-la dans Réglages › IA")?;
    let model_id = if model.trim().is_empty() {
        "gpt-4.1-mini"
    } else {
        model.trim()
    };
    let agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(120)))
        .build()
        .new_agent();
    let resp: Value = agent
        .post("https://api.openai.com/v1/chat/completions")
        .header("Authorization", &format!("Bearer {key}"))
        .send_json(json!({
            "model": model_id,
            "messages": [
                { "role": "system", "content": system },
                { "role": "user", "content": prompt }
            ]
        }))
        .context("erreur API OpenAI")?
        .body_mut()
        .read_json()
        .context("réponse OpenAI invalide")?;
    let text = resp["choices"][0]["message"]["content"]
        .as_str()
        .unwrap_or_default()
        .trim()
        .to_string();
    if text.is_empty() {
        bail!("OpenAI API a renvoyé une réponse vide");
    }
    Ok(text)
}

/// Construit le prompt de synthèse enrichie à partir des notes humaines,
/// de la transcription et de la recette sélectionnée.
pub fn build_enhance_prompt(
    title: &str,
    user_notes: &str,
    transcript: &str,
    recipe_prompt: &str,
) -> (String, String) {
    let system = format!(
        "Tu es un assistant de prise de notes de réunion sobre, précis et fidèle. \
        Rédige en Markdown structuré et lisible, dans la langue de la réunion. \
        Conserve les points importants des notes prises par l'utilisateur et enrichis-les \
        avec les détails factuels de la transcription. Cite les moments clés au format [MM:SS] \
        quand c'est utile. N'invente jamais de faits absents.\n\nConsigne de format :\n{recipe_prompt}"
    );
    let mut user = format!("# Titre : {title}\n\n");
    if !user_notes.trim().is_empty() {
        user.push_str("## Notes de l'utilisateur\n");
        user.push_str(user_notes.trim());
        user.push_str("\n\n");
    }
    if !transcript.trim().is_empty() {
        user.push_str("## Transcription\n");
        user.push_str(transcript.trim());
    }
    (system, user)
}

/// Construit le prompt de conversation sur une note ou sur plusieurs notes.
pub fn build_chat_prompt(context: &str, history: &[ChatTurn], question: &str) -> (String, String) {
    let system = "Tu es l'assistant local Diktation. Réponds de manière concise, claire et factuelle \
        en t'appuyant uniquement sur le contexte fourni (notes et transcriptions). \
        Cite les horodatages [MM:SS] quand ils sont disponibles. Réponds dans la langue de la question.";
    let mut body = format!("## Contexte\n{context}\n\n");
    if !history.is_empty() {
        body.push_str("## Historique\n");
        for turn in history.iter().rev().take(10).rev() {
            let role = if turn.role == "user" { "Utilisateur" } else { "Assistant" };
            body.push_str(&format!("{role} : {}\n", turn.content));
        }
        body.push('\n');
    }
    body.push_str(&format!("## Question\n{question}"));
    (system.to_string(), body)
}
