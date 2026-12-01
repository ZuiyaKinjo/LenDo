//! Copy and paste between LenDo and other apps.
//!
//! egui only reports Ctrl+V when the clipboard holds text, so the key itself is read
//! from Windows and the clipboard through arboard, which also returns images.

use crate::data::{media_dir, now_ts};
use eframe::egui;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

pub enum Pasted {
    /// an image saved into the media folder
    Image(String),
    Text(String),
    /// the clipboard still holds what LenDo copied last, paste the app's own item
    Internal,
}

static LAST_SET: Mutex<Option<String>> = Mutex::new(None);
static V_DOWN: AtomicBool = AtomicBool::new(false);

fn key_down(vk: u16) -> (bool, bool) {
    // high bit: held now, low bit: pressed since the last call
    let s = unsafe { windows_sys::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState(vk as i32) } as u16;
    (s & 0x8000 != 0, s & 1 != 0)
}

/// True once per Ctrl+V press while the window has focus and no text field is being edited.
pub fn paste_requested(ctx: &egui::Context) -> bool {
    let focused = ctx.input(|i| i.focused);
    let (v_held, v_tapped) = key_down(0x56); // V
    let (ctrl, _) = key_down(0x11); // Ctrl
    let was = V_DOWN.swap(v_held, Ordering::Relaxed);
    if !focused || ctx.wants_keyboard_input() {
        return false;
    }
    ctrl && ((v_held && !was) || (v_tapped && !v_held))
}

/// True when Ctrl+C was pressed outside text fields.
pub fn copy_requested(ctx: &egui::Context) -> bool {
    !ctx.wants_keyboard_input() && ctx.input(|i| i.events.iter().any(|e| matches!(e, egui::Event::Copy)))
}

/// Remember that LenDo copied something. Text goes to the system clipboard so other apps get it too.
pub fn mark_copied(text: Option<&str>) {
    let marker = match text {
        Some(t) if !t.trim().is_empty() => t.to_string(),
        _ => format!("LenDo item {}", now_ts()),
    };
    if let Ok(mut cb) = arboard::Clipboard::new() {
        let _ = cb.set_text(marker.clone());
    }
    if let Ok(mut l) = LAST_SET.lock() {
        *l = Some(marker);
    }
}

/// Read the clipboard. Images are written to the media folder as PNG.
pub fn read() -> Option<Pasted> {
    let mut cb = arboard::Clipboard::new().ok()?;
    let text = cb.get_text().ok();
    if let (Some(t), Ok(last)) = (&text, LAST_SET.lock()) {
        if last.as_deref() == Some(t.as_str()) {
            return Some(Pasted::Internal);
        }
    }
    if let Ok(img) = cb.get_image() {
        let (w, h) = (img.width as u32, img.height as u32);
        if let Some(buf) = image::RgbaImage::from_raw(w, h, img.bytes.into_owned()) {
            let dir = media_dir();
            let _ = std::fs::create_dir_all(&dir);
            let name = format!("{}-pasted.png", now_ts());
            let mut n = 0;
            let mut final_name = name.clone();
            while dir.join(&final_name).exists() {
                n += 1;
                final_name = format!("{}-pasted-{n}.png", now_ts());
            }
            if buf.save(dir.join(&final_name)).is_ok() {
                return Some(Pasted::Image(final_name));
            }
        }
    }
    match text {
        Some(t) if !t.trim().is_empty() => Some(Pasted::Text(t.replace("\r\n", "\n"))),
        _ => None,
    }
}
