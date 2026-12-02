//! Idea board: an endless canvas for stickies, text, shapes, sections, images and arrows.
//! Wheel pans, Ctrl+wheel zooms, hold Space or the middle button and drag to move around.
//! Dragging empty space draws a selection box.

use crate::Nav;
use crate::data::{Db, IdeaBoard, Item, ItemKind, Link};
use crate::i18n::{fmt, tr};
use crate::pages::gallery::{self, Action, Card, Gallery, Template, back_button};
use crate::media::{Media, fit_rect};
use crate::theme::*;
use crate::pages::gallery::{share_button, with_share};
use eframe::egui::{self, Align2, Color32, Key, Pos2, Rect, RichText, Sense, Shape, Stroke, StrokeKind, Ui, Vec2, pos2, vec2};
use egui_phosphor::regular as ph;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tool {
    Select,
    Sticky,
    Text,
    Rect,
    Ellipse,
    Section,
    Connect,
    Pen,
    Eraser,
}

#[derive(Clone, Copy, PartialEq)]
enum DragKind {
    Move,
    Resize,
    Rotate,
}

#[derive(Clone)]
struct Drag {
    kind: DragKind,
    start: Pos2,
    /// item id with its original rect; a section carries its children along
    items: Vec<(u64, [f32; 4])>,
    /// rotation when the drag began, for resizing and rotating turned items
    rot0: f32,
}

pub struct State {
    gallery: Gallery,
    current: Option<u64>,
    tool: Tool,
    color: u8,
    selected: Option<u64>,
    editing: Option<u64>,
    drag: Option<Drag>,
    connect_from: Option<u64>,
    copied: Option<Item>,
    /// world point where a drag-to-size shape started
    creating: Option<Pos2>,
    /// smooth zoom: from (zoom, pan) to (zoom, pan)
    zoom_to: Option<(f32, [f32; 2], f32, [f32; 2])>,
    confirm_delete: bool,
    /// everything in the current multi-selection; `selected` is the one with the resize handle
    picked: Vec<u64>,
    /// world point where a selection box started
    marquee: Option<Pos2>,
    /// arrow style for new arrows
    arrow: u8,
    /// where the last right-click landed, in world space
    menu_at: Pos2,
    /// the arrow under the last right-click
    link_hit: Option<usize>,
    /// pen settings
    pen_size: f32,
    pen_ink: [u8; 4],
    highlighter: bool,
    /// the stroke being drawn, in board units
    stroke: Vec<Pos2>,
    /// the link under the pointer this frame: item, address, where
    hover_link: Option<(u64, String, Pos2)>,
    /// the preview card for a link
    card: Option<LinkCard>,
    /// the video playing on the board, and whether it is shown large
    playing: Option<u64>,
    big: bool,
    /// the video that was playing last frame, to tell when one starts
    play_seen: Option<u64>,
    /// the address being typed for an item's link
    link_edit: Option<(u64, String)>,
    /// snap guides showing while an item is moved or resized, in board units
    guides: Vec<[Pos2; 2]>,
    /// the picture being cropped
    crop: Option<CropEdit>,
    /// a picture asked to be cropped from a menu or the style bar
    crop_ask: Option<u64>,
}

/// Cropping a picture: the whole picture and the part that is kept, both in board units.
#[derive(Clone)]
struct CropEdit {
    id: u64,
    full: Rect,
    cut: Rect,
    /// what is being dragged (0 the picture, 1 to 8 the cut's handles, 9 to 12 the picture's
    /// corners), where it started, and both rects at that moment
    grab: Option<(u8, Pos2, Rect, Rect)>,
}

#[derive(Clone)]
struct LinkCard {
    url: String,
    item: u64,
    at: Pos2,
    since: f64,
    seen: f64,
}

impl Default for State {
    fn default() -> Self {
        Self { gallery: Gallery::default(), current: None, tool: Tool::Select, color: 2, selected: None, editing: None, drag: None, connect_from: None, copied: None, creating: None, zoom_to: None, confirm_delete: false, picked: vec![], marquee: None, arrow: 0, menu_at: Pos2::ZERO, link_hit: None, pen_size: 4.0, pen_ink: [0xed, 0xed, 0xed, 255], highlighter: false, stroke: vec![], hover_link: None, card: None, playing: None, big: false, play_seen: None, link_edit: None, guides: vec![], crop: None, crop_ask: None }
    }
}

impl State {
    pub fn open(&mut self, id: u64) {
        self.current = Some(id);
        self.selected = None;
        self.picked.clear();
        self.editing = None;
    }
    /// Everything selected, as ids.
    fn sel_ids(&self) -> Vec<u64> {
        if self.picked.is_empty() { self.selected.into_iter().collect() } else { self.picked.clone() }
    }
    fn is_sel(&self, id: u64) -> bool {
        self.selected == Some(id) || self.picked.contains(&id)
    }
    fn select_one(&mut self, id: Option<u64>) {
        self.selected = id;
        self.picked.clear();
    }
}

const ARROW_ICONS: [&str; 3] = [ph::ARROW_RIGHT, ph::ARROW_BEND_UP_RIGHT, ph::ARROW_ELBOW_RIGHT];

fn cubic(p0: Pos2, c0: Pos2, c1: Pos2, p1: Pos2, t: f32) -> Pos2 {
    let u = 1.0 - t;
    let v = p0.to_vec2() * (u * u * u) + c0.to_vec2() * (3.0 * u * u * t) + c1.to_vec2() * (3.0 * u * t * t) + p1.to_vec2() * (t * t * t);
    v.to_pos2()
}

/// The points an arrow passes through between two item rects on screen.
fn link_path(ra: Rect, rb: Rect, style: u8) -> Vec<Pos2> {
    if style == 0 {
        return vec![edge_point(ra.expand(4.0), rb.center()), edge_point(rb.expand(6.0), ra.center())];
    }
    let d = rb.center() - ra.center();
    let horiz = d.x.abs() >= d.y.abs();
    // leave from the middle of the side that faces the other item
    let (p0, p1) = if horiz {
        if d.x >= 0.0 {
            (pos2(ra.right() + 4.0, ra.center().y), pos2(rb.left() - 6.0, rb.center().y))
        } else {
            (pos2(ra.left() - 4.0, ra.center().y), pos2(rb.right() + 6.0, rb.center().y))
        }
    } else if d.y >= 0.0 {
        (pos2(ra.center().x, ra.bottom() + 4.0), pos2(rb.center().x, rb.top() - 6.0))
    } else {
        (pos2(ra.center().x, ra.top() - 4.0), pos2(rb.center().x, rb.bottom() + 6.0))
    };
    if style == 2 {
        if horiz {
            let mx = (p0.x + p1.x) / 2.0;
            vec![p0, pos2(mx, p0.y), pos2(mx, p1.y), p1]
        } else {
            let my = (p0.y + p1.y) / 2.0;
            vec![p0, pos2(p0.x, my), pos2(p1.x, my), p1]
        }
    } else {
        let k = if horiz { vec2((p1.x - p0.x) * 0.5, 0.0) } else { vec2(0.0, (p1.y - p0.y) * 0.5) };
        (0..=28).map(|i| cubic(p0, p0 + k, p1 - k, p1, i as f32 / 28.0)).collect()
    }
}

fn dist_to_path(p: Pos2, path: &[Pos2]) -> f32 {
    path.windows(2)
        .map(|w| {
            let (a, b) = (w[0], w[1]);
            let ab = b - a;
            let t = if ab.length_sq() > 0.0 { ((p - a).dot(ab) / ab.length_sq()).clamp(0.0, 1.0) } else { 0.0 };
            (a + ab * t).distance(p)
        })
        .fold(f32::MAX, f32::min)
}

fn sticky_fill(c: u8) -> Color32 {
    // paper version of the clip color
    let b = clip(c);
    let m = |x: u8| (x as f32 + (255.0 - x as f32) * 0.45) as u8;
    Color32::from_rgb(m(b.r()), m(b.g()), m(b.b()))
}

pub fn show(ui: &mut Ui, st: &mut State, db: &mut Db, media: &mut Media, nav: &mut Nav) {
    if st.current.is_some_and(|id| !db.boards.iter().any(|b| b.id == id)) {
        st.current = None;
    }
    if st.current.is_none() {
        gallery_view(ui, st, db, media);
        return;
    }
    let full = ui.available_rect_before_wrap();
    let Some(bi) = st.current.and_then(|id| db.boards.iter().position(|b| b.id == id)) else {
        let mut e = ui.new_child(egui::UiBuilder::new().max_rect(full.shrink(80.0)));
        e.vertical_centered(|ui| {
            ui.add_space(80.0);
            ui.label(RichText::new(crate::i18n::tr("No idea boards yet")).font(f(22.0)));
            ui.label(label2(crate::i18n::tr("Dump references, lyrics thoughts and shot ideas on an open canvas")));
            ui.add_space(16.0);
            if primary_button(ui, ph::PLUS, crate::i18n::tr("New board")).clicked() {
                let id = db.id();
                db.boards.push(IdeaBoard { id, ..Default::default() });
                st.open(id);
            }
        });
        ui.allocate_rect(full, Sense::hover());
        return;
    };

    canvas(ui, st, db, bi, media, full);
    overlay(ui, st, db, bi, media, full, nav);
    ui.allocate_rect(full, Sense::hover());
}

fn template_board(db: &mut Db, key: &str) -> u64 {
    let id = db.id();
    let mut b = IdeaBoard { id, name: tr("Untitled board").into(), ..Default::default() };
    let mut push = |db: &mut Db, b: &mut IdeaBoard, kind: ItemKind, x: f32, y: f32, w: f32, h: f32, color: u8, text: &str| {
        let iid = db.id();
        b.items.push(Item { id: iid, kind, x, y, w, h, color, text: text.into(), image: None, ..Default::default() });
        iid
    };
    match key {
        "brainstorm" => {
            b.name = tr("Brainstorm").into();
            for (k, t) in [tr("Story"), tr("Visuals"), tr("Music and timing")].iter().enumerate() {
                let x = -900.0 + k as f32 * 620.0;
                push(db, &mut b, ItemKind::Section, x, -300.0, 580.0, 640.0, 7, t);
                push(db, &mut b, ItemKind::Sticky, x + 40.0, -240.0, 200.0, 200.0, [2u8, 0, 3][k], "");
            }
        }
        "shots" => {
            b.name = tr("Shot ideas").into();
            for k in 0..8 {
                let x = -700.0 + (k % 4) as f32 * 240.0;
                let y = -260.0 + (k / 4) as f32 * 240.0;
                push(db, &mut b, ItemKind::Sticky, x, y, 200.0, 200.0, (k % 6) as u8, &fmt(tr("Shot {}"), &[&(k + 1)]));
            }
        }
        "mood" => {
            b.name = tr("Mood board").into();
            push(db, &mut b, ItemKind::Section, -600.0, -360.0, 560.0, 720.0, 7, tr("Color and light"));
            push(db, &mut b, ItemKind::Section, 20.0, -360.0, 560.0, 720.0, 7, tr("Character and pose"));
            push(db, &mut b, ItemKind::Text, -600.0, -460.0, 600.0, 48.0, 0, tr("Drop reference images here"));
        }
        _ => {}
    }
    db.boards.push(b);
    id
}

fn gallery_view(ui: &mut Ui, st: &mut State, db: &mut Db, media: &mut Media) {
    let cards: Vec<Card> = db
        .boards
        .iter()
        .map(|b| Card { id: b.id, title: b.name.clone(), project: b.project_id, updated: b.updated, meta: with_share(fmt(tr("{} items"), &[&b.items.len()]), b.cloud.as_ref()) })
        .collect();
    let templates = [
        Template { key: "blank", label: crate::i18n::tr("Blank"), icon: ph::PLUS, color: TEXT2 },
        Template { key: "brainstorm", label: crate::i18n::tr("Brainstorm"), icon: ph::LIGHTBULB, color: CLIP[2] },
        Template { key: "shots", label: crate::i18n::tr("Shot ideas"), icon: ph::NOTE_BLANK, color: CLIP[0] },
        Template { key: "mood", label: crate::i18n::tr("Mood board"), icon: ph::IMAGE, color: CLIP[4] },
    ];
    let actions = {
        let boards = &db.boards;
        gallery::show(ui, &mut st.gallery, db, crate::i18n::tr("Idea board"), ph::LIGHTBULB, crate::i18n::tr("Idea boards"), &templates, &cards, |ui, r, id| {
            if let Some(b) = boards.iter().find(|b| b.id == id) {
                mini_map(ui, r, b, media);
            }
        })
    };
    for a in actions {
        match a {
            Action::Open(id) => st.open(id),
            Action::New(k) => {
                let id = template_board(db, k);
                st.open(id);
            }
            Action::Rename(id, n) => {
                if let Some(b) = db.boards.iter_mut().find(|b| b.id == id) {
                    b.name = n;
                }
            }
            Action::Link(id, p) => {
                if let Some(b) = db.boards.iter_mut().find(|b| b.id == id) {
                    b.project_id = p;
                }
            }
            Action::Duplicate(id) => {
                if let Some(mut b) = db.boards.iter().find(|b| b.id == id).cloned() {
                    b.id = db.id();
                    b.name = format!("{} {}", b.name, tr("copy"));
                    let mut map = std::collections::HashMap::new();
                    for it in b.items.iter_mut() {
                        let n = db.id();
                        map.insert(it.id, n);
                        it.id = n;
                    }
                    for l in b.links.iter_mut() {
                        l.from = map.get(&l.from).copied().unwrap_or(l.from);
                        l.to = map.get(&l.to).copied().unwrap_or(l.to);
                    }
                    b.created = crate::data::now_ts();
                    b.updated = b.created;
                    db.boards.push(b);
                }
            }
            Action::Delete(id) => db.boards.retain(|b| b.id != id),
        }
    }
}

/// Gallery preview: the whole board fitted into the card.
fn mini_map(ui: &mut Ui, r: Rect, b: &IdeaBoard, media: &mut Media) {
    let pa = ui.painter().clone();
    pa.rect_filled(r, cr(11), BG);
    if b.items.is_empty() {
        pa.text(r.center(), Align2::CENTER_CENTER, ph::LIGHTBULB, f(28.0), MUTED);
        return;
    }
    let mut bounds = Rect::NOTHING;
    for it in &b.items {
        bounds = bounds.union(Rect::from_min_size(pos2(it.x, it.y), vec2(it.w, it.h)));
    }
    let bounds = bounds.expand(40.0);
    let inner = r.shrink(12.0);
    let s = (inner.width() / bounds.width()).min(inner.height() / bounds.height());
    let off = inner.center() - bounds.center().to_vec2() * s;
    let to = |x: f32, y: f32| pos2(off.x + x * s, off.y + y * s);
    let mut order: Vec<&Item> = b.items.iter().filter(|i| i.kind == ItemKind::Section).collect();
    order.extend(b.items.iter().filter(|i| i.kind != ItemKind::Section));
    for it in order {
        let ir = Rect::from_min_max(to(it.x, it.y), to(it.x + it.w, it.y + it.h));
        match it.kind {
            ItemKind::Section => {
                pa.rect_filled(ir, cr(4), Color32::from_white_alpha(5));
                pa.rect_stroke(ir, cr(4), Stroke::new(1.0, HAIR_STRONG), StrokeKind::Inside);
            }
            ItemKind::Sticky => {
                pa.rect_filled(ir, cr(2), sticky_fill(it.color));
            }
            ItemKind::Text => {
                pa.rect_filled(Rect::from_min_size(ir.min + vec2(0.0, ir.height() * 0.3), vec2(ir.width() * 0.7, (ir.height() * 0.4).max(2.0))), cr(1), TEXT2);
            }
            ItemKind::Rect | ItemKind::Ellipse => {
                pa.rect_stroke(ir, cr(3), Stroke::new(1.0, clip(it.color)), StrokeKind::Inside);
            }
            ItemKind::Draw => {
                let sx = ir.width() / it.base[0].max(1.0);
                let sy = ir.height() / it.base[1].max(1.0);
                let pts: Vec<Pos2> = it.pts.iter().map(|p| pos2(ir.left() + p[0] * sx, ir.top() + p[1] * sy)).collect();
                if pts.len() > 1 {
                    pa.add(Shape::line(pts, Stroke::new(1.0, Color32::from_rgba_unmultiplied(it.ink[0], it.ink[1], it.ink[2], it.ink[3]))));
                }
            }
            ItemKind::Image => {
                if let Some(tex) = it.image.as_ref().and_then(|n| media.thumb(ui.ctx(), n)) {
                    let (dst, uv) = image_uv(it, ir, tex.size_vec2());
                    pa.add(Shape::Rect(egui::epaint::RectShape::filled(dst, cr(2), Color32::WHITE).with_texture(tex.id(), uv)));
                } else {
                    pa.rect_filled(ir, cr(2), RAISED);
                }
            }
        }
    }
}

pub struct View {
    pub center: Pos2,
    pub pan: Vec2,
    pub zoom: f32,
}
impl View {
    fn to_screen(&self, p: Pos2) -> Pos2 {
        self.center + (p.to_vec2() + self.pan) * self.zoom
    }
    fn to_world(&self, p: Pos2) -> Pos2 {
        ((p - self.center) / self.zoom - self.pan).to_pos2()
    }
    fn rect(&self, it: &Item) -> Rect {
        Rect::from_min_size(self.to_screen(pos2(it.x, it.y)), vec2(it.w, it.h) * self.zoom)
    }
}

fn edge_point(r: Rect, toward: Pos2) -> Pos2 {
    let c = r.center();
    let d = toward - c;
    if d.length() < 0.001 {
        return c;
    }
    let tx = if d.x.abs() > 0.0 { (r.width() / 2.0) / d.x.abs() } else { f32::INFINITY };
    let ty = if d.y.abs() > 0.0 { (r.height() / 2.0) / d.y.abs() } else { f32::INFINITY };
    c + d * tx.min(ty)
}

fn canvas(ui: &mut Ui, st: &mut State, db: &mut Db, bi: usize, media: &mut Media, full: Rect) {
    let bg = ui.interact(full, ui.id().with("idea-bg"), Sense::click_and_drag());
    let pa = ui.painter_at(full);

    if let Some((z0, p0, z1, p1)) = st.zoom_to {
        let b = &mut db.boards[bi];
        match crate::anim::from_mark(ui.ctx(), egui::Id::new("idea-zoom"), crate::anim::MED + 0.06) {
            Some(k) => {
                b.zoom = z0 + (z1 - z0) * k;
                b.pan = [p0[0] + (p1[0] - p0[0]) * k, p0[1] + (p1[1] - p0[1]) * k];
            }
            None => {
                b.zoom = z1;
                b.pan = p1;
                st.zoom_to = None;
            }
        }
    }

    // pan and zoom
    {
        let b = &mut db.boards[bi];
        let (scroll, zoom_d, hover, middle_down, delta) = ui.ctx().input(|i| (i.smooth_scroll_delta, i.zoom_delta(), i.pointer.hover_pos(), i.pointer.middle_down(), i.pointer.delta()));
        if hover.is_some_and(|p| full.contains(p)) && !ui.ctx().is_pointer_over_area() {
            if zoom_d != 1.0 {
                let p = hover.unwrap();
                let v = View { center: full.center(), pan: Vec2::from(b.pan), zoom: b.zoom };
                let before = v.to_world(p);
                b.zoom = (b.zoom * zoom_d).clamp(0.15, 4.0);
                let v2 = View { center: full.center(), pan: Vec2::from(b.pan), zoom: b.zoom };
                let after = v2.to_world(p);
                let pan = Vec2::from(b.pan) + (after - before);
                b.pan = [pan.x, pan.y];
            } else if scroll != Vec2::ZERO {
                b.pan[0] += scroll.x / b.zoom;
                b.pan[1] += scroll.y / b.zoom;
            }
            if middle_down {
                b.pan[0] += delta.x / b.zoom;
                b.pan[1] += delta.y / b.zoom;
            }
        }
        let space = ui.ctx().input(|i| i.key_down(Key::Space)) && !ui.ctx().wants_keyboard_input();
        if bg.dragged_by(egui::PointerButton::Primary) && st.tool == Tool::Select && space && st.marquee.is_none() {
            b.pan[0] += bg.drag_delta().x / b.zoom;
            b.pan[1] += bg.drag_delta().y / b.zoom;
            ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
        } else if space && bg.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
        }
        if middle_down && hover.is_some_and(|p| full.contains(p)) {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
        }
        if bg.drag_started_by(egui::PointerButton::Primary) && st.tool == Tool::Select && !space && st.crop.is_none() {
            if let Some(p) = bg.interact_pointer_pos() {
                let v = View { center: full.center(), pan: Vec2::from(b.pan), zoom: b.zoom };
                st.marquee = Some(v.to_world(p));
            }
        }
    }
    let b = &db.boards[bi];
    let v = View { center: full.center(), pan: Vec2::from(b.pan), zoom: b.zoom };

    pa.extend(backdrop_shapes(&v, &db.boards[bi], full));

    // the stroke being drawn; painted after the items so it is on top while the pen is down
    let mut live: Option<(Vec<Pos2>, f32, Color32)> = None;
    // the pen: press and drag anywhere on the board; a click makes a dot
    if st.tool == Tool::Pen {
        let (pressed, down, ptr) = ui.ctx().input(|i| (i.pointer.primary_pressed(), i.pointer.primary_down(), i.pointer.interact_pos()));
        let over_ui = ui.ctx().is_pointer_over_area();
        if pressed && ptr.is_some_and(|p| full.contains(p)) && !over_ui {
            st.stroke = vec![v.to_world(ptr.unwrap())];
        }
        if down && !st.stroke.is_empty() {
            if let Some(p) = ptr {
                let w = v.to_world(p);
                if st.stroke.last().is_none_or(|l| l.distance(w) > 1.5 / v.zoom) {
                    st.stroke.push(w);
                }
            }
        }
        let width = if st.highlighter { st.pen_size * 3.0 } else { st.pen_size };
        let ink = pen_color(st.pen_ink, st.highlighter);
        if !st.stroke.is_empty() {
            let pts: Vec<Pos2> = st.stroke.iter().map(|p| v.to_screen(*p)).collect();
            live = Some((pts, width * v.zoom, ink));
        }
        if !down && !st.stroke.is_empty() {
            let pts = std::mem::take(&mut st.stroke);
            let pad = width / 2.0 + 1.0;
            let bb = Rect::from_points(&pts).expand(pad);
            let rel: Vec<[f32; 2]> = pts.iter().map(|p| [p.x - bb.left(), p.y - bb.top()]).collect();
            let id = db.id();
            db.boards[bi].items.push(Item {
                id,
                kind: ItemKind::Draw,
                x: bb.left(),
                y: bb.top(),
                w: bb.width().max(1.0),
                h: bb.height().max(1.0),
                pts: rel,
                base: [bb.width().max(1.0), bb.height().max(1.0)],
                stroke: width,
                ink: [ink.r(), ink.g(), ink.b(), ink.a()],
                ..Default::default()
            });
        }
        // a dot the size of the pen follows the pointer
        if let Some(p) = ptr.filter(|p| full.contains(*p) && !over_ui) {
            pa.circle_stroke(p, (width * v.zoom / 2.0).max(2.0), Stroke::new(1.0, Color32::from_white_alpha(140)));
            ui.ctx().set_cursor_icon(egui::CursorIcon::Crosshair);
        }
    }
    // the eraser: drag over strokes to remove them
    if st.tool == Tool::Eraser {
        let (down, ptr) = ui.ctx().input(|i| (i.pointer.primary_down(), i.pointer.interact_pos()));
        if let Some(p) = ptr.filter(|p| full.contains(*p) && !ui.ctx().is_pointer_over_area()) {
            let radius = 12.0;
            pa.circle_stroke(p, radius, Stroke::new(1.5, Color32::from_white_alpha(160)));
            ui.ctx().set_cursor_icon(egui::CursorIcon::None);
            if down {
                let b = &mut db.boards[bi];
                let before = b.items.len();
                b.items.retain(|it| {
                    if it.kind != ItemKind::Draw {
                        return true;
                    }
                    let pts = stroke_points(&v, it);
                    let reach = radius + it.stroke * v.zoom / 2.0;
                    !pts.windows(2).any(|w| seg_dist(p, w[0], w[1]) < reach) && !(pts.len() == 1 && pts[0].distance(p) < reach)
                });
                if b.items.len() != before {
                    st.select_one(None);
                }
            }
        }
    }

    // place with a tool: click for the default size, or drag to draw the size you want
    let shape_tool = matches!(st.tool, Tool::Sticky | Tool::Text | Tool::Rect | Tool::Ellipse | Tool::Section);
    let mut placed: Option<Rect> = None;
    if shape_tool && bg.drag_started_by(egui::PointerButton::Primary) {
        if let Some(p) = bg.interact_pointer_pos() {
            st.creating = Some(v.to_world(p));
        }
    }
    if let Some(start) = st.creating {
        let (ptr, down, shift) = ui.ctx().input(|i| (i.pointer.interact_pos(), i.pointer.primary_down(), i.modifiers.shift));
        if let Some(p) = ptr {
            let mut end = v.to_world(p);
            if shift || st.tool == Tool::Sticky {
                // square, like the sticky notes
                let d = (end.x - start.x).abs().max((end.y - start.y).abs());
                end = pos2(start.x + d * (end.x - start.x).signum(), start.y + d * (end.y - start.y).signum());
            }
            let world = Rect::from_two_pos(start, end);
            let screen = Rect::from_two_pos(v.to_screen(world.min), v.to_screen(world.max));
            pa.rect_filled(screen, cr(8), dim(accent(), 0.08));
            pa.extend(Shape::dashed_line(&[screen.left_top(), screen.right_top(), screen.right_bottom(), screen.left_bottom(), screen.left_top()], Stroke::new(1.5, accent()), 6.0, 4.0));
            let label = format!("{:.0} × {:.0}", world.width(), world.height());
            let g = pa.layout_no_wrap(label, mono(11.0), TEXT);
            let lp = pos2(screen.right() - g.size().x, screen.bottom() + 6.0);
            pa.rect_filled(Rect::from_min_size(lp, g.size()).expand2(vec2(6.0, 3.0)), cr(4), RAISED_HI);
            pa.galley(lp, g, TEXT);
            if !down {
                placed = Some(world);
                st.creating = None;
            }
        } else if !down {
            st.creating = None;
        }
    }
    let click_at = if bg.clicked() { bg.interact_pointer_pos().map(|p| v.to_world(p)) } else { None };
    if bg.clicked() {
        st.editing = None;
    }
    if click_at.is_some() || placed.is_some() {
        {
            let defaults = match st.tool {
                Tool::Sticky => (200.0, 200.0),
                Tool::Text => (320.0, 48.0),
                Tool::Rect => (240.0, 160.0),
                Tool::Ellipse => (200.0, 200.0),
                Tool::Section => (720.0, 480.0),
                _ => (0.0, 0.0),
            };
            // tiny drags count as clicks
            let area = match (placed, click_at) {
                (Some(r), _) if r.width() >= 16.0 && r.height() >= 16.0 => r,
                (Some(r), _) => Rect::from_center_size(r.center(), vec2(defaults.0, defaults.1)),
                (None, Some(w)) => Rect::from_center_size(w, vec2(defaults.0, defaults.1)),
                _ => Rect::NOTHING,
            };
            let make = |kind: ItemKind, text: &str, color: u8| Item { id: 0, kind, x: area.left(), y: area.top(), w: area.width(), h: area.height(), color, text: text.into(), image: None, ..Default::default() };
            let new = match st.tool {
                Tool::Sticky => Some(make(ItemKind::Sticky, "", st.color)),
                Tool::Text => Some(make(ItemKind::Text, "", 0)),
                Tool::Rect => Some(make(ItemKind::Rect, "", st.color)),
                Tool::Ellipse => Some(make(ItemKind::Ellipse, "", st.color)),
                Tool::Section => Some(make(ItemKind::Section, crate::i18n::tr("Section"), 7)),
                _ => None,
            };
            if let Some(mut it) = new {
                it.id = db.id();
                st.selected = Some(it.id);
                if matches!(it.kind, ItemKind::Sticky | ItemKind::Text) {
                    st.editing = Some(it.id);
                }
                let b = &mut db.boards[bi];
                if it.kind == ItemKind::Section {
                    b.items.insert(0, it);
                } else {
                    b.items.push(it);
                }
                st.tool = Tool::Select;
            } else if !ui.ctx().input(|i| i.modifiers.shift) {
                st.select_one(None);
                st.connect_from = None;
            }
        }
    }

    // copy and paste: board items, or images and text from other apps
    if st.editing.is_none() && crate::clip::copy_requested(ui.ctx()) {
        if let Some(it) = st.selected.and_then(|id| db.boards[bi].items.iter().find(|i| i.id == id)).cloned() {
            crate::clip::mark_copied(if it.kind == ItemKind::Image { None } else { Some(it.text.as_str()) });
            st.copied = Some(it);
            crate::overlay::notify(ui.ctx(), ph::COPY, crate::i18n::tr("Copied"));
        }
    }
    if st.editing.is_none() && crate::clip::paste_requested(ui.ctx()) {
        let at = v.to_world(ui.ctx().input(|i| i.pointer.hover_pos()).filter(|p| full.contains(*p)).unwrap_or(full.center()));
        match crate::clip::read() {
            Some(crate::clip::Pasted::Internal) => {
                if let Some(mut n) = st.copied.clone() {
                    n.id = db.id();
                    n.x = at.x - n.w / 2.0;
                    n.y = at.y - n.h / 2.0;
                    st.selected = Some(n.id);
                    db.boards[bi].items.push(n);
                }
            }
            Some(crate::clip::Pasted::Image(name)) => {
                let size = media.dims(&name);
                let s = (360.0 / size.x).min(360.0 / size.y);
                let id = db.id();
                db.boards[bi].items.push(Item { id, kind: ItemKind::Image, x: at.x - size.x * s / 2.0, y: at.y - size.y * s / 2.0, w: size.x * s, h: size.y * s, image: Some(name), ..Default::default() });
                st.selected = Some(id);
                crate::overlay::notify(ui.ctx(), ph::CLIPBOARD, crate::i18n::tr("Image pasted"));
            }
            Some(crate::clip::Pasted::Text(t)) if !t.trim().contains(char::is_whitespace) && crate::pages::library::youtube_ids(t.trim()).is_some() => {
                let id = db.id();
                db.boards[bi].items.push(Item { id, kind: ItemKind::Image, x: at.x - 240.0, y: at.y - 135.0, w: 480.0, h: 270.0, video: t.trim().to_string(), ..Default::default() });
                st.select_one(Some(id));
                crate::overlay::notify(ui.ctx(), ph::PLAY, crate::i18n::tr("Video added. Click play to watch it here"));
            }
            Some(crate::clip::Pasted::Text(t)) => {
                let id = db.id();
                let (kind, w, h) = if t.chars().count() <= 160 { (ItemKind::Sticky, 200.0, 200.0) } else { (ItemKind::Text, 480.0, 48.0) };
                db.boards[bi].items.push(Item { id, kind, x: at.x - w / 2.0, y: at.y - h / 2.0, w, h, color: st.color, text: t, image: None, ..Default::default() });
                st.selected = Some(id);
            }
            None => {}
        }
    }

    // dropped images land at the pointer
    let (dropped, hover) = ui.ctx().input(|i| (i.raw.dropped_files.iter().filter_map(|f| f.path.clone()).collect::<Vec<_>>(), i.pointer.hover_pos()));
    if !dropped.is_empty() {
        let at = v.to_world(hover.unwrap_or(full.center()));
        for (k, p) in dropped.iter().enumerate() {
            if let Some(name) = media.import(p) {
                let size = media.dims(&name);
                let s = (360.0 / size.x).min(360.0 / size.y);
                let id = db.id();
                db.boards[bi].items.push(Item { id, kind: ItemKind::Image, x: at.x + k as f32 * 40.0, y: at.y + k as f32 * 40.0, w: size.x * s, h: size.y * s, image: Some(name), ..Default::default() });
                st.selected = Some(id);
            }
        }
    }

    let b = &db.boards[bi];
    let items: Vec<Item> = b.items.clone();
    let links: Vec<Link> = b.links.clone();

    // a right-click remembers where it landed and which arrow it touched
    if let Some(p) = ui.ctx().input(|i| if i.pointer.secondary_clicked() { i.pointer.interact_pos() } else { None }).filter(|p| full.contains(*p)) {
        st.menu_at = v.to_world(p);
        st.link_hit = None;
        let mut best = 8.0;
        for (k, l) in links.iter().enumerate() {
            let (Some(a), Some(bb)) = (items.iter().find(|i| i.id == l.from), items.iter().find(|i| i.id == l.to)) else { continue };
            let d = dist_to_path(p, &link_path(v.rect(a), v.rect(bb), l.style));
            if d < best {
                best = d;
                st.link_hit = Some(k);
            }
        }
    }
    crate::menu::context(ui, full, "idea-canvas", |m| {
        let at = st.menu_at;
        let mut add = |kind: ItemKind, w: f32, h: f32, color: u8, text: &str| {
            let id = db.id();
            let it = Item { id, kind, x: at.x - w / 2.0, y: at.y - h / 2.0, w, h, color, text: text.into(), image: None, ..Default::default() };
            if kind == ItemKind::Section {
                db.boards[bi].items.insert(0, it);
            } else {
                db.boards[bi].items.push(it);
            }
            id
        };
        if crate::menu::item_key(m, ph::NOTE_BLANK, tr("Sticky note here"), "S") {
            let id = add(ItemKind::Sticky, 200.0, 200.0, st.color, "");
            st.select_one(Some(id));
            st.editing = Some(id);
        }
        if crate::menu::item_key(m, ph::TEXT_T, tr("Text here"), "T") {
            let id = add(ItemKind::Text, 320.0, 48.0, 0, "");
            st.select_one(Some(id));
            st.editing = Some(id);
        }
        if crate::menu::item_key(m, ph::SQUARE, tr("Rectangle here"), "R") {
            let id = add(ItemKind::Rect, 240.0, 160.0, st.color, "");
            st.select_one(Some(id));
        }
        if crate::menu::item_key(m, ph::STACK, tr("Section here"), "F") {
            let id = add(ItemKind::Section, 720.0, 480.0, 7, tr("Section"));
            st.select_one(Some(id));
        }
        if let Some(c) = st.copied.clone() {
            if crate::menu::item_key(m, ph::CLIPBOARD, tr("Paste here"), "Ctrl+V") {
                let mut n = c;
                n.id = db.id();
                n.x = at.x - n.w / 2.0;
                n.y = at.y - n.h / 2.0;
                st.select_one(Some(n.id));
                db.boards[bi].items.push(n);
            }
        }
        crate::menu::separator(m);
        if crate::menu::item_key(m, ph::SELECTION_ALL, tr("Select all"), "Ctrl+A") {
            st.picked = db.boards[bi].items.iter().map(|i| i.id).collect();
            st.selected = st.picked.last().copied();
        }
        if crate::menu::item(m, ph::ARROWS_OUT, tr("Fit everything")) {
            let mut target = db.boards[bi].clone();
            fit(&mut target, full);
            let b = &db.boards[bi];
            st.zoom_to = Some((b.zoom, b.pan, target.zoom, target.pan));
            crate::anim::mark(m.ctx(), egui::Id::new("idea-zoom"));
        }
        if crate::menu::item(m, ph::MAGNIFYING_GLASS, tr("Zoom to 100%")) {
            let b = &db.boards[bi];
            st.zoom_to = Some((b.zoom, b.pan, 1.0, [-at.x, -at.y]));
            crate::anim::mark(m.ctx(), egui::Id::new("idea-zoom"));
        }
    });

    // sections first, then everything else
    let mut order: Vec<&Item> = items.iter().filter(|i| i.kind == ItemKind::Section).collect();
    order.extend(items.iter().filter(|i| i.kind != ItemKind::Section));

    let light = db.boards[bi].bg.is_some_and(|c| luma(c) > 140.0);
    draw_items(&pa, ui.ctx(), &v, &order, media, full, st.editing, true, light);
    if let Some((pts, w, ink)) = &live {
        paint_stroke(&pa, pts, *w, *ink);
    }

    // connectors
    let right_click = ui.ctx().input(|i| i.pointer.secondary_clicked());
    let ptr = ui.ctx().input(|i| i.pointer.hover_pos());
    for (k, l) in links.iter().enumerate() {
        let (Some(a), Some(bb)) = (items.iter().find(|i| i.id == l.from), items.iter().find(|i| i.id == l.to)) else { continue };
        let path = link_path(v.rect(a), v.rect(bb), l.style);
        let hot = ptr.is_some_and(|p| dist_to_path(p, &path) < 8.0) && st.tool == Tool::Select;
        draw_link(&pa, &path, l, hot, link_color(&db.boards[bi]));
        // only the arrow under the right-click competes for the menu
        let hit = if right_click && st.link_hit == Some(k) { ptr.map(|p| Rect::from_center_size(p, vec2(4.0, 4.0))).unwrap_or(Rect::NOTHING) } else { Rect::NOTHING };
        let (from, to) = (l.from, l.to);
        crate::menu::context(ui, hit, ("idea-link", from, to), |m| {
            let Some(lk) = db.boards[bi].links.iter_mut().find(|x| x.from == from && x.to == to) else { return };
            crate::menu::heading(m, tr("Arrow"));
            for (style, label) in [(0u8, tr("Straight")), (1, tr("Curved")), (2, tr("Elbow"))] {
                let icon = if lk.style == style { ph::CHECK } else { ARROW_ICONS[style as usize] };
                if crate::menu::item(m, icon, label) {
                    lk.style = style;
                    st.arrow = style;
                }
            }
            if crate::menu::item(m, if lk.dashed { ph::CHECK } else { ph::LINE_SEGMENTS }, tr("Dashed")) {
                lk.dashed = !lk.dashed;
            }
            crate::menu::separator(m);
            for (heads, label, icon) in [(0u8, tr("Head at the end"), ph::ARROW_RIGHT), (1, tr("Heads at both ends"), ph::ARROWS_LEFT_RIGHT), (2, tr("No heads"), ph::MINUS)] {
                if crate::menu::item(m, if lk.heads == heads { ph::CHECK } else { icon }, label) {
                    lk.heads = heads;
                }
            }
            crate::menu::separator(m);
            for (w, label) in [(0.0f32, tr("Thin")), (3.0, tr("Medium")), (6.0, tr("Thick"))] {
                if crate::menu::item(m, if lk.width == w { ph::CHECK } else { ph::LINE_SEGMENT }, label) {
                    lk.width = w;
                }
            }
            crate::menu::separator(m);
            if let Some(c) = crate::menu::swatches(m, lk.color.and_then(|c| (0..CLIP.len() as u8).find(|&k| { let x = clip(k); [x.r(), x.g(), x.b()] == c })).unwrap_or(255)) {
                let x = clip(c);
                lk.color = Some([x.r(), x.g(), x.b()]);
            }
            if lk.color.is_some() && crate::menu::item(m, ph::ARROW_COUNTER_CLOCKWISE, tr("Board color")) {
                lk.color = None;
            }
            if crate::menu::item(m, ph::ARROWS_LEFT_RIGHT, tr("Reverse direction")) {
                std::mem::swap(&mut lk.from, &mut lk.to);
            }
            crate::menu::separator(m);
            if crate::menu::danger(m, ph::TRASH, tr("Delete arrow")) {
                db.boards[bi].links.retain(|x| !(x.from == from && x.to == to));
            }
        });
    }

    st.hover_link = None;
    // interaction per item; later items win. The pen and eraser draw over everything instead.
    let mut select: Option<(u64, bool)> = None;
    let drawing_tool = matches!(st.tool, Tool::Pen | Tool::Eraser) || st.crop.is_some();
    for it in order.iter().filter(|_| !drawing_tool) {
        let r = v.rect(it);
        if !r.intersects(full) {
            continue;
        }
        // sections are grabbed by their title tag; turned items by their bounding box
        let hit = if it.kind == ItemKind::Section {
            Rect::from_min_size(r.min - vec2(0.0, 32.0), vec2(r.width().min(220.0), 32.0))
        } else if it.rot != 0.0 {
            Rect::from_points(&turned(r, 0.0, it.rot.to_radians()))
        } else {
            r
        };
        let resp = ui.interact(hit, ui.id().with(("it", it.id)), Sense::click_and_drag());
        // links: a hand over them, a click opens the page, resting shows a preview
        if st.tool == Tool::Select && st.editing != Some(it.id) && st.drag.is_none() {
            if let Some(p) = resp.hover_pos() {
                if let Some(url) = link_at(ui.painter(), it, &v, light, p) {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                    if resp.clicked() {
                        crate::widgets::open_target(&url);
                    }
                    st.hover_link = Some((it.id, url, p));
                }
                if !it.video.is_empty() && p.distance(r.center()) < play_radius(v.zoom) + 6.0 {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                    if resp.clicked() {
                        st.playing = Some(it.id);
                        st.big = false;
                    }
                }
            }
        }
        if resp.double_clicked() && !it.video.is_empty() {
            st.playing = Some(it.id);
        }
        if resp.clicked() || resp.drag_started() {
            if st.tool == Tool::Connect {
                if let Some(from) = st.connect_from {
                    if from != it.id {
                        let b = &mut db.boards[bi];
                        if !b.links.iter().any(|l| (l.from == from && l.to == it.id) || (l.to == from && l.from == it.id)) {
                            b.links.push(Link { from, to: it.id, style: st.arrow, ..Default::default() });
                        }
                    }
                    st.connect_from = None;
                } else {
                    st.connect_from = Some(it.id);
                }
            } else {
                select = Some((it.id, resp.clicked()));
                if st.editing != Some(it.id) {
                    st.editing = None;
                }
            }
        }
        if resp.double_clicked() && it.kind != ItemKind::Image {
            st.editing = Some(it.id);
        }
        // double-clicking a picture crops it
        if resp.double_clicked() && it.kind == ItemKind::Image && it.video.is_empty() && st.tool == Tool::Select {
            st.crop_ask = Some(it.id);
        }
        if resp.drag_started() && st.tool == Tool::Select && st.editing != Some(it.id) {
            if let Some(p) = resp.interact_pointer_pos() {
                // dragging part of a selection moves all of it
                let group: Vec<u64> = if st.picked.len() > 1 && st.picked.contains(&it.id) { st.picked.clone() } else { vec![it.id] };
                let mut moving: Vec<(u64, [f32; 4])> = vec![];
                for gid in &group {
                    let Some(g) = items.iter().find(|x| x.id == *gid) else { continue };
                    moving.push((g.id, [g.x, g.y, g.w, g.h]));
                    if g.kind == ItemKind::Section {
                        let sr = Rect::from_min_size(pos2(g.x, g.y), vec2(g.w, g.h));
                        for o in items.iter().filter(|o| o.kind != ItemKind::Section && !group.contains(&o.id)) {
                            if sr.contains_rect(Rect::from_min_size(pos2(o.x, o.y), vec2(o.w, o.h))) {
                                moving.push((o.id, [o.x, o.y, o.w, o.h]));
                            }
                        }
                    }
                }
                moving.dedup_by_key(|m| m.0);
                st.drag = Some(Drag { kind: DragKind::Move, start: v.to_world(p), items: moving, rot0: 0.0 });
            }
        }
        // right-click acts on the whole selection when the item is part of it
        let targets: Vec<u64> = if st.is_sel(it.id) { st.sel_ids() } else { vec![it.id] };
        let many = targets.len() > 1;
        crate::menu::context(ui, hit, ("idea-item", it.id), |m| {
            if many {
                crate::menu::heading(m, &fmt(tr("{} items"), &[&targets.len()]));
            }
            if it.kind != ItemKind::Image {
                if let Some(c) = crate::menu::swatches(m, it.color) {
                    for x in db.boards[bi].items.iter_mut().filter(|x| targets.contains(&x.id)) {
                        x.color = c;
                        if x.kind == ItemKind::Draw {
                            let col = clip(c);
                            x.ink = [col.r(), col.g(), col.b(), x.ink[3]];
                        }
                    }
                    st.color = c.min(5);
                }
                crate::menu::separator(m);
            }
            let first_link = if !it.link.is_empty() { Some(it.link.clone()) } else if !it.video.is_empty() { Some(it.video.clone()) } else { crate::links::find(&it.text).into_iter().next().map(|(_, u)| u) };
            if !many {
                if let Some(u) = first_link {
                    if crate::menu::item(m, ph::ARROW_SQUARE_OUT, tr("Open link")) {
                        crate::widgets::open_target(&u);
                    }
                }
                if !it.video.is_empty() && crate::menu::item(m, ph::PLAY, tr("Play")) {
                    st.playing = Some(it.id);
                    st.big = false;
                }
            }
            if !many && it.kind != ItemKind::Image && crate::menu::item(m, ph::PENCIL_SIMPLE, tr("Edit text")) {
                st.select_one(Some(it.id));
                st.editing = Some(it.id);
            }
            if crate::menu::item_key(m, ph::COPY, tr("Duplicate"), "Ctrl+D") {
                let mut fresh = vec![];
                for x in items.iter().filter(|x| targets.contains(&x.id)) {
                    let mut n = x.clone();
                    n.id = db.id();
                    n.x += 24.0;
                    n.y += 24.0;
                    fresh.push(n.id);
                    db.boards[bi].items.push(n);
                }
                st.selected = fresh.last().copied();
                st.picked = if fresh.len() > 1 { fresh } else { vec![] };
            }
            if !many && crate::menu::item_key(m, ph::CLIPBOARD_TEXT, tr("Copy"), "Ctrl+C") {
                crate::clip::mark_copied(if it.kind == ItemKind::Image { None } else { Some(it.text.as_str()) });
                st.copied = Some((*it).clone());
                crate::overlay::notify(m.ctx(), ph::COPY, tr("Copied"));
            }
            if it.kind != ItemKind::Section {
                crate::menu::separator(m);
                let mut turn = |m: &mut Ui, db: &mut Db, icon: &str, label: &str, f: &dyn Fn(&mut Item)| {
                    if crate::menu::item(m, icon, label) {
                        for x in db.boards[bi].items.iter_mut().filter(|x| targets.contains(&x.id) && x.kind != ItemKind::Section) {
                            f(x);
                        }
                    }
                };
                turn(m, db, ph::ARROW_CLOCKWISE, tr("Rotate 90° right"), &|x| x.rot = (x.rot + 90.0).rem_euclid(360.0));
                turn(m, db, ph::ARROW_COUNTER_CLOCKWISE, tr("Rotate 90° left"), &|x| x.rot = (x.rot - 90.0).rem_euclid(360.0));
                if it.rot != 0.0 {
                    turn(m, db, ph::ARROW_UP, tr("Straighten"), &|x| x.rot = 0.0);
                }
                if it.kind == ItemKind::Image && it.video.is_empty() && !many && crate::menu::item(m, ph::CROP, tr("Crop")) {
                    st.crop_ask = Some(it.id);
                }
                if it.kind == ItemKind::Image {
                    turn(m, db, ph::FLIP_HORIZONTAL, tr("Flip horizontal"), &|x| x.flip_x = !x.flip_x);
                    turn(m, db, ph::FLIP_VERTICAL, tr("Flip vertical"), &|x| x.flip_y = !x.flip_y);
                }
                crate::menu::separator(m);
            }
            if crate::menu::item(m, ph::ARROW_LINE_UP, tr("Bring to front")) {
                let b = &mut db.boards[bi];
                let (mut moved, rest): (Vec<Item>, Vec<Item>) = b.items.drain(..).partition(|x| targets.contains(&x.id));
                b.items = rest;
                b.items.append(&mut moved);
            }
            if crate::menu::item(m, ph::ARROW_LINE_DOWN, tr("Send to back")) {
                let b = &mut db.boards[bi];
                let (mut moved, rest): (Vec<Item>, Vec<Item>) = b.items.drain(..).partition(|x| targets.contains(&x.id));
                moved.extend(rest);
                b.items = moved;
            }
            if !many && crate::menu::item_key(m, ph::ARROW_RIGHT, tr("Start an arrow here"), "L") {
                st.tool = Tool::Connect;
                st.connect_from = Some(it.id);
            }
            if db.boards[bi].links.iter().any(|l| targets.contains(&l.from) || targets.contains(&l.to)) && crate::menu::item(m, ph::LINK_BREAK, tr("Remove arrows")) {
                db.boards[bi].links.retain(|l| !targets.contains(&l.from) && !targets.contains(&l.to));
            }
            crate::menu::separator(m);
            if crate::menu::danger(m, ph::TRASH, if many { tr("Delete selection") } else { tr("Delete") }) {
                let b = &mut db.boards[bi];
                b.items.retain(|x| !targets.contains(&x.id));
                b.links.retain(|l| !targets.contains(&l.from) && !targets.contains(&l.to));
                st.select_one(None);
                crate::overlay::notify(m.ctx(), ph::TRASH, tr("Deleted. Ctrl+Z brings it back"));
            }
        });
        if resp.hovered() && st.tool == Tool::Connect {
            pa.rect_stroke(r.expand(3.0), cr(8), Stroke::new(1.5, dim(accent(), 0.7)), StrokeKind::Outside);
        }
    }
    if let Some((id, clicked)) = select {
        let shift = ui.ctx().input(|i| i.modifiers.shift);
        if shift && clicked {
            // shift-click adds to the selection or takes the item out of it
            if st.picked.is_empty() {
                st.picked = st.selected.into_iter().collect();
            }
            if let Some(pos) = st.picked.iter().position(|x| *x == id) {
                st.picked.remove(pos);
                st.selected = st.picked.last().copied();
            } else {
                st.picked.push(id);
                st.selected = Some(id);
            }
            if st.picked.len() <= 1 {
                st.picked.clear();
            }
        } else if st.picked.len() > 1 && st.picked.contains(&id) && !clicked {
            // grabbing part of a group keeps the group
            st.selected = Some(id);
        } else {
            st.select_one(Some(id));
        }
    }

    // selection box
    if let Some(start) = st.marquee {
        let (ptr, down, shift) = ui.ctx().input(|i| (i.pointer.interact_pos(), i.pointer.primary_down(), i.modifiers.shift));
        let end = ptr.map(|p| v.to_world(p)).unwrap_or(start);
        let world = Rect::from_two_pos(start, end);
        let screen = Rect::from_two_pos(v.to_screen(world.min), v.to_screen(world.max));
        // sections only count when the box holds all of them, so you can box items inside one
        let inside: Vec<u64> = items
            .iter()
            .filter(|i| {
                let r = Rect::from_min_size(pos2(i.x, i.y), vec2(i.w, i.h));
                if i.kind == ItemKind::Section { world.contains_rect(r) } else { world.intersects(r) }
            })
            .map(|i| i.id)
            .collect();
        pa.rect_filled(screen, cr(4), dim(accent(), 0.08));
        pa.rect_stroke(screen, cr(4), Stroke::new(1.0, dim(accent(), 0.8)), StrokeKind::Inside);
        for id in &inside {
            if let Some(i) = items.iter().find(|i| i.id == *id) {
                pa.rect_stroke(v.rect(i).expand(3.0), cr(8), Stroke::new(1.0, dim(accent(), 0.6)), StrokeKind::Outside);
            }
        }
        if !down {
            st.marquee = None;
            let mut set: Vec<u64> = if shift { st.sel_ids() } else { vec![] };
            for id in inside {
                if !set.contains(&id) {
                    set.push(id);
                }
            }
            st.selected = set.last().copied();
            st.picked = if set.len() > 1 { set } else { vec![] };
            st.editing = None;
        }
    }

    // connect preview
    if let Some(from) = st.connect_from.and_then(|id| items.iter().find(|i| i.id == id)) {
        let r = v.rect(from);
        pa.rect_stroke(r.expand(3.0), cr(8), Stroke::new(1.5, accent()), StrokeKind::Outside);
        if let Some(p) = ui.ctx().input(|i| i.pointer.hover_pos()) {
            pa.extend(Shape::dashed_line(&[edge_point(r.expand(4.0), p), p], Stroke::new(1.5, accent()), 6.0, 4.0));
        }
    }

    // every selected item gets an outline; a single selection also gets the resize handle
    if st.picked.len() > 1 {
        for id in &st.picked {
            if let Some(i) = items.iter().find(|i| i.id == *id) {
                outline(&pa, v.rect(i), i.rot, Stroke::new(1.5, accent()));
            }
        }
    }
    if let Some(sel) = st.selected.filter(|_| st.picked.len() <= 1).and_then(|id| items.iter().find(|i| i.id == id)) {
        let r = v.rect(sel);
        let ang = sel.rot.to_radians();
        let c = r.center();
        outline(&pa, r, sel.rot, Stroke::new(1.5, accent()));
        let corner = rotp(c, r.right_bottom() + vec2(3.0, 3.0), ang);
        let hr = Rect::from_center_size(corner, vec2(10.0, 10.0));
        let resp = ui.interact(hr.expand(3.0), ui.id().with(("rs", sel.id)), Sense::drag());
        pa.rect(hr, cr(2), Color32::WHITE, Stroke::new(1.0, accent()), StrokeKind::Inside);
        if resp.hovered() || resp.dragged() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeNwSe);
        }
        if resp.drag_started() {
            if let Some(p) = resp.interact_pointer_pos() {
                st.drag = Some(Drag { kind: DragKind::Resize, start: v.to_world(p), items: vec![(sel.id, [sel.x, sel.y, sel.w, sel.h])], rot0: sel.rot });
            }
        }
        // a round handle above the item turns it; Shift snaps to 15°
        if sel.kind != ItemKind::Section {
            let top = rotp(c, pos2(c.x, r.top() - 3.0), ang);
            let knob = rotp(c, pos2(c.x, r.top() - 26.0), ang);
            pa.line_segment([top, knob], Stroke::new(1.0, dim(accent(), 0.7)));
            let kr = Rect::from_center_size(knob, vec2(12.0, 12.0));
            let kresp = ui.interact(kr.expand(4.0), ui.id().with(("rot", sel.id)), Sense::drag());
            let hot = crate::anim::flag(ui.ctx(), kresp.id, kresp.hovered() || kresp.dragged(), crate::anim::FAST);
            pa.circle(knob, 5.5 + hot, Color32::WHITE, Stroke::new(1.0, accent()));
            if kresp.hovered() || kresp.dragged() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
                kresp.clone().on_hover_text(tr("Drag to rotate, Shift snaps to 15°"));
            }
            if kresp.drag_started() {
                if let Some(p) = kresp.interact_pointer_pos() {
                    st.drag = Some(Drag { kind: DragKind::Rotate, start: v.to_world(p), items: vec![(sel.id, [sel.x, sel.y, sel.w, sel.h])], rot0: sel.rot });
                }
            }
            if st.drag.as_ref().is_some_and(|d| d.kind == DragKind::Rotate) {
                let g = pa.layout_no_wrap(format!("{:.0}°", sel.rot.rem_euclid(360.0)), mono(11.0), TEXT);
                let lp = knob + vec2(12.0, -g.size().y / 2.0);
                pa.rect_filled(Rect::from_min_size(lp, g.size()).expand2(vec2(6.0, 3.0)), cr(4), RAISED_HI);
                pa.galley(lp, g, TEXT);
            }
        }
    }

    // apply drag
    if let Some(d) = st.drag.clone() {
        let (down, p, shift) = ui.ctx().input(|i| (i.pointer.primary_down(), i.pointer.interact_pos(), i.modifiers.shift));
        if !down {
            st.drag = None;
        } else if let Some(p) = p {
            let w = v.to_world(p);
            let mut delta = w - d.start;
            // snapping: Alt turns it off for the moment
            let snap_on = !db.settings.no_snap && !ui.ctx().input(|i| i.modifiers.alt);
            let tol = 6.0 / v.zoom;
            let moving: Vec<u64> = d.items.iter().map(|m| m.0).collect();
            let seen = Rect::from_min_max(v.to_world(full.min), v.to_world(full.max)).expand(200.0 / v.zoom);
            let others: Vec<Rect> = if snap_on && d.kind != DragKind::Rotate {
                db.boards[bi].items.iter().filter(|o| !moving.contains(&o.id) && o.kind != ItemKind::Draw).map(bounds).filter(|r| r.intersects(seen)).collect()
            } else {
                vec![]
            };
            st.guides.clear();
            if d.kind == DragKind::Move && !others.is_empty() {
                let bx = d.items.iter().fold(Rect::NOTHING, |acc, (id, [x, y, ww, hh])| {
                    let rot = db.boards[bi].items.iter().find(|i| i.id == *id).map(|i| i.rot).unwrap_or(0.0);
                    acc.union(bounds_of(pos2(x + delta.x, y + delta.y), vec2(*ww, *hh), rot))
                });
                let s = crate::snap::moving(bx, &others, tol);
                delta += s.shift;
                st.guides = s.guides;
            }
            let b = &mut db.boards[bi];
            for (id, [x, y, ww, hh]) in &d.items {
                if let Some(it) = b.items.iter_mut().find(|i| i.id == *id) {
                    match d.kind {
                        DragKind::Move => {
                            it.x = x + delta.x;
                            it.y = y + delta.y;
                        }
                        DragKind::Rotate => {
                            let c = pos2(x + ww / 2.0, y + hh / 2.0);
                            let a0 = (d.start - c).angle();
                            let a1 = (w - c).angle();
                            let mut deg = d.rot0 + (a1 - a0).to_degrees();
                            if shift {
                                deg = (deg / 15.0).round() * 15.0;
                            }
                            it.rot = deg.rem_euclid(360.0);
                            if it.rot > 359.5 {
                                it.rot = 0.0;
                            }
                        }
                        DragKind::Resize => {
                            // work in the item's own turned frame, keeping its top-left corner in place
                            let ang = d.rot0.to_radians();
                            let delta = vec2(delta.x * ang.cos() + delta.y * ang.sin(), -delta.x * ang.sin() + delta.y * ang.cos());
                            let mut nw = (ww + delta.x).max(40.0);
                            let mut nh = (hh + delta.y).max(24.0);
                            let keep = (it.kind == ItemKind::Image || it.kind == ItemKind::Sticky) != shift;
                            if keep {
                                let a = ww / hh;
                                if nw / nh > a {
                                    nh = nw / a;
                                } else {
                                    nw = nh * a;
                                }
                            }
                            if ang == 0.0 && !others.is_empty() {
                                let (r2, g) = crate::snap::resizing(Rect::from_min_size(pos2(*x, *y), vec2(nw, nh)), &others, tol, true, true, keep);
                                if r2.width() >= 40.0 && r2.height() >= 24.0 {
                                    nw = r2.width();
                                    nh = r2.height();
                                    st.guides = g;
                                }
                            }
                            let c0 = pos2(x + ww / 2.0, y + hh / 2.0);
                            let tl = rotp(c0, pos2(*x, *y), ang);
                            let c1 = tl + vec2(nw / 2.0 * ang.cos() - nh / 2.0 * ang.sin(), nw / 2.0 * ang.sin() + nh / 2.0 * ang.cos());
                            it.x = c1.x - nw / 2.0;
                            it.y = c1.y - nh / 2.0;
                            it.w = nw;
                            it.h = nh;
                        }
                    }
                }
            }
        }
    }

    if st.drag.is_some() {
        crate::snap::draw(&pa, &st.guides, |p| v.to_screen(p));
    } else {
        st.guides.clear();
    }

    // cropping a picture
    if let Some(id) = st.crop_ask.take() {
        if let Some(it) = db.boards[bi].items.iter().find(|i| i.id == id).cloned() {
            start_crop(st, &it, media, ui.ctx());
        }
    }
    crop_ui(ui, st, db, bi, media, &v, &pa, full);

    // inline editing
    if let Some(eid) = st.editing {
        let zoom = v.zoom;
        if let Some(it) = db.boards[bi].items.iter_mut().find(|i| i.id == eid) {
            let r = v.rect(it);
            let lk = look(it, light);
            let size = (lk.size * zoom).max(6.0);
            let font = if lk.bold { fm(size) } else { f(size) };
            let color = if it.kind == ItemKind::Section { TEXT } else { lk.text.gamma_multiply(lk.alpha.max(0.4)) };
            let inner = match it.kind {
                ItemKind::Sticky => r.shrink(16.0 * zoom),
                ItemKind::Text => r,
                ItemKind::Section => Rect::from_min_size(r.min - vec2(-8.0, size + 14.0), vec2(r.width().max(320.0), size + 4.0)),
                _ => Rect::from_center_size(r.center(), vec2(r.width() - 24.0 * zoom, size * 1.4)),
            };
            let resp = ui.put(
                inner,
                egui::TextEdit::multiline(&mut it.text)
                    .font(font)
                    .text_color(color)
                    .frame(false)
                    .margin(vec2(0.0, 0.0))
                    .desired_width(inner.width())
                    .horizontal_align(lk.align),
            );
            if !resp.has_focus() && !resp.lost_focus() {
                resp.request_focus();
            }
            // text items grow with their content
            if it.kind == ItemKind::Text {
                let h = resp.rect.height() / zoom;
                it.h = it.h.max(h);
            }
            if resp.lost_focus() || ui.input(|i| i.key_pressed(Key::Escape)) {
                st.editing = None;
            }
        } else {
            st.editing = None;
        }
    }

    // keys
    if !ui.ctx().wants_keyboard_input() && st.crop.is_none() {
        let (del, esc, dup, all) = ui.ctx().input(|i| (i.key_pressed(Key::Delete) || i.key_pressed(Key::Backspace), i.key_pressed(Key::Escape), i.modifiers.command && i.key_pressed(Key::D), i.modifiers.command && i.key_pressed(Key::A)));
        if all {
            st.picked = db.boards[bi].items.iter().map(|i| i.id).collect();
            st.selected = st.picked.last().copied();
        }
        let shortcuts = ui.ctx().input(|i| {
            [
                (i.key_pressed(Key::V), Tool::Select),
                (i.key_pressed(Key::S), Tool::Sticky),
                (i.key_pressed(Key::T), Tool::Text),
                (i.key_pressed(Key::R), Tool::Rect),
                (i.key_pressed(Key::O), Tool::Ellipse),
                (i.key_pressed(Key::F), Tool::Section),
                (i.key_pressed(Key::L), Tool::Connect),
                (i.key_pressed(Key::P), Tool::Pen),
                (i.key_pressed(Key::E), Tool::Eraser),
            ]
        });
        for (pressed, tool) in shortcuts {
            if pressed && !ui.ctx().input(|i| i.modifiers.command) {
                st.tool = tool;
                st.connect_from = None;
            }
        }
        if esc {
            st.tool = Tool::Select;
            st.connect_from = None;
            st.select_one(None);
        }
        let ids = st.sel_ids();
        if !ids.is_empty() {
            if del {
                let b = &mut db.boards[bi];
                b.items.retain(|x| !ids.contains(&x.id));
                b.links.retain(|l| !ids.contains(&l.from) && !ids.contains(&l.to));
                st.select_one(None);
                crate::overlay::notify(ui.ctx(), ph::TRASH, crate::i18n::tr("Deleted. Ctrl+Z brings it back"));
            } else if dup {
                let mut fresh = vec![];
                for x in items.iter().filter(|x| ids.contains(&x.id)) {
                    let mut n = x.clone();
                    n.id = db.id();
                    n.x += 24.0;
                    n.y += 24.0;
                    fresh.push(n.id);
                    db.boards[bi].items.push(n);
                }
                st.selected = fresh.last().copied();
                st.picked = if fresh.len() > 1 { fresh } else { vec![] };
            }
        }
    }
    if st.tool != Tool::Select && bg.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::Crosshair);
    }

    // live cursors: send mine, draw everyone else's
    if let Some(doc) = db.boards[bi].cloud.as_ref().map(|c| c.doc.clone()) {
        let hover = ui.ctx().input(|i| i.pointer.hover_pos()).filter(|p| full.contains(*p) && !ui.ctx().is_pointer_over_area());
        crate::live::here(&doc, hover.map(|p| {
            let w = v.to_world(p);
            (w.x, w.y)
        }), -1, &st.sel_ids());
        let peers = crate::live::peers(&doc);
        // what others have selected, outlined in their color with their name
        for p in &peers {
            for id in &p.sel {
                if let Some(it) = db.boards[bi].items.iter().find(|i| i.id == *id) {
                    let b = bounds(it);
                    let r = Rect::from_min_max(v.to_screen(b.min), v.to_screen(b.max));
                    if r.intersects(full) {
                        crate::live::draw_selection(&pa, r, &p.name, crate::live::color_of(&p.id));
                    }
                }
            }
        }
        for p in peers.into_iter().filter(|p| p.inside) {
            let target = v.to_screen(pos2(p.x, p.y));
            let at = crate::anim::pos(ui.ctx(), egui::Id::new(("peer-cursor", p.sid.as_str())), target, 0.1);
            if full.contains(at) {
                crate::live::draw_cursor(&pa, at, &p.name, crate::live::color_of(&p.id));
            }
        }
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(50));
    }
}

/// The box an item covers on the board, turned items included.
fn bounds(it: &Item) -> Rect {
    bounds_of(pos2(it.x, it.y), vec2(it.w, it.h), it.rot)
}

fn bounds_of(at: Pos2, size: Vec2, rot: f32) -> Rect {
    let r = Rect::from_min_size(at, size);
    if rot == 0.0 { r } else { Rect::from_points(&turned(r, 0.0, rot.to_radians())) }
}

/// The part of the picture an image item shows (texture coordinates), and where it is drawn.
fn image_uv(it: &Item, r: Rect, tex: Vec2) -> (Rect, Rect) {
    match it.crop {
        Some(c) if c[2] > c[0] && c[3] > c[1] => (r, Rect::from_min_max(pos2(c[0], c[1]), pos2(c[2], c[3]))),
        _ => fit_rect(r, tex, true),
    }
}

/// Texture coordinates as they appear on a flipped picture (and back again).
fn mirror(uv: Rect, fx: bool, fy: bool) -> Rect {
    let (x0, x1) = if fx { (1.0 - uv.max.x, 1.0 - uv.min.x) } else { (uv.min.x, uv.max.x) };
    let (y0, y1) = if fy { (1.0 - uv.max.y, 1.0 - uv.min.y) } else { (uv.min.y, uv.max.y) };
    Rect::from_min_max(pos2(x0, y0), pos2(x1, y1))
}

/// A whole-picture texture rect drawn flipped when the item is.
fn flipped_uv(uv: Rect, fx: bool, fy: bool) -> Rect {
    let (x0, x1) = if fx { (uv.max.x, uv.min.x) } else { (uv.min.x, uv.max.x) };
    let (y0, y1) = if fy { (uv.max.y, uv.min.y) } else { (uv.min.y, uv.max.y) };
    Rect { min: pos2(x0, y0), max: pos2(x1, y1) }
}

fn start_crop(st: &mut State, it: &Item, media: &mut Media, ctx: &egui::Context) {
    if it.kind != ItemKind::Image || !it.video.is_empty() {
        return;
    }
    let Some(tex) = it.image.as_ref().and_then(|n| media.texture(ctx, n)) else { return };
    let r = Rect::from_min_size(pos2(it.x, it.y), vec2(it.w, it.h));
    let (_, uv) = image_uv(it, r, tex.size_vec2());
    // where the whole picture would be, as it is seen (flips included)
    let d = mirror(uv, it.flip_x, it.flip_y);
    let fw = r.width() / d.width().max(0.001);
    let fh = r.height() / d.height().max(0.001);
    let full = Rect::from_min_size(pos2(r.left() - d.min.x * fw, r.top() - d.min.y * fh), vec2(fw, fh));
    st.crop = Some(CropEdit { id: it.id, full, cut: r, grab: None });
    st.select_one(Some(it.id));
    st.editing = None;
    st.drag = None;
}

/// Keep the crop, or drop it, and leave crop mode.
fn finish_crop(st: &mut State, db: &mut Db, bi: usize, keep: bool) {
    let Some(ce) = st.crop.take() else { return };
    if !keep {
        return;
    }
    let Some(it) = db.boards[bi].items.iter_mut().find(|i| i.id == ce.id) else { return };
    let fs = ce.full.size();
    let d = Rect::from_min_max(((ce.cut.min - ce.full.min) / fs).to_pos2(), ((ce.cut.max - ce.full.min) / fs).to_pos2());
    let uv = mirror(d, it.flip_x, it.flip_y);
    let c = [uv.min.x.clamp(0.0, 1.0), uv.min.y.clamp(0.0, 1.0), uv.max.x.clamp(0.0, 1.0), uv.max.y.clamp(0.0, 1.0)];
    // turned pictures keep turning around the new center
    let before = Rect::from_min_size(pos2(it.x, it.y), vec2(it.w, it.h));
    it.x = ce.cut.left();
    it.y = ce.cut.top();
    it.w = ce.cut.width();
    it.h = ce.cut.height();
    it.crop = Some(c);
    if it.rot != 0.0 {
        let c0 = before.center();
        let moved = rotp(c0, ce.cut.center(), it.rot.to_radians());
        it.x = moved.x - it.w / 2.0;
        it.y = moved.y - it.h / 2.0;
    }
}

/// Crop mode, like in Canva: the whole picture shows faintly, the kept part clearly. Drag the
/// handles to change what is kept, drag the picture to move it under the frame, drag the
/// picture's round corners to scale it. Enter or a click outside keeps it, Esc cancels.
#[allow(clippy::too_many_arguments)]
fn crop_ui(ui: &mut Ui, st: &mut State, db: &mut Db, bi: usize, media: &mut Media, v: &View, pa: &egui::Painter, full: Rect) {
    let Some(mut ce) = st.crop.clone() else { return };
    let Some(it) = db.boards[bi].items.iter().find(|i| i.id == ce.id).cloned() else {
        st.crop = None;
        return;
    };
    let Some(tex) = it.image.as_ref().and_then(|n| media.texture(ui.ctx(), n)) else {
        st.crop = None;
        return;
    };
    // turned pictures are cropped straight, then turned back
    let fs = Rect::from_min_max(v.to_screen(ce.full.min), v.to_screen(ce.full.max));
    let cs = Rect::from_min_max(v.to_screen(ce.cut.min), v.to_screen(ce.cut.max));
    let whole = flipped_uv(Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), it.flip_x, it.flip_y);
    let d = Rect::from_min_max(((ce.cut.min - ce.full.min) / ce.full.size()).to_pos2(), ((ce.cut.max - ce.full.min) / ce.full.size()).to_pos2());
    let shown = flipped_uv(mirror(d, it.flip_x, it.flip_y), it.flip_x, it.flip_y);
    pa.rect_filled(full, 0.0, Color32::from_black_alpha(120));
    pa.add(Shape::Rect(egui::epaint::RectShape::filled(fs, 0.0, Color32::from_gray(90)).with_texture(tex.id(), whole)));
    pa.add(Shape::Rect(egui::epaint::RectShape::filled(cs, 0.0, Color32::WHITE).with_texture(tex.id(), shown)));
    // thirds, to help framing
    let thin = Stroke::new(1.0, Color32::from_white_alpha(70));
    for k in [1.0 / 3.0, 2.0 / 3.0] {
        let x = cs.left() + cs.width() * k;
        let y = cs.top() + cs.height() * k;
        pa.line_segment([pos2(x, cs.top()), pos2(x, cs.bottom())], thin);
        pa.line_segment([pos2(cs.left(), y), pos2(cs.right(), y)], thin);
    }
    pa.rect_stroke(fs, 0.0, Stroke::new(1.0, Color32::from_white_alpha(60)), StrokeKind::Outside);
    pa.rect_stroke(cs, 0.0, Stroke::new(1.5, Color32::WHITE), StrokeKind::Outside);

    let id = ui.id().with(("crop", ce.id));
    let mut grabs: Vec<(u8, egui::Response)> = vec![];
    let body = ui.interact(fs, id.with("body"), Sense::click_and_drag());
    if body.hovered() || body.dragged() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::Move);
    }
    grabs.push((0, body));
    let dark = Stroke::new(1.0, Color32::from_black_alpha(150));
    for (k, p) in [fs.left_top(), fs.right_top(), fs.left_bottom(), fs.right_bottom()].into_iter().enumerate() {
        let resp = ui.interact(Rect::from_center_size(p, vec2(18.0, 18.0)), id.with(("pic", k)), Sense::drag());
        pa.circle(p, 6.0, Color32::WHITE, dark);
        if resp.hovered() || resp.dragged() {
            ui.ctx().set_cursor_icon(if k == 0 || k == 3 { egui::CursorIcon::ResizeNwSe } else { egui::CursorIcon::ResizeNeSw });
            resp.clone().on_hover_text(tr("Drag to scale the picture"));
        }
        grabs.push((9 + k as u8, resp));
    }
    let handles = [
        (cs.left_top(), vec2(12.0, 12.0), egui::CursorIcon::ResizeNwSe),
        (cs.right_top(), vec2(12.0, 12.0), egui::CursorIcon::ResizeNeSw),
        (cs.left_bottom(), vec2(12.0, 12.0), egui::CursorIcon::ResizeNeSw),
        (cs.right_bottom(), vec2(12.0, 12.0), egui::CursorIcon::ResizeNwSe),
        (cs.center_top(), vec2(24.0, 6.0), egui::CursorIcon::ResizeVertical),
        (cs.center_bottom(), vec2(24.0, 6.0), egui::CursorIcon::ResizeVertical),
        (cs.left_center(), vec2(6.0, 24.0), egui::CursorIcon::ResizeHorizontal),
        (cs.right_center(), vec2(6.0, 24.0), egui::CursorIcon::ResizeHorizontal),
    ];
    for (k, (p, size, icon)) in handles.into_iter().enumerate() {
        let hr = Rect::from_center_size(p, size);
        let resp = ui.interact(hr.expand(5.0), id.with(("cut", k)), Sense::drag());
        pa.rect(hr, cr(3), Color32::WHITE, dark, StrokeKind::Outside);
        if resp.hovered() || resp.dragged() {
            ui.ctx().set_cursor_icon(icon);
        }
        grabs.push((1 + k as u8, resp));
    }
    let mut clicked_inside = false;
    for (k, resp) in &grabs {
        clicked_inside |= resp.clicked() || resp.drag_started() || resp.dragged();
        if resp.drag_started() {
            if let Some(p) = resp.interact_pointer_pos() {
                ce.grab = Some((*k, v.to_world(p), ce.full, ce.cut));
            }
        }
    }

    let (down, pointer, pressed) = ui.ctx().input(|i| (i.pointer.primary_down(), i.pointer.interact_pos(), i.pointer.primary_pressed()));
    if let Some((k, start, full0, cut0)) = ce.grab {
        if !down {
            ce.grab = None;
        } else if let Some(p) = pointer {
            let d = v.to_world(p) - start;
            let min = 16.0 / v.zoom;
            match k {
                0 => {
                    // the picture moves under the frame, never leaving part of it empty
                    let mut f = full0.translate(d);
                    let dx = (cut0.min.x - f.min.x).min(0.0) + (cut0.max.x - f.max.x).max(0.0);
                    let dy = (cut0.min.y - f.min.y).min(0.0) + (cut0.max.y - f.max.y).max(0.0);
                    f = f.translate(vec2(dx, dy));
                    ce.full = f;
                }
                1..=8 => {
                    let (l, r, t, b) = match k {
                        1 => (true, false, true, false),
                        2 => (false, true, true, false),
                        3 => (true, false, false, true),
                        4 => (false, true, false, true),
                        5 => (false, false, true, false),
                        6 => (false, false, false, true),
                        7 => (true, false, false, false),
                        _ => (false, true, false, false),
                    };
                    let mut c = cut0;
                    if l {
                        c.min.x = (cut0.min.x + d.x).clamp(full0.min.x, cut0.max.x - min);
                    }
                    if r {
                        c.max.x = (cut0.max.x + d.x).clamp(cut0.min.x + min, full0.max.x);
                    }
                    if t {
                        c.min.y = (cut0.min.y + d.y).clamp(full0.min.y, cut0.max.y - min);
                    }
                    if b {
                        c.max.y = (cut0.max.y + d.y).clamp(cut0.min.y + min, full0.max.y);
                    }
                    ce.cut = c;
                }
                _ => {
                    // scale the picture from the opposite corner; it always covers the frame
                    let corners = [full0.left_top(), full0.right_top(), full0.left_bottom(), full0.right_bottom()];
                    let i = (k - 9) as usize;
                    let corner = corners[i];
                    let anchor = corners[3 - i];
                    let diag = corner - anchor;
                    let len = diag.length().max(0.001);
                    let mut s = ((corner + d - anchor).dot(diag / len) / len).max(0.05);
                    let need_x = if diag.x > 0.0 { (cut0.max.x - anchor.x) / diag.x } else { (anchor.x - cut0.min.x) / -diag.x };
                    let need_y = if diag.y > 0.0 { (cut0.max.y - anchor.y) / diag.y } else { (anchor.y - cut0.min.y) / -diag.y };
                    s = s.max(need_x).max(need_y);
                    ce.full = Rect::from_two_pos(anchor, anchor + diag * s);
                }
            }
        }
    }

    // Done / Reset / Cancel, above the frame
    let mut done: Option<bool> = None;
    let bar = Rect::from_min_size(pos2(cs.center().x - 130.0, (cs.top().min(fs.top()) - 58.0).max(full.top() + 8.0)), vec2(260.0, 44.0));
    floating(ui, bar, "idea-crop-bar", |ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        if primary_button(ui, ph::CHECK, tr("Done")).clicked() {
            done = Some(true);
        }
        if ui.button(tr("Reset")).on_hover_text(tr("Show the whole picture again")).clicked() {
            ce.cut = ce.full;
        }
        if ui.button(tr("Cancel")).clicked() {
            done = Some(false);
        }
    });
    let (enter, esc) = ui.ctx().input(|i| (i.key_pressed(Key::Enter), i.key_pressed(Key::Escape)));
    if enter {
        done = Some(true);
    }
    if esc {
        done = Some(false);
    }
    // a press anywhere else on the board keeps the crop
    if pressed && !clicked_inside && ce.grab.is_none() && pointer.is_some_and(|p| full.contains(p) && !fs.expand(10.0).contains(p)) && !ui.ctx().is_pointer_over_area() {
        done = Some(true);
    }
    st.crop = Some(ce);
    if let Some(keep) = done {
        finish_crop(st, db, bi, keep);
    }
}

fn floating(ui: &mut Ui, rect: Rect, id: &str, add: impl FnOnce(&mut Ui)) {
    egui::Area::new(egui::Id::new(id)).order(egui::Order::Middle).fixed_pos(rect.min).show(ui.ctx(), |ui| {
        egui::Frame::NONE
            .fill(CARD)
            .stroke(Stroke::new(1.0, HAIR_STRONG))
            .corner_radius(cr(12))
            .inner_margin(egui::Margin::same(6))
            .shadow(egui::epaint::Shadow { offset: [0, 6], blur: 18, spread: 0, color: Color32::from_black_alpha(80) })
            .show(ui, |ui| {
                ui.horizontal(|ui| add(ui));
            });
    });
}

fn tool_btn(ui: &mut Ui, st: &mut State, tool: Tool, icon: &str, tip: &str) {
    let on = st.tool == tool;
    let (r, resp) = ui.allocate_exact_size(vec2(36.0, 36.0), Sense::click());
    if on {
        ui.painter().rect_filled(r, cr(8), RAISED_HI);
    } else if resp.hovered() {
        ui.painter().rect_filled(r, cr(8), RAISED);
    }
    ui.painter().text(r.center(), Align2::CENTER_CENTER, icon, f(18.0), if on { TEXT } else { TEXT2 });
    if resp.on_hover_text(tip).clicked() {
        st.tool = tool;
        st.connect_from = None;
    }
}

/// The preview for the link under the pointer: picture, title, description, site, and buttons.
fn link_card(ui: &mut Ui, st: &mut State, db: &mut Db, bi: usize, media: &mut Media, full: Rect) {
    let now = ui.input(|i| i.time);
    if let Some((id, url, p)) = st.hover_link.clone() {
        match &mut st.card {
            Some(c) if c.url == url && c.item == id => c.seen = now,
            _ => st.card = Some(LinkCard { url, item: id, at: p, since: now, seen: now }),
        }
    }
    let Some(c) = st.card.clone() else { return };
    if now - c.seen > 0.4 || st.drag.is_some() || st.editing.is_some() {
        st.card = None;
        return;
    }
    ui.ctx().request_repaint_after(std::time::Duration::from_millis(100));
    if now - c.since < 0.35 {
        return;
    }
    let ctx = ui.ctx().clone();
    let pv = crate::links::preview(&ctx, &c.url);
    let yt = crate::pages::library::youtube_ids(&c.url);
    let below = c.at.y < full.center().y;
    let x = c.at.x.clamp(full.left() + 12.0, full.right() - 340.0) - 16.0;
    let (pivot, at) = if below { (Align2::LEFT_TOP, pos2(x, c.at.y + 16.0)) } else { (Align2::LEFT_BOTTOM, pos2(x, c.at.y - 16.0)) };
    let mut play = false;
    let shown = egui::Area::new(egui::Id::new("link-card")).order(egui::Order::Foreground).pivot(pivot).fixed_pos(at).show(&ctx, |ui| {
        egui::Frame::NONE
            .fill(CARD)
            .stroke(Stroke::new(1.0, HAIR_STRONG))
            .corner_radius(cr(12))
            .inner_margin(egui::Margin::same(10))
            .shadow(egui::epaint::Shadow { offset: [0, 8], blur: 24, spread: 0, color: Color32::from_black_alpha(90) })
            .show(ui, |ui| {
                ui.set_width(300.0);
                ui.spacing_mut().item_spacing.y = 6.0;
                if let Some(tex) = pv.image.as_ref().and_then(|p| media.texture_path(&ctx, p)) {
                    let sz = tex.size_vec2();
                    let h = if yt.is_some() { 300.0 * 9.0 / 16.0 } else { (300.0 * sz.y / sz.x.max(1.0)).clamp(90.0, 170.0) };
                    let (r, resp) = ui.allocate_exact_size(vec2(300.0, h), if yt.is_some() { Sense::click() } else { Sense::hover() });
                    let (_, uv) = fit_rect(r, sz, true);
                    ui.painter().add(Shape::Rect(egui::epaint::RectShape::filled(r, cr(8), Color32::WHITE).with_texture(tex.id(), uv)));
                    if yt.is_some() {
                        play_badge(ui.painter(), r.center(), 24.0);
                        if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                            play = true;
                        }
                    }
                }
                if !pv.done {
                    ui.label(RichText::new(tr("Loading preview")).font(f(12.0)).color(MUTED));
                }
                if !pv.title.is_empty() {
                    ui.add(egui::Label::new(RichText::new(&pv.title).font(fm(14.0)).color(TEXT)).wrap());
                }
                if !pv.desc.is_empty() {
                    let d: String = pv.desc.chars().take(180).collect();
                    let d = if pv.desc.chars().count() > 180 { format!("{}…", d.trim_end()) } else { d };
                    ui.add(egui::Label::new(RichText::new(d).font(f(12.0)).color(TEXT2)).wrap());
                }
                ui.horizontal(|ui| {
                    ui.label(RichText::new(ph::GLOBE_SIMPLE).font(f(12.0)).color(MUTED));
                    ui.label(RichText::new(crate::links::site(&c.url)).font(f(12.0)).color(MUTED));
                });
                ui.horizontal(|ui| {
                    if yt.is_some() && primary_button(ui, ph::PLAY, tr("Play on the board")).clicked() {
                        play = true;
                    }
                    if ghost_button(ui, ph::ARROW_SQUARE_OUT, tr("Open in browser")).clicked() {
                        crate::widgets::open_target(&c.url);
                        st.card = None;
                    }
                });
            });
    });
    if shown.response.rect.expand(10.0).contains(ui.input(|i| i.pointer.hover_pos()).unwrap_or(Pos2::ZERO)) {
        if let Some(cc) = st.card.as_mut() {
            cc.seen = now;
        }
    }
    if play {
        // the video goes next to the text it came from, and starts playing there
        let b = &mut db.boards[bi];
        let (x, y) = b.items.iter().find(|i| i.id == c.item).map(|i| (i.x + i.w + 32.0, i.y)).unwrap_or((0.0, 0.0));
        let id = db.id();
        db.boards[bi].items.push(Item { id, kind: ItemKind::Image, x, y, w: 480.0, h: 270.0, video: c.url.clone(), ..Default::default() });
        st.select_one(Some(id));
        st.playing = Some(id);
        st.big = false;
        st.card = None;
    }
}

/// A YouTube video playing on the board, over its item, or large in the middle of the screen.
fn video(ui: &mut Ui, st: &mut State, db: &mut Db, bi: usize, full: Rect, nav: &mut Nav) {
    let started = st.playing.is_some() && st.playing != st.play_seen;
    st.play_seen = st.playing;
    let Some(pid) = st.playing else { return };
    // a video that starts partly off the screen: bring it into view first
    if started {
        if let Some(it) = db.boards[bi].items.iter().find(|i| i.id == pid).cloned() {
            let b = &mut db.boards[bi];
            let v = View { center: full.center(), pan: Vec2::from(b.pan), zoom: b.zoom };
            if !full.shrink(24.0).contains_rect(v.rect(&it)) {
                st.zoom_to = None;
                b.zoom = b.zoom.min(full.width() * 0.8 / it.w.max(1.0)).min(full.height() * 0.75 / it.h.max(1.0));
                b.pan = [-(it.x + it.w / 2.0), -(it.y + it.h / 2.0)];
            }
        }
    }
    let b = &db.boards[bi];
    let Some(it) = b.items.iter().find(|i| i.id == pid && !i.video.is_empty()).cloned() else {
        st.playing = None;
        return;
    };
    let Some((vid, list)) = crate::pages::library::youtube_ids(&it.video) else {
        st.playing = None;
        return;
    };
    let v = View { center: full.center(), pan: Vec2::from(b.pan), zoom: b.zoom };
    if ui.input(|i| i.key_pressed(Key::Escape)) {
        if st.big {
            st.big = false;
        } else {
            st.playing = None;
            return;
        }
    }
    let r = if st.big {
        let area = full.shrink2(vec2(64.0, 80.0));
        let w = area.width().min(area.height() * 16.0 / 9.0);
        Rect::from_center_size(area.center() + vec2(0.0, 10.0), vec2(w, w * 9.0 / 16.0))
    } else {
        v.rect(&it)
    };
    // off the screen: stop, the picture is back
    if !st.big && !full.shrink(2.0).contains_rect(r) {
        st.playing = None;
        return;
    }
    if st.big {
        let back = ui.interact(full, ui.id().with("video-big-back"), Sense::click());
        ui.painter().rect_filled(full, 0.0, Color32::from_black_alpha(190));
        if back.clicked() {
            st.big = false;
        }
    }
    nav.player = Some((r, crate::player::youtube_url(&vid, &list)));
    // controls above the video (below it when there is no room)
    let at = if r.top() - 52.0 > full.top() { pos2(r.left(), r.top() - 52.0) } else { pos2(r.left(), r.bottom() + 8.0) };
    floating(ui, Rect::from_min_size(at, vec2(10.0, 10.0)), "video-bar", |ui| {
        ui.spacing_mut().item_spacing.x = 2.0;
        if bar_btn(ui, ph::STOP, false, tr("Stop")) {
            st.playing = None;
            st.big = false;
        }
        if st.big {
            if bar_btn(ui, ph::ARROWS_IN, false, tr("Back to the board")) {
                st.big = false;
            }
        } else {
            if bar_btn(ui, ph::ARROWS_OUT, false, tr("Watch large")) {
                st.big = true;
            }
            for (k, icon, tip) in [(0.8f32, ph::MINUS, tr("Smaller")), (1.25, ph::PLUS, tr("Bigger"))] {
                if bar_btn(ui, icon, false, tip) {
                    if let Some(x) = db.boards[bi].items.iter_mut().find(|x| x.id == pid) {
                        let (cx, cy) = (x.x + x.w / 2.0, x.y + x.h / 2.0);
                        x.w = (x.w * k).clamp(160.0, 4000.0);
                        x.h = x.w * 9.0 / 16.0;
                        x.x = cx - x.w / 2.0;
                        x.y = cy - x.h / 2.0;
                    }
                }
            }
        }
        if bar_btn(ui, ph::ARROW_SQUARE_OUT, false, tr("Open in browser")) {
            crate::widgets::open_target(&it.video);
        }
    });
}

/// A small square button in the style bar; `on` shows it pressed.
fn bar_btn(ui: &mut Ui, icon: &str, on: bool, tip: &str) -> bool {
    let (r, resp) = ui.allocate_exact_size(vec2(30.0, 30.0), Sense::click());
    let h = crate::anim::flag(ui.ctx(), resp.id, on || resp.hovered(), crate::anim::FAST);
    if h > 0.01 {
        ui.painter().rect_filled(r, cr(8), dim(if on { RAISED_HI } else { RAISED }, h));
    }
    ui.painter().text(r.center(), Align2::CENTER_CENTER, icon, f(16.0), if on { TEXT } else { TEXT2 });
    resp.on_hover_text(tip).clicked()
}

fn bar_sep(ui: &mut Ui) {
    ui.add_space(6.0);
    let (sep, _) = ui.allocate_exact_size(vec2(1.0, 20.0), Sense::hover());
    ui.painter().rect_filled(sep, 0.0, HAIR_STRONG);
    ui.add_space(6.0);
}

fn bar_label(ui: &mut Ui, s: &str) {
    ui.label(RichText::new(s).font(f(12.0)).color(TEXT2));
}

/// The board colors plus white and black as dots; returns the one clicked.
fn bar_dots(ui: &mut Ui, current: Color32) -> Option<Color32> {
    let mut out = None;
    let extra = [Color32::from_rgb(0xf4, 0xf4, 0xf2), Color32::from_rgb(0x1c, 0x1c, 0x1e)];
    for c in CLIP.iter().copied().chain(extra) {
        let (r, resp) = ui.allocate_exact_size(vec2(20.0, 30.0), Sense::click());
        ui.painter().circle_filled(r.center(), 7.0, c);
        ui.painter().circle_stroke(r.center(), 7.0, Stroke::new(1.0, Color32::from_white_alpha(30)));
        let same = current.r() == c.r() && current.g() == c.g() && current.b() == c.b();
        if same {
            ui.painter().circle_stroke(r.center(), 9.5, Stroke::new(1.5, TEXT));
        } else if resp.hovered() {
            ui.painter().circle_stroke(r.center(), 9.5, Stroke::new(1.0, TEXT2));
        }
        if resp.clicked() {
            out = Some(c);
        }
    }
    out
}

/// A labelled color well with opacity; returns the new color when it changes.
fn bar_well(ui: &mut Ui, label: &str, c: Color32) -> Option<[u8; 4]> {
    bar_label(ui, label);
    let mut v = c.to_srgba_unmultiplied();
    ui.color_edit_button_srgba_unmultiplied(&mut v).changed().then_some(v)
}

fn bar_slider(ui: &mut Ui, v: &mut f32, range: std::ops::RangeInclusive<f32>, shown: impl Fn(f32) -> String, tip: &str) -> bool {
    ui.spacing_mut().slider_width = 84.0;
    let log = *range.start() > 0.0 && *range.end() / *range.start() >= 10.0;
    let ch = ui.add(egui::Slider::new(v, range).logarithmic(log).show_value(false)).on_hover_text(tip).changed();
    ui.label(RichText::new(shown(*v)).font(mono(11.0)).color(TEXT2));
    ch
}

type Change = Box<dyn Fn(&mut Item)>;

/// Style for what is selected: colors, text, borders, corners, see-through and stacking order.
fn style_bar(ui: &mut Ui, st: &mut State, db: &mut Db, bi: usize, full: Rect) {
    if st.tool != Tool::Select || st.drag.is_some() || st.crop.is_some() {
        return;
    }
    let Some(sel) = st.selected else { return };
    let Some(base) = db.boards[bi].items.iter().find(|i| i.id == sel).cloned() else { return };
    let targets: Vec<u64> = if st.picked.len() > 1 { st.picked.clone() } else { vec![sel] };
    let light = db.boards[bi].bg.is_some_and(|c| luma(c) > 140.0);
    let lk = look(&base, light);
    let kind = base.kind;
    let has_text = matches!(kind, ItemKind::Sticky | ItemKind::Text | ItemKind::Rect | ItemKind::Ellipse | ItemKind::Section);
    let mut ch: Vec<Change> = vec![];
    let mut order: Option<i8> = None;
    let mut link_edit = st.link_edit.take().filter(|(id, _)| *id == sel);
    let mut link_done = false;
    let mut crop_now = false;

    let k = crate::anim::enter(ui.ctx(), "style-bar", 0.0, crate::anim::MED);
    let at = pos2(full.center().x, full.bottom() - 86.0 + (1.0 - k) * 8.0);
    egui::Area::new(egui::Id::new("idea-style")).order(egui::Order::Middle).pivot(Align2::CENTER_BOTTOM).fixed_pos(at).show(ui.ctx(), |ui| {
        ui.multiply_opacity(k);
        egui::Frame::NONE
            .fill(CARD)
            .stroke(Stroke::new(1.0, HAIR_STRONG))
            .corner_radius(cr(12))
            .inner_margin(egui::Margin::symmetric(10, 6))
            .shadow(egui::epaint::Shadow { offset: [0, 6], blur: 18, spread: 0, color: Color32::from_black_alpha(80) })
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing = vec2(2.0, 4.0);
                // first row: color and shape
                ui.horizontal(|ui| {
                    match kind {
                        ItemKind::Draw => {
                            let ink = Color32::from_rgb(base.ink[0], base.ink[1], base.ink[2]);
                            if let Some(c) = bar_dots(ui, ink) {
                                ch.push(Box::new(move |x| x.ink = [c.r(), c.g(), c.b(), x.ink[3]]));
                            }
                            let mut rgb = [base.ink[0], base.ink[1], base.ink[2]];
                            if ui.color_edit_button_srgb(&mut rgb).on_hover_text(tr("Any color")).changed() {
                                ch.push(Box::new(move |x| x.ink = [rgb[0], rgb[1], rgb[2], x.ink[3]]));
                            }
                            bar_sep(ui);
                            bar_label(ui, tr("Size"));
                            let mut s = base.stroke;
                            if bar_slider(ui, &mut s, 1.0..=60.0, |v| format!("{v:.0}"), tr("Size")) {
                                ch.push(Box::new(move |x| x.stroke = s));
                            }
                        }
                        ItemKind::Text => {
                            if let Some(c) = bar_dots(ui, lk.text) {
                                ch.push(Box::new(move |x| x.text_color = Some([c.r(), c.g(), c.b(), 255])));
                            }
                            if let Some(c) = bar_well(ui, "", lk.text) {
                                ch.push(Box::new(move |x| x.text_color = Some(c)));
                            }
                            bar_sep(ui);
                            if let Some(c) = bar_well(ui, tr("Fill"), lk.fill) {
                                ch.push(Box::new(move |x| x.fill = Some(c)));
                            }
                        }
                        ItemKind::Image => {
                            if base.video.is_empty() && targets.len() == 1 && bar_btn(ui, ph::CROP, false, tr("Crop (or double-click the picture)")) {
                                crop_now = true;
                            }
                            if base.crop.is_some() && targets.len() == 1 && bar_btn(ui, ph::ARROWS_OUT_SIMPLE, false, tr("Show the whole picture")) {
                                ch.push(Box::new(|x| {
                                    // back to the picture's own shape, same width
                                    if let Some(c) = x.crop.take() {
                                        let k = (c[2] - c[0]).max(0.001) / (c[3] - c[1]).max(0.001);
                                        let a = x.w / x.h.max(0.001) / k;
                                        x.h = x.w / a;
                                    }
                                }));
                            }
                            bar_sep(ui);
                        }
                        _ => {
                            // the board colors pick the item's color; fill and border follow it
                            let cur = if kind == ItemKind::Section { Color32::TRANSPARENT } else { clip(base.color) };
                            if let Some(c) = bar_dots(ui, cur) {
                                match CLIP.iter().position(|x| *x == c) {
                                    Some(i) => ch.push(Box::new(move |x| {
                                        x.color = i as u8;
                                        x.fill = None;
                                        x.line = None;
                                    })),
                                    None => {
                                        let fill = if kind == ItemKind::Sticky { c } else { dim(c, 0.18) };
                                        let (fa, la) = (fill.to_srgba_unmultiplied(), c.to_srgba_unmultiplied());
                                        ch.push(Box::new(move |x| {
                                            x.fill = Some(fa);
                                            x.line = Some(la);
                                        }));
                                    }
                                }
                            }
                            bar_sep(ui);
                            if let Some(c) = bar_well(ui, tr("Fill"), lk.fill) {
                                ch.push(Box::new(move |x| x.fill = Some(c)));
                            }
                        }
                    }
                    if !matches!(kind, ItemKind::Draw) {
                        if kind != ItemKind::Image {
                            ui.add_space(6.0);
                        }
                        if let Some(c) = bar_well(ui, tr("Border"), lk.line) {
                            ch.push(Box::new(move |x| {
                                x.line = Some(c);
                                if x.line_w.unwrap_or(0.0) <= 0.0 && matches!(x.kind, ItemKind::Sticky | ItemKind::Text | ItemKind::Image) {
                                    x.line_w = Some(2.0);
                                }
                            }));
                        }
                        let mut w = lk.line_w;
                        if bar_slider(ui, &mut w, 0.0..=16.0, |v| format!("{v:.0}"), tr("Border width")) {
                            ch.push(Box::new(move |x| x.line_w = Some(w)));
                        }
                        if kind != ItemKind::Ellipse {
                            bar_sep(ui);
                            bar_label(ui, tr("Corners"));
                            let mut rr = lk.round;
                            if bar_slider(ui, &mut rr, 0.0..=80.0, |v| format!("{v:.0}"), tr("Corners")) {
                                ch.push(Box::new(move |x| x.round = Some(rr)));
                            }
                        }
                    }
                });
                // second row: text, see-through and order
                ui.horizontal(|ui| {
                    if has_text {
                        bar_label(ui, tr("Text"));
                        let mut s = lk.size;
                        if bar_slider(ui, &mut s, 8.0..=160.0, |v| format!("{v:.0}"), tr("Text size")) {
                            ch.push(Box::new(move |x| x.font = s.round()));
                        }
                        ui.add_space(4.0);
                        if bar_btn(ui, ph::TEXT_B, lk.bold, tr("Bold")) {
                            let w = if lk.bold { 1 } else { 2 };
                            ch.push(Box::new(move |x| x.weight = w));
                        }
                        if bar_btn(ui, ph::TEXT_ITALIC, lk.italic, tr("Italic")) {
                            let v = !lk.italic;
                            ch.push(Box::new(move |x| x.italic = v));
                        }
                        if bar_btn(ui, ph::TEXT_UNDERLINE, lk.underline, tr("Underline")) {
                            let v = !lk.underline;
                            ch.push(Box::new(move |x| x.underline = v));
                        }
                        if kind != ItemKind::Section {
                            ui.add_space(4.0);
                            for (a, icon, tip) in [(1u8, ph::TEXT_ALIGN_LEFT, tr("Align left")), (2, ph::TEXT_ALIGN_CENTER, tr("Align center")), (3, ph::TEXT_ALIGN_RIGHT, tr("Align right"))] {
                                let on = matches!((a, lk.align), (1, egui::Align::Min) | (2, egui::Align::Center) | (3, egui::Align::Max));
                                if bar_btn(ui, icon, on, tip) {
                                    ch.push(Box::new(move |x| x.align = a));
                                }
                            }
                        }
                        if kind != ItemKind::Text {
                            ui.add_space(4.0);
                            if let Some(c) = bar_well(ui, "", lk.text) {
                                ch.push(Box::new(move |x| x.text_color = Some(c)));
                            }
                        }
                        bar_sep(ui);
                    }
                    if matches!(kind, ItemKind::Sticky | ItemKind::Text | ItemKind::Rect | ItemKind::Ellipse) {
                        if bar_btn(ui, ph::LINK, !base.link.is_empty() || link_edit.is_some(), tr("Link")) {
                            link_edit = if link_edit.is_some() { None } else { Some((sel, base.link.clone())) };
                        }
                        bar_sep(ui);
                    }
                    bar_label(ui, tr("Opacity"));
                    let mut op = 1.0 - base.fade;
                    if bar_slider(ui, &mut op, 0.05..=1.0, |v| format!("{:.0}%", v * 100.0), tr("Opacity")) {
                        ch.push(Box::new(move |x| x.fade = 1.0 - op));
                    }
                    if kind != ItemKind::Section {
                        bar_sep(ui);
                        for (step, icon, tip) in [(2i8, ph::ARROW_LINE_UP, tr("Bring to front")), (1, ph::ARROW_UP, tr("Bring forward")), (-1, ph::ARROW_DOWN, tr("Send backward")), (-2, ph::ARROW_LINE_DOWN, tr("Send to back"))] {
                            if bar_btn(ui, icon, false, tip) {
                                order = Some(step);
                            }
                        }
                    }
                    bar_sep(ui);
                    if bar_btn(ui, ph::ARROW_COUNTER_CLOCKWISE, false, tr("Reset style")) {
                        ch.push(Box::new(|x| {
                            let keep = std::mem::take(x);
                            *x = Item {
                                id: keep.id,
                                kind: keep.kind,
                                x: keep.x,
                                y: keep.y,
                                w: keep.w,
                                h: keep.h,
                                color: keep.color,
                                text: keep.text,
                                image: keep.image,
                                rot: keep.rot,
                                flip_x: keep.flip_x,
                                flip_y: keep.flip_y,
                                pts: keep.pts,
                                base: keep.base,
                                stroke: keep.stroke,
                                ink: keep.ink,
                                link: keep.link,
                                video: keep.video,
                                ..Default::default()
                            };
                        }));
                    }
                });
                // third row: the address the text opens, like a link in a document
                if let Some((_, addr)) = link_edit.as_mut() {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(ph::LINK).font(f(15.0)).color(TEXT2));
                        let te = ui.add(egui::TextEdit::singleline(addr).desired_width(300.0).hint_text(tr("Paste or type a web address")));
                        if !te.has_focus() && !te.lost_focus() && ui.ctx().memory(|m| m.focused().is_none()) {
                            te.request_focus();
                        }
                        let enter = te.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
                        if enter || ghost_button(ui, ph::CHECK, tr("Apply")).clicked() {
                            match crate::links::normalize(addr) {
                                Some(u) => {
                                    ch.push(Box::new(move |x| x.link = u.clone()));
                                    link_done = true;
                                }
                                None if addr.trim().is_empty() => {
                                    ch.push(Box::new(|x| x.link.clear()));
                                    link_done = true;
                                }
                                None => crate::overlay::notify(ui.ctx(), ph::WARNING, tr("That does not look like a web address")),
                            }
                        }
                        if !base.link.is_empty() {
                            if ghost_button(ui, ph::ARROW_SQUARE_OUT, tr("Open")).clicked() {
                                crate::widgets::open_target(&base.link);
                            }
                            if ghost_button(ui, ph::LINK_BREAK, tr("Remove link")).clicked() {
                                ch.push(Box::new(|x| x.link.clear()));
                                link_done = true;
                            }
                        }
                    });
                }
            });
    });

    st.link_edit = if link_done { None } else { link_edit };
    if crop_now {
        st.crop_ask = Some(sel);
    }
    let b = &mut db.boards[bi];
    if !ch.is_empty() {
        for x in b.items.iter_mut().filter(|x| targets.contains(&x.id)) {
            for c in &ch {
                c(x);
            }
        }
    }
    match order {
        Some(2) => {
            let (mut moved, rest): (Vec<Item>, Vec<Item>) = b.items.drain(..).partition(|x| targets.contains(&x.id));
            b.items = rest;
            b.items.append(&mut moved);
        }
        Some(-2) => {
            let (mut moved, rest): (Vec<Item>, Vec<Item>) = b.items.drain(..).partition(|x| targets.contains(&x.id));
            moved.extend(rest);
            b.items = moved;
        }
        Some(1) => {
            for i in (0..b.items.len().saturating_sub(1)).rev() {
                if targets.contains(&b.items[i].id) && !targets.contains(&b.items[i + 1].id) {
                    b.items.swap(i, i + 1);
                }
            }
        }
        Some(-1) => {
            for i in 1..b.items.len() {
                if targets.contains(&b.items[i].id) && !targets.contains(&b.items[i - 1].id) {
                    b.items.swap(i, i - 1);
                }
            }
        }
        _ => {}
    }
}

fn overlay(ui: &mut Ui, st: &mut State, db: &mut Db, bi: usize, media: &mut Media, full: Rect, nav: &mut Nav) {
    // board picker, top left
    floating(ui, Rect::from_min_size(full.min + vec2(20.0, 20.0), vec2(10.0, 10.0)), "idea-top", |ui| {
        if back_button(ui, crate::i18n::tr("All boards")) {
            st.current = None;
            st.selected = None;
            st.editing = None;
        }
        let name = db.boards[bi].name.clone();
        egui::ComboBox::from_id_salt("board-pick").width(220.0).selected_text(RichText::new(name).font(fm(14.0))).show_ui(ui, |ui| {
            for b in &db.boards {
                if ui.selectable_label(st.current == Some(b.id), &b.name).clicked() {
                    st.current = Some(b.id);
                    st.select_one(None);
                }
            }
        });
        if let Some(at) = crate::refs::popout_button(ui) {
            nav.pop_ref = Some((crate::refs::BOARD, db.boards[bi].id, at));
        }
        if share_button(ui, db.boards[bi].cloud.as_ref()).clicked() {
            nav.share = Some((crate::cloud::BOARD, db.boards[bi].id));
        }
        if crate::pages::gallery::brief_button(ui, &db.boards[bi].brief).clicked() {
            nav.brief = Some((crate::cloud::BOARD, db.boards[bi].id));
        }
        if let Some(doc) = db.boards[bi].cloud.as_ref().map(|c| c.doc.clone()) {
            crate::live::faces(ui, &doc);
        }
        if icon_button(ui, ph::PLUS, crate::i18n::tr("New board")).clicked() {
            let id = db.id();
            db.boards.push(IdeaBoard { id, ..Default::default() });
            st.open(id);
        }
        ui.menu_button(RichText::new(ph::DOTS_THREE).font(f(16.0)), |ui| {
            if let Some(b) = db.boards.iter_mut().find(|b| Some(b.id) == st.current) {
                ui.label(muted(crate::i18n::tr("Name")));
                ui.text_edit_singleline(&mut b.name);
                ui.label(muted(crate::i18n::tr("Project")));
            }
            let projects: Vec<(u64, String)> = db.projects.iter().map(|p| (p.id, p.title.clone())).collect();
            if let Some(b) = db.boards.iter_mut().find(|b| Some(b.id) == st.current) {
                for (id, t) in &projects {
                    ui.selectable_value(&mut b.project_id, Some(*id), t);
                }
                ui.selectable_value(&mut b.project_id, None, crate::i18n::tr("No project"));
            }
            ui.separator();
            if let Some(b) = db.boards.iter_mut().find(|b| Some(b.id) == st.current) {
                ui.label(muted(tr("Background")));
                ui.horizontal(|ui| {
                    if ui.selectable_label(b.bg.is_none(), tr("Follow theme")).clicked() {
                        b.bg = None;
                    }
                    let presets: [[u8; 3]; 6] = [[0x14, 0x14, 0x15], [0x12, 0x16, 0x22], [0x1f, 0x1b, 0x18], [0xee, 0xec, 0xe6], [0xf6, 0xf1, 0xe4], [0xdf, 0xe6, 0xee]];
                    for c in presets {
                        let (r, resp) = ui.allocate_exact_size(vec2(20.0, 20.0), Sense::click());
                        ui.painter().circle_filled(r.center(), 8.0, Color32::from_rgb(c[0], c[1], c[2]));
                        ui.painter().circle_stroke(r.center(), 8.0, Stroke::new(1.0, if b.bg == Some(c) { TEXT } else { HAIR_STRONG }));
                        if resp.clicked() {
                            b.bg = Some(c);
                        }
                    }
                    let mut c = b.bg.unwrap_or([0x14, 0x14, 0x15]);
                    if ui.color_edit_button_srgb(&mut c).changed() {
                        b.bg = Some(c);
                    }
                });
                ui.label(muted(tr("Grid")));
                segmented(ui, &mut b.grid, &[(0u8, tr("Dots")), (1u8, tr("Lines")), (2u8, tr("None"))]);
            }
            ui.separator();
            if !st.confirm_delete {
                if ui.button(crate::i18n::tr("Delete board")).clicked() {
                    st.confirm_delete = true;
                }
            } else if ui.button(RichText::new(crate::i18n::tr("Click again to delete")).color(NEG)).clicked() {
                if let Some(id) = st.current {
                    db.boards.retain(|b| b.id != id);
                }
                st.current = None;
                st.confirm_delete = false;
                ui.close_menu();
            }
        });
    });

    // tools, bottom center
    let tw = 600.0;
    floating(ui, Rect::from_min_size(pos2(full.center().x - tw / 2.0, full.bottom() - 76.0), vec2(tw, 48.0)), "idea-tools", |ui| {
        ui.spacing_mut().item_spacing.x = 2.0;
        tool_btn(ui, st, Tool::Select, ph::CURSOR, crate::i18n::tr("Select and pan (V)"));
        tool_btn(ui, st, Tool::Sticky, ph::NOTE_BLANK, crate::i18n::tr("Sticky note (S)"));
        tool_btn(ui, st, Tool::Text, ph::TEXT_T, crate::i18n::tr("Text (T)"));
        tool_btn(ui, st, Tool::Rect, ph::SQUARE, crate::i18n::tr("Rectangle (R)"));
        tool_btn(ui, st, Tool::Ellipse, ph::CIRCLE, crate::i18n::tr("Ellipse (O)"));
        tool_btn(ui, st, Tool::Section, ph::STACK, crate::i18n::tr("Section (F)"));
        tool_btn(ui, st, Tool::Connect, ARROW_ICONS[st.arrow as usize % 3], crate::i18n::tr("Arrow: click two items (L)"));
        tool_btn(ui, st, Tool::Pen, if st.highlighter { ph::HIGHLIGHTER } else { ph::PEN_NIB }, crate::i18n::tr("Draw (P)"));
        tool_btn(ui, st, Tool::Eraser, ph::ERASER, crate::i18n::tr("Eraser (E)"));
        let (r, resp) = ui.allocate_exact_size(vec2(36.0, 36.0), Sense::click());
        if resp.hovered() {
            ui.painter().rect_filled(r, cr(8), RAISED);
        }
        ui.painter().text(r.center(), Align2::CENTER_CENTER, ph::IMAGE, f(18.0), TEXT2);
        if resp.on_hover_text(crate::i18n::tr("Image")).clicked() {
            let names = media.pick_images();
            let b = &db.boards[bi];
            let v = View { center: full.center(), pan: Vec2::from(b.pan), zoom: b.zoom };
            let at = v.to_world(full.center());
            for (k, name) in names.into_iter().enumerate() {
                let size = media.dims(&name);
                let s = (360.0 / size.x).min(360.0 / size.y);
                let id = db.id();
                db.boards[bi].items.push(Item { id, kind: ItemKind::Image, x: at.x - 180.0 + k as f32 * 40.0, y: at.y - 120.0 + k as f32 * 40.0, w: size.x * s, h: size.y * s, image: Some(name), ..Default::default() });
                st.selected = Some(id);
            }
        }
        // snapping on or off
        let snap = !db.settings.no_snap;
        let (r, resp) = ui.allocate_exact_size(vec2(36.0, 36.0), Sense::click());
        if snap {
            ui.painter().rect_filled(r, cr(8), RAISED_HI);
        } else if resp.hovered() {
            ui.painter().rect_filled(r, cr(8), RAISED);
        }
        ui.painter().text(r.center(), Align2::CENTER_CENTER, ph::MAGNET, f(18.0), if snap { TEXT } else { TEXT2 });
        let tip = if snap { tr("Snapping is on: items line up with each other. Hold Alt to move freely") } else { tr("Snapping is off") };
        if resp.on_hover_text(tip).clicked() {
            db.settings.no_snap = snap;
        }
        ui.add_space(8.0);
        let (sep, _) = ui.allocate_exact_size(vec2(1.0, 24.0), Sense::hover());
        ui.painter().rect_filled(sep, 0.0, HAIR_STRONG);
        ui.add_space(8.0);
        // sticky colors: also recolors the selected item
        for c in 0..6u8 {
            let (r, resp) = ui.allocate_exact_size(vec2(24.0, 36.0), Sense::click());
            ui.painter().circle_filled(r.center(), 8.0, sticky_fill(c));
            if st.color == c {
                ui.painter().circle_stroke(r.center(), 10.5, Stroke::new(1.5, TEXT));
            }
            if resp.on_hover_text(CLIP_NAMES[c as usize]).clicked() {
                st.color = c;
                let ids = st.sel_ids();
                for it in db.boards[bi].items.iter_mut().filter(|i| ids.contains(&i.id) && i.kind != ItemKind::Section) {
                    it.color = c;
                    if it.kind == ItemKind::Draw {
                        let col = clip(c);
                        it.ink = [col.r(), col.g(), col.b(), it.ink[3]];
                    }
                }
            }
        }
    });

    // zoom, bottom right
    let zoom = db.boards[bi].zoom;
    floating(ui, Rect::from_min_size(pos2(full.right() - 180.0, full.bottom() - 76.0), vec2(160.0, 48.0)), "idea-zoom", |ui| {
        let start = |st: &mut State, b: &IdeaBoard, z1: f32, p1: [f32; 2], ctx: &egui::Context| {
            st.zoom_to = Some((b.zoom, b.pan, z1, p1));
            crate::anim::mark(ctx, egui::Id::new("idea-zoom"));
        };
        if icon_button(ui, "−", crate::i18n::tr("Zoom out")).clicked() {
            let b = &db.boards[bi];
            start(st, b, (zoom / 1.25).max(0.15), b.pan, ui.ctx());
        }
        ui.label(RichText::new(format!("{:>3.0}%", zoom * 100.0)).font(mono(12.0)).color(TEXT2));
        if icon_button(ui, "+", crate::i18n::tr("Zoom in")).clicked() {
            let b = &db.boards[bi];
            start(st, b, (zoom * 1.25).min(4.0), b.pan, ui.ctx());
        }
        if icon_button(ui, ph::ARROWS_OUT, crate::i18n::tr("Fit everything")).clicked() {
            let mut target = db.boards[bi].clone();
            fit(&mut target, full);
            let b = &db.boards[bi];
            start(st, b, target.zoom, target.pan, ui.ctx());
        }
    });

    if matches!(st.tool, Tool::Pen | Tool::Eraser) {
        let k = crate::anim::enter(ui.ctx(), "pen-bar", 0.0, crate::anim::MED);
        floating(ui, Rect::from_min_size(pos2(full.center().x - 300.0, full.bottom() - 132.0 + (1.0 - k) * 8.0), vec2(10.0, 10.0)), "idea-pen", |ui| {
            ui.multiply_opacity(k);
            ui.spacing_mut().item_spacing.x = 2.0;
            for (tool, hi, icon, tip) in [(Tool::Pen, false, ph::PEN_NIB, tr("Pen")), (Tool::Pen, true, ph::HIGHLIGHTER, tr("Highlighter")), (Tool::Eraser, false, ph::ERASER, tr("Eraser"))] {
                let on = st.tool == tool && (tool == Tool::Eraser || st.highlighter == hi);
                let (r, resp) = ui.allocate_exact_size(vec2(32.0, 32.0), Sense::click());
                let h = crate::anim::flag(ui.ctx(), resp.id, on || resp.hovered(), crate::anim::FAST);
                if h > 0.01 {
                    ui.painter().rect_filled(r, cr(8), dim(if on { RAISED_HI } else { RAISED }, h));
                }
                ui.painter().text(r.center(), Align2::CENTER_CENTER, icon, f(17.0), if on { TEXT } else { TEXT2 });
                if resp.on_hover_text(tip).clicked() {
                    st.tool = tool;
                    if tool == Tool::Pen {
                        st.highlighter = hi;
                    }
                }
            }
            if st.tool == Tool::Pen {
                ui.add_space(8.0);
                let (sep, _) = ui.allocate_exact_size(vec2(1.0, 20.0), Sense::hover());
                ui.painter().rect_filled(sep, 0.0, HAIR_STRONG);
                ui.add_space(8.0);
                // size, with a dot that shows it
                let (dot, _) = ui.allocate_exact_size(vec2(28.0, 32.0), Sense::hover());
                let shown = if st.highlighter { st.pen_size * 3.0 } else { st.pen_size };
                ui.painter().circle_filled(dot.center(), (shown / 2.0).clamp(1.0, 13.0), pen_color(st.pen_ink, st.highlighter));
                ui.add(egui::Slider::new(&mut st.pen_size, 1.0..=40.0).show_value(false)).on_hover_text(tr("Size"));
                ui.label(RichText::new(format!("{:.0}", st.pen_size)).font(mono(11.0)).color(TEXT2));
                ui.add_space(8.0);
                let inks: [[u8; 3]; 10] = [[0xed, 0xed, 0xed], [0x1c, 0x1c, 0x1e], [0xff, 0x7a, 0x45], [0xef, 0x5b, 0x4b], [0xf0, 0xa8, 0x3c], [0x8b, 0xc3, 0x4a], [0x2b, 0xb3, 0xa3], [0x4f, 0x7c, 0xff], [0x9b, 0x7b, 0xf0], [0xe8, 0x6b, 0xa8]];
                for c in inks {
                    let (r, resp) = ui.allocate_exact_size(vec2(22.0, 32.0), Sense::click());
                    let col = Color32::from_rgb(c[0], c[1], c[2]);
                    ui.painter().circle_filled(r.center(), 8.0, col);
                    if [st.pen_ink[0], st.pen_ink[1], st.pen_ink[2]] == c {
                        ui.painter().circle_stroke(r.center(), 10.5, Stroke::new(1.5, TEXT));
                    }
                    if resp.clicked() {
                        st.pen_ink = [c[0], c[1], c[2], st.pen_ink[3]];
                    }
                }
                let mut rgb = [st.pen_ink[0], st.pen_ink[1], st.pen_ink[2]];
                if ui.color_edit_button_srgb(&mut rgb).on_hover_text(tr("Any color")).changed() {
                    st.pen_ink = [rgb[0], rgb[1], rgb[2], st.pen_ink[3]];
                }
                ui.add_space(8.0);
                let mut op = st.pen_ink[3] as f32 / 255.0;
                if ui.add(egui::Slider::new(&mut op, 0.1..=1.0).show_value(false)).on_hover_text(tr("Opacity")).changed() {
                    st.pen_ink[3] = (op * 255.0) as u8;
                }
                ui.label(RichText::new(format!("{:.0}%", op * 100.0)).font(mono(11.0)).color(TEXT2));
            } else {
                ui.add_space(8.0);
                ui.label(RichText::new(tr("Drag over strokes to erase them")).font(f(13.0)).color(TEXT2));
            }
            ui.add_space(4.0);
        });
    }

    style_bar(ui, st, db, bi, full);
    link_card(ui, st, db, bi, media, full);
    video(ui, st, db, bi, full, nav);

    if st.tool == Tool::Connect {
        let msg = if st.connect_from.is_some() { crate::i18n::tr("Now click the item the arrow points to") } else { crate::i18n::tr("Click the item the arrow starts from") };
        floating(ui, Rect::from_min_size(pos2(full.center().x - 230.0, full.bottom() - 132.0), vec2(10.0, 10.0)), "idea-hint", |ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            for (style, tip) in [(0u8, tr("Straight")), (1, tr("Curved")), (2, tr("Elbow"))] {
                let on = st.arrow == style;
                let (r, resp) = ui.allocate_exact_size(vec2(32.0, 32.0), Sense::click());
                let h = crate::anim::flag(ui.ctx(), resp.id, on || resp.hovered(), crate::anim::FAST);
                if h > 0.01 {
                    ui.painter().rect_filled(r, cr(8), dim(if on { RAISED_HI } else { RAISED }, h));
                }
                ui.painter().text(r.center(), Align2::CENTER_CENTER, ARROW_ICONS[style as usize], f(17.0), if on { TEXT } else { TEXT2 });
                if resp.on_hover_text(tip).clicked() {
                    st.arrow = style;
                }
            }
            ui.add_space(8.0);
            let (sep, _) = ui.allocate_exact_size(vec2(1.0, 20.0), Sense::hover());
            ui.painter().rect_filled(sep, 0.0, HAIR_STRONG);
            ui.add_space(8.0);
            ui.label(RichText::new(msg).font(f(13.0)).color(TEXT2));
            ui.add_space(4.0);
        });
    }
}

fn luma(c: [u8; 3]) -> f32 {
    0.2126 * c[0] as f32 + 0.7152 * c[1] as f32 + 0.0722 * c[2] as f32
}

/// Arrow color: light on dark boards, dark on light ones.
fn link_color(b: &IdeaBoard) -> Color32 {
    match b.bg {
        Some(c) if luma(c) > 140.0 => Color32::from_rgb(0x55, 0x55, 0x5c),
        _ => TEXT2,
    }
}

/// Board fill plus its grid. The spacing doubles as you zoom out so marks stay 12 to 24 px
/// apart on screen, and the ones about to drop out fade so the switch never pops.
fn backdrop_shapes(v: &View, b: &IdeaBoard, full: Rect) -> Vec<Shape> {
    let mut out = vec![Shape::rect_filled(full, 0.0, match b.bg {
        Some(c) => Color32::from_rgb(c[0], c[1], c[2]),
        None => page_bg(),
    })];
    if b.grid == 2 {
        return out;
    }
    let light = b.bg.is_some_and(|c| luma(c) > 140.0);
    let mark = |a: f32| if light { Color32::from_black_alpha((a * 1.6) as u8) } else { Color32::from_white_alpha(a as u8) };
    let mut step_w = 24.0f32;
    while step_w * v.zoom < 12.0 {
        step_w *= 2.0;
    }
    while step_w * v.zoom >= 24.0 && step_w > 24.0 {
        step_w /= 2.0;
    }
    let step = step_w * v.zoom;
    let fine = ((step - 12.0) / 12.0).clamp(0.0, 1.0);
    let w0 = v.to_world(full.min);
    let w1 = v.to_world(full.max);
    let ix0 = (w0.x / step_w).floor() as i64;
    let iy0 = (w0.y / step_w).floor() as i64;
    let ix1 = (w1.x / step_w).ceil() as i64;
    let iy1 = (w1.y / step_w).ceil() as i64;
    if b.grid == 1 {
        // lines every other step read calmer than a full mesh
        let strong = mark(14.0);
        let faint = mark(14.0 * fine * 0.6);
        for ix in ix0..=ix1 {
            let c = if ix.rem_euclid(2) == 0 { strong } else { faint };
            if c.a() > 0 {
                let x = v.to_screen(pos2(ix as f32 * step_w, 0.0)).x;
                out.push(Shape::line_segment([pos2(x, full.top()), pos2(x, full.bottom())], Stroke::new(1.0, c)));
            }
        }
        for iy in iy0..=iy1 {
            let c = if iy.rem_euclid(2) == 0 { strong } else { faint };
            if c.a() > 0 {
                let y = v.to_screen(pos2(0.0, iy as f32 * step_w)).y;
                out.push(Shape::line_segment([pos2(full.left(), y), pos2(full.right(), y)], Stroke::new(1.0, c)));
            }
        }
        return out;
    }
    let strong = mark(20.0);
    let faint = mark(20.0 * fine);
    for iy in iy0..=iy1 {
        for ix in ix0..=ix1 {
            let coarse = ix.rem_euclid(2) == 0 && iy.rem_euclid(2) == 0;
            let c = if coarse { strong } else { faint };
            if c.a() == 0 {
                continue;
            }
            out.push(Shape::circle_filled(v.to_screen(pos2(ix as f32 * step_w, iy as f32 * step_w)), 1.0, c));
        }
    }
    out
}

/// Pen color, lighter for the highlighter.
fn pen_color(ink: [u8; 4], highlighter: bool) -> Color32 {
    let a = if highlighter { (ink[3] as f32 * 0.4) as u8 } else { ink[3] };
    Color32::from_rgba_unmultiplied(ink[0], ink[1], ink[2], a)
}

/// A stroke on screen: a line with round ends, or a dot.
fn paint_stroke(pa: &egui::Painter, pts: &[Pos2], width: f32, color: Color32) {
    let w = width.max(0.6);
    match pts.len() {
        0 => {}
        1 => {
            pa.circle_filled(pts[0], w / 2.0, color);
        }
        _ => {
            pa.add(Shape::line(pts.to_vec(), Stroke::new(w, color)));
            if color.a() == 255 {
                pa.circle_filled(pts[0], w / 2.0, color);
                pa.circle_filled(pts[pts.len() - 1], w / 2.0, color);
            }
        }
    }
}

/// A drawing's points on screen, following its current size and turn.
fn stroke_points(v: &View, it: &Item) -> Vec<Pos2> {
    let r = v.rect(it);
    let sx = r.width() / it.base[0].max(1.0);
    let sy = r.height() / it.base[1].max(1.0);
    let ang = it.rot.to_radians();
    it.pts.iter().map(|p| rotp(r.center(), pos2(r.left() + p[0] * sx, r.top() + p[1] * sy), ang)).collect()
}

fn seg_dist(p: Pos2, a: Pos2, b: Pos2) -> f32 {
    let ab = b - a;
    let t = if ab.length_sq() > 0.0 { ((p - a).dot(ab) / ab.length_sq()).clamp(0.0, 1.0) } else { 0.0 };
    (a + ab * t).distance(p)
}

/// Turn `p` around `c` by `ang` radians.
fn rotp(c: Pos2, p: Pos2, ang: f32) -> Pos2 {
    if ang == 0.0 {
        return p;
    }
    let d = p - c;
    let (s, co) = ang.sin_cos();
    c + vec2(d.x * co - d.y * s, d.x * s + d.y * co)
}

/// Outline of a rounded rect turned around its center.
fn turned(r: Rect, radius: f32, ang: f32) -> Vec<Pos2> {
    let rad = radius.min(r.width() / 2.0).min(r.height() / 2.0).max(0.0);
    let mut pts = vec![];
    let corners = [(r.right_bottom(), 0.0f32), (r.left_bottom(), 90.0), (r.left_top(), 180.0), (r.right_top(), 270.0)];
    let sign = [vec2(-1.0, -1.0), vec2(1.0, -1.0), vec2(1.0, 1.0), vec2(-1.0, 1.0)];
    for (k, (p, start)) in corners.iter().enumerate() {
        if rad < 0.5 {
            pts.push(*p);
            continue;
        }
        let cc = *p + sign[k] * rad;
        for i in 0..=5 {
            let a = (start + i as f32 * 18.0).to_radians();
            pts.push(cc + vec2(a.cos(), a.sin()) * rad);
        }
    }
    pts.into_iter().map(|q| rotp(r.center(), q, ang)).collect()
}

fn outline(pa: &egui::Painter, r: Rect, rot: f32, stroke: Stroke) {
    if rot == 0.0 {
        pa.rect_stroke(r.expand(3.0), cr(8), stroke, StrokeKind::Outside);
    } else {
        pa.add(Shape::closed_line(turned(r.expand(3.0), 8.0, rot.to_radians()), stroke));
    }
}

fn draw_link(pa: &egui::Painter, path: &[Pos2], l: &Link, hot: bool, base: Color32) {
    let base = l.color.map(|c| Color32::from_rgb(c[0], c[1], c[2])).unwrap_or(base);
    let col = if hot { TEXT } else { base };
    let w = if l.width > 0.0 { l.width } else { 1.5 };
    let stroke = Stroke::new(if hot { w + 0.5 } else { w }, col);
    if l.dashed {
        pa.extend(Shape::dashed_line(path, stroke, 8.0 + w * 2.0, 5.0 + w));
    } else {
        pa.add(Shape::line(path.to_vec(), stroke));
    }
    let s = 7.5 + w * 1.5;
    let head = |tip: Pos2, back: Option<&Pos2>| {
        let back = back.copied().unwrap_or(tip - vec2(1.0, 0.0));
        let dir = (tip - back).normalized();
        let nn = vec2(-dir.y, dir.x);
        pa.add(Shape::convex_polygon(vec![tip, tip - dir * s + nn * s * 0.5, tip - dir * s - nn * s * 0.5], col, Stroke::NONE));
    };
    let n = path.len();
    if l.heads != 2 {
        head(path[n - 1], path.iter().rev().skip(1).find(|q| q.distance(path[n - 1]) > 2.0));
    }
    if l.heads == 1 {
        head(path[0], path.iter().skip(1).find(|q| q.distance(path[0]) > 2.0));
    }
}

/// How an item looks once its own style is laid over its kind's defaults.
#[derive(Clone, Copy)]
struct Look {
    size: f32,
    bold: bool,
    italic: bool,
    underline: bool,
    align: egui::Align,
    text: Color32,
    fill: Color32,
    line: Color32,
    line_w: f32,
    round: f32,
    alpha: f32,
}

fn rgba(c: [u8; 4]) -> Color32 {
    Color32::from_rgba_unmultiplied(c[0], c[1], c[2], c[3])
}

/// The kind's own size, weight and alignment, before the item's style.
fn kind_text(kind: ItemKind) -> (f32, bool, egui::Align) {
    match kind {
        ItemKind::Sticky => (17.0, false, egui::Align::Min),
        ItemKind::Text => (26.0, true, egui::Align::Min),
        ItemKind::Section => (14.0, true, egui::Align::Min),
        _ => (16.0, false, egui::Align::Center),
    }
}

fn look(it: &Item, light: bool) -> Look {
    let ink = if light { Color32::from_rgb(0x1e, 0x1e, 0x22) } else { TEXT };
    let col = clip(it.color);
    let (size, bold, align) = kind_text(it.kind);
    let (text, fill, line, line_w, round) = match it.kind {
        ItemKind::Sticky => (Color32::from_rgb(28, 24, 20), sticky_fill(it.color), col, 0.0, 6.0),
        ItemKind::Text => (ink, Color32::TRANSPARENT, col, 0.0, 6.0),
        ItemKind::Rect | ItemKind::Ellipse => (ink, dim(col, 0.18), col, 2.0, 10.0),
        ItemKind::Section => (
            TEXT2,
            if light { Color32::from_black_alpha(8) } else { Color32::from_white_alpha(4) },
            if light { Color32::from_black_alpha(40) } else { HAIR_STRONG },
            1.0,
            12.0,
        ),
        ItemKind::Image => (ink, Color32::TRANSPARENT, col, 0.0, 6.0),
        ItemKind::Draw => (ink, Color32::TRANSPARENT, Color32::TRANSPARENT, 0.0, 0.0),
    };
    Look {
        size: if it.font > 0.0 { it.font } else { size },
        bold: match it.weight {
            1 => false,
            2 => true,
            _ => bold,
        },
        italic: it.italic,
        underline: it.underline,
        align: match it.align {
            1 => egui::Align::Min,
            2 => egui::Align::Center,
            3 => egui::Align::Max,
            _ => align,
        },
        text: it.text_color.map(rgba).unwrap_or(text),
        fill: it.fill.map(rgba).unwrap_or(fill),
        line: it.line.map(rgba).unwrap_or(line),
        line_w: it.line_w.unwrap_or(line_w),
        round: it.round.unwrap_or(round),
        alpha: (1.0 - it.fade).clamp(0.0, 1.0),
    }
}

fn crf(v: f32) -> egui::CornerRadius {
    egui::CornerRadius::same(v.round().clamp(0.0, 255.0) as u8)
}

/// Web addresses in an item's text, or the item's own link over all of it, and the blue they show in.
struct Linky {
    urls: Vec<(std::ops::Range<usize>, String)>,
    all: bool,
    color: Color32,
}

fn linky(it: &Item, lk: &Look, light: bool) -> Linky {
    let all = !it.link.is_empty();
    let urls = if all { vec![] } else { crate::links::find(&it.text) };
    let on_light = if lk.fill.a() > 160 { luma([lk.fill.r(), lk.fill.g(), lk.fill.b()]) > 140.0 } else { light };
    Linky { urls, all, color: if on_light { Color32::from_rgb(0x1a, 0x5f, 0xd0) } else { Color32::from_rgb(0x6c, 0xa8, 0xff) } }
}

/// Text laid out with the item's look: size, weight, slant, underline and alignment. Links are blue and underlined.
fn text_job(text: String, lk: &Look, size: f32, width: f32, color: Color32, ly: Option<&Linky>) -> egui::text::LayoutJob {
    let font = if lk.bold { fm(size) } else { f(size) };
    let fmt = |c: Color32, under: bool| egui::TextFormat {
        font_id: font.clone(),
        color: c,
        italics: lk.italic,
        underline: if under { Stroke::new((size / 14.0).max(1.0), c) } else { Stroke::NONE },
        ..Default::default()
    };
    let mut job = egui::text::LayoutJob::default();
    let lc = ly.map(|l| l.color.gamma_multiply(color.a() as f32 / 255.0)).unwrap_or(color);
    match ly {
        Some(l) if l.all => job.append(&text, 0.0, fmt(lc, true)),
        Some(l) if !l.urls.is_empty() => {
            let chars: Vec<char> = text.chars().collect();
            let mut at = 0;
            for (rg, _) in &l.urls {
                if rg.start > at {
                    job.append(&chars[at..rg.start].iter().collect::<String>(), 0.0, fmt(color, lk.underline));
                }
                job.append(&chars[rg.clone()].iter().collect::<String>(), 0.0, fmt(lc, true));
                at = rg.end;
            }
            if at < chars.len() {
                job.append(&chars[at..].iter().collect::<String>(), 0.0, fmt(color, lk.underline));
            }
        }
        _ => job.append(&text, 0.0, fmt(color, lk.underline)),
    }
    job.wrap.max_width = width.max(4.0);
    job.halign = lk.align;
    job
}

/// The address under the pointer in an item's text, if any.
fn link_at(pa: &egui::Painter, it: &Item, v: &View, light: bool, p: Pos2) -> Option<String> {
    if !matches!(it.kind, ItemKind::Sticky | ItemKind::Text | ItemKind::Rect | ItemKind::Ellipse) || it.text.is_empty() || it.rot != 0.0 {
        return None;
    }
    let lk = look(it, light);
    let ly = linky(it, &lk, light);
    if ly.urls.is_empty() && !ly.all {
        return None;
    }
    let z = v.zoom;
    let r = v.rect(it);
    let (inner, middle) = match it.kind {
        ItemKind::Sticky => (r.shrink(16.0 * z), false),
        ItemKind::Text => (r, false),
        _ => (r.shrink(12.0 * z), true),
    };
    let g = pa.layout_job(text_job(it.text.clone(), &lk, (lk.size * z).max(4.0), inner.width(), lk.text, Some(&ly)));
    let pos = text_pos(inner, lk.align, g.size().y, middle);
    let local = p - pos;
    if !g.rows.iter().any(|row| row.rect.expand(2.0).contains(local.to_pos2())) {
        return None;
    }
    if ly.all {
        return Some(it.link.clone());
    }
    let idx = g.cursor_from_pos(local).ccursor.index;
    ly.urls.iter().find(|(rg, _)| (rg.start <= idx && idx < rg.end) || (idx == rg.end && idx > rg.start)).map(|(_, u)| u.clone())
}

fn play_radius(z: f32) -> f32 {
    (26.0 * z).clamp(14.0, 40.0)
}

fn play_badge(pa: &egui::Painter, c: Pos2, rad: f32) {
    pa.circle_filled(c, rad, Color32::from_black_alpha(170));
    let t = rad * 0.42;
    pa.add(Shape::convex_polygon(vec![c + vec2(-t * 0.7, -t), c + vec2(t * 1.1, 0.0), c + vec2(-t * 0.7, t)], Color32::WHITE, Stroke::NONE));
}

/// Where a laid-out text goes inside `inner`: its alignment picks the x, and shapes center it on y.
fn text_pos(inner: Rect, align: egui::Align, h: f32, middle: bool) -> Pos2 {
    let x = match align {
        egui::Align::Min => inner.left(),
        egui::Align::Center => inner.center().x,
        egui::Align::Max => inner.right(),
    };
    pos2(x, if middle { inner.center().y - h / 2.0 } else { inner.top() })
}

/// Paint items in order. Turned items rotate around their center; images can be mirrored.
fn draw_items(pa: &egui::Painter, ctx: &egui::Context, v: &View, order: &[&Item], media: &mut Media, full: Rect, editing_id: Option<u64>, animate: bool, light: bool) {
    for it in order {
        let r = v.rect(it);
        let ang = if it.kind == ItemKind::Section { 0.0 } else { it.rot.to_radians() };
        let reach = if ang != 0.0 { Rect::from_center_size(r.center(), vec2(r.size().length(), r.size().length())) } else { r };
        if !reach.intersects(full) {
            continue;
        }
        let pop = if animate { crate::anim::value_from(ctx, egui::Id::new(("item-in", it.id)), 0.0, 1.0, crate::anim::MED) } else { 1.0 };
        let r = Rect::from_center_size(r.center(), r.size() * (0.92 + 0.08 * pop));
        let c = r.center();
        let z = v.zoom;
        let editing = editing_id == Some(it.id);
        let lk = look(it, light);
        let a = lk.alpha;
        let (fill, line, text) = (lk.fill.gamma_multiply(a), lk.line.gamma_multiply(a), lk.text.gamma_multiply(a));
        let lw = if lk.line_w > 0.0 { (lk.line_w * z).max(0.75) } else { 0.0 };
        let round = lk.round * z;
        let text_at = |pos: Pos2, g: std::sync::Arc<egui::Galley>| {
            if ang == 0.0 {
                pa.galley(pos, g, Color32::WHITE);
            } else {
                pa.add(egui::epaint::TextShape::new(rotp(c, pos, ang), g, Color32::WHITE).with_angle(ang));
            }
        };
        // a box with the item's fill, border and corners, turned with the item
        let boxed = |rr: Rect, fill: Color32| {
            if ang == 0.0 {
                pa.rect_filled(rr, crf(round), fill);
                if lw > 0.0 {
                    pa.rect_stroke(rr, crf(round), Stroke::new(lw, line), StrokeKind::Inside);
                }
            } else {
                let pts = turned(rr.shrink(lw / 2.0), round, ang);
                pa.add(Shape::convex_polygon(pts.clone(), fill, Stroke::NONE));
                if lw > 0.0 {
                    pa.add(Shape::closed_line(pts, Stroke::new(lw, line)));
                }
            }
        };
        match it.kind {
            ItemKind::Section => {
                pa.rect_filled(r, crf(round), fill);
                if lw > 0.0 {
                    pa.rect_stroke(r, crf(round), Stroke::new(lw, line), StrokeKind::Inside);
                }
                if !editing {
                    let label = if it.text.is_empty() { crate::i18n::tr("Section").to_string() } else { it.text.clone() };
                    let tl = Look { align: egui::Align::Min, ..lk };
                    let g = pa.layout_job(text_job(label, &tl, (lk.size * z).clamp(9.0, 60.0), f32::INFINITY, text, None));
                    let tag = Rect::from_min_size(r.min + vec2(0.0, -g.size().y - 10.0), g.size() + vec2(16.0, 8.0));
                    pa.rect_filled(tag, cr(6), RAISED.gamma_multiply(a));
                    pa.galley(tag.min + vec2(8.0, 4.0), g, Color32::WHITE);
                }
            }
            ItemKind::Sticky => {
                let shadow = Color32::from_black_alpha(70).gamma_multiply(a * (lk.fill.a() as f32 / 255.0));
                if ang == 0.0 {
                    pa.rect_filled(r.translate(vec2(0.0, 4.0 * z)), crf(round), shadow);
                } else {
                    let sh: Vec<Pos2> = turned(r, round, ang).into_iter().map(|p| p + vec2(0.0, 4.0 * z)).collect();
                    pa.add(Shape::convex_polygon(sh, shadow, Stroke::NONE));
                }
                boxed(r, fill);
                if !editing {
                    let inner = r.shrink(16.0 * z);
                    let g = pa.layout_job(text_job(it.text.clone(), &lk, (lk.size * z).max(4.0), inner.width(), text, Some(&linky(it, &lk, light))));
                    let pos = text_pos(inner, lk.align, g.size().y, false);
                    if ang == 0.0 {
                        pa.with_clip_rect(r.intersect(full)).galley(pos, g, Color32::WHITE);
                    } else {
                        text_at(pos, g);
                    }
                }
            }
            ItemKind::Text => {
                if fill.a() > 0 || lw > 0.0 {
                    boxed(r, fill);
                }
                if !editing {
                    let empty = it.text.is_empty();
                    let s = if empty { crate::i18n::tr("Text").to_string() } else { it.text.clone() };
                    let g = pa.layout_job(text_job(s, &lk, (lk.size * z).max(4.0), r.width(), if empty { MUTED.gamma_multiply(a) } else { text }, (!empty).then(|| linky(it, &lk, light)).as_ref()));
                    text_at(text_pos(r, lk.align, g.size().y, false), g);
                }
            }
            ItemKind::Rect | ItemKind::Ellipse => {
                if it.kind == ItemKind::Rect {
                    boxed(r, fill);
                } else if ang == 0.0 {
                    pa.add(Shape::ellipse_filled(r.center(), r.size() / 2.0, fill));
                    if lw > 0.0 {
                        pa.add(Shape::ellipse_stroke(r.center(), (r.size() - Vec2::splat(lw)) / 2.0, Stroke::new(lw, line)));
                    }
                } else {
                    let pts: Vec<Pos2> = (0..64)
                        .map(|i| {
                            let t = i as f32 / 64.0 * std::f32::consts::TAU;
                            rotp(c, c + vec2(t.cos() * (r.width() - lw) / 2.0, t.sin() * (r.height() - lw) / 2.0), ang)
                        })
                        .collect();
                    pa.add(Shape::convex_polygon(pts.clone(), fill, Stroke::NONE));
                    if lw > 0.0 {
                        pa.add(Shape::closed_line(pts, Stroke::new(lw, line)));
                    }
                }
                if !editing && !it.text.is_empty() {
                    let inner = r.shrink(12.0 * z);
                    let g = pa.layout_job(text_job(it.text.clone(), &lk, (lk.size * z).max(4.0), inner.width(), text, Some(&linky(it, &lk, light))));
                    let pos = text_pos(inner, lk.align, g.size().y, true);
                    if ang == 0.0 {
                        pa.with_clip_rect(r.intersect(full)).galley(pos, g, Color32::WHITE);
                    } else {
                        text_at(pos, g);
                    }
                }
            }
            ItemKind::Draw => {
                let pts = stroke_points(v, it);
                let k = (r.width() / it.base[0].max(1.0) + r.height() / it.base[1].max(1.0)) / 2.0;
                paint_stroke(pa, &pts, it.stroke * k, Color32::from_rgba_unmultiplied(it.ink[0], it.ink[1], it.ink[2], it.ink[3]).gamma_multiply(a));
            }
            ItemKind::Image if !it.video.is_empty() => {
                // a YouTube video: its picture with a play button; it plays on top when started
                let tint = Color32::WHITE.gamma_multiply(a);
                match crate::links::youtube_thumb(ctx, &it.video).and_then(|p| media.texture_path(ctx, &p)) {
                    Some(tex) => {
                        let (_, uv) = fit_rect(r, tex.size_vec2(), true);
                        pa.add(Shape::Rect(egui::epaint::RectShape::filled(r, crf(round), tint).with_texture(tex.id(), uv)));
                    }
                    None => {
                        pa.rect_filled(r, crf(round), Color32::from_rgb(20, 20, 22).gamma_multiply(a));
                    }
                }
                if lw > 0.0 {
                    pa.rect_stroke(r, crf(round), Stroke::new(lw, line), StrokeKind::Inside);
                }
                let title = crate::links::preview(ctx, &it.video).title;
                if !title.is_empty() && r.height() > 90.0 {
                    let band = Rect::from_min_max(pos2(r.left(), r.bottom() - (30.0 * z).clamp(22.0, 44.0)), r.right_bottom());
                    pa.rect_filled(band, egui::CornerRadius { nw: 0, ne: 0, sw: crf(round).sw, se: crf(round).se }, Color32::from_black_alpha(150));
                    let g = pa.layout_no_wrap(title, f((13.0 * z).clamp(10.0, 18.0)), Color32::WHITE);
                    pa.with_clip_rect(band.shrink2(vec2(10.0, 0.0))).galley(pos2(band.left() + 10.0, band.center().y - g.size().y / 2.0), g, Color32::WHITE);
                }
                play_badge(pa, c, play_radius(z));
            }
            ItemKind::Image => {
                let tint = Color32::WHITE.gamma_multiply(a);
                if let Some(tex) = it.image.as_ref().and_then(|n| media.for_size(ctx, n, r.width().max(r.height()))) {
                    let (dst, uv) = image_uv(it, r, tex.size_vec2());
                    if ang == 0.0 && !it.flip_x && !it.flip_y {
                        pa.add(Shape::Rect(egui::epaint::RectShape::filled(dst, crf(round), tint).with_texture(tex.id(), uv)));
                        if lw > 0.0 {
                            pa.rect_stroke(dst, crf(round), Stroke::new(lw, line), StrokeKind::Inside);
                        }
                    } else {
                        let (u0, u1) = if it.flip_x { (uv.max.x, uv.min.x) } else { (uv.min.x, uv.max.x) };
                        let (v0, v1) = if it.flip_y { (uv.max.y, uv.min.y) } else { (uv.min.y, uv.max.y) };
                        let mut mesh = egui::Mesh::with_texture(tex.id());
                        for (p, t) in [(dst.left_top(), pos2(u0, v0)), (dst.right_top(), pos2(u1, v0)), (dst.right_bottom(), pos2(u1, v1)), (dst.left_bottom(), pos2(u0, v1))] {
                            mesh.vertices.push(egui::epaint::Vertex { pos: rotp(c, p, ang), uv: t, color: tint });
                        }
                        mesh.add_triangle(0, 1, 2);
                        mesh.add_triangle(0, 2, 3);
                        pa.add(Shape::mesh(mesh));
                        if lw > 0.0 {
                            pa.add(Shape::closed_line(turned(dst, 0.0, ang), Stroke::new(lw, line)));
                        }
                    }
                } else if ang == 0.0 {
                    pa.rect_filled(r, crf(round), RAISED.gamma_multiply(a));
                } else {
                    pa.add(Shape::convex_polygon(turned(r, round, ang), RAISED.gamma_multiply(a), Stroke::NONE));
                }
            }
        }
    }
}

/// A read-only view of a board, for reference windows.
pub fn paint_board(ui: &Ui, rect: Rect, b: &IdeaBoard, media: &mut Media, zoom: f32, pan: [f32; 2]) {
    let pa = ui.painter_at(rect);
    let v = View { center: rect.center(), pan: Vec2::from(pan), zoom };
    pa.extend(backdrop_shapes(&v, b, rect));
    let mut order: Vec<&Item> = b.items.iter().filter(|i| i.kind == ItemKind::Section).collect();
    order.extend(b.items.iter().filter(|i| i.kind != ItemKind::Section));
    draw_items(&pa, ui.ctx(), &v, &order, media, rect, None, false, b.bg.is_some_and(|c| luma(c) > 140.0));
    for l in &b.links {
        let (Some(a), Some(bb)) = (b.items.iter().find(|i| i.id == l.from), b.items.iter().find(|i| i.id == l.to)) else { continue };
        draw_link(&pa, &link_path(v.rect(a), v.rect(bb), l.style), l, false, link_color(b));
    }
}

/// Zoom and pan that fit every item into `area`.
pub fn fit_view(b: &IdeaBoard, area: Rect) -> (f32, [f32; 2]) {
    let mut t = b.clone();
    fit(&mut t, area);
    (t.zoom, t.pan)
}

fn fit(b: &mut IdeaBoard, full: Rect) {
    if b.items.is_empty() {
        b.pan = [0.0, 0.0];
        b.zoom = 1.0;
        return;
    }
    let mut r = Rect::NOTHING;
    for it in &b.items {
        r = r.union(Rect::from_min_size(pos2(it.x, it.y), vec2(it.w, it.h)));
    }
    let r = r.expand(80.0);
    b.zoom = (full.width() / r.width()).min(full.height() / r.height()).clamp(0.15, 2.0);
    b.pan = [-r.center().x, -r.center().y];
}
