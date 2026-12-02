//! Imported images: copied into %APPDATA%\LenDo\media and turned into textures on demand.
//!
//! Big photos are shrunk on the way in (at most 2560 px on the long side), and every image is
//! decoded on a few background workers, newest request first, so a board full of pictures never
//! freezes the window or eats all the memory at once. Pictures that are small on screen (zoomed
//! out boards, gallery previews) use a small copy.

use crate::data::{media_dir, now_ts};
use eframe::egui::{self, ColorImage, TextureHandle, TextureOptions};
use std::collections::{HashMap, HashSet};
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, OnceLock};

/// Long side kept for imported pictures. Plenty for references and slides.
pub const MAX_SIDE: u32 = 2560;

/// Every frame of an animated GIF and how long it shows, in seconds.
type Frames = Vec<(TextureHandle, f32)>;

/// How big a decoded copy may be: still pictures, GIF frames, and how many GIF frames.
#[derive(Clone, Copy)]
struct Size {
    still: u32,
    frame: u32,
    frames: usize,
}
const FULL: Size = Size { still: 2048, frame: 480, frames: 120 };
const SMALL: Size = Size { still: 320, frame: 240, frames: 48 };
/// On screen at this many pixels or fewer, the small copy is enough.
const SMALL_PX: f32 = 300.0;

type Job = Box<dyn FnOnce() + Send>;

/// Decoding work, done by three workers. The newest request goes first: it is what is on screen.
fn run_job(job: Job) {
    static POOL: OnceLock<Arc<(Mutex<VecDeque<Job>>, Condvar)>> = OnceLock::new();
    let pool = POOL.get_or_init(|| {
        let p = Arc::new((Mutex::new(VecDeque::<Job>::new()), Condvar::new()));
        for k in 0..3 {
            let p = p.clone();
            let _ = std::thread::Builder::new().name(format!("lendo-decode-{k}")).spawn(move || {
                loop {
                    let job = {
                        let (q, cv) = &*p;
                        let mut q = q.lock().unwrap_or_else(|e| e.into_inner());
                        loop {
                            if let Some(j) = q.pop_back() {
                                break j;
                            }
                            q = cv.wait(q).unwrap_or_else(|e| e.into_inner());
                        }
                    };
                    // a broken file must not take the worker down with it
                    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(job));
                }
            });
        }
        p
    });
    let (q, cv) = &**pool;
    q.lock().unwrap_or_else(|e| e.into_inner()).push_back(job);
    cv.notify_one();
}

#[derive(Default)]
pub struct Media {
    cache: HashMap<String, Option<TextureHandle>>,
    /// animated GIFs: their frames, and the whole loop's length
    anim: HashMap<String, (Frames, f32)>,
    /// decoded on worker threads, waiting to be picked up
    ready: Arc<Mutex<Vec<(String, Option<TextureHandle>, Frames)>>>,
    loading: HashSet<String>,
}

fn is_gif(bytes: &[u8]) -> bool {
    bytes.starts_with(b"GIF8")
}

fn is_image(ext: &str) -> bool {
    matches!(ext, "png" | "jpg" | "jpeg" | "webp" | "bmp" | "tif" | "tiff")
}

/// Shrink a still image that is bigger than it needs to be. Returns encoded bytes and the extension
/// to save them with, or None when the original is already small enough.
pub fn shrink_bytes(bytes: &[u8]) -> Option<(Vec<u8>, &'static str)> {
    // re-encoding a GIF would keep only its first frame
    if is_gif(bytes) {
        return None;
    }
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
        self.anim.remove(name);
    }

    fn collect(&mut self) {
        if let Ok(mut r) = self.ready.lock() {
            for (n, t, frames) in r.drain(..) {
                self.loading.remove(&n);
                if frames.len() > 1 {
                    let total = frames.iter().map(|f| f.1).sum();
                    self.anim.insert(n.clone(), (frames, total));
                }
                self.cache.insert(n, t);
            }
        }
    }

    /// The frame of an animated picture showing right now, and a repaint when the next one is due.
    fn frame(&self, ctx: &egui::Context, key: &str) -> Option<TextureHandle> {
        let (frames, total) = self.anim.get(key)?;
        if *total <= 0.0 {
            return frames.first().map(|f| f.0.clone());
        }
        let t = (ctx.input(|i| i.time) as f32) % total;
        let mut acc = 0.0;
        for (tex, d) in frames {
            acc += d;
            if t < acc {
                ctx.request_repaint_after(std::time::Duration::from_secs_f32((acc - t).max(0.016)));
                return Some(tex.clone());
            }
        }
        frames.last().map(|f| f.0.clone())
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
        self.request(ctx, name.to_string(), media_dir().join(name), FULL)
    }

    /// A small copy of a stored image, for previews and pictures that are small on screen.
    pub fn thumb(&mut self, ctx: &egui::Context, name: &str) -> Option<TextureHandle> {
        self.request(ctx, format!("thumb:{name}"), media_dir().join(name), SMALL)
    }

    /// The copy that suits a picture drawn `px` pixels wide (or tall) on screen. While the
    /// right one loads, whichever copy is already there stands in.
    pub fn for_size(&mut self, ctx: &egui::Context, name: &str, px: f32) -> Option<TextureHandle> {
        let small = format!("thumb:{name}");
        if px <= SMALL_PX {
            self.thumb(ctx, name).or_else(|| self.peek(ctx, name))
        } else {
            self.texture(ctx, name).or_else(|| self.peek(ctx, &small))
        }
    }

    /// A texture that is already decoded, without starting anything.
    fn peek(&mut self, ctx: &egui::Context, key: &str) -> Option<TextureHandle> {
        self.collect();
        let t = self.cache.get(key)?.clone();
        self.frame(ctx, key).or(t)
    }

    fn request(&mut self, ctx: &egui::Context, key: String, path: PathBuf, size: Size) -> Option<TextureHandle> {
        self.collect();
        if let Some(t) = self.cache.get(&key) {
            return self.frame(ctx, &key).or_else(|| t.clone());
        }
        if self.loading.insert(key.clone()) {
            let (ready, ctx2) = (self.ready.clone(), ctx.clone());
            run_job(Box::new(move || {
                let (t, frames) = decode_file(&ctx2, &path, &key, size);
                if let Ok(mut r) = ready.lock() {
                    r.push((key, t, frames));
                }
                ctx2.request_repaint();
            }));
        }
        None
    }
}

impl Media {
    /// Like `texture`, for any file on disk (Library thumbnails and previews).
    pub fn texture_path(&mut self, ctx: &egui::Context, path: &Path) -> Option<TextureHandle> {
        self.request(ctx, format!("path:{}", path.display()), path.to_path_buf(), FULL)
    }

    /// Forget a file's texture so a changed file is read again.
    pub fn forget_path(&mut self, path: &Path) {
        let key = format!("path:{}", path.display());
        self.cache.remove(&key);
        self.anim.remove(&key);
    }
}

/// A still picture, or the frames of an animated GIF. The file's real format wins over its
/// extension (shared images may be re-encoded). Sizes stay within `size`, so a long animation
/// or a board full of photos does not eat all the memory or the graphics card.
fn decode_file(ctx: &egui::Context, path: &Path, key: &str, size: Size) -> (Option<TextureHandle>, Frames) {
    let Ok(bytes) = std::fs::read(path) else { return (None, vec![]) };
    if is_gif(&bytes) {
        let frames = gif_frames(ctx, &bytes, key, size);
        if frames.len() > 1 {
            return (frames.first().map(|f| f.0.clone()), frames);
        }
    }
    let Some(img) = image::ImageReader::new(std::io::Cursor::new(&bytes)).with_guessed_format().ok().and_then(|r| r.decode().ok()) else { return (None, vec![]) };
    let img = if img.width().max(img.height()) > size.still { img.thumbnail(size.still, size.still) } else { img };
    (Some(ctx.load_texture(key, color(&img.to_rgba8()), TextureOptions::LINEAR)), vec![])
}

fn color(rgba: &image::RgbaImage) -> ColorImage {
    ColorImage::from_rgba_unmultiplied([rgba.width() as usize, rgba.height() as usize], rgba.as_raw())
}

fn gif_frames(ctx: &egui::Context, bytes: &[u8], key: &str, size: Size) -> Frames {
    use image::AnimationDecoder;
    let Ok(dec) = image::codecs::gif::GifDecoder::new(std::io::Cursor::new(bytes)) else { return vec![] };
    // frames are kept small; a long GIF keeps every second (then fourth...) frame, each shown longer
    let mut kept: Vec<(ColorImage, f32)> = vec![];
    let mut step = 1usize;
    for (k, fr) in dec.into_frames().take(1200).enumerate() {
        let Ok(fr) = fr else { break };
        let (n, d) = fr.delay().numer_denom_ms();
        // browsers treat very short delays as 0.1 s; do the same so GIFs play at their usual speed
        let secs = if d == 0 || n == 0 { 0.1 } else { n as f32 / d as f32 / 1000.0 };
        let secs = if secs < 0.02 { 0.1 } else { secs };
        if k % step != 0 {
            if let Some(last) = kept.last_mut() {
                last.1 += secs;
            }
            continue;
        }
        let buf = fr.into_buffer();
        let buf = if buf.width().max(buf.height()) > size.frame { image::DynamicImage::ImageRgba8(buf).thumbnail(size.frame, size.frame).to_rgba8() } else { buf };
        kept.push((color(&buf), secs));
        if kept.len() >= size.frames {
            // halve: merge each pair, and from now on keep only every other frame
            let mut merged = Vec::with_capacity(kept.len() / 2 + 1);
            let mut it = kept.into_iter();
            while let Some((img, a)) = it.next() {
                let b = it.next().map(|x| x.1).unwrap_or(0.0);
                merged.push((img, a + b));
            }
            kept = merged;
            step *= 2;
        }
    }
    kept.into_iter().enumerate().map(|(k, (img, secs))| (ctx.load_texture(format!("{key}#{k}"), img, TextureOptions::LINEAR), secs)).collect()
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
