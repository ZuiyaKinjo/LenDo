//! What sits behind the pages: a solid color, a gradient, or an image or GIF with optional blur.
//! Images are decoded and blurred on a thread, then uploaded as textures frame by frame.

use crate::data::{Theme, media_dir};
use eframe::egui::{self, Color32, ColorImage, Mesh, Pos2, Rect, TextureHandle, TextureOptions};
use std::sync::mpsc::{Receiver, channel};
use std::time::Instant;

type Frames = Vec<(ColorImage, f32)>;

#[derive(Default)]
pub struct Backdrop {
    /// image name and blur the frames were built for
    key: Option<(String, u32)>,
    frames: Vec<(TextureHandle, f32)>,
    total: f32,
    size: egui::Vec2,
    loading: Option<Receiver<Result<Frames, String>>>,
    pub error: Option<String>,
    started: Option<Instant>,
}

impl Backdrop {
    pub fn busy(&self) -> bool {
        self.loading.is_some()
    }

    /// Paint behind every panel. Call before the panels are shown.
    pub fn paint(&mut self, ctx: &egui::Context, t: &Theme) {
        let screen = ctx.screen_rect();
        let pa = ctx.layer_painter(egui::LayerId::background());
        let c1 = rgb(t.color1);
        match t.kind.as_str() {
            "gradient" => {
                pa.add(gradient(screen, rgb(t.color1), rgb(t.color2), t.angle));
            }
            "image" => {
                pa.rect_filled(screen, 0.0, c1);
                self.sync(ctx, t);
                if let Some(rx) = &self.loading {
                    match rx.try_recv() {
                        Ok(Ok(frames)) => {
                            self.frames = frames
                                .into_iter()
                                .enumerate()
                                .map(|(i, (img, d))| (ctx.load_texture(format!("backdrop-{i}"), img, TextureOptions::LINEAR), d))
                                .collect();
                            self.total = self.frames.iter().map(|f| f.1).sum();
                            self.size = self.frames.first().map(|f| f.0.size_vec2()).unwrap_or_default();
                            self.loading = None;
                            self.error = None;
                            self.started = Some(Instant::now());
                        }
                        Ok(Err(e)) => {
                            self.error = Some(e);
                            self.loading = None;
                        }
                        Err(std::sync::mpsc::TryRecvError::Empty) => ctx.request_repaint_after(std::time::Duration::from_millis(100)),
                        Err(_) => self.loading = None,
                    }
                }
                if self.frames.is_empty() {
                    return;
                }
                // which GIF frame is showing now
                let mut i = 0;
                if self.frames.len() > 1 && self.total > 0.0 {
                    let el = self.started.map(|s| s.elapsed().as_secs_f32()).unwrap_or(0.0) % self.total;
                    let mut acc = 0.0;
                    for (k, f) in self.frames.iter().enumerate() {
                        acc += f.1;
                        if el < acc {
                            i = k;
                            let left = acc - el;
                            ctx.request_repaint_after(std::time::Duration::from_secs_f32(left.max(0.016)));
                            break;
                        }
                    }
                }
                let (r, uv) = crate::media::fit_rect(screen, self.size, true);
                pa.image(self.frames[i].0.id(), r, uv, Color32::WHITE);
                if t.darken > 0.0 {
                    pa.rect_filled(screen, 0.0, Color32::from_black_alpha((t.darken.clamp(0.0, 1.0) * 255.0) as u8));
                }
            }
            _ => {
                pa.rect_filled(screen, 0.0, c1);
            }
        }
    }

    /// Start loading when the image or blur changed. Waits for the mouse so a blur slider
    /// does not start a decode on every step.
    fn sync(&mut self, ctx: &egui::Context, t: &Theme) {
        let Some(name) = t.image.clone() else {
            self.frames.clear();
            self.key = None;
            return;
        };
        let key = (name.clone(), t.blur.round() as u32);
        if self.key.as_ref() == Some(&key) || ctx.input(|i| i.pointer.any_down()) {
            return;
        }
        self.key = Some(key);
        let (tx, rx) = channel();
        let blur = t.blur;
        let ctx2 = ctx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(decode(&media_dir().join(&name), blur));
            ctx2.request_repaint();
        });
        self.loading = Some(rx);
    }
}

fn rgb(c: [u8; 3]) -> Color32 {
    Color32::from_rgb(c[0], c[1], c[2])
}

/// A linear gradient across `r`, `angle` degrees clockwise from left-to-right.
pub fn gradient(r: Rect, a: Color32, b: Color32, angle: f32) -> egui::Shape {
    let dir = egui::Vec2::angled(angle.to_radians());
    let corners = [r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom()];
    let proj = |p: Pos2| (p - r.center()).dot(dir);
    let (lo, hi) = corners.iter().fold((f32::MAX, f32::MIN), |(lo, hi), p| (lo.min(proj(*p)), hi.max(proj(*p))));
    let mut mesh = Mesh::default();
    // a 2x2 grid is enough for a linear gradient: color is linear in position
    for p in corners {
        let k = if hi > lo { (proj(p) - lo) / (hi - lo) } else { 0.0 };
        mesh.colored_vertex(p, lerp(a, b, k));
    }
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    egui::Shape::mesh(mesh)
}

fn lerp(a: Color32, b: Color32, k: f32) -> Color32 {
    let m = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * k).round() as u8;
    Color32::from_rgb(m(a.r(), b.r()), m(a.g(), b.g()), m(a.b(), b.b()))
}

/// Decode an image or every frame of a GIF, shrink it and blur it.
fn decode(path: &std::path::Path, blur: f32) -> Result<Frames, String> {
    use image::AnimationDecoder;
    let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
    let is_gif = path.extension().is_some_and(|e| e.eq_ignore_ascii_case("gif"));
    let mut raw: Vec<(image::RgbaImage, f32)> = vec![];
    if is_gif {
        let dec = image::codecs::gif::GifDecoder::new(std::io::Cursor::new(&bytes)).map_err(|e| e.to_string())?;
        for fr in dec.into_frames().take(300) {
            let fr = fr.map_err(|e| e.to_string())?;
            let (n, d) = fr.delay().numer_denom_ms();
            let secs = if d == 0 { 0.1 } else { (n as f32 / d as f32 / 1000.0).max(0.02) };
            raw.push((fr.into_buffer(), secs));
        }
    } else {
        let img = image::load_from_memory(&bytes).map_err(|e| e.to_string())?;
        raw.push((img.to_rgba8(), 1.0));
    }
    if raw.is_empty() {
        return Err("The image has no frames".into());
    }
    // a blurred backdrop needs few pixels; the texture is scaled up smoothly
    let long = if blur > 0.5 { 640 } else if raw.len() > 1 { 1280 } else { 2048 };
    let out = raw
        .into_iter()
        .map(|(img, d)| {
            let (w, h) = img.dimensions();
            let k = (long as f32 / w.max(h) as f32).min(1.0);
            let mut img = if k < 1.0 { image::imageops::resize(&img, (w as f32 * k) as u32, (h as f32 * k) as u32, image::imageops::FilterType::Triangle) } else { img };
            if blur > 0.5 {
                // blur is given for a 1080p screen; scale it to the shrunken image
                let sigma = blur * img.height() as f32 / 1080.0;
                img = image::imageops::fast_blur(&img, sigma.max(0.5));
            }
            let size = [img.width() as usize, img.height() as usize];
            (ColorImage::from_rgba_unmultiplied(size, img.as_raw()), d)
        })
        .collect();
    Ok(out)
}
