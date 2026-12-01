//! Idea board: an endless canvas for stickies, text, shapes, sections, images and arrows.
//! Wheel pans, Ctrl+wheel zooms, hold Space or the middle button and drag to move around.
//! Dragging empty space draws a selection box.

use crate::Nav;
use crate::data::{Db, IdeaBoard, Item, ItemKind, Link};
use crate::i18n::{fmt, tr};
use crate::pages::gallery::{self, Action, Card, Gallery, Template, back_button};
use crate::media::{Media, fit_rect};
use crate::theme::*;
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
}

#[derive(Clone, Copy, PartialEq)]
enum DragKind {
    Move,
    Resize,
}

#[derive(Clone)]
struct Drag {
    kind: DragKind,
    start: Pos2,
    /// item id with its original rect; a section carries its children along
    items: Vec<(u64, [f32; 4])>,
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
}

impl Default for State {
    fn default() -> Self {
        Self { gallery: Gallery::default(), current: None, tool: Tool::Select, color: 2, selected: None, editing: None, drag: None, connect_from: None, copied: None, creating: None, zoom_to: None, confirm_delete: false, picked: vec![], marquee: None, arrow: 0, menu_at: Pos2::ZERO, link_hit: None }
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

pub fn show(ui: &mut Ui, st: &mut State, db: &mut Db, media: &mut Media, _nav: &mut Nav) {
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
    overlay(ui, st, db, bi, media, full);
    ui.allocate_rect(full, Sense::hover());
}

fn template_board(db: &mut Db, key: &str) -> u64 {
    let id = db.id();
    let mut b = IdeaBoard { id, name: tr("Untitled board").into(), ..Default::default() };
    let mut push = |db: &mut Db, b: &mut IdeaBoard, kind: ItemKind, x: f32, y: f32, w: f32, h: f32, color: u8, text: &str| {
        let iid = db.id();
        b.items.push(Item { id: iid, kind, x, y, w, h, color, text: text.into(), image: None });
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
        .map(|b| Card { id: b.id, title: b.name.clone(), project: b.project_id, updated: b.updated, meta: fmt(tr("{} items"), &[&b.items.len()]) })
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
            ItemKind::Image => {
                if let Some(tex) = it.image.as_ref().and_then(|n| media.texture(ui.ctx(), n)) {
                    let (dst, uv) = fit_rect(ir, tex.size_vec2(), true);
                    pa.add(Shape::Rect(egui::epaint::RectShape::filled(dst, cr(2), Color32::WHITE).with_texture(tex.id(), uv)));
                } else {
                    pa.rect_filled(ir, cr(2), RAISED);
                }
            }
        }
    }
}

struct View {
    center: Pos2,
    pan: Vec2,
    zoom: f32,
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
    pa.rect_filled(full, 0.0, page_bg());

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
        if bg.drag_started_by(egui::PointerButton::Primary) && st.tool == Tool::Select && !space {
            if let Some(p) = bg.interact_pointer_pos() {
                let v = View { center: full.center(), pan: Vec2::from(b.pan), zoom: b.zoom };
                st.marquee = Some(v.to_world(p));
            }
        }
    }
    let b = &db.boards[bi];
    let v = View { center: full.center(), pan: Vec2::from(b.pan), zoom: b.zoom };

    // dot grid: the spacing doubles as you zoom out, so dots stay 12 to 24 px apart on screen.
    // Dots that are about to drop out fade, so the switch never pops.
    {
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
        let strong = Color32::from_white_alpha(20);
        let faint = Color32::from_white_alpha((20.0 * fine) as u8);
        for iy in iy0..=iy1 {
            for ix in ix0..=ix1 {
                let coarse = ix.rem_euclid(2) == 0 && iy.rem_euclid(2) == 0;
                let c = if coarse { strong } else { faint };
                if c.a() == 0 {
                    continue;
                }
                pa.circle_filled(v.to_screen(pos2(ix as f32 * step_w, iy as f32 * step_w)), 1.0, c);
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
            let make = |kind: ItemKind, text: &str, color: u8| Item { id: 0, kind, x: area.left(), y: area.top(), w: area.width(), h: area.height(), color, text: text.into(), image: None };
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
                let size = media.texture(ui.ctx(), &name).map(|t| t.size_vec2()).unwrap_or(vec2(400.0, 300.0));
                let s = (360.0 / size.x).min(360.0 / size.y);
                let id = db.id();
                db.boards[bi].items.push(Item { id, kind: ItemKind::Image, x: at.x - size.x * s / 2.0, y: at.y - size.y * s / 2.0, w: size.x * s, h: size.y * s, image: Some(name), ..Default::default() });
                st.selected = Some(id);
                crate::overlay::notify(ui.ctx(), ph::CLIPBOARD, crate::i18n::tr("Image pasted"));
            }
            Some(crate::clip::Pasted::Text(t)) => {
                let id = db.id();
                let (kind, w, h) = if t.chars().count() <= 160 { (ItemKind::Sticky, 200.0, 200.0) } else { (ItemKind::Text, 480.0, 48.0) };
                db.boards[bi].items.push(Item { id, kind, x: at.x - w / 2.0, y: at.y - h / 2.0, w, h, color: st.color, text: t, image: None });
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
                let size = media.texture(ui.ctx(), &name).map(|t| t.size_vec2()).unwrap_or(vec2(400.0, 300.0));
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
            let it = Item { id, kind, x: at.x - w / 2.0, y: at.y - h / 2.0, w, h, color, text: text.into(), image: None };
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

    for it in &order {
        let r = v.rect(it);
        if !r.intersects(full) {
            continue;
        }
        let pop = crate::anim::value_from(ui.ctx(), egui::Id::new(("item-in", it.id)), 0.0, 1.0, crate::anim::MED);
        let r = Rect::from_center_size(r.center(), r.size() * (0.92 + 0.08 * pop));
        let z = v.zoom;
        let editing = st.editing == Some(it.id);
        match it.kind {
            ItemKind::Section => {
                pa.rect_filled(r, cr(12), Color32::from_white_alpha(4));
                pa.rect_stroke(r, cr(12), Stroke::new(1.0, HAIR_STRONG), StrokeKind::Inside);
                if !editing {
                    let g = pa.layout_no_wrap(if it.text.is_empty() { crate::i18n::tr("Section").into() } else { it.text.clone() }, fm((14.0 * z).clamp(9.0, 40.0)), TEXT2);
                    let tag = Rect::from_min_size(r.min + vec2(0.0, -g.size().y - 10.0), g.size() + vec2(16.0, 8.0));
                    pa.rect_filled(tag, cr(6), RAISED);
                    pa.galley(tag.min + vec2(8.0, 4.0), g, TEXT2);
                }
            }
            ItemKind::Sticky => {
                pa.rect_filled(r.translate(vec2(0.0, 4.0 * z)), cr(6), Color32::from_black_alpha(70));
                pa.rect_filled(r, cr(6), sticky_fill(it.color));
                if !editing {
                    let g = pa.layout(it.text.clone(), f((17.0 * z).max(4.0)), Color32::from_rgb(28, 24, 20), (r.width() - 32.0 * z).max(4.0));
                    pa.with_clip_rect(r.intersect(full)).galley(r.min + vec2(16.0, 16.0) * z, g, TEXT);
                }
            }
            ItemKind::Text => {
                if !editing {
                    let text = if it.text.is_empty() { crate::i18n::tr("Text").to_string() } else { it.text.clone() };
                    let g = pa.layout(text, fm((26.0 * z).max(4.0)), if it.text.is_empty() { MUTED } else { TEXT }, r.width().max(4.0));
                    pa.galley(r.min, g, TEXT);
                }
            }
            ItemKind::Rect | ItemKind::Ellipse => {
                let c = clip(it.color);
                if it.kind == ItemKind::Rect {
                    pa.rect_filled(r, cr(10), dim(c, 0.18));
                    pa.rect_stroke(r, cr(10), Stroke::new(2.0, c), StrokeKind::Inside);
                } else {
                    pa.add(Shape::ellipse_filled(r.center(), r.size() / 2.0, dim(c, 0.18)));
                    pa.add(Shape::ellipse_stroke(r.center(), r.size() / 2.0, Stroke::new(2.0, c)));
                }
                if !editing && !it.text.is_empty() {
                    let mut job = egui::text::LayoutJob::simple(it.text.clone(), f((16.0 * z).max(4.0)), TEXT, (r.width() - 24.0 * z).max(4.0));
                    job.halign = egui::Align::Center;
                    let g = pa.layout_job(job);
                    pa.galley(pos2(r.center().x, r.center().y - g.size().y / 2.0), g, TEXT);
                }
            }
            ItemKind::Image => {
                if let Some(tex) = it.image.as_ref().and_then(|n| media.texture(ui.ctx(), n)) {
                    let (dst, uv) = fit_rect(r, tex.size_vec2(), true);
                    pa.add(Shape::Rect(egui::epaint::RectShape::filled(dst, cr(6), Color32::WHITE).with_texture(tex.id(), uv)));
                } else {
                    pa.rect_filled(r, cr(6), RAISED);
                }
            }
        }
    }

    // connectors
    let right_click = ui.ctx().input(|i| i.pointer.secondary_clicked());
    let ptr = ui.ctx().input(|i| i.pointer.hover_pos());
    for (k, l) in links.iter().enumerate() {
        let (Some(a), Some(bb)) = (items.iter().find(|i| i.id == l.from), items.iter().find(|i| i.id == l.to)) else { continue };
        let path = link_path(v.rect(a), v.rect(bb), l.style);
        let hot = ptr.is_some_and(|p| dist_to_path(p, &path) < 8.0) && st.tool == Tool::Select;
        let col = if hot { TEXT } else { TEXT2 };
        let stroke = Stroke::new(if hot { 2.0 } else { 1.5 }, col);
        if l.dashed {
            pa.extend(Shape::dashed_line(&path, stroke, 8.0, 5.0));
        } else {
            pa.add(Shape::line(path.clone(), stroke));
        }
        let n = path.len();
        let p1 = path[n - 1];
        let back = path.iter().rev().skip(1).find(|q| q.distance(p1) > 2.0).copied().unwrap_or(path[0]);
        let dir = (p1 - back).normalized();
        let nn = vec2(-dir.y, dir.x);
        let s = 9.0;
        pa.add(Shape::convex_polygon(vec![p1, p1 - dir * s + nn * s * 0.5, p1 - dir * s - nn * s * 0.5], col, Stroke::NONE));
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
            if crate::menu::item(m, ph::ARROWS_LEFT_RIGHT, tr("Reverse direction")) {
                std::mem::swap(&mut lk.from, &mut lk.to);
            }
            crate::menu::separator(m);
            if crate::menu::danger(m, ph::TRASH, tr("Delete arrow")) {
                db.boards[bi].links.retain(|x| !(x.from == from && x.to == to));
            }
        });
    }

    // interaction per item; later items win
    let mut select: Option<(u64, bool)> = None;
    for it in &order {
        let r = v.rect(it);
        if !r.intersects(full) {
            continue;
        }
        // sections are grabbed by their title tag or their border area
        let hit = if it.kind == ItemKind::Section { Rect::from_min_size(r.min - vec2(0.0, 32.0), vec2(r.width().min(220.0), 32.0)) } else { r };
        let resp = ui.interact(hit, ui.id().with(("it", it.id)), Sense::click_and_drag());
        if resp.clicked() || resp.drag_started() {
            if st.tool == Tool::Connect {
                if let Some(from) = st.connect_from {
                    if from != it.id {
                        let b = &mut db.boards[bi];
                        if !b.links.iter().any(|l| (l.from == from && l.to == it.id) || (l.to == from && l.from == it.id)) {
                            b.links.push(Link { from, to: it.id, style: st.arrow, dashed: false });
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
                st.drag = Some(Drag { kind: DragKind::Move, start: v.to_world(p), items: moving });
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
                    }
                    st.color = c.min(5);
                }
                crate::menu::separator(m);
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
                pa.rect_stroke(v.rect(i).expand(3.0), cr(8), Stroke::new(1.5, accent()), StrokeKind::Outside);
            }
        }
    }
    if let Some(sel) = st.selected.filter(|_| st.picked.len() <= 1).and_then(|id| items.iter().find(|i| i.id == id)) {
        let r = v.rect(sel);
        pa.rect_stroke(r.expand(3.0), cr(8), Stroke::new(1.5, accent()), StrokeKind::Outside);
        let hr = Rect::from_center_size(r.right_bottom() + vec2(3.0, 3.0), vec2(10.0, 10.0));
        let resp = ui.interact(hr.expand(3.0), ui.id().with(("rs", sel.id)), Sense::drag());
        pa.rect(hr, cr(2), Color32::WHITE, Stroke::new(1.0, accent()), StrokeKind::Inside);
        if resp.hovered() || resp.dragged() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeNwSe);
        }
        if resp.drag_started() {
            if let Some(p) = resp.interact_pointer_pos() {
                st.drag = Some(Drag { kind: DragKind::Resize, start: v.to_world(p), items: vec![(sel.id, [sel.x, sel.y, sel.w, sel.h])] });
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
            let delta = w - d.start;
            let b = &mut db.boards[bi];
            for (id, [x, y, ww, hh]) in &d.items {
                if let Some(it) = b.items.iter_mut().find(|i| i.id == *id) {
                    match d.kind {
                        DragKind::Move => {
                            it.x = x + delta.x;
                            it.y = y + delta.y;
                        }
                        DragKind::Resize => {
                            let mut nw = (ww + delta.x).max(40.0);
                            let mut nh = (hh + delta.y).max(24.0);
                            if (it.kind == ItemKind::Image || it.kind == ItemKind::Sticky) != shift {
                                let a = ww / hh;
                                if nw / nh > a {
                                    nh = nw / a;
                                } else {
                                    nw = nh * a;
                                }
                            }
                            it.w = nw;
                            it.h = nh;
                        }
                    }
                }
            }
        }
    }

    // inline editing
    if let Some(eid) = st.editing {
        let zoom = v.zoom;
        if let Some(it) = db.boards[bi].items.iter_mut().find(|i| i.id == eid) {
            let r = v.rect(it);
            let (font, color, inner) = match it.kind {
                ItemKind::Sticky => (f((17.0 * zoom).max(6.0)), Color32::from_rgb(28, 24, 20), r.shrink(16.0 * zoom)),
                ItemKind::Text => (fm((26.0 * zoom).max(6.0)), TEXT, r),
                ItemKind::Section => (fm((14.0 * zoom).max(9.0)), TEXT, Rect::from_min_size(r.min - vec2(-8.0, 28.0), vec2(r.width().min(320.0), 24.0))),
                _ => (f((16.0 * zoom).max(6.0)), TEXT, Rect::from_center_size(r.center(), vec2(r.width() - 24.0 * zoom, 24.0 * zoom))),
            };
            let resp = ui.put(
                inner,
                egui::TextEdit::multiline(&mut it.text)
                    .font(font)
                    .text_color(color)
                    .frame(false)
                    .margin(vec2(0.0, 0.0))
                    .desired_width(inner.width())
                    .horizontal_align(if matches!(it.kind, ItemKind::Rect | ItemKind::Ellipse) { egui::Align::Center } else { egui::Align::Min }),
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
    if !ui.ctx().wants_keyboard_input() {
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

fn overlay(ui: &mut Ui, st: &mut State, db: &mut Db, bi: usize, media: &mut Media, full: Rect) {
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
    let tw = 520.0;
    floating(ui, Rect::from_min_size(pos2(full.center().x - tw / 2.0, full.bottom() - 76.0), vec2(tw, 48.0)), "idea-tools", |ui| {
        ui.spacing_mut().item_spacing.x = 2.0;
        tool_btn(ui, st, Tool::Select, ph::CURSOR, crate::i18n::tr("Select and pan (V)"));
        tool_btn(ui, st, Tool::Sticky, ph::NOTE_BLANK, crate::i18n::tr("Sticky note (S)"));
        tool_btn(ui, st, Tool::Text, ph::TEXT_T, crate::i18n::tr("Text (T)"));
        tool_btn(ui, st, Tool::Rect, ph::SQUARE, crate::i18n::tr("Rectangle (R)"));
        tool_btn(ui, st, Tool::Ellipse, ph::CIRCLE, crate::i18n::tr("Ellipse (O)"));
        tool_btn(ui, st, Tool::Section, ph::STACK, crate::i18n::tr("Section (F)"));
        tool_btn(ui, st, Tool::Connect, ARROW_ICONS[st.arrow as usize % 3], crate::i18n::tr("Arrow: click two items (L)"));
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
                let size = media.texture(ui.ctx(), &name).map(|t| t.size_vec2()).unwrap_or(vec2(400.0, 300.0));
                let s = (360.0 / size.x).min(360.0 / size.y);
                let id = db.id();
                db.boards[bi].items.push(Item { id, kind: ItemKind::Image, x: at.x - 180.0 + k as f32 * 40.0, y: at.y - 120.0 + k as f32 * 40.0, w: size.x * s, h: size.y * s, image: Some(name), ..Default::default() });
                st.selected = Some(id);
            }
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
