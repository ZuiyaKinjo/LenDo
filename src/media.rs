//! Imported images: copied into %APPDATA%\LenDo\media and turned into textures on demand.
//!
//! Big photos are shrunk on the way in (at most 2560 px on the long side), and every image is
//! decoded on a background thread, so a 16 MB picture never freezes the board while it loads.

use crate::data::{media_dir, now_ts};
use eframe::egui::{self, ColorImage, TextureHandle, TextureOptions};
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::{Arc, Mutex};

/// Long side kept for imported pictures. Plenty for references and slides.
pub const MAX_SIDE: u32 = 2560;

#[derive(Default)]
pub struct Media {
    cache: HashMap<String, Option<TextureHandle>>,
    /// decoded on worker threads, waiting to be picked up
    ready: Arc<Mutex<Vec<(String, Option<TextureHandle>)>>>,
    loading: HashSet<String>,
}

fn is_image(ext: &str) -> bool {
    matches!(ext, "png" | "jpg" | "jpeg" | "webp" | "bmp" | "tif" | "tiff")
}

/// Shrink a still image that is bigger than it needs to be. Returns encoded bytes and the extension
/// to save them with, or None when the original is already small enough.
pub fn shrink_bytes(bytes: &[u8]) -> Option<(Vec<u8>, &'static str)> {
    let img = image::ImageReader::new(std::io::Cursor::new(bytes)).with_guessed_format().ok()?.decode().ok()?;
    let big = img.width().max(img.height()) > MAX_SIDE;
    if !big && bytes.len() < 4 * 1024 * 1024 {
        return None;
    }
    let img = if big { img.resize(MAX_SIDE, MAX_SIDE, image::imageops::FilterType::Lanczos3) } else { img };
    let mut out = vec![];
    // keep transparency as PNG, everything else as a high quality JPEG
    if img.color().has_alpha() {
        img.write_to(&mut std::io::Cursor::new(&mut out), image::ImageFormat::Png).ok()?;
        if out.len() >= bytes.len() {
            return None;
        }
        Some((out, "png"))
    } else {
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 90).encode_image(&img.to_rgb8()).ok()?;
        Some((out, "jpg"))
    }
}

impl Media {
    /// Copy a file into the media folder and return its stored name. Big stills are shrunk.
    pub fn import(&mut self, src: &Path) -> Option<String> {
        let dir = media_dir();
        std::fs::create_dir_all(&dir).ok()?;
        let stem = src.file_stem()?.to_string_lossy().chars().filter(|c| c.is_alphanumeric() || *c == '-' || *c == '_').take(40).collect::<String>();
        let mut ext = src.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_else(|| "png".into());
        let mut shrunk = None;
        if is_image(&ext) {
            if let Ok(bytes) = std::fs::read(src) {
                if let Some((b, e)) = shrink_bytes(&bytes) {
                    ext = e.to_string();
                    shrunk = Some(b);
                }
            }
        }
        let mut n = 0;
        loop {
            let name = format!("{}-{}{}.{}", now_ts(), stem, if n == 0 { String::new() } else { format!("-{n}") }, ext);
            let dst = dir.join(&name);
            if !dst.exists() {
                match &shrunk {
                    Some(b) => std::fs::write(&dst, b).ok()?,
                    None => {
                        std::fs::copy(src, &dst).ok()?;
                    }
                }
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

    /// Width and height without decoding the whole picture, for sizing new items.
    pub fn dims(&self, name: &str) -> egui::Vec2 {
        image::image_dimensions(media_dir().join(name)).map(|(w, h)| egui::vec2(w as f32, h as f32)).unwrap_or(egui::vec2(400.0, 300.0))
    }

    /// True while a picture is still being decoded.
    pub fn is_loading(&self, name: &str) -> bool {
        self.loading.contains(name)
    }

    /// The texture for a stored image. The first call starts decoding in the background and
    /// returns None; the picture shows up a moment later.
    pub fn texture(&mut self, ctx: &egui::Context, name: &str) -> Option<TextureHandle> {
        if let Ok(mut r) = self.ready.lock() {
            for (n, t) in r.drain(..) {
                self.loading.remove(&n);
                self.cache.insert(n, t);
            }
        }
        if let Some(t) = self.cache.get(name) {
            return t.clone();
        }
        if self.loading.insert(name.to_string()) {
            let (ready, ctx2, n) = (self.ready.clone(), ctx.clone(), name.to_string());
            std::thread::spawn(move || {
                let t = load(&ctx2, &n);
                if let Ok(mut r) = ready.lock() {
                    r.push((n, t));
                }
                ctx2.request_repaint();
            });
        }
        None
    }
}

impl Media {
    /// Like `texture`, for any file on disk (Library thumbnails and previews).
    pub fn texture_path(&mut self, ctx: &egui::Context, path: &Path) -> Option<TextureHandle> {
        let key = format!("path:{}", path.display());
        if let Ok(mut r) = self.ready.lock() {
            for (n, t) in r.drain(..) {
                self.loading.remove(&n);
                self.cache.insert(n, t);
            }
        }
        if let Some(t) = self.cache.get(&key) {
            return t.clone();
        }
        if self.loading.insert(key.clone()) {
            let (ready, ctx2, p) = (self.ready.clone(), ctx.clone(), path.to_path_buf());
            std::thread::spawn(move || {
                let t = load_path(&ctx2, &p, &key);
                if let Ok(mut r) = ready.lock() {
                    r.push((key, t));
                }
                ctx2.request_repaint();
            });
        }
        None
    }

    /// Forget a file's texture so a changed file is read again.
    pub fn forget_path(&mut self, path: &Path) {
        self.cache.remove(&format!("path:{}", path.display()));
    }
}

fn load_path(ctx: &egui::Context, path: &Path, key: &str) -> Option<TextureHandle> {
    let img = image::ImageReader::open(path).ok()?.with_guessed_format().ok()?.decode().ok()?;
    let img = if img.width().max(img.height()) > 2048 { img.thumbnail(2048, 2048) } else { img };
    let rgba = img.to_rgba8();
    let ci = ColorImage::from_rgba_unmultiplied([rgba.width() as usize, rgba.height() as usize], rgba.as_raw());
    Some(ctx.load_texture(key, ci, TextureOptions::LINEAR))
}

fn load(ctx: &egui::Context, name: &str) -> Option<TextureHandle> {
    let path = media_dir().join(name);
    // the file's real format wins over its extension (shared images may be re-encoded)
    let img = image::ImageReader::open(&path).ok()?.with_guessed_format().ok()?.decode().ok()?;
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
