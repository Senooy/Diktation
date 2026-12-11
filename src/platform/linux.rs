//! Intégration Linux (Wayland/Hyprland & X11) :
//! - Presse-papiers : `wl-copy`/`wl-paste` natif sur Wayland, `arboard` sur X11.
//! - Collage : `wtype` sur Wayland, `enigo` (`Ctrl+V`) sur X11.
//! - Fenêtre active : `hyprctl activewindow -j` sur Hyprland, `xdotool` sur X11.

use std::io::Write;
use std::process::{Command, Stdio};
use std::time::Duration;

use arboard::Clipboard;
use enigo::{Direction, Enigo, Key, Keyboard, Settings};

pub enum Selection {
    Text(String),
    Empty,
    Unknown,
}

pub fn accessibility_trusted(_prompt: bool) -> bool {
    true
}

pub fn open_privacy_pane(_pane: &str) {}

pub fn fn_key_usage() -> Option<i64> {
    None
}

fn is_wayland() -> bool {
    std::env::var_os("WAYLAND_DISPLAY").is_some()
}

fn get_clipboard_text() -> Option<String> {
    if is_wayland()
        && let Ok(out) = Command::new("wl-paste").args(["--no-newline"]).output()
        && out.status.success()
    {
        return Some(String::from_utf8_lossy(&out.stdout).into_owned());
    }
    Clipboard::new().ok().and_then(|mut cb| cb.get_text().ok())
}

fn set_clipboard_text(text: &str) {
    if is_wayland()
        && let Ok(mut child) = Command::new("wl-copy")
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
    {
        if let Some(mut stdin) = child.stdin.take() {
            let _ = stdin.write_all(text.as_bytes());
        }
        let _ = child.wait();
        return;
    }
    if let Ok(mut cb) = Clipboard::new() {
        let _ = cb.set_text(text.to_string());
    }
}

pub fn paste(text: &str, restore_clipboard: bool) {
    let saved = if restore_clipboard {
        get_clipboard_text()
    } else {
        None
    };

    set_clipboard_text(text);
    std::thread::sleep(Duration::from_millis(25));
    send_ctrl_key('v');

    if let Some(prev) = saved {
        let text_owned = text.to_string();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(350));
            if get_clipboard_text().as_deref() == Some(text_owned.as_str()) {
                set_clipboard_text(&prev);
            }
        });
    }
}

pub fn copy_selection() -> Option<String> {
    if is_wayland()
        && let Ok(out) = Command::new("wl-paste")
            .args(["--primary", "--no-newline"])
            .output()
        && out.status.success()
    {
        let s = String::from_utf8_lossy(&out.stdout).into_owned();
        if !s.trim().is_empty() {
            return Some(s);
        }
    }

    let saved = get_clipboard_text();
    let sentinel = format!("__diktation_sel_{}__", std::process::id());
    set_clipboard_text(&sentinel);
    send_ctrl_key('c');
    let mut copied = None;
    for _ in 0..15 {
        std::thread::sleep(Duration::from_millis(20));
        if let Some(now) = get_clipboard_text()
            && now != sentinel
        {
            copied = Some(now);
            break;
        }
    }
    if let Some(prev) = saved {
        set_clipboard_text(&prev);
    }
    copied.filter(|t| !t.trim().is_empty())
}

fn send_ctrl_key(ch: char) {
    if is_wayland() {
        let status = Command::new("wtype")
            .args(["-M", "ctrl", "-k", &ch.to_string(), "-m", "ctrl"])
            .status();
        if status.is_ok_and(|s| s.success()) {
            return;
        }
    }
    if let Ok(mut enigo) = Enigo::new(&Settings::default()) {
        let _ = enigo.key(Key::Control, Direction::Press);
        let _ = enigo.key(Key::Unicode(ch), Direction::Click);
        let _ = enigo.key(Key::Control, Direction::Release);
    }
}

pub fn selected_text() -> Selection {
    Selection::Unknown
}

pub fn enable_accessibility_tree(_bundle_id: &str) {}

pub fn tree_recently_enabled(_within: Duration) -> bool {
    false
}

fn hyprland_active_window() -> Option<serde_json::Value> {
    if std::env::var_os("HYPRLAND_INSTANCE_SIGNATURE").is_none() {
        return None;
    }
    let out = Command::new("hyprctl")
        .args(["activewindow", "-j"])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    serde_json::from_slice(&out.stdout).ok()
}

pub fn front_window_title() -> Option<String> {
    if let Some(v) = hyprland_active_window()
        && let Some(t) = v["title"].as_str()
        && !t.trim().is_empty()
    {
        return Some(t.to_string());
    }
    let out = Command::new("xdotool")
        .args(["getactivewindow", "getwindowname"])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
    (!s.is_empty()).then_some(s)
}

pub fn frontmost_app() -> Option<String> {
    if let Some(v) = hyprland_active_window()
        && let Some(c) = v["class"].as_str()
        && !c.trim().is_empty()
    {
        return Some(c.to_string());
    }
    front_window_title()
}

pub fn frontmost_bundle_id() -> Option<String> {
    if let Some(v) = hyprland_active_window()
        && let Some(c) = v["class"].as_str()
        && !c.trim().is_empty()
    {
        return Some(c.to_lowercase());
    }
    let out = Command::new("xdotool")
        .args(["getactivewindow", "getwindowclassname"])
        .output()
        .ok()?;
    if !out.status.success() {
        return front_window_title().map(|t| t.to_lowercase());
    }
    let s = String::from_utf8_lossy(&out.stdout).trim().to_lowercase();
    (!s.is_empty()).then_some(s)
}

pub fn play(_sound: &str) {}
