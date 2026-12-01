//! Motion. One easing curve, a few durations, and nothing that loops for no reason.
//! Everything here respects the "Animations" switch in Settings.

use eframe::egui::{self, Id, Pos2, pos2};
use std::sync::atomic::{AtomicBool, Ordering};

static MOTION: AtomicBool = AtomicBool::new(true);

pub fn set_motion(on: bool) {
    MOTION.store(on, Ordering::Relaxed);
}
pub fn motion() -> bool {
    MOTION.load(Ordering::Relaxed)
}

/// Durations, in seconds
pub const FAST: f32 = 0.16;
pub const MED: f32 = 0.24;
pub const SLOW: f32 = 0.4;

/// Close to cubic-bezier(0.22, 1, 0.36, 1): quick start, long soft landing.
pub fn ease(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    1.0 - (1.0 - t).powi(4)
}

#[derive(Clone, Copy)]
struct Track {
    from: f32,
    to: f32,
    start: f64,
    dur: f32,
}

fn now(ctx: &egui::Context) -> f64 {
    ctx.input(|i| i.time)
}

/// Smoothly follows `target`. The first call jumps straight there.
pub fn value(ctx: &egui::Context, id: Id, target: f32, dur: f32) -> f32 {
    track(ctx, id, None, target, dur)
}

/// Like `value`, but the very first time it is seen it starts from `initial`. Good for entrances.
pub fn value_from(ctx: &egui::Context, id: Id, initial: f32, target: f32, dur: f32) -> f32 {
    track(ctx, id, Some(initial), target, dur)
}

fn track(ctx: &egui::Context, id: Id, initial: Option<f32>, target: f32, dur: f32) -> f32 {
    if !motion() {
        return target;
    }
    let t_now = now(ctx);
    let id = id.with("anim");
    let mut tr: Track = ctx.data(|d| d.get_temp(id)).unwrap_or(Track { from: initial.unwrap_or(target), to: target, start: t_now, dur });
    let progress = |tr: &Track| if tr.dur <= 0.0 { 1.0 } else { ((t_now - tr.start) as f32 / tr.dur).clamp(0.0, 1.0) };
    let current = |tr: &Track| tr.from + (tr.to - tr.from) * ease(progress(tr));
    if (tr.to - target).abs() > f32::EPSILON {
        let cur = current(&tr);
        tr = Track { from: cur, to: target, start: t_now, dur };
    }
    let p = progress(&tr);
    let v = current(&tr);
    ctx.data_mut(|d| d.insert_temp(id, tr));
    if p < 1.0 {
        ctx.request_repaint();
    }
    v
}

/// 0..1 that eases toward 1 when `on` and 0 when off.
pub fn flag(ctx: &egui::Context, id: Id, on: bool, dur: f32) -> f32 {
    value(ctx, id, if on { 1.0 } else { 0.0 }, dur)
}

pub fn pos(ctx: &egui::Context, id: Id, target: Pos2, dur: f32) -> Pos2 {
    pos2(value(ctx, id.with("x"), target.x, dur), value(ctx, id.with("y"), target.y, dur))
}

/// 0..1 progress since `key` last changed under `id`, with an optional delay. Used for entrances.
pub fn since(ctx: &egui::Context, id: Id, key: u64, delay: f32, dur: f32) -> f32 {
    if !motion() {
        return 1.0;
    }
    let t_now = now(ctx);
    let id = id.with("since");
    let (k, start): (u64, f64) = ctx.data(|d| d.get_temp(id)).unwrap_or((u64::MAX, t_now));
    let start = if k != key { t_now } else { start };
    ctx.data_mut(|d| d.insert_temp(id, (key, start)));
    let p = (((t_now - start) as f32 - delay) / dur).clamp(0.0, 1.0);
    if p < 1.0 {
        ctx.request_repaint();
    }
    ease(p)
}

/// Seconds since a moment stored with `mark`, eased over `dur`.
pub fn mark(ctx: &egui::Context, id: Id) {
    let t = now(ctx);
    ctx.data_mut(|d| d.insert_temp(id.with("mark"), t));
}
pub fn from_mark(ctx: &egui::Context, id: Id, dur: f32) -> Option<f32> {
    let start: f64 = ctx.data(|d| d.get_temp(id.with("mark")))?;
    if !motion() {
        return None;
    }
    let p = ((now(ctx) - start) as f32 / dur).clamp(0.0, 1.0);
    if p >= 1.0 {
        ctx.data_mut(|d| d.remove::<f64>(id.with("mark")));
        return None;
    }
    ctx.request_repaint();
    Some(ease(p))
}

pub fn lerp_pos(a: Pos2, b: Pos2, t: f32) -> Pos2 {
    pos2(a.x + (b.x - a.x) * t, a.y + (b.y - a.y) * t)
}

/// Forget a tracked value so the next call jumps straight to its target.
pub fn reset(ctx: &egui::Context, id: Id) {
    ctx.data_mut(|d| d.remove::<Track>(id.with("anim")));
}

/// Bumped each time a page is opened, so entrances replay on every visit.
pub fn visit(ctx: &egui::Context) -> u64 {
    ctx.data(|d| d.get_temp::<u64>(Id::new("page-visit"))).unwrap_or(0)
}
pub fn bump_visit(ctx: &egui::Context) {
    let v = visit(ctx) + 1;
    ctx.data_mut(|d| d.insert_temp(Id::new("page-visit"), v));
}

/// Entrance progress for this page visit.
pub fn enter(ctx: &egui::Context, key: &str, delay: f32, dur: f32) -> f32 {
    since(ctx, Id::new(("enter", key)), visit(ctx), delay, dur)
}
