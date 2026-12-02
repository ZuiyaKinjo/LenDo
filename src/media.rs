//! Imported images: copied into %APPDATA%\LenDo\media and turned into textures on demand.

use crate::data::{media_dir, now_ts};
use eframe::egui::{self, ColorImage, TextureHandle, TextureOptions};
use std::collections::HashMap;
use std::path::Path;

#[derive(Default)]
pub struct Media {
    cache: HashMap<String, Option<TextureHandle>>,
}

impl Media {
    /// Copy a file into the media folder and return its stored name.
    pub fn import(&mut self, src: &Path) -> Option<String> {
        let dir = media_dir();
        std::fs::create_dir_all(&dir).ok()?;
        let stem = src.file_stem()?.to_string_lossy().chars().filter(|c| c.is_alphanumeric() || *c == '-' || *c == '_').take(40).collect::<String>();
        let ext = src.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_else(|| "png".into());
        let mut n = 0;
        loop {
            let name = format!("{}-{}{}.{}", now_ts(), stem, if n == 0 { String::new() } else { format!("-{n}") }, ext);
            let dst = dir.join(&name);
            if !dst.exists() {
                std::fs::copy(src, &dst).ok()?;
                return Some(name);
            }
            n += 1;
        }
    }

    /// Ask for one or more images and import them.
    pub fn pick_images(&mut self) -> Vec<String> {
        let files = rfd::FileDialog::new().add_filter("Images", &["png", "jpg", "jpeg", "webp", "gif", "bmp"]).pick_files().unwrap_or_default();
        files.iter().filter_map(|p| self.import(p)).collect()
    }

    /// Drop a cached result so the file is read again, e.g. after it was downloaded.
    pub fn forget(&mut self, name: &str) {
        self.cache.remove(name);
    }

    pub fn texture(&mut self, ctx: &egui::Context, name: &str) -> Option<TextureHandle> {
        if let Some(t) = self.cache.get(name) {
            return t.clone();
        }
        let tex = load(ctx, name);
        self.cache.insert(name.to_string(), tex.clone());
        tex
    }
}

fn load(ctx: &egui::Context, name: &str) -> Option<TextureHandle> {
    let path = media_dir().join(name);
    let img = image::open(&path).ok()?;
    // keep memory sane: nothing bigger than 2048 on the long side
    let img = if img.width().max(img.height()) > 2048 { img.thumbnail(2048, 2048) } else { img };
    let rgba = img.to_rgba8();
    let size = [rgba.width() as usize, rgba.height() as usize];
    let ci = ColorImage::from_rgba_unmultiplied(size, rgba.as_raw());
    Some(ctx.load_texture(name, ci, TextureOptions::LINEAR))
}

/// Fit `tex` inside `rect` keeping its aspect (contain) or filling it (cover).
pub fn fit_rect(rect: egui::Rect, tex_size: egui::Vec2, cover: bool) -> (egui::Rect, egui::Rect) {
    let uv_full = egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
    if tex_size.x <= 0.0 || tex_size.y <= 0.0 {
        return (rect, uv_full);
    }
    let ra = rect.width() / rect.height();
    let ta = tex_size.x / tex_size.y;
    if cover {
        // crop the uv so the image fills the rect
        if ta > ra {
            let w = ra / ta;
            let x0 = (1.0 - w) / 2.0;
            (rect, egui::Rect::from_min_max(egui::pos2(x0, 0.0), egui::pos2(x0 + w, 1.0)))
        } else {
            let h = ta / ra;
            let y0 = (1.0 - h) / 2.0;
            (rect, egui::Rect::from_min_max(egui::pos2(0.0, y0), egui::pos2(1.0, y0 + h)))
        }
    } else {
        let size = if ta > ra { egui::vec2(rect.width(), rect.width() / ta) } else { egui::vec2(rect.height() * ta, rect.height()) };
        (egui::Rect::from_center_size(rect.center(), size), uv_full)
    }
}
