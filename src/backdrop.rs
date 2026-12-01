//! What sits behind the pages: a solid color, a gradient, or an image or GIF with optional blur.
//! Images are decoded and blurred on a thread, then uploaded as textures frame by frame.
//!
//! See-through boxes: after a frame is laid out, every card-colored box is made translucent,
//! and over an image it first gets a more blurred copy of what sits behind it (frosted glass).

use crate::data::{Theme, media_dir};
use crate::theme::CARD;
use eframe::egui::{self, Color32, ColorImage, Mesh, Pos2, Rect, Shape, TextureHandle, TextureOptions};
use std::sync::mpsc::{Receiver, channel};
use std::time::Instant;

/// (backdrop, frosted copy, seconds on screen)
type Frames = Vec<(ColorImage, ColorImage, f32)>;
type Key = (String, u32, u32);

#[derive(Default)]
pub struct Backdrop {
    /// image name, blur and glass blur the frames were built for
    key: Option<Key>,
    /// a change waits a moment so sliders do not start a decode on every step
    pending: Option<(Key, f64)>,
    frames: Vec<(TextureHandle, TextureHandle, f32)>,
    total: f32,
    size: egui::Vec2,
    loading: Option<Receiver<Result<Frames, String>>>,
    pub error: Option<String>,
    started: Option<Instant>,
    /// frame shown this pass
    current: usize,
}

impl Backdrop {
    pub fn busy(&self) -> bool {
        self.loading.is_some() || self.pending.is_some()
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
                                .map(|(i, (img, glass, d))| {
                                    (ctx.load_texture(format!("backdrop-{i}"), img, TextureOptions::LINEAR), ctx.load_texture(format!("backdrop-glass-{i}"), glass, TextureOptions::LINEAR), d)
                                })
                                .collect();
                            self.total = self.frames.iter().map(|f| f.2).sum();
                            self.size = self.frames.first().map(|f| f.0.size_vec2()).unwrap_or_default();
                            self.loading = None;
                            self.error = None;
                            self.started.get_or_insert_with(Instant::now);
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
                        acc += f.2;
                        if el < acc {
                            i = k;
                            let left = acc - el;
                            ctx.request_repaint_after(std::time::Duration::from_secs_f32(left.max(0.016)));
                            break;
                        }
                    }
                }
                self.current = i.min(self.frames.len() - 1);
                let (r, uv) = crate::media::fit_rect(screen, self.size, true);
                pa.image(self.frames[self.current].0.id(), r, uv, Color32::WHITE);
                if t.darken > 0.0 {
                    pa.rect_filled(screen, 0.0, darken(t));
                }
            }
            _ => {
                pa.rect_filled(screen, 0.0, c1);
            }
        }
    }

    /// Make card-colored boxes see-through, with frosted glass over an image backdrop.
    /// Call after every page and panel has been laid out for this pass.
    pub fn glassify(&self, ctx: &egui::Context, t: &Theme) {
        let alpha = t.boxes.clamp(0.0, 1.0);
        if alpha >= 0.999 {
            return;
        }
        let fill = CARD.gamma_multiply(alpha);
        let screen = ctx.screen_rect();
        let glass = (t.kind == "image" && t.glass > 0.5).then(|| self.frames.get(self.current)).flatten().map(|f| f.1.id());
        let (_, uv) = crate::media::fit_rect(screen, self.size, true);
        let cover = crate::theme::page_bg();
        let dark = darken(t);
        let mut layers: Vec<egui::LayerId> = ctx.memory(|m| m.layer_ids().filter(|l| matches!(l.order, egui::Order::Background | egui::Order::Middle)).collect());
        if !layers.contains(&egui::LayerId::background()) {
            layers.push(egui::LayerId::background());
        }
        ctx.graphics_mut(|g| {
            for l in layers {
                let Some(list) = g.get_mut(l) else { continue };
                let n = list.next_idx().0;
                for i in 0..n {
                    list.mutate_shape(egui::layers::ShapeIdx(i), |cs| {
                        let Shape::Rect(r) = &cs.shape else { return };
                        if r.fill != CARD || r.brush.is_some() {
                            return;
                        }
                        let mut card = r.clone();
                        card.fill = fill;
                        match glass {
                            Some(tex) if self.size.x > 0.0 => {
                                // the part of the backdrop right behind this box, blurred harder
                                let to_uv = |p: Pos2| {
                                    let k = (p - screen.min) / screen.size();
                                    uv.min + k * uv.size()
                                };
                                let guv = Rect::from_min_max(to_uv(r.rect.min), to_uv(r.rect.max));
                                let mut parts = vec![Shape::Rect(egui::epaint::RectShape::filled(r.rect, r.corner_radius, Color32::WHITE).with_texture(tex, guv))];
                                if dark.a() > 0 {
                                    parts.push(Shape::Rect(egui::epaint::RectShape::filled(r.rect, r.corner_radius, dark)));
                                }
                                parts.push(Shape::Rect(egui::epaint::RectShape::filled(r.rect, r.corner_radius, cover)));
                                parts.push(Shape::Rect(card));
                                cs.shape = Shape::Vec(parts);
                            }
                            _ => cs.shape = Shape::Rect(card),
                        }
                    });
                }
            }
        });
    }

    /// Start loading when the image or a blur changed, once the value has held still briefly.
    fn sync(&mut self, ctx: &egui::Context, t: &Theme) {
        let Some(name) = t.image.clone() else {
            self.frames.clear();
            self.key = None;
            self.pending = None;
            return;
        };
        let key = (name.clone(), t.blur.round() as u32, t.glass.round() as u32);
        if self.key.as_ref() == Some(&key) {
            self.pending = None;
            return;
        }
        let now = ctx.input(|i| i.time);
        let fresh_image = self.key.as_ref().is_none_or(|k| k.0 != key.0);
        if !fresh_image {
            // a blur slider is moving: wait until it rests for a quarter second
            match &self.pending {
                Some((k, at)) if *k == key => {
                    if now - at < 0.25 {
                        ctx.request_repaint_after(std::time::Duration::from_millis(60));
                        return;
                    }
                }
                _ => {
                    self.pending = Some((key, now));
                    ctx.request_repaint_after(std::time::Duration::from_millis(300));
                    return;
                }
            }
        }
        self.pending = None;
        if fresh_image {
            self.started = None;
        }
        self.key = Some(key);
        let (tx, rx) = channel();
        let (blur, glass) = (t.blur, t.glass);
        let ctx2 = ctx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(decode(&media_dir().join(&name), blur, glass));
            ctx2.request_repaint();
        });
        self.loading = Some(rx);
    }
}

fn darken(t: &Theme) -> Color32 {
    Color32::from_black_alpha((t.darken.clamp(0.0, 1.0) * 255.0) as u8)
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

fn shrink(img: &image::RgbaImage, long: u32) -> image::RgbaImage {
    let (w, h) = img.dimensions();
    let k = (long as f32 / w.max(h) as f32).min(1.0);
    if k < 1.0 {
        image::imageops::resize(img, ((w as f32 * k) as u32).max(1), ((h as f32 * k) as u32).max(1), image::imageops::FilterType::Triangle)
    } else {
        img.clone()
    }
}

/// Blur given in px for a 1080p screen, scaled to the shrunken image.
fn blurred(img: image::RgbaImage, blur: f32) -> image::RgbaImage {
    if blur <= 0.5 {
        return img;
    }
    let sigma = blur * img.height().min(img.width()) as f32 / 1080.0;
    image::imageops::fast_blur(&img, sigma.max(0.6))
}

fn color_image(img: &image::RgbaImage) -> ColorImage {
    ColorImage::from_rgba_unmultiplied([img.width() as usize, img.height() as usize], img.as_raw())
}

/// Decode an image or every frame of a GIF, shrink it, blur it, and make the frosted copy.
fn decode(path: &std::path::Path, blur: f32, glass: f32) -> Result<Frames, String> {
    use image::AnimationDecoder;
    let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
    let is_gif = path.extension().is_some_and(|e| e.eq_ignore_ascii_case("gif"));
    let mut raw: Vec<(image::RgbaImage, f32)> = vec![];
    if is_gif {
        let dec = image::codecs::gif::GifDecoder::new(std::io::Cursor::new(&bytes)).map_err(|e| e.to_string())?;
        for fr in dec.into_frames().take(150) {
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
    // a blurred image needs few pixels; the texture is scaled up smoothly
    let long = if blur > 0.5 { 640 } else if raw.len() > 1 { 960 } else { 2048 };
    let out = raw
        .into_iter()
        .map(|(img, d)| {
            let bg = blurred(shrink(&img, long), blur);
            let frost = blurred(shrink(&img, 320), blur.max(glass));
            (color_image(&bg), color_image(&frost), d)
        })
        .collect();
    Ok(out)
}
