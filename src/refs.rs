//! Reference windows: a storyboard, deck or idea board in a small window of its own that can
//! stay on top of other apps (After Effects, a browser) while you work.
//!
//! Each one is a real OS window. Its bar drags the window, pins it on top, hides itself for a
//! clean view, and jumps back into LenDo. The corner grip resizes it. They reopen where you left
//! them next time LenDo starts.

use crate::Nav;
use crate::data::{Db, LayerKind, RefSpec};
use crate::i18n::tr;
use crate::media::{Media, fit_rect};
use crate::theme::*;
use eframe::egui::{self, Align2, Color32, Pos2, Rect, Sense, Stroke, Ui, ViewportCommand, ViewportId, pos2, vec2};
use egui_phosphor::regular as ph;

pub const STORYBOARD: u8 = 0;
pub const DECK: u8 = 1;
pub const BOARD: u8 = 2;

/// A button that opens the current document as a reference window. Click it, or press and drag
/// it out to drop the window where you let go. Returns the screen point when it should open.
pub fn popout_button(ui: &mut Ui) -> Option<Option<Pos2>> {
    let (r, resp) = ui.allocate_exact_size(vec2(34.0, 34.0), Sense::click_and_drag());
    let resp = resp.on_hover_text(tr("Open as a reference window that stays on top. Drag it out to place it"));
    let h = crate::anim::flag(ui.ctx(), resp.id, resp.hovered() || resp.dragged(), crate::anim::FAST);
    ui.painter().rect_filled(r, cr(8), dim(RAISED, 0.4 + 0.6 * h));
    ui.painter().rect_stroke(r, cr(8), Stroke::new(1.0, HAIR), egui::StrokeKind::Inside);
    ui.painter().text(r.center(), Align2::CENTER_CENTER, ph::PICTURE_IN_PICTURE, f(17.0), if h > 0.5 { TEXT } else { TEXT2 });
    if resp.dragged() {
        // a ghost of the window follows the pointer
        if let Some(p) = ui.ctx().input(|i| i.pointer.hover_pos()) {
            let pa = ui.ctx().layer_painter(egui::LayerId::new(egui::Order::Tooltip, egui::Id::new("ref-ghost")));
            let g = Rect::from_min_size(p + vec2(8.0, 8.0), vec2(208.0, 136.0));
            pa.rect_filled(g, cr(10), dim(CARD, 0.9));
            pa.rect_stroke(g, cr(10), Stroke::new(1.5, accent()), egui::StrokeKind::Inside);
            pa.text(g.center(), Align2::CENTER_CENTER, ph::PICTURE_IN_PICTURE, f(28.0), TEXT2);
            ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
        }
    }
    if resp.drag_stopped() {
        let at = ui.ctx().input(|i| {
            let origin = i.viewport().inner_rect.map(|r| r.min).unwrap_or(Pos2::ZERO);
            i.pointer.interact_pos().map(|p| origin + p.to_vec2())
        });
        return Some(at);
    }
    if resp.clicked() {
        return Some(None);
    }
    None
}

/// Open a reference window for a document, or bring an existing one forward.
pub fn open(ctx: &egui::Context, db: &mut Db, kind: u8, doc: u64, at: Option<Pos2>) {
    if let Some(r) = db.settings.refs.iter().find(|r| r.kind == kind && r.doc == doc) {
        ctx.send_viewport_cmd_to(vid(r.id), ViewportCommand::Focus);
        return;
    }
    let id = crate::data::now_ts().unsigned_abs() * 1000 + db.settings.refs.len() as u64;
    let size = [520.0, if kind == DECK { 320.0 } else { 340.0 }];
    let pos = at.map(|p| [p.x - 40.0, p.y - 16.0]).or_else(|| {
        ctx.input(|i| i.viewport().outer_rect).map(|r| [r.right() - size[0] - 48.0, r.top() + 96.0 + 24.0 * db.settings.refs.len() as f32])
    });
    db.settings.refs.push(RefSpec { id, kind, doc, pos, size, ..Default::default() });
    crate::overlay::notify(ctx, ph::PICTURE_IN_PICTURE, tr("Reference window opened"));
}

fn vid(id: u64) -> ViewportId {
    ViewportId::from_hash_of(("lendo-ref", id))
}

/// Draw every reference window. `story_now` is the storyboard open in LenDo and its playhead,
/// so a storyboard reference follows playback live.
pub fn show(ctx: &egui::Context, db: &mut Db, media: &mut Media, story_now: Option<(u64, f32)>, nav: &mut Nav) {
    let mut remove = vec![];
    for i in 0..db.settings.refs.len() {
        let mut spec = db.settings.refs[i].clone();
        let title = match spec.kind {
            STORYBOARD => db.storyboards.iter().find(|s| s.id == spec.doc).map(|s| s.name.clone()),
            DECK => db.decks.iter().find(|d| d.id == spec.doc).map(|d| d.name.clone()),
            _ => db.boards.iter().find(|b| b.id == spec.doc).map(|b| b.name.clone()),
        };
        let Some(title) = title else {
            remove.push(spec.id);
            continue;
        };
        let id = vid(spec.id);
        // position and size only on the first pass, so dragging and resizing are left alone
        let seen = ctx.data(|d| d.get_temp::<bool>(egui::Id::new(("ref-seen", spec.id)))).unwrap_or(false);
        let mut b = egui::ViewportBuilder::default()
            .with_title(format!("{title} · LenDo"))
            .with_decorations(false)
            .with_resizable(true)
            .with_min_inner_size([220.0, 150.0])
            .with_window_level(if spec.pinned { egui::WindowLevel::AlwaysOnTop } else { egui::WindowLevel::Normal });
        if !seen {
            b = b.with_inner_size(spec.size);
            if let Some(p) = spec.pos {
                b = b.with_position(p);
            }
            ctx.data_mut(|d| d.insert_temp(egui::Id::new(("ref-seen", spec.id)), true));
        }
        let mut close = false;
        ctx.show_viewport_immediate(id, b, |c, _class| {
            let info = c.input(|i| (i.viewport().close_requested(), i.viewport().outer_rect, i.viewport().inner_rect));
            if info.0 {
                close = true;
            }
            if let Some(r) = info.1 {
                spec.pos = Some([r.min.x, r.min.y]);
            }
            if let Some(r) = info.2 {
                spec.size = [r.width(), r.height()];
            }
            egui::CentralPanel::default().frame(egui::Frame::NONE.fill(BG_DEEP)).show(c, |ui| {
                let full = ui.max_rect();
                match spec.kind {
                    STORYBOARD => story_view(ui, full, db, media, &mut spec, story_now),
                    DECK => deck_view(ui, full, db, media, &mut spec),
                    _ => board_view(ui, full, db, media, &mut spec),
                }
                if hud(ui, full, &mut spec, &title, db, nav) {
                    close = true;
                }
                // a hairline edge so the window never melts into what is behind it
                ui.painter().rect_stroke(full, 0.0, Stroke::new(1.0, HAIR_STRONG), egui::StrokeKind::Inside);
            });
        });
        if close {
            remove.push(spec.id);
        }
        if db.settings.refs[i] != spec {
            db.settings.refs[i] = spec;
        }
    }
    if !remove.is_empty() {
        db.settings.refs.retain(|r| !remove.contains(&r.id));
    }
}

/// The bar on top: drag to move, page arrows for decks, pin, hide, back to LenDo, close.
/// With the bar hidden it only fades in while the pointer is over the window.
fn hud(ui: &mut Ui, full: Rect, spec: &mut RefSpec, title: &str, db: &Db, nav: &mut Nav) -> bool {
    let ctx = ui.ctx().clone();
    let inside = ctx.input(|i| i.pointer.hover_pos()).is_some_and(|p| full.contains(p));
    let k = crate::anim::flag(&ctx, egui::Id::new(("ref-hud", spec.id)), spec.hud || inside, crate::anim::FAST);
    if k < 0.02 {
        return false;
    }
    let mut close = false;
    let bar = Rect::from_min_size(full.min, vec2(full.width(), 36.0));
    let pa = ui.painter().clone();
    pa.rect_filled(bar, 0.0, dim(BG_DEEP, 0.88 * k));
    pa.line_segment([bar.left_bottom(), bar.right_bottom()], Stroke::new(1.0, dim(HAIR_STRONG, k)));
    let mut bui = ui.new_child(egui::UiBuilder::new().max_rect(bar.shrink2(vec2(8.0, 2.0))).layout(egui::Layout::right_to_left(egui::Align::Center)));
    bui.multiply_opacity(k);
    bui.spacing_mut().item_spacing.x = 2.0;
    let mut btn = |ui: &mut Ui, icon: &str, tip: &str, on: bool| -> bool {
        let (r, resp) = ui.allocate_exact_size(vec2(28.0, 28.0), Sense::click());
        let h = crate::anim::flag(ui.ctx(), resp.id, resp.hovered(), crate::anim::FAST);
        if h > 0.01 || on {
            ui.painter().rect_filled(r, cr(6), dim(RAISED, if on { 1.0 } else { h }));
        }
        ui.painter().text(r.center(), Align2::CENTER_CENTER, icon, f(15.0), if on { TEXT } else { TEXT2 });
        resp.on_hover_text(tip).clicked()
    };
    if btn(&mut bui, ph::X, tr("Close"), false) {
        close = true;
    }
    if btn(&mut bui, ph::ARROW_SQUARE_OUT, tr("Open in LenDo"), false) {
        match spec.kind {
            STORYBOARD => nav.open_storyboard = Some(spec.doc),
            DECK => nav.open_deck = Some(spec.doc),
            _ => nav.open_board = Some(spec.doc),
        }
        ctx.send_viewport_cmd_to(ViewportId::ROOT, ViewportCommand::Focus);
    }
    if btn(&mut bui, if spec.hud { ph::EYE } else { ph::EYE_SLASH }, if spec.hud { tr("Hide the bar until you point at the window") } else { tr("Always show the bar") }, !spec.hud) {
        spec.hud = !spec.hud;
    }
    if btn(&mut bui, if spec.pinned { ph::PUSH_PIN } else { ph::PUSH_PIN_SLASH }, if spec.pinned { tr("Pinned on top of other windows") } else { tr("Pin on top of other windows") }, spec.pinned) {
        spec.pinned = !spec.pinned;
        ctx.send_viewport_cmd(ViewportCommand::WindowLevel(if spec.pinned { egui::WindowLevel::AlwaysOnTop } else { egui::WindowLevel::Normal }));
    }
    if spec.kind == DECK {
        let n = db.decks.iter().find(|d| d.id == spec.doc).map(|d| d.slides.len()).unwrap_or(1).max(1);
        bui.add_space(6.0);
        if btn(&mut bui, ph::CARET_RIGHT, tr("Next slide"), false) {
            spec.index = (spec.index + 1).min(n - 1);
        }
        bui.label(egui::RichText::new(format!("{} / {}", spec.index.min(n - 1) + 1, n)).font(mono(11.0)).color(TEXT2));
        if btn(&mut bui, ph::CARET_LEFT, tr("Previous slide"), false) {
            spec.index = spec.index.saturating_sub(1);
        }
    }
    // the rest of the bar moves the window
    let left = bui.min_rect().left();
    let grip = Rect::from_min_max(bar.min, pos2(left - 4.0, bar.bottom()));
    let drag = ui.interact(grip, ui.id().with(("ref-move", spec.id)), Sense::click_and_drag());
    if drag.drag_started() {
        ctx.send_viewport_cmd(ViewportCommand::StartDrag);
    }
    let icon = match spec.kind {
        STORYBOARD => ph::FILM_STRIP,
        DECK => ph::PRESENTATION,
        _ => ph::LIGHTBULB,
    };
    pa.text(pos2(bar.left() + 20.0, bar.center().y), Align2::CENTER_CENTER, icon, f(15.0), dim(TEXT2, k));
    pa.with_clip_rect(grip).text(pos2(bar.left() + 36.0, bar.center().y), Align2::LEFT_CENTER, title, fm(13.0), dim(TEXT, k));

    // resize from the corner
    let corner = Rect::from_min_max(full.max - vec2(18.0, 18.0), full.max);
    let cresp = ui.interact(corner, ui.id().with(("ref-size", spec.id)), Sense::drag());
    for d in [5.0, 9.0, 13.0] {
        pa.line_segment([pos2(full.right() - 3.0, full.bottom() - d), pos2(full.right() - d, full.bottom() - 3.0)], Stroke::new(1.0, dim(TEXT2, 0.6 * k)));
    }
    if cresp.hovered() || cresp.dragged() {
        ctx.set_cursor_icon(egui::CursorIcon::ResizeNwSe);
    }
    if cresp.drag_started() {
        ctx.send_viewport_cmd(ViewportCommand::BeginResize(egui::viewport::ResizeDirection::SouthEast));
    }
    close
}

/// The board, read-only: drag to look around, wheel to zoom, double-click to fit everything.
fn board_view(ui: &mut Ui, full: Rect, db: &Db, media: &mut Media, spec: &mut RefSpec) {
    let Some(b) = db.boards.iter().find(|b| b.id == spec.doc) else { return };
    let area = if spec.hud { Rect::from_min_max(full.min + vec2(0.0, 36.0), full.max) } else { full };
    if spec.zoom <= 0.0 {
        let (z, p) = crate::pages::idea::fit_view(b, area);
        spec.zoom = z;
        spec.pan = p;
    }
    let resp = ui.interact(full, ui.id().with(("ref-board", spec.id)), Sense::click_and_drag());
    if resp.dragged() {
        spec.pan[0] += resp.drag_delta().x / spec.zoom;
        spec.pan[1] += resp.drag_delta().y / spec.zoom;
    }
    if resp.double_clicked() {
        let (z, p) = crate::pages::idea::fit_view(b, area);
        spec.zoom = z;
        spec.pan = p;
    }
    let (scroll, zd, hover) = ui.ctx().input(|i| (i.smooth_scroll_delta.y, i.zoom_delta(), i.pointer.hover_pos()));
    if let Some(p) = hover.filter(|p| full.contains(*p)) {
        let factor = zd * (scroll * 0.0025).exp();
        if factor != 1.0 {
            let center = area.center();
            let before = ((p - center) / spec.zoom).to_pos2() - egui::Vec2::from(spec.pan);
            spec.zoom = (spec.zoom * factor).clamp(0.05, 4.0);
            let after = ((p - center) / spec.zoom).to_pos2() - egui::Vec2::from(spec.pan);
            spec.pan[0] += after.x - before.x;
            spec.pan[1] += after.y - before.y;
        }
    }
    crate::pages::idea::paint_board(ui, area, b, media, spec.zoom, spec.pan);
}

/// One slide, fitted. Click the right half for the next slide, the left half to go back.
fn deck_view(ui: &mut Ui, full: Rect, db: &Db, media: &mut Media, spec: &mut RefSpec) {
    let Some(d) = db.decks.iter().find(|d| d.id == spec.doc) else { return };
    if d.slides.is_empty() {
        return;
    }
    spec.index = spec.index.min(d.slides.len() - 1);
    let area = if spec.hud { Rect::from_min_max(full.min + vec2(0.0, 36.0), full.max) } else { full };
    let w = area.width().min(area.height() * 16.0 / 9.0);
    let rect = Rect::from_center_size(area.center(), vec2(w, w * 9.0 / 16.0));
    crate::pages::design::paint_slide(ui, rect, &d.slides[spec.index], media, None);
    let resp = ui.interact(area, ui.id().with(("ref-deck", spec.id)), Sense::click());
    if resp.clicked() {
        if resp.interact_pointer_pos().is_some_and(|p| p.x > area.center().x) {
            spec.index = (spec.index + 1).min(d.slides.len() - 1);
        } else {
            spec.index = spec.index.saturating_sub(1);
        }
    }
    let keys = ui.ctx().input(|i| (i.key_pressed(egui::Key::ArrowRight) || i.key_pressed(egui::Key::Space), i.key_pressed(egui::Key::ArrowLeft)));
    if keys.0 {
        spec.index = (spec.index + 1).min(d.slides.len() - 1);
    }
    if keys.1 {
        spec.index = spec.index.saturating_sub(1);
    }
}

/// The shot under the playhead when that storyboard is open in LenDo, so it follows playback;
/// otherwise click to step through the shots.
fn story_view(ui: &mut Ui, full: Rect, db: &Db, media: &mut Media, spec: &mut RefSpec, story_now: Option<(u64, f32)>) {
    let Some(sb) = db.storyboards.iter().find(|s| s.id == spec.doc) else { return };
    let mut shots: Vec<&crate::data::Clip> = sb.clips.iter().filter(|c| sb.layers.get(c.track).is_some_and(|l| l.kind == LayerKind::Shots && !l.hidden)).collect();
    shots.sort_by(|a, b| a.start.total_cmp(&b.start));
    let area = if spec.hud { Rect::from_min_max(full.min + vec2(0.0, 36.0), full.max) } else { full };
    let pa = ui.painter_at(full);
    if shots.is_empty() {
        pa.text(area.center(), Align2::CENTER_CENTER, tr("No shots yet"), f(14.0), MUTED);
        return;
    }
    let live = story_now.filter(|(id, _)| *id == spec.doc).map(|(_, t)| t);
    let idx = match live {
        Some(t) => shots.iter().rposition(|c| c.start <= t + 1e-4).unwrap_or(0),
        None => spec.index.min(shots.len() - 1),
    };
    spec.index = idx;
    let shot = shots[idx];
    match shot.image.as_ref().and_then(|n| media.texture(ui.ctx(), n)) {
        Some(tex) => {
            let (dst, uv) = fit_rect(area, tex.size_vec2(), false);
            pa.image(tex.id(), dst, uv, Color32::WHITE);
        }
        None => {
            pa.rect_filled(area.shrink(12.0), cr(10), dim(clip(shot.color), 0.25));
            pa.text(area.center(), Align2::CENTER_CENTER, ph::FILM_SLATE, f(32.0), TEXT2);
        }
    }
    if spec.hud {
        // caption: shot number, title, time
        let cap = Rect::from_min_max(pos2(area.left(), area.bottom() - 40.0), area.max);
        pa.rect_filled(cap, 0.0, dim(BG_DEEP, 0.8));
        let t = shot.start;
        pa.text(pos2(cap.left() + 12.0, cap.center().y), Align2::LEFT_CENTER, format!("{}  {}", idx + 1, shot.title), fm(13.0), TEXT);
        pa.text(pos2(cap.right() - 12.0, cap.center().y), Align2::RIGHT_CENTER, format!("{}:{:05.2}{}", t as u32 / 60, t % 60.0, if live.is_some() { "  ·  live" } else { "" }), mono(11.0), TEXT2);
    }
    if live.is_none() {
        let resp = ui.interact(area, ui.id().with(("ref-story", spec.id)), Sense::click());
        if resp.clicked() {
            if resp.interact_pointer_pos().is_some_and(|p| p.x > area.center().x) {
                spec.index = (idx + 1).min(shots.len() - 1);
            } else {
                spec.index = idx.saturating_sub(1);
            }
        }
    }
}
