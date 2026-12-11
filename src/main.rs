//! Outils de test en ligne de commande, sans interface (l'app elle-même est
//! en Swift, dans `app/`, et lie le cœur comme bibliothèque statique).
//!
//! - `diktation --transcribe fichier.wav [modèle]`
//! - `diktation --meeting fichier.wav [modèle]` (mode réunion + horodatages)
//! - `diktation --benchmark fichier.wav [modèle]`
//! - `diktation --diarize fichier.wav [nb_intervenants] [modèle] [dossier_intervenants]`
//! - `diktation --rewrite <bundle id> "texte" ["titre de fenêtre"]`
//! - `diktation --command "consigne" ["sélection"]`
//! - `diktation --selection` (lit la sélection de l'app au premier plan)

use std::time::{Duration, Instant};

use diktation::core::{read_selection, rewrite, run_command};
use diktation::engine::{self, Engine};
use diktation::prefs::Prefs;
use diktation::{assist, audio, llm, platform, text};

fn main() {
    let args: Vec<String> = std::env::args().collect();
    match args.get(1).map(String::as_str) {
        Some("--transcribe") if args.len() >= 3 => cli_transcribe(&args[2], args.get(3).map(String::as_str)),
        Some("--meeting") if args.len() >= 3 => cli_meeting(&args[2], args.get(3).map(String::as_str)),
        Some("--benchmark" | "--bench") if args.len() >= 3 => cli_benchmark(&args[2], args.get(3).map(String::as_str)),
        Some("--diarize") if args.len() >= 3 => cli_diarize(
            &args[2],
            args.get(3).and_then(|s| s.parse().ok()).unwrap_or(0),
            args.get(4).map(String::as_str),
            args.get(5).map(String::as_str),
        ),
        Some("--rewrite") if args.len() >= 4 => cli_rewrite(&args[2], &args[3], args.get(4).map(String::as_str)),
        Some("--command") if args.len() >= 3 => cli_command(&args[2], args.get(3).map(String::as_str)),
        Some("--selection") => cli_selection(),
        _ => eprintln!(
            "usage : diktation --transcribe f.wav [model] | --meeting f.wav [model] | --benchmark f.wav [model] | --diarize f.wav [count=0] [model] [speaker-model-dir] | --rewrite <bundle id> \"texte\" [titre] | --command \"consigne\" [sélection] | --selection"
        ),
    }
}

fn cli_transcribe(path: &str, model: Option<&str>) {
    let prefs = Prefs::load();
    let model = engine::resolve_model(model.unwrap_or(&prefs.model)).expect("aucun modèle Cohere 2 installé");
    eprintln!("modèle : {}", model.display());
    let t = Instant::now();
    let eng = Engine::load(&model).expect("chargement");
    eprintln!("modèle chargé + préchauffé en {:?}", t.elapsed());
    let samples = audio::load_wav(std::path::Path::new(path)).expect("wav");
    let audio_secs = samples.len() as f64 / engine::SAMPLE_RATE as f64;
    let out = eng.transcribe(&samples, &prefs.language).expect("transcription");
    let rtf = if out.millis > 0 { audio_secs / (out.millis as f64 / 1000.0) } else { 0.0 };
    println!("[{} ms · {:.1}× temps réel] brut : {}", out.millis, rtf, out.text);
    println!("final : {}", text::process(&out.text, &prefs));
}

fn cli_meeting(path: &str, model: Option<&str>) {
    let prefs = Prefs::load();
    let model = engine::resolve_model(model.unwrap_or(&prefs.model)).expect("aucun modèle Cohere 2 installé");
    eprintln!("modèle : {}", model.display());
    let t = Instant::now();
    let eng = Engine::load(&model).expect("chargement");
    eprintln!("modèle chargé + préchauffé en {:?}", t.elapsed());
    let samples = audio::load_wav(std::path::Path::new(path)).expect("wav");
    let out = eng.transcribe_meeting(&samples, &prefs.language).expect("transcription réunion");
    let rtf = if out.millis > 0 { out.audio_secs / (out.millis as f64 / 1000.0) } else { 0.0 };
    eprintln!(
        "réunion {:.1} s (parole {:.1} s) → {} ms ({:.1}× temps réel, {} mots, {} segments)",
        out.audio_secs, out.speech_secs, out.millis, rtf, out.words.len(), out.segments.len()
    );
    for seg in &out.segments {
        println!("[{:02}:{:02}–{:02}:{:02}] {}", (seg.start as u64) / 60, (seg.start as u64) % 60, (seg.end as u64) / 60, (seg.end as u64) % 60, seg.text);
    }
}

fn cli_rewrite(bundle_id: &str, text: &str, title: Option<&str>) {
    let prefs = Prefs::load();
    let llm = llm::Llm::new();
    let category = assist::category_in(bundle_id, title);
    let tone = prefs.tones.get(category);
    let Some(instructions) = assist::rewrite_instructions(category, tone, &prefs.dictionary) else {
        return println!("{} : ton « {} », pas de reformulation", category.label(), tone.label());
    };
    let t = Instant::now();
    let out = rewrite(&llm, &instructions, text::process(text, &prefs), &prefs);
    println!("[{} · {} · {} ms] {out}", category.label(), tone.label(), t.elapsed().as_millis());
}

fn cli_command(instruction: &str, selection: Option<&str>) {
    let llm = llm::Llm::new();
    let t = Instant::now();
    match run_command(&llm, instruction, selection) {
        Ok(out) => println!("[{} ms] {out}", t.elapsed().as_millis()),
        Err(e) => println!("[{} ms] erreur : {e}", t.elapsed().as_millis()),
    }
}

fn cli_selection() {
    std::thread::sleep(Duration::from_secs(1));
    platform::enable_accessibility_tree(&platform::frontmost_bundle_id().unwrap_or_default());
    std::thread::sleep(Duration::from_millis(1500));
    let t = Instant::now();
    let selection = read_selection();
    let how = match platform::selected_text() {
        platform::Selection::Text(_) => "Accessibilité",
        platform::Selection::Empty => "Accessibilité (vide)",
        platform::Selection::Unknown => "indisponible",
    };
    let bundle_id = platform::frontmost_bundle_id().unwrap_or_default();
    let title = platform::front_window_title();
    println!("{selection:?} (lue en {} ms, Accessibilité ensuite : {how})", t.elapsed().as_millis());
    println!("fenêtre {title:?} → {}", assist::category_in(&bundle_id, title.as_deref()).label());
}

fn cli_benchmark(path: &str, model: Option<&str>) {
    let prefs = Prefs::load();
    let model = engine::resolve_model(model.unwrap_or(&prefs.model)).expect("model");
    let samples = audio::load_wav(std::path::Path::new(path)).expect("wav");
    let started = Instant::now();
    let eng = Engine::load(&model).expect("loading model");
    eprintln!("load_ms={}", started.elapsed().as_millis());
    for run in 0..4 {
        let out = eng.transcribe(&samples, &prefs.language).expect("transcription");
        println!(
            "{}",
            serde_json::json!({
                "run": run,
                "millis": out.millis,
                "audio_seconds": samples.len() as f64 / engine::SAMPLE_RATE as f64,
                "text": out.text
            })
        );
    }
}

fn cli_diarize(path: &str, count: usize, model: Option<&str>, dir: Option<&str>) {
    let mut prefs = Prefs::load();
    prefs.language = "auto".into();
    let model = engine::resolve_model(model.unwrap_or(&prefs.model)).expect("model");
    let eng = Engine::load(&model).expect("loading model");
    let dir = dir.map(std::path::PathBuf::from).unwrap_or_else(engine::install_dir);
    let diarizer = diktation::speakers::Diarizer::load(&dir).expect("speaker models");
    let samples = audio::load_wav(std::path::Path::new(path)).expect("wav");
    let started = Instant::now();
    let turns = diarizer.analyze(&samples, &eng, &prefs, count).expect("speaker analysis");
    eprintln!("analysis_ms={}", started.elapsed().as_millis());
    println!("{}", serde_json::to_string_pretty(&turns).unwrap());
}
