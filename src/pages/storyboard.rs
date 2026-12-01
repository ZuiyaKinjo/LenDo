//! Storyboard: a small edit timeline for boards. Layers come in three kinds:
//! shots (images), text (lyrics, notes) and audio. Add as many of each as you like.
//! Ctrl or Alt + wheel zooms the timeline around the pointer, the wheel alone scrolls it.

use crate::Nav;
use crate::audio::{AUDIO_EXT, Audio, PEAKS_PER_SEC, Wave, is_audio};
use crate::clip::{self as clipboard, Pasted};
use crate::data::{Clip, Db, Layer, LayerKind, Storyboard, timecode};
use crate::i18n::{fmt, tr};
use crate::media::{Media, fit_rect};
use crate::pages::gallery::{self, Action, Card, Gallery, Template, back_button};
use crate::theme::*;
use eframe::egui::{self, Align2, Color32, Key, Rect, RichText, Sense, Stroke, StrokeKind, Ui, pos2, vec2};
use egui_phosphor::regular as ph;
use std::time::Instant;

#[derive(Clone, Copy, PartialEq)]
enum DragMode {
    Move,
    Left,
    Right,
}

#[derive(Clone, Copy)]
struct DragOp {
    clip: u64,
    mode: DragMode,
    grab: f32,
}

pub struct State {
    current: Option<u64>,
    playhead: f32,
    playing: bool,
    last_tick: Option<Instant>,
    selected: Option<u64>,
    /// layer that receives new clips
    layer: usize,
    drag: Option<DragOp>,
    snap: bool,
    loop_play: bool,
    confirm_delete: bool,
    gallery: Gallery,
    pub audio: Audio,
    /// playhead as playback left it, to notice when the user moved it
    ph_after: f32,
    scroll_x: f32,
    copied: Option<Clip>,
    /// middle mouse held over the timeline
    panning: bool,
}

impl Default for State {
    fn default() -> Self {
        Self {
            current: None,
            playhead: 0.0,
            playing: false,
            last_tick: None,
            selected: None,
            layer: 0,
            drag: None,
            snap: true,
            loop_play: false,
            confirm_delete: false,
            gallery: Gallery::default(),
            audio: Audio::default(),
            ph_after: 0.0,
            scroll_x: 0.0,
            copied: None,
            panning: false,
        }
    }
}

impl State {
    pub fn open(&mut self, id: u64) {
        self.current = Some(id);
        self.playhead = 0.0;
        self.selected = None;
        self.layer = 0;
        self.scroll_x = 0.0;
        self.pause();
    }
    /// The open storyboard and its playhead, for reference windows that follow along.
    pub fn now(&self) -> Option<(u64, f32)> {
        self.current.map(|id| (id, self.playhead))
    }
    pub fn pause(&mut self) {
        self.playing = false;
        self.audio.stop_all();
    }
}

const CAMERA: [&str; 14] = [
    "Static", "Push in", "Pull out", "Pan left", "Pan right", "Tilt up", "Tilt down", "Tracking", "Handheld", "ECU", "Close up", "Medium", "Wide", "Zoom",
];

const FPS_PRESETS: [u32; 8] = [12, 15, 24, 25, 30, 48, 50, 60];

fn kind_icon(k: LayerKind) -> &'static str {
    match k {
        LayerKind::Shots => ph::IMAGE,
        LayerKind::Text => ph::TEXT_T,
        LayerKind::Audio => ph::MUSIC_NOTES,
    }
}

fn layer_h(k: LayerKind) -> f32 {
    match k {
        LayerKind::Shots => 80.0,
        LayerKind::Text => 40.0,
        LayerKind::Audio => 56.0,
    }
}

fn kind_name(k: LayerKind) -> &'static str {
    match k {
        LayerKind::Shots => tr("Shots"),
        LayerKind::Text => tr("Text"),
        LayerKind::Audio => tr("Audio"),
    }
}

fn new_from_template(db: &mut Db, key: &str) -> u64 {
    let id = db.id();
    let fps = db.settings.default_fps;
    let (name, length, bpm) = match key {
        "mv" => (tr("Full MV"), 210.0, 128.0),
        "teaser" => (tr("Teaser"), 30.0, 120.0),
        "opening" => (tr("Stream opening"), 20.0, 140.0),
        _ => (tr("New storyboard"), 60.0, 120.0),
    };
    let mut sb = Storyboard { id, fps, name: name.to_string(), length, bpm, ..Default::default() };
    let aid = db.id();
    sb.layers.push(Layer::new(aid, tr("Song"), LayerKind::Audio));
    db.storyboards.push(sb);
    id
}

fn gallery_view(ui: &mut Ui, st: &mut State, db: &mut Db, media: &mut Media) {
    let cards: Vec<Card> = db
        .storyboards
        .iter()
        .map(|s| {
            let shots = s.clips.iter().filter(|c| s.layers.get(c.track).is_some_and(|l| l.kind == LayerKind::Shots)).count();
            Card {
                id: s.id,
                title: s.name.clone(),
                project: s.project_id,
                updated: s.updated,
                meta: format!("{} · {} · {} BPM", fmt(tr("{} shots"), &[&shots]), &timecode(s.length, s.fps)[3..8], s.bpm),
            }
        })
        .collect();
    let templates = [
        Template { key: "blank", label: "Blank", icon: ph::PLUS, color: TEXT2 },
        Template { key: "mv", label: "Full MV", icon: ph::MUSIC_NOTES, color: CLIP[0] },
        Template { key: "teaser", label: "Teaser", icon: ph::FILM_STRIP, color: CLIP[1] },
        Template { key: "opening", label: "Stream opening", icon: ph::PLAY, color: CLIP[3] },
    ];
    let actions = {
        let sbs = &db.storyboards;
        let audio = &mut st.audio;
        gallery::show(ui, &mut st.gallery, db, "Storyboard", ph::FILM_STRIP, "Storyboards", &templates, &cards, |ui, r, id| {
            if let Some(sb) = sbs.iter().find(|s| s.id == id) {
                thumb(ui, r, sb, media, audio);
            }
        })
    };
    for a in actions {
        match a {
            Action::Open(id) => st.open(id),
            Action::New(k) => {
                let id = new_from_template(db, k);
                st.open(id);
            }
            Action::Rename(id, n) => {
                if let Some(s) = db.storyboards.iter_mut().find(|s| s.id == id) {
                    s.name = n;
                }
            }
            Action::Link(id, p) => {
                if let Some(s) = db.storyboards.iter_mut().find(|s| s.id == id) {
                    s.project_id = p;
                }
            }
            Action::Duplicate(id) => {
                if let Some(mut s) = db.storyboards.iter().find(|s| s.id == id).cloned() {
                    s.id = db.id();
                    s.name = format!("{} {}", s.name, tr("copy"));
                    for c in s.clips.iter_mut() {
                        c.id = db.id();
                    }
                    s.created = crate::data::now_ts();
                    s.updated = s.created;
                    db.storyboards.push(s);
                }
            }
            Action::Delete(id) => db.storyboards.retain(|s| s.id != id),
        }
    }
}

/// Gallery preview: four frames on top, every layer in miniature underneath.
fn thumb(ui: &mut Ui, r: Rect, sb: &Storyboard, media: &mut Media, audio: &mut Audio) {
    let pa = ui.painter().clone();
    pa.rect_filled(r, cr(11), Color32::from_rgb(12, 12, 13));
    let mut shots: Vec<&Clip> = sb.clips.iter().filter(|c| sb.layers.get(c.track).is_some_and(|l| l.kind == LayerKind::Shots)).collect();
    shots.sort_by(|a, b| a.start.total_cmp(&b.start));
    let strip = Rect::from_min_max(r.min + vec2(10.0, 10.0), pos2(r.right() - 10.0, r.bottom() - r.height() * 0.32));
    let n = 4;
    let gap = 6.0;
    let fw = (strip.width() - gap * (n as f32 - 1.0)) / n as f32;
    for i in 0..n {
        let fh = (fw * 9.0 / 16.0).min(strip.height());
        let fr = Rect::from_min_size(pos2(strip.left() + i as f32 * (fw + gap), strip.center().y - fh / 2.0), vec2(fw, fh));
        match shots.get(i) {
            Some(c) => {
                if let Some(tex) = c.image.as_ref().and_then(|n| media.texture(ui.ctx(), n)) {
                    let (dst, uv) = fit_rect(fr, tex.size_vec2(), true);
                    pa.add(egui::Shape::Rect(egui::epaint::RectShape::filled(dst, cr(4), Color32::WHITE).with_texture(tex.id(), uv)));
                } else {
                    pa.rect_filled(fr, cr(4), dim(clip(c.color), 0.35));
                    pa.with_clip_rect(fr.shrink(4.0)).text(fr.left_top() + vec2(6.0, 6.0), Align2::LEFT_TOP, &c.title, f(10.0), TEXT2);
                }
            }
            None => {
                pa.rect_filled(fr, cr(4), RAISED);
            }
        }
    }
    let tl = Rect::from_min_max(pos2(r.left() + 10.0, strip.bottom() + 8.0), pos2(r.right() - 10.0, r.bottom() - 10.0));
    let len = sb.length.max(1.0);
    let x = |t: f32| tl.left() + (t / len).clamp(0.0, 1.0) * tl.width();
    let lh = tl.height() / sb.layers.len().max(1) as f32;
    for c in &sb.clips {
        let Some(layer) = sb.layers.get(c.track) else { continue };
        let y = tl.top() + c.track as f32 * lh;
        let cr_ = Rect::from_min_max(pos2(x(c.start), y + 1.0), pos2(x(c.start + c.dur).max(x(c.start) + 1.0), y + lh - 1.0));
        if layer.kind == LayerKind::Audio {
            if let Some(Wave::Ready(peaks, _)) = c.audio.as_ref().map(|n| audio.wave(ui.ctx(), n)) {
                let cols = cr_.width() as usize;
                for k in 0..cols {
                    let t = c.src_in + k as f32 / cr_.width().max(1.0) * c.dur;
                    let p = peaks.get((t * PEAKS_PER_SEC) as usize).copied().unwrap_or(0.0);
                    let h = (p * cr_.height() * 0.45).max(0.5);
                    pa.line_segment([pos2(cr_.left() + k as f32, cr_.center().y - h), pos2(cr_.left() + k as f32, cr_.center().y + h)], Stroke::new(1.0, dim(CLIP[3], 0.8)));
                }
                continue;
            }
        }
        pa.rect_filled(cr_, cr(2), dim(clip(c.color), 0.8));
    }
}

/// The layer new clips of this kind go to: the selected one if it fits, else the first of that kind, else a new one.
fn layer_of(st: &State, db: &mut Db, idx: usize, kind: LayerKind) -> usize {
    let sb = &db.storyboards[idx];
    if sb.layers.get(st.layer).is_some_and(|l| l.kind == kind) {
        return st.layer;
    }
    if let Some(i) = sb.layers.iter().position(|l| l.kind == kind) {
        return i;
    }
    let id = db.id();
    let sb = &mut db.storyboards[idx];
    sb.layers.push(Layer::new(id, kind_name(kind), kind));
    sb.layers.len() - 1
}

fn add_audio(st: &mut State, db: &mut Db, idx: usize, name: String, title: String, at: f32) {
    let track = layer_of(st, db, idx, LayerKind::Audio);
    let id = db.id();
    let sb = &mut db.storyboards[idx];
    let dur = (sb.length - at).max(1.0);
    sb.clips.push(Clip { id, track, start: at, dur, title, audio: Some(name), color: 3, fit: true, ..Default::default() });
    st.selected = Some(id);
}

fn add_shot(st: &mut State, db: &mut Db, idx: usize, name: String, title: String, at: f32) -> f32 {
    let track = layer_of(st, db, idx, LayerKind::Shots);
    let id = db.id();
    let sb = &mut db.storyboards[idx];
    let dur = bar_len(sb);
    sb.clips.push(Clip { id, track, start: at, dur, title, image: Some(name), ..Default::default() });
    st.selected = Some(id);
    dur
}

fn add_text(st: &mut State, db: &mut Db, idx: usize, text: String, at: f32) {
    let track = layer_of(st, db, idx, LayerKind::Text);
    let id = db.id();
    let sb = &mut db.storyboards[idx];
    let dur = bar_len(sb);
    sb.clips.push(Clip { id, track, start: at, dur, title: text, color: 7, ..Default::default() });
    st.selected = Some(id);
}

fn file_title(p: &std::path::Path) -> String {
    p.file_stem().map(|s| s.to_string_lossy().replace(['_', '-'], " ")).unwrap_or_default()
}

fn bar_len(sb: &Storyboard) -> f32 {
    if sb.bpm > 0.0 { 60.0 / sb.bpm * 4.0 } else { 2.0 }
}

pub fn show(ui: &mut Ui, st: &mut State, db: &mut Db, media: &mut Media, nav: &mut Nav) {
    if st.current.is_some_and(|id| !db.storyboards.iter().any(|s| s.id == id)) {
        st.current = None;
    }
    if st.current.is_none() {
        st.pause();
        gallery_view(ui, st, db, media);
        return;
    }
    let full = ui.available_rect_before_wrap();

    let top = Rect::from_min_size(full.min, vec2(full.width(), 72.0));
    let mut tui = ui.new_child(egui::UiBuilder::new().max_rect(top.shrink2(vec2(24.0, 16.0))));
    top_bar(&mut tui, st, db, nav);

    let Some(idx) = st.current.and_then(|id| db.storyboards.iter().position(|s| s.id == id)) else {
        ui.allocate_rect(full, Sense::hover());
        return;
    };
    if st.layer >= db.storyboards[idx].layers.len() {
        st.layer = 0;
    }

    // files dropped from Explorer land at the playhead
    let dropped: Vec<_> = ui.ctx().input(|i| i.raw.dropped_files.iter().filter_map(|f| f.path.clone()).collect());
    let mut at = st.playhead;
    for p in dropped {
        if let Some(name) = media.import(&p) {
            if is_audio(&p) {
                add_audio(st, db, idx, name, p.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default(), st.playhead);
            } else {
                at += add_shot(st, db, idx, name, file_title(&p), at);
            }
        }
    }

    // audio clips learn their real length once the file is decoded
    for i in 0..db.storyboards[idx].clips.len() {
        let c = &db.storyboards[idx].clips[i];
        if c.fit {
            if let Some(name) = c.audio.clone() {
                match st.audio.wave(ui.ctx(), &name) {
                    Wave::Ready(_, d) => {
                        let sb = &mut db.storyboards[idx];
                        let c = &mut sb.clips[i];
                        c.dur = (d - c.src_in).max(0.1);
                        c.fit = false;
                        let end = c.start + c.dur;
                        if end > sb.length {
                            sb.length = end.ceil();
                        }
                    }
                    Wave::Failed => db.storyboards[idx].clips[i].fit = false,
                    Wave::Loading => {}
                }
            }
        }
    }

    clipboard_keys(ui, st, db, idx);
    playback(ui, st, &db.storyboards[idx]);
    keys(ui, st, db, idx);

    let tl_h = (full.height() * 0.46).clamp(280.0, 460.0);
    let mid = Rect::from_min_max(pos2(full.left(), top.bottom()), pos2(full.right(), full.bottom() - tl_h));
    let insp_w = 320.0;
    let preview_rect = Rect::from_min_max(pos2(mid.left() + 24.0, mid.top()), pos2(mid.right() - insp_w - 40.0, mid.bottom() - 16.0));
    let insp_rect = Rect::from_min_max(pos2(mid.right() - insp_w - 24.0, mid.top()), pos2(mid.right() - 24.0, mid.bottom() - 16.0));
    let tl_rect = Rect::from_min_max(pos2(full.left(), full.bottom() - tl_h), full.max);

    let mut pui = ui.new_child(egui::UiBuilder::new().max_rect(preview_rect));
    preview(&mut pui, st, &db.storyboards[idx], media);

    let mut iui = ui.new_child(egui::UiBuilder::new().max_rect(insp_rect));
    inspector(&mut iui, st, db, idx, media, nav);

    let mut lui = ui.new_child(egui::UiBuilder::new().max_rect(tl_rect));
    timeline(&mut lui, st, db, idx, media);

    ui.allocate_rect(full, Sense::hover());
}

fn top_bar(ui: &mut Ui, st: &mut State, db: &mut Db, nav: &mut Nav) {
    ui.horizontal_centered(|ui| {
        if back_button(ui, "All storyboards") {
            st.current = None;
            st.pause();
            return;
        }
        ui.add_space(8.0);
        let current_name = st.current.and_then(|id| db.storyboards.iter().find(|s| s.id == id)).map(|s| s.name.clone()).unwrap_or_default();
        egui::ComboBox::from_id_salt("sb-pick").width(260.0).selected_text(RichText::new(current_name).font(fm(15.0))).show_ui(ui, |ui| {
            for s in &db.storyboards {
                if ui.selectable_label(st.current == Some(s.id), &s.name).clicked() {
                    st.open(s.id);
                }
            }
        });
        let Some(idx) = st.current.and_then(|id| db.storyboards.iter().position(|s| s.id == id)) else { return };
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if let Some(at) = crate::refs::popout_button(ui) {
                nav.pop_ref = Some((crate::refs::STORYBOARD, db.storyboards[idx].id, at));
            }
            ui.add_space(8.0);
            if ghost_button(ui, ph::FILE_ARROW_DOWN, tr("Export shot list")).clicked() {
                export(&db.storyboards[idx], db);
            }
            ui.add_space(8.0);
            let sb = &mut db.storyboards[idx];
            ui.add(egui::DragValue::new(&mut sb.length).range(1.0..=3600.0).speed(1.0).custom_formatter(|v, _| format!("{}:{:02}", v as u32 / 60, v as u32 % 60)));
            ui.label(muted(tr("Length")));
            ui.add_space(8.0);
            ui.add(egui::DragValue::new(&mut sb.bpm).range(0.0..=400.0).speed(0.5).max_decimals(1));
            ui.label(muted("BPM"));
            ui.add_space(8.0);
            // any frame rate: type it, drag it, or pick a common one
            ui.menu_button(RichText::new(ph::CARET_DOWN).color(TEXT2), |ui| {
                for f in FPS_PRESETS {
                    if ui.selectable_label(sb.fps == f, format!("{f} fps")).clicked() {
                        sb.fps = f;
                        ui.close_menu();
                    }
                }
            });
            ui.add(egui::DragValue::new(&mut sb.fps).range(1..=240).speed(0.2).suffix(" fps")).on_hover_text(tr("Frame rate. Drag, type a number, or pick one from the list"));
            ui.label(muted("FPS"));
        });
    });
}

fn playback(ui: &mut Ui, st: &mut State, sb: &Storyboard) {
    // the user moved the playhead: restart sound from the new spot
    if (st.playhead - st.ph_after).abs() > 0.0001 {
        st.audio.stop_all();
    }
    if st.playing {
        let now = Instant::now();
        if let Some(last) = st.last_tick {
            st.playhead += (now - last).as_secs_f32();
        }
        st.last_tick = Some(now);
        if st.playhead >= sb.length {
            st.audio.stop_all();
            if st.loop_play {
                st.playhead = 0.0;
            } else {
                st.playhead = sb.length;
                st.playing = false;
            }
        }
        // every audio clip under the playhead sounds, mixed together
        let mut wanted = vec![];
        if st.playing {
            for c in &sb.clips {
                let Some(layer) = sb.layers.get(c.track) else { continue };
                let Some(name) = &c.audio else { continue };
                if layer.kind != LayerKind::Audio || layer.muted {
                    continue;
                }
                let local = st.playhead - c.start;
                let vol = c.volume * layer.volume;
                if local >= 0.0 && local < c.dur {
                    wanted.push(c.id);
                    if !st.audio.is_live(c.id) {
                        st.audio.play(c.id, name, c.src_in + local, vol);
                    } else {
                        st.audio.set_volume(c.id, vol);
                    }
                }
            }
        }
        for id in st.audio.live_ids() {
            if !wanted.contains(&id) {
                st.audio.stop(id);
            }
        }
        ui.ctx().request_repaint();
    } else {
        st.last_tick = None;
        st.audio.stop_all();
    }
    st.ph_after = st.playhead;
}

fn clipboard_keys(ui: &mut Ui, st: &mut State, db: &mut Db, idx: usize) {
    if clipboard::copy_requested(ui.ctx()) {
        if let Some(c) = st.selected.and_then(|id| db.storyboards[idx].clips.iter().find(|c| c.id == id)).cloned() {
            let text = if c.image.is_none() && c.audio.is_none() { Some(c.title.clone()) } else { None };
            clipboard::mark_copied(text.as_deref());
            st.copied = Some(c);
            crate::overlay::notify(ui.ctx(), ph::COPY, tr("Copied"));
        }
    }
    if clipboard::paste_requested(ui.ctx()) {
        match clipboard::read() {
            Some(Pasted::Internal) => {
                if let Some(c) = st.copied.clone() {
                    let id = db.id();
                    let sb = &mut db.storyboards[idx];
                    let same_kind = sb.layers.get(st.layer).map(|l| l.kind) == sb.layers.get(c.track).map(|l| l.kind);
                    let track = if same_kind { st.layer } else { c.track };
                    sb.clips.push(Clip { id, start: st.playhead, track, ..c });
                    st.selected = Some(id);
                }
            }
            Some(Pasted::Image(name)) => {
                add_shot(st, db, idx, name, tr("Pasted image").to_string(), st.playhead);
                crate::overlay::notify(ui.ctx(), ph::CLIPBOARD, tr("Image pasted as a shot"));
            }
            Some(Pasted::Text(t)) => add_text(st, db, idx, t, st.playhead),
            None => {}
        }
    }
}

fn keys(ui: &mut Ui, st: &mut State, db: &mut Db, idx: usize) {
    if ui.ctx().wants_keyboard_input() {
        return;
    }
    let sb = &mut db.storyboards[idx];
    let frame = 1.0 / sb.fps.max(1) as f32;
    let (space, del, left, right, home, end, dup) = ui.ctx().input(|i| {
        (
            i.key_pressed(Key::Space),
            i.key_pressed(Key::Delete) || i.key_pressed(Key::Backspace),
            i.key_pressed(Key::ArrowLeft),
            i.key_pressed(Key::ArrowRight),
            i.key_pressed(Key::Home),
            i.key_pressed(Key::End),
            i.modifiers.command && i.key_pressed(Key::D),
        )
    });
    if space {
        st.playing = !st.playing;
        if st.playing && st.playhead >= sb.length {
            st.playhead = 0.0;
        }
    }
    if left {
        st.playhead = (st.playhead - frame).max(0.0);
    }
    if right {
        st.playhead = (st.playhead + frame).min(sb.length);
    }
    if home {
        st.playhead = 0.0;
    }
    if end {
        st.playhead = sb.length;
    }
    if del {
        if let Some(id) = st.selected.take() {
            sb.clips.retain(|c| c.id != id);
            crate::overlay::notify(ui.ctx(), ph::TRASH, tr("Clip deleted. Ctrl+Z brings it back"));
        }
    }
    if dup {
        if let Some(c) = st.selected.and_then(|id| sb.clips.iter().find(|c| c.id == id)).cloned() {
            let nid = db.id();
            db.storyboards[idx].clips.push(Clip { id: nid, start: c.start + c.dur, ..c });
            st.selected = Some(nid);
        }
    }
}

#[derive(Clone, Copy)]
enum ClipOp {
    Color(u8),
    Split,
    Duplicate,
    Seek,
    Delete,
}

fn clip_at(sb: &Storyboard, track: usize, t: f32) -> Option<&Clip> {
    sb.clips.iter().filter(|c| c.track == track && t >= c.start && t < c.start + c.dur).max_by(|a, b| a.start.total_cmp(&b.start))
}

fn tr_cam(s: &str) -> String {
    CAMERA.iter().find(|c| **c == s).map(|c| tr(c).to_string()).unwrap_or_else(|| s.to_string())
}

fn preview(ui: &mut Ui, st: &mut State, sb: &Storyboard, media: &mut Media) {
    let r = ui.max_rect();
    let controls_h = 56.0;
    let area = Rect::from_min_max(r.min, pos2(r.right(), r.bottom() - controls_h));
    let w = area.width().min(area.height() * 16.0 / 9.0);
    let frame = Rect::from_center_size(area.center(), vec2(w, w * 9.0 / 16.0));
    ui.painter().rect_filled(frame, cr(12), Color32::from_rgb(8, 8, 9));

    // the top-most visible shot layer wins, like a comp
    let shot = sb.layers.iter().enumerate().filter(|(_, l)| l.kind == LayerKind::Shots && !l.hidden).find_map(|(i, _)| clip_at(sb, i, st.playhead));
    if let Some(c) = shot {
        let mut drew = false;
        if let Some(tex) = c.image.as_ref().and_then(|n| media.texture(ui.ctx(), n)) {
            let (dst, uv) = fit_rect(frame, tex.size_vec2(), false);
            egui::Image::new((tex.id(), dst.size())).uv(uv).corner_radius(cr(12)).paint_at(ui, dst);
            drew = true;
        }
        if !drew {
            let pa = ui.painter();
            pa.rect_filled(frame.shrink(1.0), cr(12), dim(clip(c.color), 0.18));
            pa.text(frame.center() - vec2(0.0, 12.0), Align2::CENTER_CENTER, &c.title, f(22.0), TEXT);
            if !c.camera.is_empty() {
                pa.text(frame.center() + vec2(0.0, 18.0), Align2::CENTER_CENTER, tr_cam(&c.camera), f(14.0), TEXT2);
            }
        }
    } else {
        ui.painter().text(frame.center(), Align2::CENTER_CENTER, tr("No shot at the playhead"), f(14.0), MUTED);
    }
    // first text layer is the subtitle, the others are tags in the corner
    let mut tag_row = 0;
    let mut first_text = true;
    for (i, l) in sb.layers.iter().enumerate() {
        if l.kind != LayerKind::Text || l.hidden {
            continue;
        }
        let is_sub = first_text;
        first_text = false;
        let Some(c) = clip_at(sb, i, st.playhead) else { continue };
        let pa = ui.painter();
        if is_sub {
            let g = pa.layout(c.title.clone(), fm((frame.height() / 16.0).clamp(14.0, 28.0)), Color32::WHITE, frame.width() * 0.8);
            let pos = pos2(frame.center().x - g.size().x / 2.0, frame.bottom() - g.size().y - frame.height() * 0.07);
            pa.rect_filled(Rect::from_min_size(pos, g.size()).expand2(vec2(10.0, 4.0)), cr(6), Color32::from_black_alpha(150));
            pa.galley(pos, g, Color32::WHITE);
        } else {
            let g = pa.layout_no_wrap(c.title.clone(), f(12.0), TEXT);
            let pos = pos2(frame.left() + 16.0, frame.top() + 16.0 + tag_row as f32 * 28.0);
            pa.rect_filled(Rect::from_min_size(pos, g.size()).expand2(vec2(8.0, 4.0)), cr(6), Color32::from_black_alpha(170));
            pa.rect_filled(Rect::from_min_size(pos - vec2(8.0, 4.0), vec2(3.0, g.size().y + 8.0)), cr(1), clip(c.color));
            pa.galley(pos, g, TEXT);
            tag_row += 1;
        }
    }
    ui.painter().rect_stroke(frame, cr(12), Stroke::new(1.0, HAIR), StrokeKind::Inside);

    let cr_rect = Rect::from_min_max(pos2(frame.left(), r.bottom() - controls_h + 12.0), pos2(frame.right(), r.bottom()));
    let mut cui = ui.new_child(egui::UiBuilder::new().max_rect(cr_rect));
    cui.horizontal(|ui| {
        if icon_button(ui, ph::SKIP_BACK, tr("Back to start (Home)")).clicked() {
            st.playhead = 0.0;
        }
        let (icon, tip) = if st.playing { (ph::PAUSE, tr("Pause (Space)")) } else { (ph::PLAY, tr("Play (Space)")) };
        if icon_button(ui, icon, tip).clicked() {
            st.playing = !st.playing;
            if st.playing && st.playhead >= sb.length {
                st.playhead = 0.0;
            }
        }
        ui.add_space(8.0);
        ui.label(RichText::new(timecode(st.playhead, sb.fps)).font(mono(18.0)).color(TEXT));
        ui.label(RichText::new(format!("/ {}", timecode(sb.length, sb.fps))).font(mono(13.0)).color(MUTED));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if sb.bpm > 0.0 {
                let beat = ((st.playhead - sb.offset).max(0.0) * sb.bpm / 60.0).floor() as i32;
                ui.label(RichText::new(fmt(tr("Bar {} · beat {}"), &[&(beat / 4 + 1), &(beat % 4 + 1)])).font(mono(12.0)).color(MUTED));
            }
            ui.toggle_value(&mut st.loop_play, RichText::new(tr("Loop")).font(f(12.0)));
        });
    });
}

fn inspector(ui: &mut Ui, st: &mut State, db: &mut Db, idx: usize, media: &mut Media, _nav: &mut Nav) {
    let k = crate::anim::since(ui.ctx(), egui::Id::new("sb-insp-fade"), st.selected.unwrap_or(0), 0.0, crate::anim::FAST + 0.06);
    panel_frame(16).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.set_min_height(ui.available_height());
        ui.multiply_opacity(k);
        egui::ScrollArea::vertical().id_salt("sb-insp").auto_shrink(false).show(ui, |ui| {
            let sel = st.selected.and_then(|id| db.storyboards[idx].clips.iter().position(|c| c.id == id));
            match sel {
                Some(ci) => clip_inspector(ui, st, db, idx, ci, media),
                None => board_inspector(ui, st, db, idx),
            }
        });
    });
}

fn clip_inspector(ui: &mut Ui, st: &mut State, db: &mut Db, idx: usize, ci: usize, media: &mut Media) {
    let fps = db.storyboards[idx].fps;
    let layers: Vec<(usize, String, LayerKind)> = db.storyboards[idx].layers.iter().enumerate().map(|(i, l)| (i, l.name.clone(), l.kind)).collect();
    let mut delete = false;
    let mut dup = false;
    {
        let c = &mut db.storyboards[idx].clips[ci];
        let kind = layers.get(c.track).map(|l| l.2).unwrap_or(LayerKind::Shots);
        ui.horizontal(|ui| {
            ui.label(muted(format!("{}  {}", kind_icon(kind), layers.get(c.track).map(|l| l.1.clone()).unwrap_or_default())));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if icon_button(ui, ph::X, tr("Deselect")).clicked() {
                    st.selected = None;
                }
            });
        });
        ui.add(egui::TextEdit::multiline(&mut c.title).font(fm(16.0)).frame(false).desired_rows(1).desired_width(f32::INFINITY).hint_text(tr("Shot description")));
        ui.add_space(4.0);
        ui.columns(2, |col| {
            field_label(&mut col[0], tr("Start"));
            col[0].add(egui::DragValue::new(&mut c.start).speed(1.0 / fps as f64).range(0.0..=36000.0).custom_formatter(|v, _| timecode(v as f32, fps)));
            field_label(&mut col[1], tr("Duration"));
            col[1].add(egui::DragValue::new(&mut c.dur).speed(1.0 / fps as f64).range(1.0 / fps as f32..=3600.0).custom_formatter(|v, _| format!("{:.2}s", v)));
        });
        field_label(ui, tr("Layer"));
        egui::ComboBox::from_id_salt("track").width(ui.available_width()).selected_text(layers.get(c.track).map(|l| l.1.clone()).unwrap_or_default()).show_ui(ui, |ui| {
            for (i, name, k) in &layers {
                if *k == kind {
                    ui.selectable_value(&mut c.track, *i, format!("{}  {}", kind_icon(*k), name));
                }
            }
        });
        match kind {
            LayerKind::Shots => {
                field_label(ui, tr("Camera"));
                egui::ComboBox::from_id_salt("cam").width(ui.available_width()).selected_text(if c.camera.is_empty() { tr("Not set").to_string() } else { tr_cam(&c.camera) }).show_ui(ui, |ui| {
                    for cam in CAMERA {
                        ui.selectable_value(&mut c.camera, cam.to_string(), tr(cam));
                    }
                });
                field_label(ui, tr("Image"));
                if let Some(tex) = c.image.as_ref().and_then(|n| media.texture(ui.ctx(), n)) {
                    let w = ui.available_width();
                    let (r, _) = ui.allocate_exact_size(vec2(w, w * 9.0 / 16.0), Sense::hover());
                    ui.painter().rect_filled(r, cr(8), BG_DEEP);
                    let (dst, uv) = fit_rect(r, tex.size_vec2(), false);
                    egui::Image::new((tex.id(), dst.size())).uv(uv).corner_radius(cr(8)).paint_at(ui, dst);
                }
                ui.horizontal(|ui| {
                    if ghost_button(ui, ph::IMAGE, if c.image.is_some() { tr("Replace") } else { tr("Add image") }).clicked() {
                        if let Some(p) = rfd::FileDialog::new().add_filter(tr("Images"), &["png", "jpg", "jpeg", "webp", "gif", "bmp"]).pick_file() {
                            c.image = media.import(&p);
                        }
                    }
                    if c.image.is_some() && ghost_button(ui, "", tr("Remove")).clicked() {
                        c.image = None;
                    }
                });
            }
            LayerKind::Audio => {
                field_label(ui, tr("Starts in the file at"));
                ui.add(egui::DragValue::new(&mut c.src_in).speed(0.01).range(0.0..=36000.0).suffix(" s").max_decimals(2));
                field_label(ui, tr("Volume"));
                ui.horizontal(|ui| {
                    ui.spacing_mut().slider_width = (ui.available_width() - 60.0).max(40.0);
                    ui.add(egui::Slider::new(&mut c.volume, 0.0..=1.5).show_value(false));
                    ui.label(meta(format!("{:.0}%", c.volume * 100.0)));
                });
                ui.horizontal(|ui| {
                    if ghost_button(ui, ph::MUSIC_NOTES, tr("Replace audio")).clicked() {
                        if let Some(p) = rfd::FileDialog::new().add_filter(tr("Audio"), &AUDIO_EXT).pick_file() {
                            if let Some(n) = media.import(&p) {
                                c.audio = Some(n);
                                c.src_in = 0.0;
                                c.fit = true;
                            }
                        }
                    }
                    if ghost_button(ui, "", tr("Full length")).on_hover_text(tr("Stretch the clip to the whole file")).clicked() {
                        c.src_in = 0.0;
                        c.fit = true;
                    }
                });
            }
            LayerKind::Text => {}
        }
        field_label(ui, tr("Notes"));
        text_area(ui, &mut c.note, tr("Action, timing, FX, what the client asked for"), 3);
        field_label(ui, tr("Color"));
        clip_picker(ui, &mut c.color);
        ui.add_space(12.0);
        ui.horizontal(|ui| {
            if ghost_button(ui, ph::COPY, tr("Duplicate")).on_hover_text("Ctrl+D").clicked() {
                dup = true;
            }
            if ghost_button(ui, ph::TRASH, tr("Delete")).on_hover_text(tr("Delete key")).clicked() {
                delete = true;
            }
        });
    }
    if dup {
        let c = db.storyboards[idx].clips[ci].clone();
        let nid = db.id();
        db.storyboards[idx].clips.push(Clip { id: nid, start: c.start + c.dur, ..c });
        st.selected = Some(nid);
    }
    if delete {
        let id = db.storyboards[idx].clips[ci].id;
        db.storyboards[idx].clips.retain(|c| c.id != id);
        st.selected = None;
    }
}

fn layer_menu(ui: &mut Ui, out: &mut Option<LayerKind>) {
    for (k, label) in [(LayerKind::Shots, tr("Shot layer")), (LayerKind::Text, tr("Text layer")), (LayerKind::Audio, tr("Audio layer"))] {
        if ui.button(format!("{}  {}", kind_icon(k), label)).clicked() {
            *out = Some(k);
            ui.close_menu();
        }
    }
}

fn push_layer(st: &mut State, db: &mut Db, idx: usize, k: LayerKind) {
    let id = db.id();
    db.storyboards[idx].layers.push(Layer::new(id, kind_name(k), k));
    st.layer = db.storyboards[idx].layers.len() - 1;
}

fn board_inspector(ui: &mut Ui, st: &mut State, db: &mut Db, idx: usize) {
    let projects = db.projects.clone();
    let mut delete_sb = false;
    let mut layer_op: Option<(usize, i32)> = None; // -1 up, 1 down, 0 delete
    let mut new_layer: Option<LayerKind> = None;
    {
        let sb = &mut db.storyboards[idx];
        ui.label(muted(tr("Storyboard")));
        ui.add(egui::TextEdit::singleline(&mut sb.name).font(fm(16.0)).frame(false).desired_width(f32::INFINITY));
        field_label(ui, tr("Project"));
        let cur = projects.iter().find(|p| Some(p.id) == sb.project_id).map(|p| p.title.clone()).unwrap_or(tr("No project").into());
        egui::ComboBox::from_id_salt("sb-proj").width(ui.available_width()).selected_text(cur).show_ui(ui, |ui| {
            ui.selectable_value(&mut sb.project_id, None, tr("No project"));
            for p in &projects {
                ui.selectable_value(&mut sb.project_id, Some(p.id), &p.title);
            }
        });
        field_label(ui, tr("First downbeat (seconds)"));
        ui.horizontal(|ui| {
            ui.add(egui::DragValue::new(&mut sb.offset).speed(0.01).range(0.0..=60.0).max_decimals(3));
            if sb.bpm > 0.0 && ui.small_button(tr("Set to playhead")).clicked() {
                sb.offset = st.playhead;
            }
        });

        ui.add_space(8.0);
        ui.horizontal(|ui| {
            ui.label(RichText::new(tr("Layers")).font(fm(14.0)));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.menu_button(RichText::new(format!("{}  {}", ph::PLUS, tr("Add layer"))).color(TEXT2), |ui| layer_menu(ui, &mut new_layer));
            });
        });
        ui.add_space(4.0);
        let n = sb.layers.len();
        for (i, l) in sb.layers.iter_mut().enumerate() {
            let on = st.layer == i;
            egui::Frame::NONE.fill(if on { RAISED } else { BG }).stroke(Stroke::new(1.0, HAIR)).corner_radius(cr(8)).inner_margin(egui::Margin::same(6)).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.label(RichText::new(kind_icon(l.kind)).color(MUTED));
                    let r = ui.add(egui::TextEdit::singleline(&mut l.name).frame(false).desired_width((ui.available_width() - 136.0).max(40.0)));
                    if r.gained_focus() {
                        st.layer = i;
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 0.0;
                        if n > 1 && icon_button(ui, ph::TRASH, tr("Remove layer")).clicked() {
                            layer_op = Some((i, 0));
                        }
                        if i + 1 < n && icon_button(ui, ph::ARROW_DOWN, tr("Move down")).clicked() {
                            layer_op = Some((i, 1));
                        }
                        if i > 0 && icon_button(ui, ph::ARROW_UP, tr("Move up")).clicked() {
                            layer_op = Some((i, -1));
                        }
                    });
                });
                if l.kind == LayerKind::Audio {
                    ui.horizontal(|ui| {
                        ui.checkbox(&mut l.muted, tr("Mute"));
                        ui.spacing_mut().slider_width = (ui.available_width() - 60.0).max(40.0);
                        ui.add(egui::Slider::new(&mut l.volume, 0.0..=1.5).show_value(false));
                        ui.label(meta(format!("{:.0}%", l.volume * 100.0)));
                    });
                }
            });
            ui.add_space(4.0);
        }
        ui.add_space(12.0);
        let shots = sb.clips.iter().filter(|c| sb.layers.get(c.track).is_some_and(|l| l.kind == LayerKind::Shots)).count();
        ui.label(muted(fmt(tr("{} shots"), &[&shots])));
        ui.add_space(8.0);
        ui.label(muted(tr("Space plays, arrows step a frame, Delete removes the clip. Ctrl or Alt + wheel zooms the timeline, the wheel scrolls it. Ctrl+C and Ctrl+V copy clips, or paste images and text from other apps. Drop images or audio from Explorer to add them at the playhead.")));
        ui.add_space(16.0);
        if !st.confirm_delete {
            if ui.add(egui::Button::new(RichText::new(format!("{}  {}", ph::TRASH, tr("Delete storyboard"))).color(TEXT2)).frame(false)).clicked() {
                st.confirm_delete = true;
            }
        } else {
            ui.horizontal(|ui| {
                ui.label(RichText::new(tr("Delete for good?")).color(NEG));
                if ui.button(tr("Delete")).clicked() {
                    delete_sb = true;
                }
                if ui.button(tr("Keep")).clicked() {
                    st.confirm_delete = false;
                }
            });
        }
    }
    if let Some(k) = new_layer {
        push_layer(st, db, idx, k);
    }
    if let Some((i, op)) = layer_op {
        let sb = &mut db.storyboards[idx];
        if op == 0 {
            sb.layers.remove(i);
            sb.clips.retain(|c| c.track != i);
            for c in sb.clips.iter_mut() {
                if c.track > i {
                    c.track -= 1;
                }
            }
            st.layer = 0;
        } else {
            let j = (i as i32 + op) as usize;
            sb.layers.swap(i, j);
            for c in sb.clips.iter_mut() {
                if c.track == i {
                    c.track = j;
                } else if c.track == j {
                    c.track = i;
                }
            }
            st.layer = j;
        }
    }
    if delete_sb {
        let id = db.storyboards[idx].id;
        db.storyboards.retain(|s| s.id != id);
        st.current = None;
        st.selected = None;
        st.confirm_delete = false;
    }
}

fn snap_time(sb: &Storyboard, t: f32, zoom: f32, skip: u64, playhead: f32, snap: bool) -> f32 {
    let fps = sb.fps.max(1) as f32;
    if !snap {
        return (t * fps).round() / fps;
    }
    let tol = 8.0 / zoom;
    let mut best = t;
    let mut best_d = tol;
    let mut consider = |c: f32| {
        let d = (c - t).abs();
        if d < best_d {
            best_d = d;
            best = c;
        }
    };
    if sb.bpm > 0.0 {
        let beat = 60.0 / sb.bpm;
        let n = ((t - sb.offset) / beat).round();
        consider(sb.offset + n * beat);
    }
    for c in sb.clips.iter().filter(|c| c.id != skip) {
        consider(c.start);
        consider(c.start + c.dur);
    }
    consider(playhead);
    consider(0.0);
    if best_d < tol { best } else { (t * fps).round() / fps }
}

fn timeline(ui: &mut Ui, st: &mut State, db: &mut Db, idx: usize, media: &mut Media) {
    let outer = ui.max_rect();
    ui.painter().rect_filled(outer, 0.0, side_bg());
    ui.painter().line_segment([outer.left_top(), outer.right_top()], Stroke::new(1.0, HAIR));

    // toolbar
    let bar = Rect::from_min_size(outer.min + vec2(16.0, 8.0), vec2(outer.width() - 32.0, 40.0));
    let mut bui = ui.new_child(egui::UiBuilder::new().max_rect(bar));
    let mut add_shots = false;
    let mut add_song = false;
    let mut add_txt = false;
    let mut new_layer: Option<LayerKind> = None;
    bui.horizontal_centered(|ui| {
        if ghost_button(ui, ph::IMAGE, tr("Add shots")).on_hover_text(tr("Pick images, they are laid end to end")).clicked() {
            add_shots = true;
        }
        if ghost_button(ui, ph::MUSIC_NOTES, tr("Add audio")).on_hover_text(tr("MP3, WAV, FLAC, OGG or M4A. Each file becomes a clip you can move, trim and layer")).clicked() {
            add_song = true;
        }
        if ghost_button(ui, ph::TEXT_T, tr("Add text")).on_hover_text(tr("Adds a text clip at the playhead on the selected text layer")).clicked() {
            add_txt = true;
        }
        ui.menu_button(RichText::new(format!("{}  {}", ph::STACK, tr("Add layer"))).color(TEXT), |ui| layer_menu(ui, &mut new_layer));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let sb = &mut db.storyboards[idx];
            ui.spacing_mut().slider_width = 140.0;
            ui.add(egui::Slider::new(&mut sb.zoom, 5.0..=600.0).logarithmic(true).show_value(false)).on_hover_text(tr("Zoom. Ctrl or Alt + mouse wheel over the timeline"));
            ui.label(RichText::new(ph::MAGNIFYING_GLASS).color(MUTED));
            ui.add_space(12.0);
            ui.toggle_value(&mut st.snap, RichText::new(tr("Snap")).font(f(13.0))).on_hover_text(tr("Snap to beats, clip edges and the playhead"));
        });
    });

    if let Some(k) = new_layer {
        push_layer(st, db, idx, k);
    }
    if add_shots {
        let names = media.pick_images();
        if !names.is_empty() {
            let track = layer_of(st, db, idx, LayerKind::Shots);
            let mut at = db.storyboards[idx].clips.iter().filter(|c| c.track == track).map(|c| c.start + c.dur).fold(0.0f32, f32::max);
            for n in names {
                let title = n.split_once('-').map(|x| x.1).unwrap_or(&n).rsplit_once('.').map(|x| x.0).unwrap_or(&n).replace(['_', '-'], " ");
                at += add_shot(st, db, idx, n, title, at);
            }
            let sb = &mut db.storyboards[idx];
            if at > sb.length {
                sb.length = at.ceil();
            }
        }
    }
    if add_song {
        let files = rfd::FileDialog::new().add_filter(tr("Audio"), &AUDIO_EXT).pick_files().unwrap_or_default();
        for p in files {
            if let Some(name) = media.import(&p) {
                add_audio(st, db, idx, name, p.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default(), st.playhead);
            }
        }
    }
    if add_txt {
        add_text(st, db, idx, tr("Lyric line").to_string(), st.playhead);
    }

    let header_w = 156.0;
    let body = Rect::from_min_max(pos2(outer.left(), bar.bottom() + 8.0), outer.max);
    let ruler_h = 28.0;

    // layer headers, fixed on the left
    let mut y = body.top() + ruler_h;
    let layer_count = db.storyboards[idx].layers.len();
    for i in 0..layer_count {
        let (kind, name, muted_, hidden) = {
            let l = &db.storyboards[idx].layers[i];
            (l.kind, l.name.clone(), l.muted, l.hidden)
        };
        let h = layer_h(kind);
        let r = Rect::from_min_size(pos2(body.left(), y), vec2(header_w, h));
        let resp = ui.interact(r, ui.id().with(("lh", i)), Sense::click());
        if st.layer == i {
            ui.painter().rect_filled(r.shrink2(vec2(6.0, 3.0)), cr(6), RAISED);
            ui.painter().rect_filled(Rect::from_min_size(pos2(r.left() + 6.0, r.top() + 8.0), vec2(2.0, h - 16.0)), cr(1), accent());
        } else if resp.hovered() {
            ui.painter().rect_filled(r.shrink2(vec2(6.0, 3.0)), cr(6), CARD);
        }
        if resp.clicked() {
            st.layer = i;
        }
        ui.painter().text(pos2(r.left() + 22.0, r.center().y), Align2::CENTER_CENTER, kind_icon(kind), f(14.0), MUTED);
        ui.painter().with_clip_rect(Rect::from_min_max(r.min, pos2(r.right() - 36.0, r.bottom()))).text(pos2(r.left() + 36.0, r.center().y), Align2::LEFT_CENTER, &name, f(13.0), if hidden || muted_ { MUTED } else { TEXT2 });
        // mute for audio, hide for pictures and text
        let tr_ = Rect::from_center_size(pos2(r.right() - 20.0, r.center().y), vec2(24.0, 24.0));
        let t_resp = ui.interact(tr_, ui.id().with(("lt", i)), Sense::click());
        let (icon, off) = if kind == LayerKind::Audio { (if muted_ { ph::SPEAKER_SLASH } else { ph::SPEAKER_HIGH }, muted_) } else { (if hidden { ph::EYE_SLASH } else { ph::EYE }, hidden) };
        if t_resp.hovered() {
            ui.painter().rect_filled(tr_, cr(6), RAISED_HI);
        }
        ui.painter().text(tr_.center(), Align2::CENTER_CENTER, icon, f(14.0), if off { dim(MUTED, 0.6) } else { TEXT2 });
        if t_resp.on_hover_text(if kind == LayerKind::Audio { tr("Mute") } else { tr("Hide") }).clicked() {
            let l = &mut db.storyboards[idx].layers[i];
            if kind == LayerKind::Audio {
                l.muted = !l.muted;
            } else {
                l.hidden = !l.hidden;
            }
        }
        ui.painter().line_segment([pos2(body.left(), r.bottom()), pos2(body.right(), r.bottom())], Stroke::new(1.0, HAIR));
        y += h;
    }

    let scroll_rect = Rect::from_min_max(pos2(body.left() + header_w, body.top()), body.max);
    let origin_pad = 8.0;

    // Ctrl or Alt + wheel zooms around the pointer, like After Effects; the wheel alone scrolls sideways
    let (hover, zoom_d, scroll, alt) = ui.ctx().input(|i| (i.pointer.hover_pos(), i.zoom_delta(), i.smooth_scroll_delta, i.modifiers.alt));
    // hold the middle button and drag to slide the timeline
    let (mid_pressed, mid_down, delta) = ui.ctx().input(|i| (i.pointer.button_pressed(egui::PointerButton::Middle), i.pointer.middle_down(), i.pointer.delta()));
    if mid_pressed && hover.is_some_and(|p| scroll_rect.contains(p)) {
        st.panning = true;
    }
    if !mid_down {
        st.panning = false;
    }
    if st.panning {
        st.scroll_x = (st.scroll_x - delta.x).max(0.0);
        ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
    }
    if let Some(p) = hover.filter(|p| scroll_rect.contains(*p)) {
        if !ui.ctx().is_pointer_over_area() {
            let mut factor = 1.0;
            if zoom_d != 1.0 {
                factor = zoom_d;
            } else if alt && (scroll.y != 0.0 || scroll.x != 0.0) {
                let d = if scroll.y != 0.0 { scroll.y } else { scroll.x };
                factor = (d * 0.004).exp();
            } else if scroll.y != 0.0 || scroll.x != 0.0 {
                st.scroll_x = (st.scroll_x - scroll.y - scroll.x).max(0.0);
            }
            if factor != 1.0 {
                let sb = &mut db.storyboards[idx];
                let px = p.x - scroll_rect.left();
                let t_at = (px + st.scroll_x - origin_pad) / sb.zoom;
                sb.zoom = (sb.zoom * factor).clamp(5.0, 600.0);
                st.scroll_x = (t_at * sb.zoom + origin_pad - px).max(0.0);
            }
            ui.ctx().input_mut(|i| {
                i.smooth_scroll_delta = egui::Vec2::ZERO;
                i.raw_scroll_delta = egui::Vec2::ZERO;
            });
        }
    }

    let mut sui = ui.new_child(egui::UiBuilder::new().max_rect(scroll_rect));
    let (zoom, content_w, layers_h, content_h, sb_id) = {
        let sbz = &db.storyboards[idx];
        let zoom = sbz.zoom;
        let content_w = (sbz.length * zoom + 200.0).max(scroll_rect.width());
        let layers_h: f32 = sbz.layers.iter().map(|l| layer_h(l.kind)).sum();
        let content_h = (ruler_h + layers_h + 8.0).max(scroll_rect.height() - 8.0);
        (zoom, content_w, layers_h, content_h, sbz.id)
    };
    st.scroll_x = st.scroll_x.min((content_w - scroll_rect.width()).max(0.0));

    let out = egui::ScrollArea::horizontal().id_salt(("sb-tl", sb_id)).auto_shrink(false).horizontal_scroll_offset(st.scroll_x).show(&mut sui, |ui| {
        let (rect, bg_resp) = ui.allocate_exact_size(vec2(content_w, content_h), Sense::click_and_drag());
        let origin = rect.left() + origin_pad;
        let x_of = |t: f32| origin + t * zoom;
        let t_of = |x: f32| ((x - origin) / zoom).max(0.0);
        let pa = ui.painter_at(rect);
        let grid_bottom = rect.top() + ruler_h + layers_h;
        let vis = ui.clip_rect();
        {
            let sb = &db.storyboards[idx];
            pa.rect_filled(Rect::from_min_max(pos2(x_of(sb.length), rect.top()), rect.max), 0.0, Color32::from_black_alpha(60));

            // beat grid, or seconds when there is no tempo
            if sb.bpm > 0.0 {
                let beat = 60.0 / sb.bpm;
                let beat_px = beat * zoom;
                let label_every = if beat_px * 4.0 > 28.0 { 1 } else if beat_px * 16.0 > 28.0 { 4 } else { 16 };
                let mut n = 0;
                loop {
                    let t = sb.offset + n as f32 * beat;
                    if t > sb.length {
                        break;
                    }
                    let x = x_of(t);
                    let is_bar = n % 4 == 0;
                    if x >= vis.left() - 2.0 && x <= vis.right() + 2.0 {
                        if is_bar || beat_px > 10.0 {
                            pa.line_segment(
                                [pos2(x, rect.top() + if is_bar { 14.0 } else { 20.0 }), pos2(x, grid_bottom)],
                                Stroke::new(1.0, if is_bar { Color32::from_white_alpha(14) } else { Color32::from_white_alpha(6) }),
                            );
                        }
                        if is_bar && (n / 4) % label_every == 0 {
                            pa.text(pos2(x + 4.0, rect.top() + 8.0), Align2::LEFT_CENTER, format!("{}", n / 4 + 1), mono(10.0), MUTED);
                        }
                    }
                    n += 1;
                }
            } else {
                let step = if zoom > 80.0 { 1.0 } else if zoom > 30.0 { 5.0 } else if zoom > 10.0 { 10.0 } else { 30.0 };
                let mut t = 0.0;
                while t <= sb.length {
                    let x = x_of(t);
                    pa.line_segment([pos2(x, rect.top() + 14.0), pos2(x, grid_bottom)], Stroke::new(1.0, Color32::from_white_alpha(10)));
                    pa.text(pos2(x + 4.0, rect.top() + 8.0), Align2::LEFT_CENTER, format!("{}:{:02}", t as u32 / 60, t as u32 % 60), mono(10.0), MUTED);
                    t += step;
                }
            }
            pa.line_segment([pos2(rect.left(), rect.top() + ruler_h), pos2(rect.right(), rect.top() + ruler_h)], Stroke::new(1.0, HAIR));
        }

        let mut tops = vec![];
        let mut kinds = vec![];
        {
            let mut yy = rect.top() + ruler_h;
            for l in &db.storyboards[idx].layers {
                tops.push(yy);
                kinds.push(l.kind);
                yy += layer_h(l.kind);
            }
        }
        let layer_at = |y: f32| -> Option<usize> {
            for (i, top) in tops.iter().enumerate() {
                if y >= *top && y < top + layer_h(kinds[i]) {
                    return Some(i);
                }
            }
            None
        };

        let mut clicked_clip = None;
        let mut new_drag: Option<DragOp> = None;
        let mut clip_op: Option<(u64, ClipOp)> = None;
        let clips: Vec<Clip> = db.storyboards[idx].clips.clone();
        let layers: Vec<Layer> = db.storyboards[idx].layers.clone();
        for c in &clips {
            let Some(layer) = layers.get(c.track) else { continue };
            let top = tops[c.track] + 4.0;
            let r = Rect::from_min_max(pos2(x_of(c.start), top), pos2(x_of(c.start + c.dur), top + layer_h(layer.kind) - 8.0));
            if !r.intersects(vis) && st.drag.is_none_or(|d| d.clip != c.id) {
                continue;
            }
            let resp = ui.interact(r, ui.id().with(("clip", c.id)), Sense::click_and_drag());
            let sel = st.selected == Some(c.id);
            let col = clip(c.color);
            let pop = crate::anim::value_from(ui.ctx(), egui::Id::new(("clip-in", c.id)), 0.0, 1.0, crate::anim::MED);
            let r = Rect::from_center_size(r.center(), vec2(r.width(), r.height() * (0.55 + 0.45 * pop)));
            let a = if layer.hidden || layer.muted { 0.45 } else { 1.0 } * pop;
            let edge = 6.0f32.min(r.width() / 3.0);
            let hp = resp.hover_pos();
            if hp.is_some_and(|p| p.x > r.right() - edge || p.x < r.left() + edge) || st.drag.is_some_and(|d| d.clip == c.id && d.mode != DragMode::Move) {
                ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
            }
            if resp.drag_started() {
                if let Some(p) = resp.interact_pointer_pos() {
                    let mode = if p.x > r.right() - edge { DragMode::Right } else if p.x < r.left() + edge { DragMode::Left } else { DragMode::Move };
                    new_drag = Some(DragOp { clip: c.id, mode, grab: t_of(p.x) - c.start });
                }
            }
            if resp.clicked() || resp.drag_started() {
                clicked_clip = Some((c.id, c.track));
            }
            let rad = if layer.kind == LayerKind::Shots { 8 } else { 6 };
            match layer.kind {
                LayerKind::Shots => {
                    pa.rect_filled(r, cr(8), dim(dim(col, 0.28), a));
                    let mut text_left = r.left() + 10.0;
                    if let Some(tex) = c.image.as_ref().and_then(|n| media.texture(ui.ctx(), n)) {
                        let th = r.height() - 8.0;
                        let tw = (th * 16.0 / 9.0).min(r.width() - 8.0);
                        if tw > 12.0 {
                            let tr_ = Rect::from_min_size(r.min + vec2(4.0, 4.0), vec2(tw, th));
                            let (dst, uv) = fit_rect(tr_, tex.size_vec2(), true);
                            pa.add(egui::Shape::Rect(egui::epaint::RectShape::filled(dst, cr(5), dim(Color32::WHITE, a)).with_texture(tex.id(), uv)));
                            text_left = tr_.right() + 8.0;
                        }
                    }
                    let tclip = pa.with_clip_rect(r.shrink(2.0).intersect(vis));
                    tclip.text(pos2(text_left, r.top() + 16.0), Align2::LEFT_CENTER, &c.title, fm(13.0), dim(TEXT, a));
                    if !c.camera.is_empty() {
                        tclip.text(pos2(text_left, r.top() + 34.0), Align2::LEFT_CENTER, tr_cam(&c.camera), f(12.0), dim(TEXT2, a));
                    }
                    tclip.text(pos2(text_left, r.bottom() - 12.0), Align2::LEFT_CENTER, format!("{:.2}s", c.dur), mono(11.0), MUTED);
                }
                LayerKind::Text => {
                    pa.rect_filled(r, cr(6), dim(dim(col, 0.32), a));
                    pa.rect_filled(Rect::from_min_size(r.min, vec2(3.0, r.height())), cr(1), dim(col, a));
                    pa.with_clip_rect(r.shrink(2.0).intersect(vis)).text(pos2(r.left() + 10.0, r.center().y), Align2::LEFT_CENTER, &c.title, f(12.0), dim(TEXT, a));
                }
                LayerKind::Audio => {
                    pa.rect_filled(r, cr(6), dim(dim(col, 0.14), a));
                    let cy = r.center().y + 5.0;
                    match c.audio.as_ref().map(|n| st.audio.wave(ui.ctx(), n)) {
                        Some(Wave::Ready(peaks, _)) => {
                            let per_px = PEAKS_PER_SEC / zoom;
                            let vr = vis.intersect(r);
                            let mut x = vr.left().floor();
                            while x < vr.right() {
                                let t0 = c.src_in + (x - r.left()) / zoom;
                                let i0 = (t0 * PEAKS_PER_SEC).max(0.0) as usize;
                                let i1 = (i0 + per_px.ceil().max(1.0) as usize).min(peaks.len());
                                let mut m = 0f32;
                                for k in i0..i1 {
                                    m = m.max(peaks[k]);
                                }
                                let h = (m * (r.height() - 18.0) * 0.5).max(0.5);
                                pa.line_segment([pos2(x, cy - h), pos2(x, cy + h)], Stroke::new(1.0, dim(col, 0.9 * a)));
                                x += 1.0;
                            }
                        }
                        Some(Wave::Failed) => {
                            pa.text(pos2(r.left() + 10.0, cy), Align2::LEFT_CENTER, tr("Could not read this audio file"), f(12.0), NEG);
                        }
                        _ => {
                            pa.text(pos2(r.left() + 10.0, cy), Align2::LEFT_CENTER, tr("Reading waveform"), f(12.0), MUTED);
                        }
                    }
                    pa.with_clip_rect(r.shrink(2.0).intersect(vis)).text(pos2(r.left().max(vis.left()) + 8.0, r.top() + 9.0), Align2::LEFT_CENTER, &c.title, f(11.0), dim(TEXT, a));
                }
            }
            let sel_k = crate::anim::flag(ui.ctx(), egui::Id::new(("clip-sel", c.id)), sel, crate::anim::FAST);
            if sel_k > 0.01 {
                pa.rect_stroke(r, cr(rad), Stroke::new(1.5, dim(accent(), sel_k)), StrokeKind::Inside);
            } else if resp.hovered() {
                pa.rect_stroke(r, cr(rad), Stroke::new(1.0, Color32::from_white_alpha(50)), StrokeKind::Inside);
            }
            if resp.drag_stopped() {
                st.drag = None;
            }
            let (cid, ccol) = (c.id, c.color);
            let can_split = st.playhead > c.start + 0.05 && st.playhead < c.start + c.dur - 0.05;
            crate::menu::context(ui, r, ("sb-clip", cid), |m| {
                if let Some(col) = crate::menu::swatches(m, ccol) {
                    clip_op = Some((cid, ClipOp::Color(col)));
                }
                crate::menu::separator(m);
                if can_split && crate::menu::item(m, ph::SCISSORS, tr("Split at playhead")) {
                    clip_op = Some((cid, ClipOp::Split));
                }
                if crate::menu::item_key(m, ph::COPY, tr("Duplicate"), "Ctrl+D") {
                    clip_op = Some((cid, ClipOp::Duplicate));
                }
                if crate::menu::item(m, ph::ARROW_LINE_LEFT, tr("Move playhead here")) {
                    clip_op = Some((cid, ClipOp::Seek));
                }
                crate::menu::separator(m);
                if crate::menu::danger(m, ph::TRASH, tr("Delete clip")) {
                    clip_op = Some((cid, ClipOp::Delete));
                }
            });
        }
        if let Some((id, op)) = clip_op {
            let sb = &mut db.storyboards[idx];
            match op {
                ClipOp::Color(col) => {
                    if let Some(c) = sb.clips.iter_mut().find(|c| c.id == id) {
                        c.color = col;
                    }
                }
                ClipOp::Split => {
                    if let Some(c) = sb.clips.iter().find(|c| c.id == id).cloned() {
                        let cut = st.playhead - c.start;
                        if cut > 0.0 && cut < c.dur {
                            let nid = db.id();
                            let sb = &mut db.storyboards[idx];
                            if let Some(a) = sb.clips.iter_mut().find(|x| x.id == id) {
                                a.dur = cut;
                            }
                            sb.clips.push(Clip { id: nid, start: c.start + cut, dur: c.dur - cut, src_in: c.src_in + cut, ..c });
                            st.selected = Some(nid);
                        }
                    }
                }
                ClipOp::Duplicate => {
                    if let Some(c) = sb.clips.iter().find(|c| c.id == id).cloned() {
                        let nid = db.id();
                        db.storyboards[idx].clips.push(Clip { id: nid, start: c.start + c.dur, ..c });
                        st.selected = Some(nid);
                    }
                }
                ClipOp::Seek => {
                    if let Some(c) = sb.clips.iter().find(|c| c.id == id) {
                        st.playhead = c.start;
                    }
                }
                ClipOp::Delete => {
                    sb.clips.retain(|c| c.id != id);
                    if st.selected == Some(id) {
                        st.selected = None;
                    }
                    crate::overlay::notify(ui.ctx(), ph::TRASH, tr("Clip deleted. Ctrl+Z brings it back"));
                }
            }
        }
        if let Some(d) = new_drag {
            st.drag = Some(d);
        }
        if let Some((id, track)) = clicked_clip {
            st.selected = Some(id);
            st.layer = track;
        }

        // drag: move, or trim either edge
        if let Some(d) = st.drag {
            let (pointer, down) = ui.ctx().input(|i| (i.pointer.interact_pos(), i.pointer.primary_down()));
            if !down {
                st.drag = None;
            } else if let Some(p) = pointer {
                let snap = st.snap;
                let ph_ = st.playhead;
                let sbr: &Storyboard = &db.storyboards[idx];
                let min_d = 1.0 / sbr.fps.max(1) as f32;
                if let Some(c) = sbr.clips.iter().find(|c| c.id == d.clip).cloned() {
                    let mut nc = c.clone();
                    match d.mode {
                        DragMode::Move => {
                            let raw = t_of(p.x) - d.grab;
                            let s1 = snap_time(sbr, raw, zoom, c.id, ph_, snap);
                            let s2 = snap_time(sbr, raw + c.dur, zoom, c.id, ph_, snap) - c.dur;
                            nc.start = if (s1 - raw).abs() <= (s2 - raw).abs() { s1 } else { s2 }.max(0.0);
                            if let Some(tr_) = layer_at(p.y) {
                                if kinds[tr_] == kinds[c.track] {
                                    nc.track = tr_;
                                }
                            }
                        }
                        DragMode::Right => {
                            let end = snap_time(sbr, t_of(p.x), zoom, c.id, ph_, snap);
                            nc.dur = (end - c.start).max(min_d);
                        }
                        DragMode::Left => {
                            let end = c.start + c.dur;
                            let lo = if c.audio.is_some() { c.start - c.src_in } else { 0.0 };
                            let s = snap_time(sbr, t_of(p.x), zoom, c.id, ph_, snap).min(end - min_d).max(lo.max(0.0));
                            if c.audio.is_some() {
                                // trimming the head keeps the sound where it is
                                nc.src_in = (c.src_in + (s - c.start)).max(0.0);
                            }
                            nc.start = s;
                            nc.dur = end - s;
                        }
                    }
                    if let Some(cm) = db.storyboards[idx].clips.iter_mut().find(|x| x.id == d.clip) {
                        *cm = nc;
                    }
                }
            }
        }

        // background: click moves the playhead, double-click adds a clip
        if st.drag.is_none() {
            if let Some(p) = bg_resp.interact_pointer_pos() {
                if bg_resp.clicked() || bg_resp.dragged() {
                    let sbr = &db.storyboards[idx];
                    st.playhead = snap_time(sbr, t_of(p.x), zoom, 0, -1.0, st.snap && p.y < rect.top() + ruler_h).min(sbr.length);
                    if bg_resp.clicked() && p.y > rect.top() + ruler_h {
                        st.selected = None;
                        if let Some(l) = layer_at(p.y) {
                            st.layer = l;
                        }
                    }
                }
                if bg_resp.double_clicked() {
                    if let Some(tr_) = layer_at(p.y) {
                        let kind = kinds[tr_];
                        let start = snap_time(&db.storyboards[idx], t_of(p.x), zoom, 0, -1.0, true);
                        st.layer = tr_;
                        match kind {
                            LayerKind::Audio => {
                                if let Some(f) = rfd::FileDialog::new().add_filter(tr("Audio"), &AUDIO_EXT).pick_file() {
                                    if let Some(n) = media.import(&f) {
                                        add_audio(st, db, idx, n, f.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default(), start);
                                    }
                                }
                            }
                            _ => {
                                let id = db.id();
                                let sbm = &mut db.storyboards[idx];
                                let dur = bar_len(sbm);
                                let (title, color) = if kind == LayerKind::Shots { (tr("New shot"), 0) } else { (tr("Lyric line"), 7) };
                                sbm.clips.push(Clip { id, track: tr_, start, dur, title: title.into(), color, ..Default::default() });
                                st.selected = Some(id);
                            }
                        }
                    }
                }
            }
        }

        let len = db.storyboards[idx].length;
        let x = x_of(st.playhead.min(len));
        playhead(&pa, x, rect.top() + 2.0, grid_bottom);
        x - rect.left()
    });
    // keep our scroll in step with the scrollbar, and follow the playhead while playing
    st.scroll_x = out.state.offset.x;
    let view_w = out.inner_rect.width();
    if st.playing {
        let x_local = out.inner;
        if x_local > st.scroll_x + view_w - 40.0 || x_local < st.scroll_x {
            st.scroll_x = (x_local - 40.0).max(0.0);
        }
    }
}

fn export(sb: &Storyboard, db: &Db) {
    let Some(path) = rfd::FileDialog::new().set_file_name(format!("{} shot list.md", sb.name.replace(['/', '\\', ':'], " "))).add_filter("Markdown", &["md"]).save_file() else {
        return;
    };
    let mut out = format!("# {}\n\n", sb.name);
    if let Some(p) = db.project(sb.project_id) {
        out += &format!("Project: {} · Client: {}\n\n", p.title, db.client_name(p.client_id));
    }
    if !db.settings.name.is_empty() {
        out += &format!("Boards by {}\n\n", db.settings.name);
    }
    out += &format!("{} fps · {} BPM · length {}\n\n", sb.fps, sb.bpm, timecode(sb.length, sb.fps));
    out += "| # | In | Out | Length | Shot | Camera | Lyric | Notes |\n|---|---|---|---|---|---|---|---|\n";
    let shot_layer = sb.layers.iter().position(|l| l.kind == LayerKind::Shots);
    let text_layer = sb.layers.iter().position(|l| l.kind == LayerKind::Text);
    let mut shots: Vec<&Clip> = sb.clips.iter().filter(|c| Some(c.track) == shot_layer).collect();
    shots.sort_by(|a, b| a.start.total_cmp(&b.start));
    for (i, c) in shots.iter().enumerate() {
        let lyric = sb
            .clips
            .iter()
            .filter(|l| Some(l.track) == text_layer && l.start < c.start + c.dur && l.start + l.dur > c.start)
            .map(|l| l.title.clone())
            .collect::<Vec<_>>()
            .join(" / ");
        out += &format!(
            "| {} | {} | {} | {:.2}s | {} | {} | {} | {} |\n",
            i + 1,
            timecode(c.start, sb.fps),
            timecode(c.start + c.dur, sb.fps),
            c.dur,
            c.title.replace('|', "/").replace('\n', " "),
            c.camera,
            lyric.replace('|', "/"),
            c.note.replace('|', "/").replace('\n', " ")
        );
    }
    let _ = std::fs::write(path, out);
}
