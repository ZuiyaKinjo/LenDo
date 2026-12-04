//! Library: links and files you reach for again and again, sorted the way you work.
//!
//! Tabs are yours to name, reorder and delete, and each tab has a folder: files added to a tab
//! (dropped in, or picked) are copied there. Inside a tab, categories split things further
//! ("MV/PV" > "Abstract"), and tags cut across everything for search (#lyric).
//! Pictures, video, audio and YouTube links play right here in the preview.

use crate::Nav;
use crate::data::{Db, LibItem, LibTab, data_dir, now_ts};
use crate::i18n::{fmt, tr};
use crate::media::{Media, fit_rect};
use crate::theme::*;
use crate::widgets::open_target;
use eframe::egui::{self, Align2, Color32, Rect, RichText, Sense, Stroke, StrokeKind, Ui, pos2, vec2};
use egui_phosphor::regular as ph;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Image,
    Video,
    Audio,
    Youtube,
    Link,
    File,
    Note,
}

pub fn kind_of(target: &str) -> Kind {
    let t = target.trim();
    if t.is_empty() {
        return Kind::Note;
    }
    if t.starts_with("http://") || t.starts_with("https://") {
        return if youtube_ids(t).is_some() { Kind::Youtube } else { Kind::Link };
    }
    let ext = Path::new(t).extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    match ext.as_str() {
        "png" | "jpg" | "jpeg" | "webp" | "gif" | "bmp" | "tif" | "tiff" => Kind::Image,
        "mp4" | "mov" | "webm" | "mkv" | "m4v" | "avi" | "wmv" => Kind::Video,
        "mp3" | "wav" | "ogg" | "flac" | "m4a" | "aac" | "opus" => Kind::Audio,
        _ => Kind::File,
    }
}

fn kind_icon(k: Kind) -> &'static str {
    match k {
        Kind::Image => ph::IMAGE,
        Kind::Video => ph::FILM_STRIP,
        Kind::Audio => ph::MUSIC_NOTES,
        Kind::Youtube => ph::YOUTUBE_LOGO,
        Kind::Link => ph::LINK,
        Kind::File => ph::FILE,
        Kind::Note => ph::NOTE,
    }
}

fn kind_label(k: Kind) -> &'static str {
    match k {
        Kind::Image => tr("Picture"),
        Kind::Video => tr("Video"),
        Kind::Audio => tr("Audio"),
        Kind::Youtube => "YouTube",
        Kind::Link => tr("Link"),
        Kind::File => tr("File"),
        Kind::Note => tr("Note"),
    }
}

/// (video id, playlist id) from any YouTube address: watch, youtu.be, shorts, embed or playlist.
pub fn youtube_ids(url: &str) -> Option<(String, String)> {
    let u = url::Url::parse(url.trim()).ok()?;
    let host = u.host_str()?.trim_start_matches("www.").trim_start_matches("m.").trim_start_matches("music.");
    let q = |k: &str| u.query_pairs().find(|(a, _)| a == k).map(|(_, v)| v.to_string()).unwrap_or_default();
    let clean = |s: String| s.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_').collect::<String>();
    let (v, list) = match host {
        "youtu.be" => (u.path().trim_start_matches('/').to_string(), q("list")),
        "youtube.com" | "youtube-nocookie.com" => {
            let p = u.path();
            if let Some(rest) = p.strip_prefix("/shorts/").or_else(|| p.strip_prefix("/embed/")).or_else(|| p.strip_prefix("/live/")) {
                (rest.split('/').next().unwrap_or("").to_string(), q("list"))
            } else {
                (q("v"), q("list"))
            }
        }
        _ => return None,
    };
    let (v, list) = (clean(v), clean(list));
    if v.is_empty() && list.is_empty() { None } else { Some((v, list)) }
}

fn thumbs_dir() -> PathBuf {
    data_dir().join("thumbs")
}

fn thumb_path(id: u64) -> PathBuf {
    thumbs_dir().join(format!("{id}.jpg"))
}

/// Work done off the main thread that comes back to change an item.
enum Done {
    /// a YouTube title and thumbnail arrived
    Youtube { id: u64, title: String },
    Thumb,
    /// a copy into the tab folder finished, or failed and points back at the original
    Copied { id: u64, ok: bool, original: String },
}

#[derive(Default)]
pub struct State {
    /// None = All
    tab: Option<u64>,
    category: Option<String>,
    search: String,
    pub selected: Option<u64>,
    renaming_tab: Option<u64>,
    new_category: Option<String>,
    renaming_category: Option<(String, String)>,
    link_draft: Option<String>,
    tag_draft: String,
    jobs: Arc<Mutex<Vec<Done>>>,
    working: HashSet<u64>,
    failed: HashSet<u64>,
    /// files still copying into a tab folder
    copying: HashSet<u64>,
}

fn file_size(p: &str) -> u64 {
    std::fs::metadata(p).map(|m| m.len()).unwrap_or(0)
}

fn human_size(b: u64) -> String {
    match b {
        0 => String::new(),
        b if b < 1024 * 1024 => format!("{:.0} KB", b as f64 / 1024.0),
        b if b < 1024 * 1024 * 1024 => format!("{:.1} MB", b as f64 / 1024.0 / 1024.0),
        b => format!("{:.2} GB", b as f64 / 1024.0 / 1024.0 / 1024.0),
    }
}

/// A file name that does not exist yet in `dir`.
fn free_name(dir: &Path, name: &str) -> PathBuf {
    let p = Path::new(name);
    let stem = p.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| "file".into());
    let ext = p.extension().map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_default();
    let mut n = 0;
    loop {
        let cand = dir.join(if n == 0 { format!("{stem}{ext}") } else { format!("{stem} ({n}){ext}") });
        if !cand.exists() {
            return cand;
        }
        n += 1;
    }
}

fn reveal(path: &str) {
    if cfg!(target_os = "macos") {
        let _ = std::process::Command::new("open").arg("-R").arg(path).spawn();
    } else {
        let _ = std::process::Command::new("explorer").arg(format!("/select,{path}")).spawn();
    }
}

impl State {
    /// Add files to a tab: each is copied into the tab's folder in the background.
    fn add_files(&mut self, db: &mut Db, ctx: &egui::Context, files: Vec<PathBuf>) {
        let tab = self.tab.and_then(|id| db.lib_tabs.iter().find(|t| t.id == id)).or(db.lib_tabs.first()).cloned();
        let Some(tab) = tab else { return };
        let dir = tab.dir();
        let _ = std::fs::create_dir_all(&dir);
        let mut last = None;
        for src in files {
            if src.is_dir() {
                continue;
            }
            let title = src.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
            let already_here = src.parent().is_some_and(|p| p == dir);
            let dst = if already_here { src.clone() } else { free_name(&dir, &src.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default()) };
            let id = db.id();
            db.library.insert(0, LibItem {
                id,
                title,
                target: dst.display().to_string(),
                tab: tab.id,
                tag: tab.name.clone(),
                category: self.category.clone().unwrap_or_default(),
                added: now_ts(),
                ..Default::default()
            });
            last = Some(id);
            if !already_here {
                self.copying.insert(id);
                let (jobs, ctx2, original) = (self.jobs.clone(), ctx.clone(), src.display().to_string());
                std::thread::spawn(move || {
                    let ok = std::fs::copy(&src, &dst).is_ok();
                    if let Ok(mut j) = jobs.lock() {
                        j.push(Done::Copied { id, ok, original });
                    }
                    ctx2.request_repaint();
                });
            }
        }
        if let Some(id) = last {
            self.selected = Some(id);
            crate::overlay::notify(ctx, ph::FOLDER_SIMPLE_PLUS, fmt(tr("Saved to {}"), &[&tab.name]));
        }
    }

    fn add_link(&mut self, db: &mut Db, url: String) {
        let url = url.trim().to_string();
        if url.is_empty() {
            return;
        }
        let tab = self.tab.or(db.lib_tabs.first().map(|t| t.id)).unwrap_or(0);
        let id = db.id();
        let title = if youtube_ids(&url).is_some() { String::new() } else { url::Url::parse(&url).ok().and_then(|u| u.host_str().map(|h| h.trim_start_matches("www.").to_string())).unwrap_or_else(|| url.clone()) };
        db.library.insert(0, LibItem { id, title, target: url, tab, category: self.category.clone().unwrap_or_default(), added: now_ts(), ..Default::default() });
        self.selected = Some(id);
    }

    /// Thumbnails: pictures are shrunk to 480 px, YouTube asks for its title and cover.
    fn ensure_thumb(&mut self, ctx: &egui::Context, it: &LibItem) {
        let k = kind_of(&it.target);
        if !matches!(k, Kind::Image | Kind::Youtube) || self.working.contains(&it.id) || self.failed.contains(&it.id) || self.copying.contains(&it.id) {
            return;
        }
        if thumb_path(it.id).exists() && !(k == Kind::Youtube && it.title.is_empty()) {
            return;
        }
        self.working.insert(it.id);
        let (jobs, ctx2, id, target, need_title) = (self.jobs.clone(), ctx.clone(), it.id, it.target.clone(), it.title.is_empty());
        std::thread::spawn(move || {
            let _ = std::fs::create_dir_all(thumbs_dir());
            let done = match k {
                Kind::Image => {
                    let ok = image::ImageReader::open(&target)
                        .ok()
                        .and_then(|r| r.with_guessed_format().ok())
                        .and_then(|r| r.decode().ok())
                        .map(|img| img.thumbnail(480, 480).to_rgb8().save(thumb_path(id)).is_ok())
                        .unwrap_or(false);
                    if ok { Some(Done::Thumb) } else { None }
                }
                _ => {
                    let agent = ureq::AgentBuilder::new().timeout(std::time::Duration::from_secs(15)).user_agent("LenDo").build();
                    let o = agent.get("https://www.youtube.com/oembed").query("url", &target).query("format", "json").call().ok().and_then(|r| r.into_json::<serde_json::Value>().ok());
                    let mut title = String::new();
                    let mut got = false;
                    if let Some(o) = &o {
                        title = o["title"].as_str().unwrap_or("").to_string();
                        if let Some(t) = o["thumbnail_url"].as_str() {
                            if let Ok(r) = agent.get(t).call() {
                                let mut b = vec![];
                                if std::io::Read::read_to_end(&mut r.into_reader(), &mut b).is_ok() {
                                    got = std::fs::write(thumb_path(id), b).is_ok();
                                }
                            }
                        }
                    }
                    if !got {
                        if let Some((v, _)) = youtube_ids(&target).filter(|(v, _)| !v.is_empty()) {
                            if let Ok(r) = agent.get(&format!("https://i.ytimg.com/vi/{v}/hqdefault.jpg")).call() {
                                let mut b = vec![];
                                if std::io::Read::read_to_end(&mut r.into_reader(), &mut b).is_ok() {
                                    got = std::fs::write(thumb_path(id), b).is_ok();
                                }
                            }
                        }
                    }
                    if got || !title.is_empty() { Some(Done::Youtube { id, title: if need_title { title } else { String::new() } }) } else { None }
                }
            };
            if let Ok(mut j) = jobs.lock() {
                j.push(done.unwrap_or(Done::Copied { id, ok: true, original: String::new() }));
            }
            ctx2.request_repaint();
        });
    }

    fn collect(&mut self, db: &mut Db, media: &mut Media, ctx: &egui::Context) {
        let done: Vec<Done> = self.jobs.lock().map(|mut j| j.drain(..).collect()).unwrap_or_default();
        for d in done {
            match d {
                Done::Youtube { id, title } => {
                    self.working.remove(&id);
                    media.forget_path(&thumb_path(id));
                    if let Some(it) = db.library.iter_mut().find(|x| x.id == id) {
                        if !title.is_empty() && it.title.is_empty() {
                            it.title = title;
                        }
                    }
                }
                Done::Thumb => {
                    self.working.clear();
                }
                Done::Copied { id, ok, original } => {
                    self.working.remove(&id);
                    if original.is_empty() {
                        // a thumbnail that could not be made: do not try again this session
                        self.failed.insert(id);
                        continue;
                    }
                    self.copying.remove(&id);
                    if !ok {
                        if let Some(it) = db.library.iter_mut().find(|x| x.id == id) {
                            it.target = original;
                        }
                        crate::overlay::notify(ctx, ph::WARNING, tr("Could not copy into the tab folder; it points at the original file"));
                    }
                }
            }
        }
    }
}

pub fn show(ui: &mut Ui, st: &mut State, db: &mut Db, media: &mut Media, nav: &mut Nav) {
    let ctx = ui.ctx().clone();
    st.collect(db, media, &ctx);
    if st.tab.is_some_and(|id| !db.lib_tabs.iter().any(|t| t.id == id)) {
        st.tab = None;
        st.category = None;
    }

    // dropped files land in the current tab
    let (dropped, hovering) = ctx.input(|i| (i.raw.dropped_files.iter().filter_map(|f| f.path.clone()).collect::<Vec<_>>(), !i.raw.hovered_files.is_empty()));
    if !dropped.is_empty() {
        st.add_files(db, &ctx, dropped);
    }

    let total: u64 = db.library.len() as u64;
    page_header(ui, &fmt(tr("{} saved"), &[&total]), tr("Library"), |ui| {
        if primary_button(ui, ph::LINK, tr("Add link")).clicked() {
            st.link_draft = Some(String::new());
        }
        if ghost_button(ui, ph::FOLDER_OPEN, tr("Add files")).clicked() {
            if let Some(files) = rfd::FileDialog::new().pick_files() {
                st.add_files(db, &ctx, files);
            }
        }
        ui.add_sized(vec2(240.0, 34.0), egui::TextEdit::singleline(&mut st.search).hint_text(format!("{}  {}", ph::MAGNIFYING_GLASS, tr("Search, or #tag"))).margin(vec2(10.0, 8.0)));
    });

    let row_top = ui.cursor().top();
    tab_bar(ui, st, db);
    view_toggle(ui, db, row_top);
    ui.add_space(8.0);
    category_bar(ui, st, db);
    ui.add_space(12.0);

    // add a link
    if st.link_draft.is_some() {
        let mut close = false;
        let mut add = None;
        panel_frame(12).show(ui, |ui| {
            ui.set_width(ui.available_width().min(900.0));
            ui.horizontal(|ui| {
                ui.label(RichText::new(ph::LINK).font(f(16.0)).color(MUTED));
                let draft = st.link_draft.as_mut().unwrap();
                let r = ui.add(egui::TextEdit::singleline(draft).hint_text(tr("Paste a link: YouTube video or playlist, Drive, Pinterest, a font site")).desired_width(ui.available_width() - 160.0).margin(vec2(10.0, 6.0)));
                if !r.has_focus() && draft.is_empty() {
                    r.request_focus();
                }
                let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                if primary_button(ui, ph::PLUS, tr("Add")).clicked() || enter {
                    add = Some(draft.clone());
                }
                if icon_button(ui, ph::X, tr("Cancel")).clicked() {
                    close = true;
                }
            });
        });
        ui.add_space(12.0);
        if let Some(u) = add {
            st.add_link(db, u);
            close = true;
        }
        if close {
            st.link_draft = None;
        }
    }

    // what is shown
    let q = st.search.trim().to_lowercase();
    let (tags_q, words): (Vec<String>, Vec<String>) = q.split_whitespace().map(String::from).partition(|w| w.starts_with('#'));
    let tags_q: Vec<String> = tags_q.into_iter().map(|t| t.trim_start_matches('#').to_string()).filter(|t| !t.is_empty()).collect();
    let visible: Vec<usize> = (0..db.library.len())
        .filter(|i| {
            let it = &db.library[*i];
            if st.tab.is_some_and(|t| it.tab != t) {
                return false;
            }
            if st.category.as_ref().is_some_and(|c| &it.category != c) {
                return false;
            }
            if !tags_q.iter().all(|t| it.tags.iter().any(|x| x.to_lowercase().contains(t.as_str()))) {
                return false;
            }
            let hay = format!("{} {} {} {} {}", it.title, it.note, it.target, it.category, it.tags.join(" ")).to_lowercase();
            words.iter().all(|w| hay.contains(w.as_str()))
        })
        .collect();

    let avail = ui.available_rect_before_wrap();
    let open = crate::anim::value(&ctx, egui::Id::new("lib-pane"), if st.selected.is_some() { 1.0 } else { 0.0 }, crate::anim::MED);
    if st.selected.is_some_and(|id| !db.library.iter().any(|x| x.id == id)) {
        st.selected = None;
    }
    let center = db.settings.lib_center;
    let max_w = (avail.width() * 0.6).max(320.0);
    let pane_w = db.settings.lib_pane_w.clamp(320.0, max_w);
    let side_open = if center { 0.0 } else { open };
    let grid_rect = Rect::from_min_max(avail.min, pos2(avail.right() - (pane_w + 20.0) * side_open, avail.bottom()));
    let mut gui = ui.new_child(egui::UiBuilder::new().max_rect(grid_rect).layout(egui::Layout::top_down(egui::Align::Min)));
    grid(&mut gui, st, db, media, &visible);

    if let Some(id) = st.selected.filter(|_| open > 0.01) {
        if center {
            let screen = ctx.screen_rect();
            // as wide as fits, then just tall enough for a 16:9 player plus the header row
            let (head, side) = (44.0, 340.0);
            let mut w = (screen.width() * 0.88).min(1400.0);
            let max_h = screen.height() * 0.86 - 40.0;
            if (w - side) * 9.0 / 16.0 + head > max_h {
                w = (max_h - head) * 16.0 / 9.0 + side;
            }
            let size = vec2(w, ((w - side) * 9.0 / 16.0 + head).max(420.0));
            let modal = egui::Modal::new(egui::Id::new("lib-center")).frame(panel_frame(20)).show(&ctx, |ui| {
                let (r, _) = ui.allocate_exact_size(size, Sense::hover());
                let mut cui = ui.new_child(egui::UiBuilder::new().max_rect(r).layout(egui::Layout::top_down(egui::Align::Min)));
                pane(&mut cui, st, db, media, nav, id, open > 0.98, true);
            });
            if modal.should_close() {
                st.selected = None;
            }
        } else {
            let left = avail.right() - pane_w * open;
            let r = Rect::from_min_max(pos2(left + (1.0 - open) * 24.0, avail.top()), pos2(left + pane_w, avail.bottom()));
            // drag the left edge to make the preview wider or narrower
            let grip = Rect::from_min_max(pos2(r.left() - 8.0, r.top() + 16.0), pos2(r.left() + 4.0, r.bottom() - 16.0));
            let g = ui.interact(grip, egui::Id::new("lib-pane-grip"), Sense::drag());
            if g.hovered() || g.dragged() {
                ctx.set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
            }
            if g.dragged() {
                db.settings.lib_pane_w = (pane_w - g.drag_delta().x).clamp(320.0, max_w);
            }
            let mut pui = ui.new_child(egui::UiBuilder::new().max_rect(r).layout(egui::Layout::top_down(egui::Align::Min)));
            pui.set_clip_rect(r.intersect(ui.clip_rect()));
            pui.multiply_opacity(open);
            pane(&mut pui, st, db, media, nav, id, open > 0.98, false);
            let k = crate::anim::flag(&ctx, g.id, g.hovered() || g.dragged(), crate::anim::FAST);
            if k > 0.01 {
                let c = r.left_center();
                ui.painter().rect_filled(Rect::from_center_size(pos2(c.x - 1.0, c.y), vec2(4.0, 44.0)), cr(2), dim(accent(), k));
            }
        }
    }

    // a quiet sheet while files are dragged over the window
    let k = crate::anim::flag(&ctx, egui::Id::new("lib-drop"), hovering, crate::anim::FAST);
    if k > 0.01 {
        let name = st.tab.and_then(|id| db.lib_tabs.iter().find(|t| t.id == id)).or(db.lib_tabs.first()).map(|t| t.name.clone()).unwrap_or_default();
        let pa = ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, egui::Id::new("lib-drop-sheet")));
        pa.rect_filled(avail, cr(16), Color32::from_black_alpha((150.0 * k) as u8));
        pa.rect_stroke(avail.shrink(8.0), cr(14), Stroke::new(1.5, dim(accent(), k)), StrokeKind::Inside);
        pa.text(avail.center() - vec2(0.0, 14.0), Align2::CENTER_CENTER, ph::DOWNLOAD_SIMPLE, f(32.0), dim(TEXT, k));
        pa.text(avail.center() + vec2(0.0, 24.0), Align2::CENTER_CENTER, fmt(tr("Drop to save into {}"), &[&name]), f(15.0), dim(TEXT, k));
    }
    ui.allocate_rect(avail, Sense::hover());
}

/// Where a preview opens: beside the grid, or big in the middle. Sits at the right of the tab row.
fn view_toggle(ui: &mut Ui, db: &mut Db, row_top: f32) {
    let ctx = ui.ctx().clone();
    let right = ui.max_rect().right();
    let opts = [(false, ph::SIDEBAR_SIMPLE, tr("Side")), (true, ph::CORNERS_OUT, tr("Center"))];
    let widths: Vec<f32> = opts.iter().map(|(_, ic, l)| ui.painter().layout_no_wrap(format!("{ic}  {l}"), f(13.0), TEXT).size().x + 24.0).collect();
    let total: f32 = widths.iter().sum::<f32>() + 6.0;
    let bg = Rect::from_min_size(pos2(right - total, row_top + 1.0), vec2(total, 32.0));
    ui.painter().rect_filled(bg, cr(9), BG_DEEP);
    let mut x = bg.left() + 3.0;
    let cur = db.settings.lib_center;
    let mut on_rect = None;
    let mut rects = vec![];
    for ((val, ic, l), w) in opts.iter().zip(widths) {
        let r = Rect::from_min_size(pos2(x, bg.top() + 3.0), vec2(w, 26.0));
        let resp = ui.interact(r, egui::Id::new(("lib-view", *val)), Sense::click()).on_hover_text(if *val { tr("Open previews big in the middle") } else { tr("Open previews beside the grid") });
        if resp.clicked() {
            db.settings.lib_center = *val;
        }
        if cur == *val {
            on_rect = Some(r);
        }
        rects.push((r, format!("{ic}  {l}"), cur == *val, resp.hovered()));
        x += w;
    }
    if let Some(t) = on_rect {
        let l = crate::anim::value(&ctx, egui::Id::new("lib-view-x"), t.left(), crate::anim::MED);
        let w = crate::anim::value(&ctx, egui::Id::new("lib-view-w"), t.width(), crate::anim::MED);
        ui.painter().rect_filled(Rect::from_min_size(pos2(l, t.top()), vec2(w, t.height())), cr(7), RAISED);
    }
    for (r, label, on, hov) in rects {
        ui.painter().text(r.center(), Align2::CENTER_CENTER, label, f(13.0), if on || hov { TEXT } else { MUTED });
    }
}

/// All + your tabs, with a sliding underline. Right-click a tab to rename, move, set its folder or delete it.
fn tab_bar(ui: &mut Ui, st: &mut State, db: &mut Db) {
    let ctx = ui.ctx().clone();
    let mut op: Option<(u64, u8)> = None;
    let mut active_rect: Option<Rect> = None;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        let cur = st.tab;
        let mut tab_ui = |ui: &mut Ui, id: Option<u64>, label: String, count: usize| -> egui::Response {
            let on = cur == id;
            let g = ui.painter().layout_no_wrap(label.clone(), f(14.0), TEXT);
            let w = g.size().x + 28.0 + if count > 0 { 18.0 } else { 0.0 };
            let (r, resp) = ui.allocate_exact_size(vec2(w, 34.0), Sense::click());
            let h = crate::anim::flag(&ctx, resp.id, resp.hovered(), crate::anim::FAST);
            if h > 0.01 && !on {
                ui.painter().rect_filled(r, cr(8), dim(RAISED, h * 0.7));
            }
            ui.painter().text(pos2(r.left() + 14.0, r.center().y), Align2::LEFT_CENTER, label, f(14.0), if on { TEXT } else { TEXT2 });
            if count > 0 {
                ui.painter().text(pos2(r.right() - 12.0, r.center().y), Align2::RIGHT_CENTER, count.to_string(), mono(11.0), MUTED);
            }
            if on {
                active_rect = Some(r);
            }
            resp
        };
        if tab_ui(ui, None, tr("All").to_string(), db.library.len()).clicked() {
            st.tab = None;
            st.category = None;
        }
        let tabs = db.lib_tabs.clone();
        let n = tabs.len();
        for (i, t) in tabs.iter().enumerate() {
            if st.renaming_tab == Some(t.id) {
                let mut name = t.name.clone();
                let r = ui.add(egui::TextEdit::singleline(&mut name).desired_width(140.0).margin(vec2(8.0, 6.0)));
                if !r.has_focus() && !r.lost_focus() {
                    r.request_focus();
                }
                if let Some(x) = db.lib_tabs.iter_mut().find(|x| x.id == t.id) {
                    x.name = name;
                }
                if r.lost_focus() {
                    st.renaming_tab = None;
                }
                continue;
            }
            let count = db.library.iter().filter(|x| x.tab == t.id).count();
            let resp = tab_ui(ui, Some(t.id), t.name.clone(), count);
            if resp.clicked() {
                st.tab = Some(t.id);
                st.category = None;
            }
            if resp.double_clicked() {
                st.renaming_tab = Some(t.id);
            }
            let (tid, folder) = (t.id, t.dir());
            crate::menu::context(ui, resp.rect, ("lib-tab", tid), |m| {
                if crate::menu::item(m, ph::PENCIL_SIMPLE, tr("Rename")) {
                    op = Some((tid, 0));
                }
                if crate::menu::item(m, ph::FOLDER_OPEN, tr("Open folder")) {
                    let _ = std::fs::create_dir_all(&folder);
                    open_target(&folder.display().to_string());
                }
                if crate::menu::item(m, ph::FOLDER_SIMPLE_PLUS, tr("Change folder")) {
                    op = Some((tid, 1));
                }
                if i > 0 && crate::menu::item(m, ph::ARROW_LEFT, tr("Move left")) {
                    op = Some((tid, 2));
                }
                if i + 1 < n && crate::menu::item(m, ph::ARROW_RIGHT, tr("Move right")) {
                    op = Some((tid, 3));
                }
                crate::menu::separator(m);
                if n > 1 && crate::menu::danger(m, ph::TRASH, tr("Delete tab")) {
                    op = Some((tid, 4));
                }
            });
        }
        // add a tab
        let (r, resp) = ui.allocate_exact_size(vec2(34.0, 34.0), Sense::click());
        let h = crate::anim::flag(&ctx, resp.id, resp.hovered(), crate::anim::FAST);
        ui.painter().rect_filled(r, cr(8), dim(RAISED, 0.3 + 0.7 * h));
        ui.painter().text(r.center(), Align2::CENTER_CENTER, ph::PLUS, f(15.0), TEXT2);
        if resp.on_hover_text(tr("New tab")).clicked() {
            let id = db.id();
            db.lib_tabs.push(LibTab { id, name: tr("New tab").into(), ..Default::default() });
            st.tab = Some(id);
            st.category = None;
            st.renaming_tab = Some(id);
        }
    });
    // the underline glides to the active tab
    if let Some(r) = active_rect {
        let x = crate::anim::value(&ctx, egui::Id::new("lib-tab-x"), r.left(), crate::anim::MED);
        let w = crate::anim::value(&ctx, egui::Id::new("lib-tab-w"), r.width(), crate::anim::MED);
        ui.painter().rect_filled(Rect::from_min_size(pos2(x + 10.0, r.bottom() - 2.0), vec2((w - 20.0).max(4.0), 2.0)), cr(1), accent());
    }
    ui.painter().line_segment([pos2(ui.min_rect().left(), ui.cursor().top()), pos2(ui.max_rect().right(), ui.cursor().top())], Stroke::new(1.0, HAIR));

    match op {
        Some((id, 0)) => st.renaming_tab = Some(id),
        Some((id, 1)) => {
            if let Some(p) = rfd::FileDialog::new().set_title(tr("Folder for this tab")).pick_folder() {
                if let Some(t) = db.lib_tabs.iter_mut().find(|t| t.id == id) {
                    t.folder = p.display().to_string();
                    crate::overlay::notify(&ctx, ph::FOLDER_OPEN, fmt(tr("{} now saves to {}"), &[&t.name, &t.folder]));
                }
            }
        }
        Some((id, d @ (2 | 3))) => {
            if let Some(i) = db.lib_tabs.iter().position(|t| t.id == id) {
                let j = if d == 2 { i.saturating_sub(1) } else { (i + 1).min(db.lib_tabs.len() - 1) };
                db.lib_tabs.swap(i, j);
            }
        }
        Some((id, _)) => {
            // items move to the first remaining tab; files stay where they are
            db.lib_tabs.retain(|t| t.id != id);
            let first = db.lib_tabs.first().map(|t| t.id).unwrap_or(0);
            for it in db.library.iter_mut().filter(|x| x.tab == id) {
                it.tab = first;
                it.category.clear();
            }
            if st.tab == Some(id) {
                st.tab = None;
            }
            crate::overlay::notify(&ctx, ph::TRASH, tr("Tab deleted. Its items moved to the first tab; files were not touched"));
        }
        None => {}
    }
}

/// Categories inside the current tab, plus where the tab saves files.
fn category_bar(ui: &mut Ui, st: &mut State, db: &mut Db) {
    let Some(tid) = st.tab else { return };
    let Some(ti) = db.lib_tabs.iter().position(|t| t.id == tid) else { return };
    let ctx = ui.ctx().clone();
    let mut op: Option<(String, u8)> = None;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        let chip = |ui: &mut Ui, label: &str, on: bool, count: usize| -> egui::Response {
            let text = if count > 0 { format!("{label}  {count}") } else { label.to_string() };
            let g = ui.painter().layout_no_wrap(text.clone(), f(13.0), TEXT);
            let (r, resp) = ui.allocate_exact_size(vec2(g.size().x + 24.0, 28.0), Sense::click());
            let h = crate::anim::flag(ui.ctx(), resp.id, on || resp.hovered(), crate::anim::FAST);
            ui.painter().rect(r, cr(14), dim(RAISED, if on { 1.0 } else { 0.35 + 0.4 * h }), Stroke::new(1.0, if on { dim(accent(), 0.7) } else { HAIR }), StrokeKind::Inside);
            ui.painter().text(r.center(), Align2::CENTER_CENTER, text, f(13.0), if on { TEXT } else { TEXT2 });
            resp
        };
        let all_n = db.library.iter().filter(|x| x.tab == tid).count();
        if chip(ui, tr("Everything"), st.category.is_none(), all_n).clicked() {
            st.category = None;
        }
        for c in db.lib_tabs[ti].categories.clone() {
            if st.renaming_category.as_ref().is_some_and(|(old, _)| *old == c) {
                let (old, draft) = st.renaming_category.as_mut().unwrap();
                let old = old.clone();
                let r = ui.add(egui::TextEdit::singleline(draft).desired_width(120.0).margin(vec2(8.0, 4.0)));
                if !r.has_focus() && !r.lost_focus() {
                    r.request_focus();
                }
                if r.lost_focus() {
                    let new = draft.trim().to_string();
                    if !new.is_empty() && new != old {
                        op = Some((format!("{old}\u{1}{new}"), 2));
                    }
                    st.renaming_category = None;
                }
                continue;
            }
            let n = db.library.iter().filter(|x| x.tab == tid && x.category == c).count();
            let resp = chip(ui, &c, st.category.as_deref() == Some(c.as_str()), n);
            if resp.clicked() {
                st.category = Some(c.clone());
            }
            let cc = c.clone();
            crate::menu::context(ui, resp.rect, ("lib-cat", tid, cc.clone()), |m| {
                if crate::menu::item(m, ph::PENCIL_SIMPLE, tr("Rename")) {
                    op = Some((cc.clone(), 0));
                }
                crate::menu::separator(m);
                if crate::menu::danger(m, ph::TRASH, tr("Delete category")) {
                    op = Some((cc.clone(), 1));
                }
            });
        }
        match st.new_category.as_mut() {
            Some(draft) => {
                let r = ui.add(egui::TextEdit::singleline(draft).hint_text(tr("Category name")).desired_width(140.0).margin(vec2(8.0, 4.0)));
                if !r.has_focus() && !r.lost_focus() {
                    r.request_focus();
                }
                if r.lost_focus() {
                    let name = draft.trim().to_string();
                    if !name.is_empty() && !db.lib_tabs[ti].categories.contains(&name) {
                        db.lib_tabs[ti].categories.push(name.clone());
                        st.category = Some(name);
                    }
                    st.new_category = None;
                }
            }
            None => {
                if chip(ui, &format!("{}  {}", ph::PLUS, tr("Category")), false, 0).clicked() {
                    st.new_category = Some(String::new());
                }
            }
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let dir = db.lib_tabs[ti].dir();
            if ui.add(egui::Button::new(RichText::new(ph::FOLDER_OPEN).color(TEXT2)).frame(false)).on_hover_text(tr("Change where this tab saves files")).clicked() {
                if let Some(p) = rfd::FileDialog::new().set_title(tr("Folder for this tab")).pick_folder() {
                    db.lib_tabs[ti].folder = p.display().to_string();
                }
            }
            let shown = dir.display().to_string();
            let short: String = if shown.chars().count() > 48 { format!("…{}", shown.chars().rev().take(46).collect::<Vec<_>>().into_iter().rev().collect::<String>()) } else { shown.clone() };
            if ui.add(egui::Label::new(RichText::new(fmt(tr("Saves to {}"), &[&short])).font(f(12.0)).color(MUTED)).sense(Sense::click())).on_hover_text(tr("Open this folder")).clicked() {
                let _ = std::fs::create_dir_all(&dir);
                open_target(&shown);
            }
        });
    });
    match op {
        Some((c, 0)) => st.renaming_category = Some((c.clone(), c)),
        Some((c, 1)) => {
            db.lib_tabs[ti].categories.retain(|x| *x != c);
            for it in db.library.iter_mut().filter(|x| x.tab == tid && x.category == c) {
                it.category.clear();
            }
            if st.category.as_ref() == Some(&c) {
                st.category = None;
            }
        }
        Some((pair, _)) => {
            if let Some((old, new)) = pair.split_once('\u{1}') {
                for x in db.lib_tabs[ti].categories.iter_mut() {
                    if x == old {
                        *x = new.to_string();
                    }
                }
                for it in db.library.iter_mut().filter(|x| x.tab == tid && x.category == old) {
                    it.category = new.to_string();
                }
                if st.category.as_deref() == Some(old) {
                    st.category = Some(new.to_string());
                }
            }
        }
        None => {}
    }
    let _ = ctx;
}

/// Cards with a thumbnail, title, and what they are.
fn grid(ui: &mut Ui, st: &mut State, db: &mut Db, media: &mut Media, visible: &[usize]) {
    let ctx = ui.ctx().clone();
    let mut remove: Option<(u64, bool)> = None;
    let mut move_to: Option<(u64, u64)> = None;
    egui::ScrollArea::vertical().id_salt("library-grid").auto_shrink(false).show(ui, |ui| {
        if visible.is_empty() {
            ui.add_space(48.0);
            ui.vertical_centered(|ui| {
                ui.label(RichText::new(ph::TRAY_ARROW_DOWN).font(f(36.0)).color(MUTED));
                ui.add_space(8.0);
                ui.label(RichText::new(tr("Nothing here yet")).font(f(18.0)));
                ui.label(label2(tr("Drop files here, or add a link. Pictures, video, music and YouTube play right in LenDo")));
            });
            return;
        }
        let gap = 16.0;
        let w = ui.available_width();
        let cols = ((w + gap) / (220.0 + gap)).floor().max(1.0) as usize;
        let cw = ((w - gap * (cols as f32 - 1.0)) / cols as f32).floor();
        let th = (cw * 9.0 / 16.0).round();
        let ch = th + 64.0;
        let visit = crate::anim::visit(&ctx);
        for (row_i, row) in visible.chunks(cols).enumerate() {
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                for (col_i, &i) in row.iter().enumerate() {
                    let it = db.library[i].clone();
                    st.ensure_thumb(&ctx, &it);
                    let idx = row_i * cols + col_i;
                    let (slot, resp) = ui.allocate_exact_size(vec2(cw, ch), Sense::click());
                    let a = crate::anim::since(&ctx, egui::Id::new(("lib-card", it.id)), visit ^ st.tab.unwrap_or(0), idx.min(12) as f32 * 0.025, crate::anim::MED);
                    let sel = st.selected == Some(it.id);
                    let lift = crate::anim::flag(&ctx, resp.id, resp.hovered() || sel, crate::anim::FAST);
                    let r = slot.translate(vec2(0.0, (1.0 - a) * 10.0 - 2.0 * lift));
                    let thumb_r = Rect::from_min_size(r.min, vec2(cw, th));
                    let k = kind_of(&it.target);
                    let pa = ui.painter().clone();
                    pa.rect_filled(thumb_r, cr(12), dim(RAISED, a));
                    // the picture, or a quiet icon for the kind
                    let tex = match k {
                        Kind::Image | Kind::Youtube if thumb_path(it.id).exists() => media.texture_path(&ctx, &thumb_path(it.id)),
                        _ => None,
                    };
                    match tex {
                        Some(t) => {
                            let (dst, uv) = fit_rect(thumb_r.shrink(1.0), t.size_vec2(), true);
                            pa.add(egui::Shape::Rect(egui::epaint::RectShape::filled(dst, cr(11), Color32::WHITE.gamma_multiply(a)).with_texture(t.id(), uv)));
                        }
                        None => {
                            pa.text(thumb_r.center() - vec2(0.0, 6.0), Align2::CENTER_CENTER, kind_icon(k), f(30.0), dim(MUTED, a));
                            let ext = Path::new(&it.target).extension().map(|e| e.to_string_lossy().to_uppercase()).unwrap_or_default();
                            if matches!(k, Kind::Video | Kind::Audio | Kind::File) && !ext.is_empty() {
                                pa.text(thumb_r.center() + vec2(0.0, 22.0), Align2::CENTER_CENTER, ext, mono(11.0), dim(MUTED, a));
                            }
                        }
                    }
                    if matches!(k, Kind::Video | Kind::Youtube | Kind::Audio) {
                        // a play mark in the corner
                        let c = thumb_r.right_bottom() - vec2(22.0, 22.0);
                        pa.circle_filled(c, 13.0, Color32::from_black_alpha((160.0 * a) as u8));
                        pa.text(c + vec2(1.0, 0.0), Align2::CENTER_CENTER, ph::PLAY, f(13.0), dim(TEXT, a));
                    }
                    if st.copying.contains(&it.id) {
                        pa.text(thumb_r.left_top() + vec2(10.0, 10.0), Align2::LEFT_TOP, tr("Copying"), f(11.0), dim(TEXT2, a));
                    }
                    pa.rect_stroke(thumb_r, cr(12), Stroke::new(1.0, if sel { dim(accent(), 0.9) } else if lift > 0.01 { HAIR_STRONG } else { HAIR }), StrokeKind::Inside);
                    let clip = pa.with_clip_rect(Rect::from_min_max(pos2(r.left(), thumb_r.bottom()), pos2(r.right(), r.bottom())));
                    let title = if it.title.is_empty() { it.target.clone() } else { it.title.clone() };
                    clip.text(pos2(r.left() + 2.0, thumb_r.bottom() + 18.0), Align2::LEFT_CENTER, title, fm(14.0), dim(TEXT, a));
                    let mut meta = vec![kind_label(k).to_string()];
                    if !it.category.is_empty() {
                        meta.push(it.category.clone());
                    }
                    if st.tab.is_none() {
                        if let Some(t) = db.lib_tabs.iter().find(|t| t.id == it.tab) {
                            meta.insert(0, t.name.clone());
                        }
                    }
                    let tags: String = it.tags.iter().take(3).map(|t| format!("#{t}")).collect::<Vec<_>>().join(" ");
                    clip.text(pos2(r.left() + 2.0, thumb_r.bottom() + 38.0), Align2::LEFT_CENTER, meta.join(" · "), f(12.0), dim(MUTED, a));
                    if !tags.is_empty() {
                        clip.text(pos2(r.left() + 2.0, thumb_r.bottom() + 54.0), Align2::LEFT_CENTER, tags, f(12.0), dim(TEXT2, a));
                    }
                    if resp.clicked() {
                        st.selected = if sel { None } else { Some(it.id) };
                        st.tag_draft.clear();
                    }
                    if resp.double_clicked() {
                        open_target(&it.target);
                    }
                    let (iid, target, in_folder) = (it.id, it.target.clone(), db.lib_tabs.iter().find(|t| t.id == it.tab).is_some_and(|t| Path::new(&it.target).starts_with(t.dir())));
                    let tabs: Vec<(u64, String)> = db.lib_tabs.iter().filter(|t| t.id != it.tab).map(|t| (t.id, t.name.clone())).collect();
                    crate::menu::context(ui, r, ("lib-card-menu", iid), |m| {
                        if !target.is_empty() && crate::menu::item(m, ph::ARROW_SQUARE_OUT, tr("Open")) {
                            open_target(&target);
                        }
                        if !target.is_empty() && !target.starts_with("http") && crate::menu::item(m, ph::FOLDER_OPEN, tr("Show in folder")) {
                            reveal(&target);
                        }
                        if !target.is_empty() && crate::menu::item(m, ph::CLIPBOARD_TEXT, if target.starts_with("http") { tr("Copy link") } else { tr("Copy path") }) {
                            m.ctx().copy_text(target.clone());
                            crate::overlay::notify(m.ctx(), ph::COPY, tr("Copied"));
                        }
                        if !tabs.is_empty() {
                            crate::menu::separator(m);
                            crate::menu::heading(m, tr("Move to"));
                            for (tid, name) in &tabs {
                                if crate::menu::item(m, ph::ARROW_BEND_DOWN_RIGHT, name) {
                                    move_to = Some((iid, *tid));
                                }
                            }
                        }
                        crate::menu::separator(m);
                        if crate::menu::danger(m, ph::TRASH, tr("Remove from Library")) {
                            remove = Some((iid, false));
                        }
                        if in_folder && crate::menu::danger(m, ph::TRASH, tr("Remove and delete the file")) {
                            remove = Some((iid, true));
                        }
                    });
                }
            });
            ui.add_space(20.0);
        }
        ui.add_space(24.0);
    });
    if let Some((id, tid)) = move_to {
        move_item(db, id, tid);
        crate::overlay::notify(&ctx, ph::ARROW_BEND_DOWN_RIGHT, tr("Moved"));
    }
    if let Some((id, delete_file)) = remove {
        if let Some(it) = db.library.iter().find(|x| x.id == id) {
            if delete_file {
                let _ = std::fs::remove_file(&it.target);
            }
        }
        db.library.retain(|x| x.id != id);
        let _ = std::fs::remove_file(thumb_path(id));
        if st.selected == Some(id) {
            st.selected = None;
        }
        crate::overlay::notify(&ctx, ph::TRASH, if delete_file { tr("Removed and the file was deleted") } else { tr("Removed from Library. Ctrl+Z brings it back") });
    }
}

/// Move an item to another tab; a file that lives in the old tab's folder moves to the new one.
fn move_item(db: &mut Db, id: u64, to: u64) {
    let Some(new_dir) = db.lib_tabs.iter().find(|t| t.id == to).map(|t| t.dir()) else { return };
    let Some(i) = db.library.iter().position(|x| x.id == id) else { return };
    let old_dir = db.lib_tabs.iter().find(|t| t.id == db.library[i].tab).map(|t| t.dir());
    let target = PathBuf::from(&db.library[i].target);
    if old_dir.is_some_and(|d| target.starts_with(&d)) && target.exists() {
        let _ = std::fs::create_dir_all(&new_dir);
        let dst = free_name(&new_dir, &target.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default());
        if std::fs::rename(&target, &dst).is_ok() || (std::fs::copy(&target, &dst).is_ok() && std::fs::remove_file(&target).is_ok()) {
            db.library[i].target = dst.display().to_string();
        }
    }
    db.library[i].tab = to;
    db.library[i].category.clear();
    if let Some(t) = db.lib_tabs.iter().find(|t| t.id == to) {
        db.library[i].tag = t.name.clone();
    }
}

/// The preview on the right: plays the item and holds its details.
fn pane(ui: &mut Ui, st: &mut State, db: &mut Db, media: &mut Media, nav: &mut Nav, id: u64, settled: bool, center: bool) {
    let ctx = ui.ctx().clone();
    let Some(i) = db.library.iter().position(|x| x.id == id) else { return };
    let full = ui.max_rect();
    if !center {
        ui.painter().rect(full, cr(16), CARD, Stroke::new(1.0, HAIR), StrokeKind::Inside);
    }
    let inner = if center { full } else { full.shrink(16.0) };
    let mut ui = ui.new_child(egui::UiBuilder::new().max_rect(inner).layout(egui::Layout::top_down(egui::Align::Min)));
    let ui = &mut ui;
    let it = db.library[i].clone();
    let k = kind_of(&it.target);

    ui.horizontal(|ui| {
        ui.label(RichText::new(format!("{}  {}", kind_icon(k), kind_label(k))).font(f(12.0)).color(MUTED));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if icon_button(ui, ph::X, tr("Close")).clicked() {
                st.selected = None;
            }
        });
    });
    ui.add_space(4.0);

    if center {
        // big player on the left, details on the right
        let top = ui.cursor().top();
        let details_w = 320.0;
        let mw = inner.width() - details_w - 20.0;
        let mh = ((mw * 9.0 / 16.0).round()).min(inner.bottom() - top);
        let mr = Rect::from_min_size(pos2(inner.left(), top), vec2(mw, mh));
        draw_media(ui, media, nav, &it, k, mr, settled);
        let dr = Rect::from_min_max(pos2(mr.right() + 20.0, top), inner.max);
        let mut dui = ui.new_child(egui::UiBuilder::new().max_rect(dr).layout(egui::Layout::top_down(egui::Align::Min)));
        egui::ScrollArea::vertical().id_salt(("lib-center-scroll", id)).auto_shrink(false).show(&mut dui, |ui| details(ui, st, db, i, id));
        ui.allocate_rect(Rect::from_min_max(pos2(inner.left(), top), inner.max), Sense::hover());
        return;
    }
    let mw = inner.width();
    let mh = (mw * 9.0 / 16.0).round();
    let (mr, _) = ui.allocate_exact_size(vec2(mw, mh), Sense::hover());
    draw_media(ui, media, nav, &it, k, mr, settled);
    ui.add_space(12.0);
    egui::ScrollArea::vertical().id_salt(("lib-pane-scroll", id)).auto_shrink(false).show(ui, |ui| details(ui, st, db, i, id));
    let _ = ctx;
}

/// The picture or the player, inside `mr`.
fn draw_media(ui: &mut Ui, media: &mut Media, nav: &mut Nav, it: &LibItem, k: Kind, mr: Rect, settled: bool) {
    let ctx = ui.ctx().clone();
    ui.painter().rect_filled(mr, cr(10), BG_DEEP);
    match k {
        Kind::Image => match media.texture_path(&ctx, Path::new(&it.target)) {
            Some(t) => {
                let (dst, uv) = fit_rect(mr, t.size_vec2(), false);
                ui.painter().image(t.id(), dst, uv, Color32::WHITE);
            }
            None => {
                ui.painter().text(mr.center(), Align2::CENTER_CENTER, if media.is_loading(&format!("path:{}", it.target)) { tr("Loading") } else { tr("Can't open this picture") }, f(13.0), MUTED);
            }
        },
        Kind::Video | Kind::Audio => {
            if Path::new(&it.target).exists() {
                // the player sits on top once the pane has finished sliding in
                if settled {
                    nav.player = Some((mr, crate::player::file_url(Path::new(&it.target))));
                }
            } else {
                ui.painter().text(mr.center(), Align2::CENTER_CENTER, tr("The file is not there any more"), f(13.0), MUTED);
            }
        }
        Kind::Youtube => {
            if let Some((v, list)) = youtube_ids(&it.target) {
                if settled {
                    nav.player = Some((mr, crate::player::youtube_url(&v, &list)));
                }
            }
        }
        _ => {
            ui.painter().text(mr.center(), Align2::CENTER_CENTER, kind_icon(k), f(40.0), MUTED);
        }
    }
}

/// Name, where it lives, tab, category, tags and note.
fn details(ui: &mut Ui, st: &mut State, db: &mut Db, i: usize, id: u64) {
        let it = &mut db.library[i];
        ui.add(egui::TextEdit::singleline(&mut it.title).font(f(18.0)).frame(false).desired_width(f32::INFINITY).hint_text(tr("Name")));
        ui.add_space(4.0);
        // where it lives
        let target = it.target.clone();
        ui.horizontal(|ui| {
            let shown = if target.chars().count() > 46 { format!("…{}", target.chars().rev().take(44).collect::<Vec<_>>().into_iter().rev().collect::<String>()) } else { target.clone() };
            ui.label(RichText::new(shown).font(mono(11.0)).color(MUTED)).on_hover_text(&target);
        });
        ui.horizontal(|ui| {
            if !target.is_empty() && ghost_button(ui, ph::ARROW_SQUARE_OUT, tr("Open")).clicked() {
                open_target(&target);
            }
            if !target.is_empty() && !target.starts_with("http") && ghost_button(ui, ph::FOLDER_OPEN, tr("Show in folder")).clicked() {
                reveal(&target);
            }
            if !target.is_empty() && icon_button(ui, ph::CLIPBOARD_TEXT, tr("Copy")).clicked() {
                ui.ctx().copy_text(target.clone());
                crate::overlay::notify(ui.ctx(), ph::COPY, tr("Copied"));
            }
        });
        if kind_of(&target) == Kind::Link || kind_of(&target) == Kind::Note {
            ui.add(egui::TextEdit::singleline(&mut it.target).hint_text("https://").desired_width(f32::INFINITY).margin(vec2(8.0, 6.0)));
        }
        ui.add_space(12.0);

        // tab and category
        field_label(ui, tr("Tab"));
        let current_tab = db.lib_tabs.iter().find(|t| t.id == db.library[i].tab).map(|t| t.name.clone()).unwrap_or_default();
        let mut to_tab = None;
        egui::ComboBox::from_id_salt(("lib-tab-pick", id)).width(ui.available_width()).selected_text(current_tab).show_ui(ui, |ui| {
            for t in &db.lib_tabs {
                if ui.selectable_label(t.id == db.library[i].tab, &t.name).clicked() {
                    to_tab = Some(t.id);
                }
            }
        });
        if let Some(t) = to_tab.filter(|t| *t != db.library[i].tab) {
            move_item(db, id, t);
        }
        let cats = db.lib_tabs.iter().find(|t| t.id == db.library[i].tab).map(|t| t.categories.clone()).unwrap_or_default();
        if !cats.is_empty() {
            field_label(ui, tr("Category"));
            let it = &mut db.library[i];
            egui::ComboBox::from_id_salt(("lib-cat-pick", id)).width(ui.available_width()).selected_text(if it.category.is_empty() { tr("None").to_string() } else { it.category.clone() }).show_ui(ui, |ui| {
                ui.selectable_value(&mut it.category, String::new(), tr("None"));
                for c in &cats {
                    ui.selectable_value(&mut it.category, c.clone(), c);
                }
            });
        }

        // tags
        field_label(ui, tr("Tags"));
        let it = &mut db.library[i];
        let mut drop_tag = None;
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
            for (ti, t) in it.tags.iter().enumerate() {
                let g = ui.painter().layout_no_wrap(format!("#{t}"), f(12.0), TEXT2);
                let (r, resp) = ui.allocate_exact_size(vec2(g.size().x + 32.0, 26.0), Sense::click());
                let h = crate::anim::flag(ui.ctx(), resp.id, resp.hovered(), crate::anim::FAST);
                ui.painter().rect(r, cr(13), dim(RAISED, 0.6 + 0.4 * h), Stroke::new(1.0, HAIR), StrokeKind::Inside);
                ui.painter().galley(pos2(r.left() + 10.0, r.center().y - g.size().y / 2.0), g, TEXT2);
                ui.painter().text(pos2(r.right() - 12.0, r.center().y), Align2::CENTER_CENTER, ph::X, f(10.0), dim(TEXT2, 0.5 + 0.5 * h));
                if resp.on_hover_text(tr("Remove tag")).clicked() {
                    drop_tag = Some(ti);
                }
            }
            let r = ui.add(egui::TextEdit::singleline(&mut st.tag_draft).hint_text(tr("Add tag")).desired_width(110.0).margin(vec2(8.0, 4.0)));
            let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            if enter || st.tag_draft.contains(',') {
                for t in st.tag_draft.split(',') {
                    let t = t.trim().trim_start_matches('#').to_string();
                    if !t.is_empty() && !it.tags.iter().any(|x| x.eq_ignore_ascii_case(&t)) {
                        it.tags.push(t);
                    }
                }
                st.tag_draft.clear();
                if enter {
                    r.request_focus();
                }
            }
        });
        if let Some(ti) = drop_tag {
            it.tags.remove(ti);
        }
        ui.add_space(8.0);
        field_label(ui, tr("Note"));
        ui.add(egui::TextEdit::multiline(&mut it.note).hint_text(tr("License, credit line, where it was used")).desired_width(f32::INFINITY).desired_rows(3).margin(vec2(10.0, 8.0)));
        ui.add_space(8.0);
        let size = human_size(file_size(&it.target));
        if !size.is_empty() {
            ui.label(meta(size));
        }
        ui.add_space(16.0);
}
