//! Design: slide decks for pitches, mood boards and delivery sheets.
//! Slides are 1920 x 1080 and hold text, shapes, lines and images.

use crate::Nav;
use crate::data::{Db, Deck, ElKind, Element, HAlign, Slide};
use crate::i18n::{fmt, tr};
use crate::pages::gallery::{self, Action, Card, Gallery, Template, back_button};
use crate::media::{Media, fit_rect};
use crate::theme::*;
use crate::pages::gallery::{share_button, with_share};
use eframe::egui::{self, Align2, Color32, Key, Pos2, Rect, RichText, Sense, Stroke, StrokeKind, Ui, pos2, vec2};
use egui_phosphor::regular as ph;

const SW: f32 = 1920.0;
const SH: f32 = 1080.0;

#[derive(Clone, Copy, PartialEq)]
enum Handle {
    Move,
    Corner(u8),
}

#[derive(Clone, Copy)]
struct Drag {
    el: u64,
    handle: Handle,
    start: Pos2,
    orig: [f32; 4],
}

#[derive(Default)]
pub struct State {
    gallery: Gallery,
    current: Option<u64>,
    slide: usize,
    selected: Option<u64>,
    drag: Option<Drag>,
    editing: Option<u64>,
    present: Option<usize>,
    copied: Option<Element>,
    hide_strip: bool,
    hide_inspector: bool,
    confirm_delete: bool,
    /// canvas zoom, 1 = the slide fits the stage
    zoom: f32,
    /// canvas offset in screen pixels
    pan: egui::Vec2,
    /// animated zoom: from (zoom, pan) to (zoom, pan)
    zoom_to: Option<(f32, egui::Vec2, f32, egui::Vec2)>,
}

impl State {
    pub fn open(&mut self, id: u64) {
        self.current = Some(id);
        self.slide = 0;
        self.selected = None;
        self.editing = None;
        self.zoom = 1.0;
        self.pan = egui::Vec2::ZERO;
    }
    fn glide(&mut self, ctx: &egui::Context, zoom: f32, pan: egui::Vec2) {
        self.zoom_to = Some((self.zoom.max(0.05), self.pan, zoom, pan));
        crate::anim::mark(ctx, egui::Id::new("deck-zoom"));
    }
    pub fn presenting(&self) -> bool {
        self.present.is_some()
    }
}

pub fn c32(c: [u8; 4]) -> Color32 {
    Color32::from_rgba_unmultiplied(c[0], c[1], c[2], c[3])
}
fn arr(c: Color32) -> [u8; 4] {
    c.to_srgba_unmultiplied()
}

fn title_slide(db: &mut Db, title: &str, sub: &str) -> Slide {
    let id = db.id();
    let a = db.id();
    let b = db.id();
    let c = db.id();
    Slide {
        id,
        bg: [20, 20, 22],
        notes: String::new(),
        elements: vec![
            Element { id: c, kind: ElKind::Rect, x: 120.0, y: 400.0, w: 12.0, h: 200.0, fill: [255, 122, 69, 255], ..Default::default() },
            Element { id: a, kind: ElKind::Text, x: 168.0, y: 400.0, w: 1500.0, h: 130.0, text: title.into(), size: 110.0, bold: true, ..Default::default() },
            Element { id: b, kind: ElKind::Text, x: 168.0, y: 540.0, w: 1500.0, h: 70.0, text: sub.into(), size: 44.0, fill: [161, 161, 166, 255], ..Default::default() },
        ],
    }
}

pub fn new_deck(db: &mut Db, name: &str, project: Option<u64>) -> u64 {
    let id = db.id();
    let sub = db.project(project).map(|p| format!("{} · {}", p.kind.label(), db.client_name(p.client_id))).unwrap_or_else(|| crate::i18n::tr("Subtitle").into());
    let title = name.split(" — ").next().unwrap_or(name).to_string();
    let s = title_slide(db, &title, &sub);
    db.decks.push(Deck { id, name: name.into(), project_id: project, slides: vec![s], created: crate::data::now_ts(), updated: crate::data::now_ts(), cloud: None, brief: vec![] });
    id
}

fn template_deck(db: &mut Db, key: &str) -> u64 {
    let id = match key {
        "pitch" => new_deck(db, tr("Concept pitch"), None),
        "mood" | "delivery" | "rates" => {
            let id = db.id();
            let (name, heading) = match key {
                "mood" => (tr("Mood board"), tr("References")),
                "delivery" => (tr("Delivery sheet"), tr("Delivery")),
                _ => (tr("Rate card"), tr("Rates")),
            };
            let sid = db.id();
            let mut s = Slide { id: sid, bg: [20, 20, 22], ..Default::default() };
            let hid = db.id();
            s.elements.push(Element { id: hid, kind: ElKind::Text, x: 120.0, y: 96.0, w: 1680.0, h: 100.0, text: heading.into(), size: 72.0, bold: true, ..Default::default() });
            if key == "mood" {
                for k in 0..3 {
                    let id = db.id();
                    let x = 120.0 + k as f32 * 568.0;
                    s.elements.push(Element { id, kind: ElKind::Rect, x, y: 260.0, w: 528.0, h: 680.0, fill: [35, 35, 37, 255], radius: 24.0, ..Default::default() });
                }
            } else {
                let rows: &[(&'static str, &'static str)] = if key == "delivery" {
                    &[(crate::i18n::tr("Format"), crate::i18n::tr("MP4 · H.264 · 1920 x 1080 · 30 fps")), (crate::i18n::tr("Length"), "3:30"), (crate::i18n::tr("Revisions"), "2 included"), (crate::i18n::tr("Files"), crate::i18n::tr("Final MV, thumbnail, lyric SRT"))]
                } else {
                    &[(crate::i18n::tr("Full MV"), "from $900"), (crate::i18n::tr("PV / teaser"), "from $450"), (crate::i18n::tr("Lyric video"), "from $500"), (crate::i18n::tr("Rush (under 2 weeks)"), "+30%")]
                };
                for (k, (a, b)) in rows.iter().enumerate() {
                    let y = 280.0 + k as f32 * 150.0;
                    let (i1, i2, i3) = (db.id(), db.id(), db.id());
                    s.elements.push(Element { id: i1, kind: ElKind::Text, x: 120.0, y, w: 700.0, h: 70.0, text: tr(*a).into(), size: 48.0, fill: [161, 161, 166, 255], ..Default::default() });
                    s.elements.push(Element { id: i2, kind: ElKind::Text, x: 840.0, y, w: 960.0, h: 70.0, text: (*b).into(), size: 48.0, ..Default::default() });
                    s.elements.push(Element { id: i3, kind: ElKind::Line, x: 120.0, y: y + 104.0, w: 1680.0, h: 2.0, fill: [60, 60, 64, 255], ..Default::default() });
                }
            }
            db.decks.push(Deck { id, name: name.into(), project_id: None, slides: vec![s], created: crate::data::now_ts(), updated: crate::data::now_ts(), cloud: None, brief: vec![] });
            id
        }
        _ => {
            let id = db.id();
            let sid = db.id();
            db.decks.push(Deck { id, name: tr("Untitled design").into(), project_id: None, slides: vec![Slide { id: sid, ..Default::default() }], created: crate::data::now_ts(), updated: crate::data::now_ts(), cloud: None, brief: vec![] });
            id
        }
    };
    id
}

fn gallery_view(ui: &mut Ui, st: &mut State, db: &mut Db, media: &mut Media) {
    let cards: Vec<Card> = db
        .decks
        .iter()
        .map(|d| Card { id: d.id, title: d.name.clone(), project: d.project_id, updated: d.updated, meta: with_share(fmt(tr("{} slides"), &[&d.slides.len()]), d.cloud.as_ref()) })
        .collect();
    let templates = [
        Template { key: "blank", label: crate::i18n::tr("Blank"), icon: ph::PLUS, color: TEXT2 },
        Template { key: "pitch", label: crate::i18n::tr("Concept pitch"), icon: ph::PRESENTATION, color: accent() },
        Template { key: "mood", label: crate::i18n::tr("Mood board"), icon: ph::IMAGE, color: CLIP[4] },
        Template { key: "delivery", label: crate::i18n::tr("Delivery sheet"), icon: ph::FILE_ARROW_DOWN, color: CLIP[3] },
        Template { key: "rates", label: crate::i18n::tr("Rate card"), icon: ph::CURRENCY_DOLLAR, color: CLIP[2] },
    ];
    let actions = {
        let decks = &db.decks;
        gallery::show(ui, &mut st.gallery, db, crate::i18n::tr("Design"), ph::PRESENTATION, crate::i18n::tr("Designs"), &templates, &cards, |ui, r, id| {
            if let Some(d) = decks.iter().find(|d| d.id == id) {
                if let Some(s) = d.slides.first() {
                    let w = r.width().min(r.height() * 16.0 / 9.0);
                    let sr = Rect::from_center_size(r.center(), vec2(w, w * 9.0 / 16.0));
                    paint_slide(ui, sr, s, media, None);
                }
            }
        })
    };
    for a in actions {
        match a {
            Action::Open(id) => st.open(id),
            Action::New(k) => {
                let id = template_deck(db, k);
                st.open(id);
            }
            Action::Rename(id, n) => {
                if let Some(d) = db.decks.iter_mut().find(|d| d.id == id) {
                    d.name = n;
                }
            }
            Action::Link(id, p) => {
                if let Some(d) = db.decks.iter_mut().find(|d| d.id == id) {
                    d.project_id = p;
                }
            }
            Action::Duplicate(id) => {
                if let Some(mut d) = db.decks.iter().find(|d| d.id == id).cloned() {
                    d.id = db.id();
                    d.name = format!("{} {}", d.name, tr("copy"));
                    for s in d.slides.iter_mut() {
                        s.id = db.id();
                        for e in s.elements.iter_mut() {
                            e.id = db.id();
                        }
                    }
                    d.created = crate::data::now_ts();
                    d.updated = d.created;
                    db.decks.push(d);
                }
            }
            Action::Delete(id) => db.decks.retain(|d| d.id != id),
        }
    }
}

fn deck_idx(st: &State, db: &Db) -> Option<usize> {
    st.current.and_then(|id| db.decks.iter().position(|d| d.id == id))
}

pub fn show(ui: &mut Ui, st: &mut State, db: &mut Db, media: &mut Media, nav: &mut Nav) {
    if st.current.is_some_and(|id| !db.decks.iter().any(|d| d.id == id)) {
        st.current = None;
    }
    if st.current.is_none() && st.present.is_none() {
        gallery_view(ui, st, db, media);
        return;
    }
    if let Some(i) = st.present {
        present(ui, st, db, media, i);
        return;
    }
    let full = ui.available_rect_before_wrap();
    let top = Rect::from_min_size(full.min, vec2(full.width(), 72.0));
    let mut tui = ui.new_child(egui::UiBuilder::new().max_rect(top.shrink2(vec2(24.0, 16.0))));
    top_bar(&mut tui, st, db, nav);

    let Some(di) = deck_idx(st, db) else {
        let mut e = ui.new_child(egui::UiBuilder::new().max_rect(Rect::from_min_max(pos2(full.left(), top.bottom() + 80.0), full.max)));
        e.vertical_centered(|ui| {
            ui.label(RichText::new(crate::i18n::tr("No decks yet")).font(f(22.0)));
            ui.label(label2(crate::i18n::tr("Pitch a concept, collect references, or send a delivery sheet")));
            ui.add_space(16.0);
            if primary_button(ui, ph::PLUS, crate::i18n::tr("New deck")).clicked() {
                let id = new_deck(db, crate::i18n::tr("Untitled deck"), None);
                st.open(id);
            }
        });
        ui.allocate_rect(full, Sense::hover());
        return;
    };
    if db.decks[di].slides.is_empty() {
        let id = db.id();
        db.decks[di].slides.push(Slide { id, ..Default::default() });
    }
    st.slide = st.slide.min(db.decks[di].slides.len() - 1);

    // dropped images
    let dropped: Vec<_> = ui.ctx().input(|i| i.raw.dropped_files.iter().filter_map(|f| f.path.clone()).collect());
    for p in dropped {
        if let Some(name) = media.import(&p) {
            add_image(st, db, di, media, ui.ctx(), name);
        }
    }

    // copy and paste: LenDo items, or images and text from other apps
    if crate::clip::copy_requested(ui.ctx()) && st.editing.is_none() {
        if let Some(e) = st.selected.and_then(|id| db.decks[di].slides[st.slide].elements.iter().find(|e| e.id == id)).cloned() {
            crate::clip::mark_copied(if e.kind == ElKind::Text { Some(e.text.as_str()) } else { None });
            st.copied = Some(e);
            crate::overlay::notify(ui.ctx(), egui_phosphor::regular::COPY, crate::i18n::tr("Copied"));
        }
    }
    if st.editing.is_none() && crate::clip::paste_requested(ui.ctx()) {
        match crate::clip::read() {
            Some(crate::clip::Pasted::Internal) => {
                if let Some(e) = st.copied.clone() {
                    let id = db.id();
                    db.decks[di].slides[st.slide].elements.push(Element { id, x: e.x + 40.0, y: e.y + 40.0, ..e });
                    st.selected = Some(id);
                }
            }
            Some(crate::clip::Pasted::Image(name)) => {
                add_image(st, db, di, media, ui.ctx(), name);
                crate::overlay::notify(ui.ctx(), egui_phosphor::regular::CLIPBOARD, crate::i18n::tr("Image pasted"));
            }
            Some(crate::clip::Pasted::Text(t)) => {
                let id = db.id();
                let lines = t.lines().count().max(1) as f32;
                db.decks[di].slides[st.slide].elements.push(Element { id, kind: ElKind::Text, x: 160.0, y: 160.0, w: 1200.0, h: 80.0 * lines, text: t, size: 56.0, ..Default::default() });
                st.selected = Some(id);
            }
            None => {}
        }
    }

    // the slide list and the inspector fold away for a bigger canvas
    let strip_k = crate::anim::value(ui.ctx(), egui::Id::new("deck-strip"), if st.hide_strip { 0.0 } else { 1.0 }, crate::anim::MED);
    let insp_k = crate::anim::value(ui.ctx(), egui::Id::new("deck-insp"), if st.hide_inspector { 0.0 } else { 1.0 }, crate::anim::MED);
    let strip_w = 208.0 * strip_k;
    let insp_w = 300.0;
    let body = Rect::from_min_max(pos2(full.left(), top.bottom()), full.max);
    let strip = Rect::from_min_max(body.min, pos2(body.left() + strip_w, body.bottom()));
    // the inspector slides out to the right
    let insp_shift = (insp_w + 24.0) * (1.0 - insp_k);
    let insp = Rect::from_min_max(pos2(body.right() - insp_w - 24.0 + insp_shift, body.top()), pos2(body.right() - 24.0 + insp_shift, body.bottom() - 24.0));
    let canvas_left = strip.right() + 16.0 + 8.0 * (1.0 - strip_k);
    let canvas_right = (body.right() - (insp_w + 48.0) * insp_k).min(body.right() - 24.0);
    let canvas_area = Rect::from_min_max(pos2(canvas_left, body.top()), pos2(canvas_right, body.bottom() - 24.0));

    if strip_k > 0.02 {
        let full_strip = Rect::from_min_size(pos2(strip.right() - 208.0, strip.top()), vec2(208.0, strip.height()));
        let mut sui = ui.new_child(egui::UiBuilder::new().max_rect(full_strip));
        sui.set_clip_rect(strip.intersect(ui.clip_rect()));
        sui.multiply_opacity(strip_k);
        slide_strip(&mut sui, st, db, di, media);
    }

    let mut cui = ui.new_child(egui::UiBuilder::new().max_rect(canvas_area));
    canvas(&mut cui, st, db, di, media);

    if insp_k > 0.02 {
        let mut iui = ui.new_child(egui::UiBuilder::new().max_rect(insp));
        iui.set_clip_rect(Rect::from_min_max(insp.min, pos2(body.right(), insp.bottom())).intersect(ui.clip_rect()));
        iui.multiply_opacity(insp_k);
        inspector(&mut iui, st, db, di, media);
    }

    ui.allocate_rect(full, Sense::hover());
}

fn top_bar(ui: &mut Ui, st: &mut State, db: &mut Db, nav: &mut Nav) {
    ui.horizontal_centered(|ui| {
        if back_button(ui, crate::i18n::tr("All designs")) {
            st.current = None;
            st.selected = None;
            st.editing = None;
            return;
        }
        ui.add_space(8.0);
        let name = deck_idx(st, db).map(|i| db.decks[i].name.clone()).unwrap_or(crate::i18n::tr("No deck").into());
        egui::ComboBox::from_id_salt("deck-pick").width(280.0).selected_text(RichText::new(name).font(fm(15.0))).show_ui(ui, |ui| {
            for d in &db.decks {
                if ui.selectable_label(st.current == Some(d.id), &d.name).clicked() {
                    st.current = Some(d.id);
                    st.slide = 0;
                    st.selected = None;
                }
            }
        });
        if ghost_button(ui, ph::PLUS, crate::i18n::tr("New")).clicked() {
            let id = new_deck(db, crate::i18n::tr("Untitled deck"), None);
            st.open(id);
        }
        if deck_idx(st, db).is_some() {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let present = primary_button(ui, ph::PLAY, crate::i18n::tr("Present"));
                ui.add_space(8.0);
                let insp_tip = if st.hide_inspector { crate::i18n::tr("Show the inspector") } else { crate::i18n::tr("Hide the inspector") };
                if toggle_icon(ui, ph::SIDEBAR_SIMPLE, !st.hide_inspector, insp_tip, true).clicked() {
                    st.hide_inspector = !st.hide_inspector;
                }
                if let (Some(at), Some(id)) = (crate::refs::popout_button(ui), st.current) {
                    nav.pop_ref = Some((crate::refs::DECK, id, at));
                }
                if let Some(di) = deck_idx(st, db) {
                    if share_button(ui, db.decks[di].cloud.as_ref()).clicked() {
                        nav.share = Some((crate::cloud::DECK, db.decks[di].id));
                    }
                    if crate::pages::gallery::brief_button(ui, &db.decks[di].brief).clicked() {
                        nav.brief = Some((crate::cloud::DECK, db.decks[di].id));
                    }
                    if let Some(doc) = db.decks[di].cloud.as_ref().map(|c| c.doc.clone()) {
                        crate::live::faces(ui, &doc);
                    }
                }
                ui.add_space(8.0);
                let strip_tip = if st.hide_strip { crate::i18n::tr("Show slides") } else { crate::i18n::tr("Hide slides") };
                if toggle_icon(ui, ph::SIDEBAR_SIMPLE, !st.hide_strip, strip_tip, false).clicked() {
                    st.hide_strip = !st.hide_strip;
                }
                if present.clicked() {
                    st.present = Some(st.slide);
                    st.selected = None;
                    st.editing = None;
                    ui.ctx().send_viewport_cmd(egui::ViewportCommand::Fullscreen(true));
                }
            });
        }
    });
}

/// Panel toggle: a sidebar glyph, mirrored for the right side, lit while the panel is open.
fn toggle_icon(ui: &mut Ui, icon: &str, on: bool, tip: &str, mirror: bool) -> egui::Response {
    let (r, resp) = ui.allocate_exact_size(vec2(34.0, 34.0), Sense::click());
    let resp = resp.on_hover_text(tip);
    let bg = if on { RAISED } else if resp.hovered() { CARD } else { Color32::TRANSPARENT };
    ui.painter().rect_filled(r, cr(8), bg);
    ui.painter().rect_stroke(r, cr(8), Stroke::new(1.0, HAIR), StrokeKind::Inside);
    let g = ui.painter().layout_no_wrap(icon.to_string(), f(17.0), if on { TEXT } else { MUTED });
    let pos = r.center() - g.size() / 2.0;
    if mirror {
        // draw the glyph flipped so the panel bar sits on the right
        let mut shape = egui::epaint::TextShape::new(pos, g, TEXT);
        shape.angle = std::f32::consts::PI;
        shape.pos = r.center() + shape.galley.size() / 2.0;
        ui.painter().add(shape);
    } else {
        ui.painter().galley(pos, g, TEXT);
    }
    resp
}

fn add_image(st: &mut State, db: &mut Db, di: usize, media: &mut Media, ctx: &egui::Context, name: String) {
    let _ = ctx;
    let (w, h) = {
        let s = media.dims(&name);
        let scale = (900.0 / s.x).min(700.0 / s.y).min(1.0);
        (s.x * scale, s.y * scale)
    };
    let id = db.id();
    let slide = &mut db.decks[di].slides[st.slide];
    slide.elements.push(Element { id, kind: ElKind::Image, x: (SW - w) / 2.0, y: (SH - h) / 2.0, w, h, image: Some(name), radius: 0.0, ..Default::default() });
    st.selected = Some(id);
}

fn slide_strip(ui: &mut Ui, st: &mut State, db: &mut Db, di: usize, media: &mut Media) {
    let r = ui.max_rect();
    ui.painter().rect_filled(r, 0.0, side_bg());
    ui.painter().line_segment([r.right_top(), r.right_bottom()], Stroke::new(1.0, HAIR));
    let mut move_op: Option<(usize, isize)> = None;
    let mut slide_op: Option<(usize, SlideOp)> = None;
    egui::ScrollArea::vertical().id_salt("strip").auto_shrink(false).show(ui, |ui| {
        ui.add_space(8.0);
        let n = db.decks[di].slides.len();
        for i in 0..n {
            let w = r.width() - 56.0;
            let (row, resp) = ui.allocate_exact_size(vec2(r.width(), w * 9.0 / 16.0 + 16.0), Sense::click());
            let thumb = Rect::from_min_size(pos2(row.left() + 40.0, row.top() + 8.0), vec2(w, w * 9.0 / 16.0));
            ui.painter().text(pos2(row.left() + 24.0, thumb.top() + 8.0), Align2::CENTER_CENTER, format!("{}", i + 1), mono(12.0), if st.slide == i { TEXT } else { MUTED });
            paint_slide(ui, thumb, &db.decks[di].slides[i], media, None);
            let sel = st.slide == i;
            ui.painter().rect_stroke(thumb, cr(6), Stroke::new(if sel { 2.0 } else { 1.0 }, if sel { accent() } else if resp.hovered() { HAIR_STRONG } else { HAIR }), StrokeKind::Outside);
            if resp.clicked() {
                st.slide = i;
                st.selected = None;
                st.editing = None;
            }
            crate::menu::context(ui, row, ("deck-slide", db.decks[di].slides[i].id), |m| {
                if crate::menu::item(m, ph::COPY, tr("Duplicate slide")) {
                    slide_op = Some((i, SlideOp::Duplicate));
                }
                if i > 0 && crate::menu::item(m, ph::ARROW_UP, tr("Move up")) {
                    move_op = Some((i, -1));
                }
                if i + 1 < n && crate::menu::item(m, ph::ARROW_DOWN, tr("Move down")) {
                    move_op = Some((i, 1));
                }
                if crate::menu::item(m, ph::PLAY, tr("Present from here")) {
                    slide_op = Some((i, SlideOp::Present));
                }
                if n > 1 {
                    crate::menu::separator(m);
                    if crate::menu::danger(m, ph::TRASH, tr("Delete slide")) {
                        slide_op = Some((i, SlideOp::Delete));
                    }
                }
            });
        }
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            ui.add_space(40.0);
            ui.menu_button(RichText::new(format!("{}  {}", ph::PLUS, crate::i18n::tr("Add slide"))).color(TEXT2), |ui| {
                if ui.button(crate::i18n::tr("Blank")).clicked() {
                    let id = db.id();
                    let bg = db.decks[di].slides.get(st.slide).map(|s| s.bg).unwrap_or([24, 24, 27]);
                    db.decks[di].slides.insert(st.slide + 1, Slide { id, bg, ..Default::default() });
                    st.slide += 1;
                    ui.close_menu();
                }
                if ui.button(crate::i18n::tr("Title")).clicked() {
                    let s = title_slide(db, crate::i18n::tr("Title"), crate::i18n::tr("Subtitle"));
                    db.decks[di].slides.insert(st.slide + 1, s);
                    st.slide += 1;
                    ui.close_menu();
                }
                if ui.button(crate::i18n::tr("Heading and three frames")).clicked() {
                    let sid = db.id();
                    let mut s = Slide { id: sid, bg: [20, 20, 22], ..Default::default() };
                    let hid = db.id();
                    s.elements.push(Element { id: hid, kind: ElKind::Text, x: 120.0, y: 96.0, w: 1680.0, h: 100.0, text: crate::i18n::tr("References").into(), size: 72.0, bold: true, ..Default::default() });
                    for k in 0..3 {
                        let id = db.id();
                        let tid = db.id();
                        let x = 120.0 + k as f32 * 568.0;
                        s.elements.push(Element { id, kind: ElKind::Rect, x, y: 260.0, w: 528.0, h: 600.0, fill: [35, 35, 37, 255], radius: 24.0, ..Default::default() });
                        s.elements.push(Element { id: tid, kind: ElKind::Text, x, y: 884.0, w: 528.0, h: 60.0, text: crate::i18n::fmt(crate::i18n::tr("Frame {}"), &[&(k + 1)]), size: 36.0, fill: [161, 161, 166, 255], ..Default::default() });
                    }
                    db.decks[di].slides.insert(st.slide + 1, s);
                    st.slide += 1;
                    ui.close_menu();
                }
            });
        });
        ui.add_space(16.0);
    });
    if let Some((i, d)) = move_op {
        let j = i as isize + d;
        let slides = &mut db.decks[di].slides;
        if j >= 0 && (j as usize) < slides.len() {
            slides.swap(i, j as usize);
            st.slide = j as usize;
        }
    }
    match slide_op {
        Some((i, SlideOp::Duplicate)) => {
            let mut copy = db.decks[di].slides[i].clone();
            copy.id = db.id();
            for e in copy.elements.iter_mut() {
                e.id = db.id();
            }
            db.decks[di].slides.insert(i + 1, copy);
            st.slide = i + 1;
            st.selected = None;
        }
        Some((i, SlideOp::Delete)) => {
            if db.decks[di].slides.len() > 1 {
                db.decks[di].slides.remove(i);
                st.slide = st.slide.min(db.decks[di].slides.len() - 1);
                st.selected = None;
                crate::overlay::notify(ui.ctx(), ph::TRASH, tr("Slide deleted · Ctrl+Z brings it back"));
            }
        }
        Some((i, SlideOp::Present)) => {
            st.present = Some(i);
            st.selected = None;
            st.editing = None;
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::Fullscreen(true));
        }
        None => {}
    }
}

#[derive(Clone, Copy)]
enum SlideOp {
    Duplicate,
    Delete,
    Present,
}

/// Paint a slide into `rect`. `skip` hides the element being edited inline.
pub fn paint_slide(ui: &mut Ui, rect: Rect, slide: &Slide, media: &mut Media, skip: Option<u64>) {
    let s = rect.width() / SW;
    let pa = ui.painter_at(rect);
    pa.rect_filled(rect, 0.0, Color32::from_rgb(slide.bg[0], slide.bg[1], slide.bg[2]));
    for e in &slide.elements {
        if Some(e.id) == skip {
            continue;
        }
        let r = Rect::from_min_size(pos2(rect.left() + e.x * s, rect.top() + e.y * s), vec2(e.w * s, e.h * s));
        let rad = egui::CornerRadius::from((e.radius * s).min(255.0));
        match e.kind {
            ElKind::Rect => {
                pa.rect_filled(r, rad, c32(e.fill));
                if e.stroke_w > 0.0 {
                    pa.rect_stroke(r, rad, Stroke::new(e.stroke_w * s, c32(e.stroke)), StrokeKind::Inside);
                }
            }
            ElKind::Ellipse => {
                pa.add(egui::Shape::ellipse_filled(r.center(), r.size() / 2.0, c32(e.fill)));
                if e.stroke_w > 0.0 {
                    pa.add(egui::Shape::ellipse_stroke(r.center(), r.size() / 2.0, Stroke::new(e.stroke_w * s, c32(e.stroke))));
                }
            }
            ElKind::Line => {
                pa.line_segment([r.left_center(), r.right_center()], Stroke::new((e.h * s).max(1.0).min(r.height().max(1.0)), c32(e.fill)));
            }
            ElKind::Text => {
                let font = if e.bold { fm(e.size * s) } else { f(e.size * s) };
                let mut job = egui::text::LayoutJob::simple(e.text.clone(), font, c32(e.fill), r.width().max(1.0));
                job.halign = match e.align {
                    HAlign::Left => egui::Align::Min,
                    HAlign::Center => egui::Align::Center,
                    HAlign::Right => egui::Align::Max,
                };
                let g = pa.layout_job(job);
                let x = match e.align {
                    HAlign::Left => r.left(),
                    HAlign::Center => r.center().x,
                    HAlign::Right => r.right(),
                };
                pa.galley(pos2(x, r.top()), g, c32(e.fill));
            }
            ElKind::Image => {
                if let Some(tex) = e.image.as_ref().and_then(|n| media.for_size(ui.ctx(), n, r.width().max(r.height()))) {
                    let (dst, uv) = fit_rect(r, tex.size_vec2(), true);
                    pa.add(egui::Shape::Rect(egui::epaint::RectShape::filled(dst, rad, Color32::WHITE).with_texture(tex.id(), uv)));
                } else {
                    pa.rect_filled(r, rad, RAISED);
                    pa.text(r.center(), Align2::CENTER_CENTER, ph::IMAGE, f((40.0 * s).max(10.0)), MUTED);
                }
            }
        }
    }
}

fn canvas(ui: &mut Ui, st: &mut State, db: &mut Db, di: usize, media: &mut Media) {
    let area = ui.max_rect();
    // toolbar
    let tb = Rect::from_min_size(area.min, vec2(area.width(), 40.0));
    let mut tui = ui.new_child(egui::UiBuilder::new().max_rect(tb));
    tui.horizontal_centered(|ui| {
        let mut add = |kind: ElKind| -> Element {
            match kind {
                ElKind::Text => Element { kind, x: 160.0, y: 160.0, w: 900.0, h: 100.0, text: crate::i18n::tr("Text").into(), size: 64.0, ..Default::default() },
                ElKind::Rect => Element { kind, x: 660.0, y: 340.0, w: 600.0, h: 400.0, fill: [255, 122, 69, 255], radius: 24.0, ..Default::default() },
                ElKind::Ellipse => Element { kind, x: 760.0, y: 340.0, w: 400.0, h: 400.0, fill: [79, 124, 255, 255], ..Default::default() },
                ElKind::Line => Element { kind, x: 160.0, y: 540.0, w: 800.0, h: 6.0, fill: [237, 237, 237, 255], ..Default::default() },
                ElKind::Image => Element::default(),
            }
        };
        let mut new_el: Option<Element> = None;
        if ghost_button(ui, ph::TEXT_T, crate::i18n::tr("Text")).clicked() {
            new_el = Some(add(ElKind::Text));
        }
        if ghost_button(ui, ph::SQUARE, crate::i18n::tr("Rectangle")).clicked() {
            new_el = Some(add(ElKind::Rect));
        }
        if ghost_button(ui, ph::CIRCLE, crate::i18n::tr("Ellipse")).clicked() {
            new_el = Some(add(ElKind::Ellipse));
        }
        if ghost_button(ui, "", crate::i18n::tr("Line")).clicked() {
            new_el = Some(add(ElKind::Line));
        }
        if ghost_button(ui, ph::IMAGE, crate::i18n::tr("Image")).clicked() {
            for n in media.pick_images() {
                add_image(st, db, di, media, ui.ctx(), n);
            }
        }
        if let Some(mut e) = new_el {
            e.id = db.id();
            st.selected = Some(e.id);
            db.decks[di].slides[st.slide].elements.push(e);
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let n = db.decks[di].slides.len();
            ui.label(meta(format!("{} / {}", st.slide + 1, n)));
        });
    });

    let stage = Rect::from_min_max(pos2(area.left(), tb.bottom() + 16.0), area.max);
    let w = stage.width().min(stage.height() * 16.0 / 9.0);
    let fit_rect = Rect::from_center_size(pos2(stage.center().x, stage.top() + w * 9.0 / 32.0), vec2(w, w * 9.0 / 16.0));
    if st.zoom <= 0.0 {
        st.zoom = 1.0;
    }
    if let Some((z0, p0, z1, p1)) = st.zoom_to {
        match crate::anim::from_mark(ui.ctx(), egui::Id::new("deck-zoom"), crate::anim::MED) {
            Some(k) => {
                st.zoom = z0 + (z1 - z0) * k;
                st.pan = p0 + (p1 - p0) * k;
            }
            None => {
                st.zoom = z1;
                st.pan = p1;
                st.zoom_to = None;
            }
        }
    }
    // Ctrl+wheel zooms at the pointer, the wheel pans once zoomed in, the middle button drags
    {
        let (zd, scroll, hover, middle, delta) = ui.ctx().input(|i| (i.zoom_delta(), i.smooth_scroll_delta, i.pointer.hover_pos(), i.pointer.middle_down(), i.pointer.delta()));
        if let Some(p) = hover.filter(|p| stage.contains(*p) && !ui.ctx().is_pointer_over_area()) {
            if zd != 1.0 {
                let cur = Rect::from_center_size(fit_rect.center() + st.pan, fit_rect.size() * st.zoom);
                let u = (p - cur.min) / cur.size();
                let nz = (st.zoom * zd).clamp(0.25, 8.0);
                let size = fit_rect.size() * nz;
                let min = p - u * size;
                st.pan = (min + size / 2.0) - fit_rect.center();
                st.zoom = nz;
                st.zoom_to = None;
            } else if scroll != egui::Vec2::ZERO && st.zoom > 1.0 {
                st.pan += scroll;
            }
            if middle {
                st.pan += delta;
                ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
            }
        }
        if st.zoom <= 1.0 + 1e-3 && st.zoom_to.is_none() && !middle {
            // at fit or smaller there is nothing to pan to; drift back to the middle
            st.pan = egui::Vec2::ZERO;
        }
    }
    let rect = Rect::from_center_size(fit_rect.center() + st.pan, fit_rect.size() * st.zoom);
    let s = rect.width() / SW;
    ui.set_clip_rect(stage.intersect(ui.clip_rect()));

    let bg = ui.interact(stage, ui.id().with("stage-bg"), Sense::click());
    if bg.clicked() {
        st.selected = None;
        st.editing = None;
    }
    let menu_at = ui.ctx().input(|i| i.pointer.interact_pos()).map(|p| pos2((p.x - rect.left()) / s, (p.y - rect.top()) / s));
    if ui.ctx().input(|i| i.pointer.secondary_clicked()) {
        if let Some(p) = menu_at {
            ui.ctx().data_mut(|d| d.insert_temp(egui::Id::new("deck-menu-at"), p));
        }
    }
    crate::menu::context(ui, stage, "deck-stage", |m| {
        let at: Pos2 = m.ctx().data(|d| d.get_temp(egui::Id::new("deck-menu-at"))).unwrap_or(pos2(SW / 2.0, SH / 2.0));
        if crate::menu::item(m, ph::TEXT_T, tr("Text here")) {
            let id = db.id();
            db.decks[di].slides[st.slide].elements.push(Element { id, kind: ElKind::Text, x: at.x, y: at.y, w: 900.0, h: 100.0, text: tr("Text").into(), size: 64.0, ..Default::default() });
            st.selected = Some(id);
            st.editing = Some(id);
        }
        if crate::menu::item(m, ph::SQUARE, tr("Rectangle here")) {
            let id = db.id();
            db.decks[di].slides[st.slide].elements.push(Element { id, kind: ElKind::Rect, x: at.x - 300.0, y: at.y - 200.0, w: 600.0, h: 400.0, fill: arr(accent()), radius: 24.0, ..Default::default() });
            st.selected = Some(id);
        }
        if let Some(e) = st.copied.clone() {
            if crate::menu::item_key(m, ph::CLIPBOARD, tr("Paste here"), "Ctrl+V") {
                let id = db.id();
                db.decks[di].slides[st.slide].elements.push(Element { id, x: at.x - e.w / 2.0, y: at.y - e.h / 2.0, ..e });
                st.selected = Some(id);
            }
        }
        crate::menu::separator(m);
        if crate::menu::item_key(m, ph::CORNERS_OUT, tr("Zoom to fit"), "Ctrl+0") {
            st.glide(m.ctx(), 1.0, egui::Vec2::ZERO);
        }
        if crate::menu::item(m, ph::MAGNIFYING_GLASS_PLUS, tr("Zoom to 200%")) {
            st.glide(m.ctx(), 2.0, egui::Vec2::ZERO);
        }
    });

    // shadow and slide
    ui.painter().rect_filled(rect.translate(vec2(0.0, 6.0)).expand(2.0), cr(4), Color32::from_black_alpha(60));
    paint_slide(ui, rect, &db.decks[di].slides[st.slide], media, st.editing);
    // switching slides fades the new one in
    {
        let key = (db.decks[di].id << 16) + st.slide as u64;
        let k = crate::anim::since(ui.ctx(), egui::Id::new("slide-fade"), key, 0.0, crate::anim::MED);
        if k < 1.0 {
            let bg = db.decks[di].slides[st.slide].bg;
            ui.painter().rect_filled(rect, 0.0, Color32::from_rgba_unmultiplied(bg[0], bg[1], bg[2], ((1.0 - k) * 255.0) as u8));
        }
    }

    let to_screen = |e: &Element| Rect::from_min_size(pos2(rect.left() + e.x * s, rect.top() + e.y * s), vec2(e.w * s, e.h * s));
    let pointer_slide = |p: Pos2| pos2((p.x - rect.left()) / s, (p.y - rect.top()) / s);

    // element hit areas, in paint order so the top one wins
    let els: Vec<Element> = db.decks[di].slides[st.slide].elements.clone();
    for e in &els {
        let r = to_screen(e).expand(if e.kind == ElKind::Line { 6.0 } else { 0.0 });
        let resp = ui.interact(r, ui.id().with(("el", e.id)), Sense::click_and_drag());
        if resp.hovered() && st.selected != Some(e.id) {
            ui.painter().rect_stroke(r, cr(2), Stroke::new(1.0, dim(accent(), 0.6)), StrokeKind::Outside);
        }
        if resp.clicked() || resp.drag_started() {
            st.selected = Some(e.id);
            if st.editing != Some(e.id) {
                st.editing = None;
            }
        }
        if resp.double_clicked() && e.kind == ElKind::Text {
            st.editing = Some(e.id);
        }
        if resp.drag_started() && st.editing != Some(e.id) {
            if let Some(p) = resp.interact_pointer_pos() {
                st.drag = Some(Drag { el: e.id, handle: Handle::Move, start: pointer_slide(p), orig: [e.x, e.y, e.w, e.h] });
            }
        }
        let eid = e.id;
        crate::menu::context(ui, r, ("deck-el", eid), |m| {
            st.selected = Some(eid);
            let els = &mut db.decks[di].slides[st.slide].elements;
            if e.kind == ElKind::Text && crate::menu::item(m, ph::PENCIL_SIMPLE, tr("Edit text")) {
                st.editing = Some(eid);
            }
            if crate::menu::item_key(m, ph::COPY, tr("Duplicate"), "Ctrl+D") {
                let nid = db.id();
                db.decks[di].slides[st.slide].elements.push(Element { id: nid, x: e.x + 40.0, y: e.y + 40.0, ..e.clone() });
                st.selected = Some(nid);
                return;
            }
            if crate::menu::item_key(m, ph::CLIPBOARD_TEXT, tr("Copy"), "Ctrl+C") {
                crate::clip::mark_copied(if e.kind == ElKind::Text { Some(e.text.as_str()) } else { None });
                st.copied = Some(e.clone());
                crate::overlay::notify(m.ctx(), ph::COPY, tr("Copied"));
            }
            crate::menu::separator(m);
            let pos = els.iter().position(|x| x.id == eid);
            if let Some(pos) = pos {
                if crate::menu::item(m, ph::ARROW_LINE_UP, tr("Bring to front")) {
                    let x = els.remove(pos);
                    els.push(x);
                }
                if crate::menu::item(m, ph::ARROW_UP, tr("Bring forward")) && pos + 1 < els.len() {
                    els.swap(pos, pos + 1);
                }
                if crate::menu::item(m, ph::ARROW_DOWN, tr("Send backward")) && pos > 0 {
                    els.swap(pos, pos - 1);
                }
                if crate::menu::item(m, ph::ARROW_LINE_DOWN, tr("Send to back")) {
                    let x = els.remove(pos);
                    els.insert(0, x);
                }
            }
            crate::menu::separator(m);
            if crate::menu::item(m, ph::ALIGN_CENTER_HORIZONTAL, tr("Center on slide")) {
                if let Some(x) = els.iter_mut().find(|x| x.id == eid) {
                    x.x = ((SW - x.w) / 2.0).round();
                    x.y = ((SH - x.h) / 2.0).round();
                }
            }
            crate::menu::separator(m);
            if crate::menu::danger(m, ph::TRASH, tr("Delete")) {
                els.retain(|x| x.id != eid);
                st.selected = None;
                crate::overlay::notify(m.ctx(), ph::TRASH, tr("Deleted. Ctrl+Z brings it back"));
            }
        });
    }

    // selection + handles
    if let Some(sel) = st.selected.and_then(|id| els.iter().find(|e| e.id == id)) {
        let r = to_screen(sel);
        ui.painter().rect_stroke(r, cr(2), Stroke::new(1.5, accent()), StrokeKind::Outside);
        if st.editing != Some(sel.id) {
            for (k, c) in [r.left_top(), r.right_top(), r.left_bottom(), r.right_bottom()].iter().enumerate() {
                let hr = Rect::from_center_size(*c, vec2(10.0, 10.0));
                let resp = ui.interact(hr.expand(3.0), ui.id().with(("h", sel.id, k)), Sense::drag());
                ui.painter().rect(hr, cr(2), Color32::WHITE, Stroke::new(1.0, accent()), StrokeKind::Inside);
                if resp.hovered() || resp.dragged() {
                    ui.ctx().set_cursor_icon(if k == 0 || k == 3 { egui::CursorIcon::ResizeNwSe } else { egui::CursorIcon::ResizeNeSw });
                }
                if resp.drag_started() {
                    if let Some(p) = resp.interact_pointer_pos() {
                        st.drag = Some(Drag { el: sel.id, handle: Handle::Corner(k as u8), start: pointer_slide(p), orig: [sel.x, sel.y, sel.w, sel.h] });
                    }
                }
            }
        }
    }

    // drag
    if let Some(d) = st.drag {
        let (down, p, shift) = ui.ctx().input(|i| (i.pointer.primary_down(), i.pointer.interact_pos(), i.modifiers.shift));
        if !down {
            st.drag = None;
        } else if let Some(p) = p {
            let cur = pointer_slide(p);
            let dx = cur.x - d.start.x;
            let dy = cur.y - d.start.y;
            let [ox, oy, ow, oh] = d.orig;
            // what things snap to: the slide, its safe margins, and every other element; Alt moves freely
            let snap_on = !db.settings.no_snap && !ui.ctx().input(|i| i.modifiers.alt);
            let mut others: Vec<Rect> = vec![Rect::from_min_size(pos2(0.0, 0.0), vec2(SW, SH)), Rect::from_min_max(pos2(120.0, 96.0), pos2(SW - 120.0, SH - 96.0))];
            others.extend(db.decks[di].slides[st.slide].elements.iter().filter(|e| e.id != d.el).map(|e| Rect::from_min_size(pos2(e.x, e.y), vec2(e.w, e.h))));
            let mut guides: Vec<[Pos2; 2]> = vec![];
            if let Some(e) = db.decks[di].slides[st.slide].elements.iter_mut().find(|e| e.id == d.el) {
                match d.handle {
                    Handle::Move => {
                        // line up with the slide (edges, center, safe margins) and the other elements
                        let r = Rect::from_min_size(pos2(ox + dx, oy + dy), vec2(ow, oh));
                        let snapped = if snap_on { crate::snap::moving(r, &others, 8.0 / s) } else { crate::snap::Snapped { shift: egui::Vec2::ZERO, guides: vec![] } };
                        e.x = (r.left() + snapped.shift.x).round();
                        e.y = (r.top() + snapped.shift.y).round();
                        guides = snapped.guides;
                    }
                    Handle::Corner(k) => {
                        let (mut x0, mut y0, mut x1, mut y1) = (ox, oy, ox + ow, oy + oh);
                        match k {
                            0 => {
                                x0 += dx;
                                y0 += dy;
                            }
                            1 => {
                                x1 += dx;
                                y0 += dy;
                            }
                            2 => {
                                x0 += dx;
                                y1 += dy;
                            }
                            _ => {
                                x1 += dx;
                                y1 += dy;
                            }
                        }
                        let mut w = (x1 - x0).max(8.0);
                        let mut h = (y1 - y0).max(4.0);
                        let keep = (e.kind == ElKind::Image) != shift;
                        if keep && oh > 0.0 {
                            let a = ow / oh;
                            if w / h > a {
                                h = w / a;
                            } else {
                                w = h * a;
                            }
                        }
                        let right = k == 1 || k == 3;
                        let bottom = k == 2 || k == 3;
                        let mut r = Rect::from_min_size(pos2(if right { ox } else { ox + ow - w }, if bottom { oy } else { oy + oh - h }), vec2(w, h));
                        if snap_on {
                            let (r2, g) = crate::snap::resizing(r, &others, 8.0 / s, right, bottom, keep);
                            if r2.width() >= 8.0 && r2.height() >= 4.0 {
                                r = r2;
                                guides = g;
                            }
                        }
                        e.w = r.width().round();
                        e.h = r.height().round();
                        e.x = r.left().round();
                        e.y = r.top().round();
                    }
                }
            }
            crate::snap::draw(ui.painter(), &guides, |q| pos2(rect.left() + q.x * s, rect.top() + q.y * s));
        }
    }

    // inline text editing
    if let Some(eid) = st.editing {
        if let Some(e) = db.decks[di].slides[st.slide].elements.iter_mut().find(|e| e.id == eid) {
            let r = Rect::from_min_size(pos2(rect.left() + e.x * s, rect.top() + e.y * s), vec2(e.w * s, (e.h * s).max(e.size * s * 1.4)));
            let font = if e.bold { fm(e.size * s) } else { f(e.size * s) };
            let resp = ui.put(
                r,
                egui::TextEdit::multiline(&mut e.text)
                    .font(font)
                    .text_color(c32(e.fill))
                    .frame(false)
                    .margin(vec2(0.0, 0.0))
                    .horizontal_align(match e.align {
                        HAlign::Left => egui::Align::Min,
                        HAlign::Center => egui::Align::Center,
                        HAlign::Right => egui::Align::Max,
                    })
                    .desired_width(r.width()),
            );
            if !resp.has_focus() && !resp.lost_focus() {
                resp.request_focus();
            }
            if resp.lost_focus() || ui.input(|i| i.key_pressed(Key::Escape)) {
                st.editing = None;
            }
        } else {
            st.editing = None;
        }
    }

    // live cursors on this slide
    if let Some(doc) = db.decks[di].cloud.as_ref().map(|c| c.doc.clone()) {
        let hover = ui.ctx().input(|i| i.pointer.hover_pos()).filter(|p| stage.contains(*p) && !ui.ctx().is_pointer_over_area());
        crate::live::here(&doc, hover.map(|p| {
            let q = pointer_slide(p);
            (q.x, q.y)
        }), st.slide as i64, &st.selected.into_iter().collect::<Vec<_>>());
        let peers = crate::live::peers(&doc);
        for p in peers.iter().filter(|p| p.slide == st.slide as i64) {
            for id in &p.sel {
                if let Some(e) = db.decks[di].slides.get(st.slide).and_then(|sl| sl.elements.iter().find(|e| e.id == *id)) {
                    let r = Rect::from_min_size(pos2(rect.left() + e.x * s, rect.top() + e.y * s), vec2(e.w * s, e.h * s));
                    crate::live::draw_selection(ui.painter(), r, &p.name, crate::live::color_of(&p.id));
                }
            }
        }
        for p in peers.into_iter().filter(|p| p.inside && p.slide == st.slide as i64) {
            let target = pos2(rect.left() + p.x * s, rect.top() + p.y * s);
            let at = crate::anim::pos(ui.ctx(), egui::Id::new(("peer-cursor", p.sid.as_str())), target, 0.1);
            if stage.contains(at) {
                crate::live::draw_cursor(ui.painter(), at, &p.name, crate::live::color_of(&p.id));
            }
        }
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(50));
    }

    // zoom control, bottom right of the stage
    {
        let zr = Rect::from_min_size(pos2(stage.right() - 172.0, stage.bottom() - 44.0), vec2(164.0, 36.0));
        let mut zui = ui.new_child(egui::UiBuilder::new().max_rect(zr).layout(egui::Layout::left_to_right(egui::Align::Center)));
        zui.painter().rect(zr, cr(10), CARD, Stroke::new(1.0, HAIR_STRONG), StrokeKind::Inside);
        zui.add_space(4.0);
        zui.spacing_mut().item_spacing.x = 0.0;
        if icon_button(&mut zui, ph::MINUS, tr("Zoom out (Ctrl+-)")).clicked() {
            let z = (st.zoom / 1.25).max(0.25);
            st.glide(zui.ctx(), z, st.pan * (z / st.zoom));
        }
        let (lr, lresp) = zui.allocate_exact_size(vec2(52.0, 28.0), Sense::click());
        zui.painter().text(lr.center(), Align2::CENTER_CENTER, format!("{:.0}%", st.zoom * 100.0), mono(12.0), TEXT2);
        if lresp.on_hover_text(tr("Back to fit")).clicked() {
            st.glide(zui.ctx(), 1.0, egui::Vec2::ZERO);
        }
        if icon_button(&mut zui, ph::PLUS, tr("Zoom in (Ctrl+=)")).clicked() {
            let z = (st.zoom * 1.25).min(8.0);
            st.glide(zui.ctx(), z, st.pan * (z / st.zoom));
        }
        if icon_button(&mut zui, ph::CORNERS_OUT, tr("Fit (Ctrl+0)")).clicked() {
            st.glide(zui.ctx(), 1.0, egui::Vec2::ZERO);
        }
    }

    // keys
    if !ui.ctx().wants_keyboard_input() {
        let (zin, zout, zfit) = ui.input(|i| {
            let c = i.modifiers.command;
            (c && (i.key_pressed(Key::Equals) || i.key_pressed(Key::Plus)), c && i.key_pressed(Key::Minus), c && i.key_pressed(Key::Num0))
        });
        if zin {
            let z = (st.zoom * 1.25).min(8.0);
            st.glide(ui.ctx(), z, st.pan * (z / st.zoom));
        }
        if zout {
            let z = (st.zoom / 1.25).max(0.25);
            st.glide(ui.ctx(), z, st.pan * (z / st.zoom));
        }
        if zfit {
            st.glide(ui.ctx(), 1.0, egui::Vec2::ZERO);
        }
        let (del, dup, arrows, shift) = ui.input(|i| {
            (
                i.key_pressed(Key::Delete) || i.key_pressed(Key::Backspace),
                i.modifiers.command && i.key_pressed(Key::D),
                [i.key_pressed(Key::ArrowLeft), i.key_pressed(Key::ArrowRight), i.key_pressed(Key::ArrowUp), i.key_pressed(Key::ArrowDown)],
                i.modifiers.shift,
            )
        });
        if let Some(id) = st.selected {
            let step = if shift { 40.0 } else { 4.0 };
            let els = &mut db.decks[di].slides[st.slide].elements;
            if del {
                els.retain(|e| e.id != id);
                st.selected = None;
                crate::overlay::notify(ui.ctx(), egui_phosphor::regular::TRASH, crate::i18n::tr("Deleted. Ctrl+Z brings it back"));
            } else if let Some(e) = els.iter_mut().find(|e| e.id == id) {
                if arrows[0] {
                    e.x -= step;
                }
                if arrows[1] {
                    e.x += step;
                }
                if arrows[2] {
                    e.y -= step;
                }
                if arrows[3] {
                    e.y += step;
                }
            }
            if dup {
                if let Some(e) = db.decks[di].slides[st.slide].elements.iter().find(|e| e.id == id).cloned() {
                    let nid = db.id();
                    db.decks[di].slides[st.slide].elements.push(Element { id: nid, x: e.x + 40.0, y: e.y + 40.0, ..e });
                    st.selected = Some(nid);
                }
            }
        } else {
            let n = db.decks[di].slides.len();
            if arrows[1] || arrows[3] {
                st.slide = (st.slide + 1).min(n - 1);
            }
            if arrows[0] || arrows[2] {
                st.slide = st.slide.saturating_sub(1);
            }
        }
    }
}

fn color_row(ui: &mut Ui, label: &str, c: &mut [u8; 4]) {
    ui.horizontal(|ui| {
        let mut col = c32(*c);
        if egui::color_picker::color_edit_button_srgba(ui, &mut col, egui::color_picker::Alpha::OnlyBlend).changed() {
            *c = arr(col);
        }
        ui.label(RichText::new(label).color(TEXT2));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            // a few swatches from the clip palette plus white and ink
            for sw in [Color32::from_rgb(20, 20, 22), Color32::from_rgb(237, 237, 237), accent(), CLIP[0], CLIP[3]] {
                let (r, resp) = ui.allocate_exact_size(vec2(16.0, 16.0), Sense::click());
                ui.painter().circle_filled(r.center(), 7.0, sw);
                ui.painter().circle_stroke(r.center(), 7.0, Stroke::new(1.0, HAIR_STRONG));
                if resp.clicked() {
                    let a = c[3];
                    *c = arr(sw);
                    c[3] = a;
                }
            }
        });
    });
}

fn inspector(ui: &mut Ui, st: &mut State, db: &mut Db, di: usize, media: &mut Media) {
    let fade = crate::anim::since(ui.ctx(), egui::Id::new("deck-insp-fade"), st.selected.unwrap_or(u64::MAX - st.slide as u64), 0.0, crate::anim::FAST + 0.06);
    panel_frame(16).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.set_min_height(ui.available_height());
        ui.multiply_opacity(fade);
        egui::ScrollArea::vertical().id_salt("d-insp").auto_shrink(false).show(ui, |ui| {
            let si = st.slide;
            let sel = st.selected.and_then(|id| db.decks[di].slides[si].elements.iter().position(|e| e.id == id));
            if let Some(ei) = sel {
                let mut layer: Option<isize> = None;
                let mut delete = false;
                let mut dup = false;
                {
                    let e = &mut db.decks[di].slides[si].elements[ei];
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(match e.kind {
                            ElKind::Text => crate::i18n::tr("Text"),
                            ElKind::Rect => crate::i18n::tr("Rectangle"),
                            ElKind::Ellipse => crate::i18n::tr("Ellipse"),
                            ElKind::Image => crate::i18n::tr("Image"),
                            ElKind::Line => crate::i18n::tr("Line"),
                        }).font(fm(15.0)));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if icon_button(ui, ph::X, crate::i18n::tr("Deselect")).clicked() {
                                st.selected = None;
                            }
                        });
                    });
                    field_label(ui, crate::i18n::tr("Position and size"));
                    egui::Grid::new("pos").num_columns(4).spacing(vec2(6.0, 6.0)).show(ui, |ui| {
                        ui.label(muted(crate::i18n::tr("X")));
                        ui.add(egui::DragValue::new(&mut e.x).speed(1.0));
                        ui.label(muted(crate::i18n::tr("Y")));
                        ui.add(egui::DragValue::new(&mut e.y).speed(1.0));
                        ui.end_row();
                        ui.label(muted(crate::i18n::tr("W")));
                        ui.add(egui::DragValue::new(&mut e.w).speed(1.0).range(4.0..=4000.0));
                        ui.label(muted(crate::i18n::tr("H")));
                        ui.add(egui::DragValue::new(&mut e.h).speed(1.0).range(1.0..=4000.0));
                        ui.end_row();
                    });
                    match e.kind {
                        ElKind::Text => {
                            field_label(ui, crate::i18n::tr("Text"));
                            text_area(ui, &mut e.text, crate::i18n::tr("Type here"), 3);
                            field_label(ui, crate::i18n::tr("Size"));
                            ui.add(egui::Slider::new(&mut e.size, 12.0..=240.0).step_by(1.0));
                            ui.horizontal(|ui| {
                                ui.toggle_value(&mut e.bold, crate::i18n::tr("Medium weight"));
                                ui.add_space(8.0);
                                segmented(ui, &mut e.align, &[(HAlign::Left, crate::i18n::tr("Left")), (HAlign::Center, crate::i18n::tr("Center")), (HAlign::Right, crate::i18n::tr("Right"))]);
                            });
                            field_label(ui, crate::i18n::tr("Color"));
                            color_row(ui, crate::i18n::tr("Text"), &mut e.fill);
                        }
                        ElKind::Rect | ElKind::Ellipse => {
                            field_label(ui, crate::i18n::tr("Fill"));
                            color_row(ui, crate::i18n::tr("Fill"), &mut e.fill);
                            field_label(ui, crate::i18n::tr("Border"));
                            color_row(ui, crate::i18n::tr("Border"), &mut e.stroke);
                            ui.add(egui::Slider::new(&mut e.stroke_w, 0.0..=40.0).text("width"));
                            if e.kind == ElKind::Rect {
                                field_label(ui, crate::i18n::tr("Corner radius"));
                                ui.add(egui::Slider::new(&mut e.radius, 0.0..=300.0));
                            }
                        }
                        ElKind::Line => {
                            field_label(ui, crate::i18n::tr("Color"));
                            color_row(ui, crate::i18n::tr("Line"), &mut e.fill);
                            field_label(ui, crate::i18n::tr("Thickness"));
                            ui.add(egui::Slider::new(&mut e.h, 1.0..=60.0));
                        }
                        ElKind::Image => {
                            field_label(ui, crate::i18n::tr("Corner radius"));
                            ui.add(egui::Slider::new(&mut e.radius, 0.0..=300.0));
                            ui.label(muted(crate::i18n::tr("Images keep their shape when resized. Hold Shift to stretch.")));
                            if ghost_button(ui, ph::IMAGE, crate::i18n::tr("Replace image")).clicked() {
                                if let Some(p) = rfd::FileDialog::new().add_filter(crate::i18n::tr("Images"), &["png", "jpg", "jpeg", "webp", "gif", "bmp"]).pick_file() {
                                    if let Some(n) = media.import(&p) {
                                        e.image = Some(n);
                                    }
                                }
                            }
                        }
                    }
                    ui.add_space(12.0);
                    field_label(ui, crate::i18n::tr("Arrange"));
                    ui.horizontal_wrapped(|ui| {
                        if ghost_button(ui, ph::ARROW_UP, crate::i18n::tr("Forward")).clicked() {
                            layer = Some(1);
                        }
                        if ghost_button(ui, ph::ARROW_DOWN, crate::i18n::tr("Back")).clicked() {
                            layer = Some(-1);
                        }
                        if ghost_button(ui, "", crate::i18n::tr("Center")).clicked() {
                            e.x = ((SW - e.w) / 2.0).round();
                            e.y = ((SH - e.h) / 2.0).round();
                        }
                    });
                    ui.horizontal(|ui| {
                        if ghost_button(ui, ph::COPY, crate::i18n::tr("Duplicate")).clicked() {
                            dup = true;
                        }
                        if ghost_button(ui, ph::TRASH, crate::i18n::tr("Delete")).clicked() {
                            delete = true;
                        }
                    });
                }
                let els = &mut db.decks[di].slides[si].elements;
                if let Some(d) = layer {
                    let j = ei as isize + d;
                    if j >= 0 && (j as usize) < els.len() {
                        els.swap(ei, j as usize);
                    }
                }
                if dup {
                    let e = els[ei].clone();
                    let nid = db.id();
                    db.decks[di].slides[si].elements.push(Element { id: nid, x: e.x + 40.0, y: e.y + 40.0, ..e });
                    st.selected = Some(nid);
                } else if delete {
                    els.remove(ei);
                    st.selected = None;
                }
            } else {
                let projects: Vec<(u64, String)> = db.projects.iter().map(|p| (p.id, p.title.clone())).collect();
                let mut del_slide = false;
                let mut dup_slide = false;
                let mut del_deck = false;
                {
                    let deck = &mut db.decks[di];
                    ui.label(muted(crate::i18n::tr("Deck")));
                    ui.add(egui::TextEdit::singleline(&mut deck.name).font(fm(16.0)).frame(false).desired_width(f32::INFINITY));
                    field_label(ui, crate::i18n::tr("Project"));
                    let cur = projects.iter().find(|p| Some(p.0) == deck.project_id).map(|p| p.1.clone()).unwrap_or(crate::i18n::tr("No project").into());
                    egui::ComboBox::from_id_salt("deck-proj").width(ui.available_width()).selected_text(cur).show_ui(ui, |ui| {
                        ui.selectable_value(&mut deck.project_id, None, crate::i18n::tr("No project"));
                        for (id, t) in &projects {
                            ui.selectable_value(&mut deck.project_id, Some(*id), t);
                        }
                    });
                    ui.add_space(12.0);
                    hairline_h(ui);
                    ui.add_space(8.0);
                    let slide = &mut deck.slides[si];
                    ui.label(RichText::new(crate::i18n::fmt(crate::i18n::tr("Slide {}"), &[&(si + 1)])).font(fm(15.0)));
                    field_label(ui, crate::i18n::tr("Background"));
                    let mut bg = [slide.bg[0], slide.bg[1], slide.bg[2], 255];
                    color_row(ui, crate::i18n::tr("Background"), &mut bg);
                    slide.bg = [bg[0], bg[1], bg[2]];
                    field_label(ui, crate::i18n::tr("Speaker notes"));
                    text_area(ui, &mut slide.notes, crate::i18n::tr("What to say on this slide"), 4);
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        if ghost_button(ui, ph::COPY, crate::i18n::tr("Duplicate slide")).clicked() {
                            dup_slide = true;
                        }
                        if deck.slides.len() > 1 && ghost_button(ui, ph::TRASH, crate::i18n::tr("Delete slide")).clicked() {
                            del_slide = true;
                        }
                    });
                    ui.add_space(16.0);
                    ui.label(muted(crate::i18n::tr("Double-click text to edit it on the slide. Arrows nudge, Shift+arrows move further, Ctrl+D duplicates. Drop images from Explorer onto the page.")));
                    ui.add_space(16.0);
                    if !st.confirm_delete {
                        if ui.add(egui::Button::new(RichText::new(format!("{}  {}", ph::TRASH, crate::i18n::tr("Delete deck"))).color(TEXT2)).frame(false)).clicked() {
                            st.confirm_delete = true;
                        }
                    } else {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(crate::i18n::tr("Delete for good?")).color(NEG));
                            if ui.button(crate::i18n::tr("Delete")).clicked() {
                                del_deck = true;
                            }
                            if ui.button(crate::i18n::tr("Keep")).clicked() {
                                st.confirm_delete = false;
                            }
                        });
                    }
                }
                if dup_slide {
                    let mut s = db.decks[di].slides[si].clone();
                    s.id = db.id();
                    for e in s.elements.iter_mut() {
                        e.id = db.id();
                    }
                    db.decks[di].slides.insert(si + 1, s);
                    st.slide = si + 1;
                }
                if del_slide {
                    db.decks[di].slides.remove(si);
                    st.slide = si.saturating_sub(1);
                }
                if del_deck {
                    db.decks.remove(di);
                    st.current = None;
                    st.confirm_delete = false;
                }
            }
        });
    });
}

fn present(ui: &mut Ui, st: &mut State, db: &mut Db, media: &mut Media, i: usize) {
    let Some(di) = deck_idx(st, db) else {
        st.present = None;
        return;
    };
    let screen = ui.ctx().screen_rect();
    let n = db.decks[di].slides.len();
    let i = i.min(n.saturating_sub(1));
    let (next, prev, esc) = ui.ctx().input(|inp| {
        (
            inp.key_pressed(Key::ArrowRight) || inp.key_pressed(Key::Space) || inp.key_pressed(Key::PageDown) || inp.pointer.primary_clicked(),
            inp.key_pressed(Key::ArrowLeft) || inp.key_pressed(Key::PageUp) || inp.pointer.secondary_clicked(),
            inp.key_pressed(Key::Escape),
        )
    });
    egui::Area::new(egui::Id::new("present")).order(egui::Order::Foreground).fixed_pos(screen.min).show(ui.ctx(), |ui| {
        ui.painter().rect_filled(screen, 0.0, Color32::BLACK);
        let w = screen.width().min(screen.height() * 16.0 / 9.0);
        let r = Rect::from_center_size(screen.center(), vec2(w, w * 9.0 / 16.0));
        if n > 0 {
            paint_slide(ui, r, &db.decks[di].slides[i], media, None);
        }
        ui.painter().text(screen.right_bottom() - vec2(24.0, 20.0), Align2::RIGHT_BOTTOM, crate::i18n::fmt(crate::i18n::tr("{} / {}  ·  Esc to exit"), &[&(i + 1), &(n)]), f(12.0), Color32::from_white_alpha(60));
        ui.allocate_rect(screen, Sense::click());
    });
    if esc || (next && i + 1 >= n) {
        st.present = None;
        st.slide = i;
        ui.ctx().send_viewport_cmd(egui::ViewportCommand::Fullscreen(false));
    } else if next {
        st.present = Some(i + 1);
    } else if prev {
        st.present = Some(i.saturating_sub(1));
    }
}
