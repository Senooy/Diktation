//! Hôte desktop unifié Tauri v2 pour macOS, Windows et Linux.
//! Relie directement le cœur Rust `diktation` à l'interface unifiée (`ui/`),
//! gère l'icône de barre des menus / zone de notification, les fenêtres
//! flottantes (pastille de dictée `pill` et widget de réunion `nub`) et les
//! raccourcis globaux.

use std::sync::{Arc, Mutex};

use diktation::ai_provider::{self, ChatTurn, ProviderStatus};
use diktation::calendar::{self, CalendarSnapshot};
use diktation::core::{self, CORE};
use diktation::downloader::{self, DownloadProgress};
use diktation::hotkey;
use diktation::prefs::Prefs;
use diktation::system_audio;
use serde_json::{Value, json};
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, PhysicalPosition, WindowEvent};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};

static REGISTERED_SHORTCUT: Mutex<Option<String>> = Mutex::new(None);
#[cfg(target_os = "linux")]
static REGISTERED_HYPR_BIND: Mutex<Option<String>> = Mutex::new(None);

/// Envoie une commande légère (`toggle`, `show`) à l'instance Diktation déjà ouverte
/// via socket Unix local (idéal sur Wayland / Hyprland : `diktation --toggle`).
pub fn send_ipc_command(cmd: &str) -> bool {
    #[cfg(unix)]
    {
        use std::io::Write;
        use std::os::unix::net::UnixStream;
        let sock = diktation::platform::data_dir().join("ctl.sock");
        if let Ok(mut stream) = UnixStream::connect(&sock) {
            return stream.write_all(cmd.as_bytes()).is_ok();
        }
        false
    }
    #[cfg(not(unix))]
    {
        let _ = cmd;
        false
    }
}

#[cfg(unix)]
fn start_ipc_listener(app: AppHandle) {
    use std::io::Read;
    use std::os::unix::net::UnixListener;
    let sock = diktation::platform::data_dir().join("ctl.sock");
    if let Some(parent) = sock.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let _ = std::fs::remove_file(&sock);
    let Ok(listener) = UnixListener::bind(&sock) else {
        return;
    };
    let _ = std::thread::Builder::new()
        .name("diktation-ipc".into())
        .spawn(move || {
            for stream in listener.incoming().flatten() {
                let mut s = stream;
                let mut buf = String::new();
                if s.read_to_string(&mut buf).is_ok() {
                    match buf.trim() {
                        "toggle" => trigger_dictation_toggle(),
                        "show" => show_main_window(app.clone()),
                        _ => {}
                    }
                }
            }
        });
}

#[cfg(target_os = "linux")]
fn to_hyprland_combo(shortcut: &str) -> String {
    let tokens: Vec<&str> = shortcut.split('+').map(str::trim).filter(|s| !s.is_empty()).collect();
    let mapped: Vec<String> = tokens
        .into_iter()
        .map(|t| match t.to_ascii_lowercase().as_str() {
            "mod" | "ctrl" | "control" => "CTRL".to_string(),
            "alt" | "option" => "ALT".to_string(),
            "shift" => "SHIFT".to_string(),
            "super" | "meta" | "cmd" => "SUPER".to_string(),
            "space" => "SPACE".to_string(),
            other => other.to_ascii_uppercase(),
        })
        .collect();
    mapped.join(" + ")
}

#[cfg(target_os = "linux")]
fn register_hyprland_shortcut(shortcut: &str) -> bool {
    if std::env::var_os("HYPRLAND_INSTANCE_SIGNATURE").is_none() {
        return false;
    }
    let mut guard = REGISTERED_HYPR_BIND
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    if let Some(prev) = guard.take() {
        let _ = std::process::Command::new("hyprctl")
            .args(["eval", &format!("hl.unbind(\"{prev}\")")])
            .output();
    }
    let trimmed = shortcut.trim();
    if trimmed.is_empty() {
        return true;
    }
    let combo = to_hyprland_combo(trimmed);
    let exe = std::env::current_exe()
        .map(|p| p.display().to_string())
        .unwrap_or_else(|_| "diktation".to_string());
    let lua = format!("o.bind(\"{combo}\", \"Diktation\", \"{exe} --toggle\")");
    let ok = std::process::Command::new("hyprctl")
        .args(["eval", &lua])
        .output()
        .is_ok_and(|o| o.status.success() && !String::from_utf8_lossy(&o.stdout).contains("error:"));
    if ok {
        *guard = Some(combo);
    }
    ok
}

#[cfg(target_os = "linux")]
fn configure_hyprland_overlay_rules() {
    if std::env::var_os("HYPRLAND_INSTANCE_SIGNATURE").is_none() {
        return;
    }
    let pill_rule = "hl.window_rule({ match = { title = \"^Diktation Pill$\" }, float = true, pin = true, no_initial_focus = true, border_size = 0, no_shadow = true, no_blur = true, move = \"(monitor_w-window_w)*0.5 (monitor_h-window_h-88)\" })";
    let nub_rule = "hl.window_rule({ match = { title = \"^Diktation Meeting$\" }, float = true, pin = true, no_initial_focus = true, border_size = 0, no_shadow = true, no_blur = true, move = \"monitor_w-window_w-32 monitor_h-window_h-32\" })";
    for lua in [pill_rule, nub_rule] {
        let _ = std::process::Command::new("hyprctl")
            .args(["eval", lua])
            .output();
    }
}

fn register_global_shortcut_inner(app: &AppHandle, shortcut: &str) -> Result<(), String> {
    #[cfg(target_os = "linux")]
    if register_hyprland_shortcut(shortcut) {
        return Ok(());
    }

    let gs = app.global_shortcut();
    let mut guard = REGISTERED_SHORTCUT
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    if let Some(prev) = guard.take() {
        let _ = gs.unregister(prev.as_str());
    }
    let trimmed = shortcut.trim();
    if trimmed.is_empty() {
        return Ok(());
    }
    // Normalise `Mod+...` selon l'OS pour `tauri-plugin-global-shortcut`.
    let normalized = if cfg!(target_os = "macos") {
        trimmed.replace("Mod+", "Super+")
    } else {
        trimmed.replace("Mod+", "Control+")
    };
    gs.on_shortcut(normalized.as_str(), |_app, _sc, event| {
        if event.state == ShortcutState::Pressed {
            trigger_dictation_toggle();
        }
    })
    .map_err(|e| format!("Impossible d'enregistrer « {trimmed} » : {e}"))?;
    *guard = Some(normalized);
    Ok(())
}

#[tauri::command]
fn update_global_shortcut(app: AppHandle, shortcut: String) -> Result<(), String> {
    register_global_shortcut_inner(&app, &shortcut)
}

fn get_apple_llm() -> Option<Arc<diktation::llm::Llm>> {
    CORE.lock()
        .unwrap_or_else(|e| e.into_inner())
        .as_ref()
        .map(|c| c.apple_llm())
}

#[tauri::command]
fn get_state() -> Option<String> {
    let guard = CORE.lock().unwrap_or_else(|e| e.into_inner());
    guard.as_ref().map(|c| c.state_json())
}

#[tauri::command]
fn log_frontend(msg: String) {
    eprintln!("diktation-ui: {msg}");
}

#[tauri::command]
fn send_command(cmd: Value) {
    core::enqueue_command(cmd);
}

#[tauri::command]
fn trigger_dictation_toggle() {
    hotkey::push_external(hotkey::Event::HandsFree);
}

#[tauri::command]
fn start_meeting_capture(app: AppHandle, id: i64, capture_system: bool) -> Result<(), String> {
    core::enqueue_command(json!({ "cmd": "meeting_start", "id": id }));
    let mic = Prefs::load().microphone;
    // Laisse le cœur exécuter `meeting_start` et préparer le timeline audio.
    let app_c = app.clone();
    std::thread::spawn(move || {
        for _ in 0..25 {
            let ready = {
                let guard = CORE.lock().unwrap_or_else(|e| e.into_inner());
                guard
                    .as_ref()
                    .and_then(|c| serde_json::from_str::<Value>(&c.state_json()).ok())
                    .and_then(|v| v["meetings"]["recording_id"].as_i64())
                    == Some(id)
            };
            if ready {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        if let Err(e) = system_audio::start(id, &mic, capture_system) {
            eprintln!("diktation: démarrage capture réunion : {e}");
        }
        sync_nub_window(&app_c, true);
    });
    Ok(())
}

#[tauri::command]
fn stop_meeting_capture(app: AppHandle, id: i64) {
    system_audio::stop();
    core::enqueue_command(json!({ "cmd": "meeting_stop", "id": id }));
    sync_nub_window(&app, false);
}

#[tauri::command]
fn get_meeting_level() -> f32 {
    system_audio::current_level()
}

#[tauri::command]
fn list_ai_providers() -> Vec<ProviderStatus> {
    let prefs = Prefs::load();
    let apple_ready = {
        let guard = CORE.lock().unwrap_or_else(|e| e.into_inner());
        guard
            .as_ref()
            .and_then(|c| serde_json::from_str::<Value>(&c.state_json()).ok())
            .and_then(|v| v["llm"]["ready"].as_bool())
            .unwrap_or(false)
    };
    ai_provider::list_providers(&prefs, apple_ready)
}

#[tauri::command]
fn save_api_key(provider: String, key: String) -> Result<(), String> {
    ai_provider::save_api_key(&provider, &key).map_err(|e| e.to_string())
}

#[tauri::command]
async fn enhance_note(
    note_id: i64,
    title: String,
    user_notes: String,
    transcript: String,
    recipe_id: String,
    recipe_prompt: String,
) -> Result<String, String> {
    let prefs = Prefs::load();
    let (system, prompt) =
        ai_provider::build_enhance_prompt(&title, &user_notes, &transcript, &recipe_prompt);

    let apple = get_apple_llm();
    let result = tauri::async_runtime::spawn_blocking(move || {
        ai_provider::complete(&prefs, apple.as_deref(), &system, &prompt)
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| e.to_string())?;

    core::enqueue_command(json!({
        "cmd": "meeting_edit",
        "id": note_id,
        "enhanced_notes": result,
        "recipe_id": recipe_id,
    }));
    Ok(result)
}

#[tauri::command]
async fn ask_note_chat(
    note_id: i64,
    context: String,
    history: Vec<ChatTurn>,
    question: String,
) -> Result<String, String> {
    let prefs = Prefs::load();
    core::enqueue_command(json!({
        "cmd": "meeting_chat_add",
        "meeting_id": note_id,
        "role": "user",
        "content": question,
    }));
    let (system, prompt) = ai_provider::build_chat_prompt(&context, &history, &question);
    let apple = get_apple_llm();
    let answer = tauri::async_runtime::spawn_blocking(move || {
        ai_provider::complete(&prefs, apple.as_deref(), &system, &prompt)
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| e.to_string())?;

    core::enqueue_command(json!({
        "cmd": "meeting_chat_add",
        "meeting_id": note_id,
        "role": "assistant",
        "content": answer,
    }));
    Ok(answer)
}

#[tauri::command]
async fn ask_global_chat(
    context: String,
    history: Vec<ChatTurn>,
    question: String,
) -> Result<String, String> {
    let prefs = Prefs::load();
    let (system, prompt) = ai_provider::build_chat_prompt(&context, &history, &question);
    let apple = get_apple_llm();
    tauri::async_runtime::spawn_blocking(move || {
        ai_provider::complete(&prefs, apple.as_deref(), &system, &prompt)
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| e.to_string())
}

#[tauri::command]
async fn fetch_calendar() -> CalendarSnapshot {
    let prefs = Prefs::load();
    tauri::async_runtime::spawn_blocking(move || {
        calendar::fetch_upcoming(&prefs.google_calendar_ics, prefs.apple_calendar_enabled)
    })
    .await
    .unwrap_or(CalendarSnapshot {
        events: Vec::new(),
        apple_status: "error".into(),
        ics_count: 0,
        error: Some("Erreur interne calendrier".into()),
    })
}

#[tauri::command]
fn start_model_download(app: AppHandle, model_id: String) -> Result<(), String> {
    let app_done = app.clone();
    downloader::start_model_download(
        model_id,
        Arc::new(move || {
            core::enqueue_command(json!({ "cmd": "reload_model" }));
            let _ = app_done.emit("diktation:changed", ());
        }),
    )
    .map_err(|e| e.to_string())
}

#[tauri::command]
fn cancel_model_download() {
    downloader::cancel();
}

#[tauri::command]
fn get_download_progress() -> DownloadProgress {
    downloader::progress()
}

#[tauri::command]
fn show_main_window(app: AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.show();
        let _ = w.unminimize();
        let _ = w.set_focus();
    }
}

fn position_bottom_center(app: &AppHandle, label: &str, logical_w: f64, logical_h: f64, logical_margin_y: f64) {
    let Some(win) = app.get_webview_window(label) else {
        return;
    };
    if let Ok(Some(monitor)) = win.primary_monitor() {
        let scale = monitor.scale_factor();
        let size = monitor.size();
        let pos = monitor.position();
        let w = (logical_w * scale).round() as i32;
        let h = (logical_h * scale).round() as i32;
        let margin = (logical_margin_y * scale).round() as i32;
        let x = pos.x + (size.width as i32 - w) / 2;
        let y = pos.y + size.height as i32 - h - margin;
        let _ = win.set_position(PhysicalPosition::new(x, y));
    }
}

fn position_bottom_right(app: &AppHandle, label: &str, logical_w: f64, logical_h: f64, logical_margin: f64) {
    let Some(win) = app.get_webview_window(label) else {
        return;
    };
    if let Ok(Some(monitor)) = win.primary_monitor() {
        let scale = monitor.scale_factor();
        let size = monitor.size();
        let pos = monitor.position();
        let w = (logical_w * scale).round() as i32;
        let h = (logical_h * scale).round() as i32;
        let margin = (logical_margin * scale).round() as i32;
        let x = pos.x + size.width as i32 - w - margin;
        let y = pos.y + size.height as i32 - h - margin;
        let _ = win.set_position(PhysicalPosition::new(x, y));
    }
}

#[cfg(target_os = "macos")]
mod macos_overlay {
    use objc2::msg_send;
    use objc2::runtime::AnyObject;
    use tauri::WebviewWindow;

    /// Configure une fenêtre Tauri macOS en HUD non-activant qui ne vole jamais
    /// le focus du champ de texte actif, traverse tous les Spaces / plein écran,
    /// et laisse passer les clics si `click_through == true`.
    pub fn configure(win: &WebviewWindow, click_through: bool) {
        let w = win.clone();
        let _ = win.run_on_main_thread(move || {
            let Ok(ptr) = w.ns_window() else { return };
            unsafe {
                let ns_win = ptr as *mut AnyObject;
                // NSWindowStyleMaskBorderless (0) | NSWindowStyleMaskNonactivatingPanel (1 << 7)
                let mask: usize = msg_send![ns_win, styleMask];
                let _: () = msg_send![ns_win, setStyleMask: mask | (1usize << 7)];
                // NSStatusWindowLevel = 25
                let _: () = msg_send![ns_win, setLevel: 25isize];
                let _: () = msg_send![ns_win, setOpaque: false];
                let _: () = msg_send![ns_win, setHasShadow: false];
                let _: () = msg_send![ns_win, setHidesOnDeactivate: false];
                let _: () = msg_send![ns_win, setIgnoresMouseEvents: click_through];
                // CanJoinAllSpaces (1<<0) | Stationary (1<<4) | IgnoresCycle (1<<6) | FullScreenAuxiliary (1<<8)
                let behavior: usize = (1 << 0) | (1 << 4) | (1 << 6) | (1 << 8);
                let _: () = msg_send![ns_win, setCollectionBehavior: behavior];
            }
        });
    }

    /// Affiche la fenêtre sans jamais activer Diktation ni voler le focus clavier.
    pub fn show_no_focus(win: &WebviewWindow) {
        let w = win.clone();
        let _ = win.run_on_main_thread(move || {
            let Ok(ptr) = w.ns_window() else { return };
            unsafe {
                let ns_win = ptr as *mut AnyObject;
                let _: () = msg_send![ns_win, orderFrontRegardless];
            }
        });
    }

    /// Masque la fenêtre proprement sans modifier la fenêtre active.
    pub fn hide(win: &WebviewWindow) {
        let w = win.clone();
        let _ = win.run_on_main_thread(move || {
            let Ok(ptr) = w.ns_window() else { return };
            unsafe {
                let ns_win = ptr as *mut AnyObject;
                let _: () = msg_send![ns_win, orderOut: std::ptr::null::<AnyObject>()];
            }
        });
    }
}

fn show_overlay_no_focus(win: &tauri::WebviewWindow) {
    #[cfg(target_os = "macos")]
    macos_overlay::show_no_focus(win);
    #[cfg(not(target_os = "macos"))]
    {
        let _ = win.show();
    }
}

fn hide_overlay(win: &tauri::WebviewWindow) {
    #[cfg(target_os = "macos")]
    macos_overlay::hide(win);
    #[cfg(not(target_os = "macos"))]
    {
        let _ = win.hide();
    }
}

fn sync_nub_window(app: &AppHandle, recording: bool) {
    let show = recording && Prefs::load().show_nub;
    if let Some(nub) = app.get_webview_window("nub") {
        if show {
            position_bottom_right(app, "nub", 244.0, 56.0, 32.0);
            show_overlay_no_focus(&nub);
        } else {
            hide_overlay(&nub);
        }
    }
}

fn setup_tray(app: &AppHandle) -> tauri::Result<()> {
    let show_i = MenuItem::with_id(app, "show", "Ouvrir Diktation", true, None::<&str>)?;
    let new_note_i = MenuItem::with_id(app, "new_note", "Nouvelle note", true, None::<&str>)?;
    let dictate_i = MenuItem::with_id(app, "dictate", "Démarrer / Arrêter dictée", true, None::<&str>)?;
    let sep = PredefinedMenuItem::separator(app)?;
    let quit_i = MenuItem::with_id(app, "quit", "Quitter Diktation", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&show_i, &new_note_i, &dictate_i, &sep, &quit_i])?;

    let mut builder = TrayIconBuilder::new()
        .menu(&menu)
        .tooltip("Diktation — Dictée & Notes locales")
        .on_menu_event(|app, event| match event.id.as_ref() {
            "show" => show_main_window(app.clone()),
            "new_note" => {
                show_main_window(app.clone());
                let _ = app.emit("diktation:action", "new_note");
            }
            "dictate" => trigger_dictation_toggle(),
            "quit" => {
                system_audio::stop();
                app.exit(0);
            }
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                show_main_window(tray.app_handle().clone());
            }
        });

    if let Some(icon) = app.default_window_icon().cloned() {
        builder = builder.icon(icon);
    }
    let _ = builder.build(app)?;
    Ok(())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .setup(|app| {
            let handle = app.handle().clone();
            let _ = setup_tray(&handle);

            // Écouteur IPC local (`diktation --toggle` pour Hyprland / Sway / CLI).
            #[cfg(unix)]
            start_ipc_listener(handle.clone());

            // Règles fenêtres flottantes natives sous Hyprland (Omarchy / Wayland).
            #[cfg(target_os = "linux")]
            configure_hyprland_overlay_rules();

            // Raccourci global configurable (Windows / Linux ; sur macOS, CGEventTap gère Fn
            // et les combinaisons de modificateurs, mais un raccourci global optionnel reste possible).
            #[cfg(not(target_os = "macos"))]
            {
                let sc = Prefs::load().shortcuts.dictate_global;
                if let Err(e) = register_global_shortcut_inner(&handle, &sc) {
                    eprintln!("diktation: raccourci global : {e}");
                }
            }

            // Configure les fenêtres flottantes (`pill` et `nub`) pour ne jamais voler le focus.
            if let Some(pill) = app.get_webview_window("pill") {
                let _ = pill.set_ignore_cursor_events(true);
                #[cfg(target_os = "macos")]
                macos_overlay::configure(&pill, true);
            }
            if let Some(nub) = app.get_webview_window("nub") {
                #[cfg(target_os = "macos")]
                macos_overlay::configure(&nub, false);
            }

            // Démarre le cœur Rust unifié et propage ses événements vers le frontend.
            let emit_handle = handle.clone();
            let pill_shown = std::sync::atomic::AtomicBool::new(false);
            core::run(move |raw_json| {
                let Ok(val) = serde_json::from_str::<Value>(raw_json) else {
                    return;
                };
                match val["type"].as_str() {
                    Some("changed") => {
                        let _ = emit_handle.emit("diktation:changed", ());
                    }
                    Some("pill") => {
                        let visible = val["visible"].as_bool().unwrap_or(false);
                        let _ = emit_handle.emit("diktation:pill", &val);
                        if pill_shown.swap(visible, std::sync::atomic::Ordering::SeqCst) != visible
                            && let Some(pill_win) = emit_handle.get_webview_window("pill")
                        {
                            if visible {
                                position_bottom_center(&emit_handle, "pill", 288.0, 62.0, 92.0);
                                show_overlay_no_focus(&pill_win);
                            } else {
                                hide_overlay(&pill_win);
                            }
                        }
                    }
                    _ => {}
                }
            });

            // Sur fermeture de la fenêtre principale, on cache dans le tray pour
            // garder la dictée globale toujours prête.
            if let Some(main_win) = app.get_webview_window("main") {
                let w = main_win.clone();
                main_win.on_window_event(move |event| {
                    if let WindowEvent::CloseRequested { api, .. } = event {
                        api.prevent_close();
                        let _ = w.hide();
                    }
                });
            }

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_state,
            log_frontend,
            send_command,
            trigger_dictation_toggle,
            update_global_shortcut,
            start_meeting_capture,
            stop_meeting_capture,
            get_meeting_level,
            list_ai_providers,
            save_api_key,
            enhance_note,
            ask_note_chat,
            ask_global_chat,
            fetch_calendar,
            start_model_download,
            cancel_model_download,
            get_download_progress,
            show_main_window,
        ])
        .run(tauri::generate_context!())
        .expect("erreur lors du lancement de Diktation");
}
