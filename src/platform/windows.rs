//! Intégration Windows : presse-papiers (`arboard`), collage (`enigo`),
//! fenêtre active (Win32 User32) et sons système.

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

pub fn open_privacy_pane(_pane: &str) {
    std::thread::spawn(|| {
        let _ = std::process::Command::new("cmd")
            .args(["/C", "start", "ms-settings:privacy-microphone"])
            .status();
    });
}

pub fn fn_key_usage() -> Option<i64> {
    None
}

pub fn paste(text: &str, restore_clipboard: bool) {
    let saved = if restore_clipboard {
        Clipboard::new().ok().and_then(|mut cb| cb.get_text().ok())
    } else {
        None
    };

    if let Ok(mut cb) = Clipboard::new() {
        let _ = cb.set_text(text.to_string());
    }
    std::thread::sleep(Duration::from_millis(25));
    send_ctrl_key('v');

    if let Some(prev) = saved {
        let text_owned = text.to_string();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(350));
            if let Ok(mut cb) = Clipboard::new() {
                if cb.get_text().ok().as_deref() == Some(text_owned.as_str()) {
                    let _ = cb.set_text(prev);
                }
            }
        });
    }
}

pub fn copy_selection() -> Option<String> {
    let saved = Clipboard::new().ok().and_then(|mut cb| cb.get_text().ok());
    let sentinel = format!("__diktation_sel_{}__", std::process::id());
    if let Ok(mut cb) = Clipboard::new() {
        let _ = cb.set_text(sentinel.clone());
    }
    send_ctrl_key('c');
    let mut copied = None;
    for _ in 0..15 {
        std::thread::sleep(Duration::from_millis(20));
        if let Ok(mut cb) = Clipboard::new() {
            if let Ok(now) = cb.get_text() {
                if now != sentinel {
                    copied = Some(now);
                    break;
                }
            }
        }
    }
    if let Some(prev) = saved {
        if let Ok(mut cb) = Clipboard::new() {
            let _ = cb.set_text(prev);
        }
    }
    copied.filter(|t| !t.trim().is_empty())
}

fn send_ctrl_key(ch: char) {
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

#[link(name = "user32")]
unsafe extern "system" {
    fn GetForegroundWindow() -> *mut std::ffi::c_void;
    fn GetWindowTextW(hwnd: *mut std::ffi::c_void, lp_string: *mut u16, n_max_count: i32) -> i32;
    fn MessageBeep(u_type: u32) -> i32;
}

pub fn front_window_title() -> Option<String> {
    unsafe {
        let hwnd = GetForegroundWindow();
        if hwnd.is_null() {
            return None;
        }
        let mut buf = [0u16; 512];
        let len = GetWindowTextW(hwnd, buf.as_mut_ptr(), buf.len() as i32);
        if len <= 0 {
            return None;
        }
        let title = String::from_utf16_lossy(&buf[..len as usize]);
        (!title.trim().is_empty()).then_some(title)
    }
}

pub fn frontmost_app() -> Option<String> {
    front_window_title()
}

pub fn frontmost_bundle_id() -> Option<String> {
    front_window_title().map(|t| t.to_lowercase())
}

pub fn play(_sound: &str) {
    unsafe {
        let _ = MessageBeep(0);
    }
}
