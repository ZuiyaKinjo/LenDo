#![windows_subsystem = "windows"]

mod account;
mod anim;
mod audio;
mod backdrop;
mod clip;
mod live;
mod cloud;
mod data;
mod i18n;
mod media;
mod menu;
mod overlay;
mod player;
mod crash;
mod links;
mod snap;
mod refs;
mod pages;
mod theme;
mod updater;
mod widgets;

use data::{Db, fmt_clock, now_ts};
use eframe::egui::{self, Align2, Margin, RichText, Sense, Stroke, StrokeKind, vec2};
use egui_phosphor::regular as ph;
use media::Media;
use std::time::{Duration, Instant};
use theme::*;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Page {
    Home,
    Queue,
    Calendar,
    Todo,
    Plans,
    Storyboard,
    Design,
    Idea,
    Clients,
    Earnings,
    Library,
    Settings,
}

impl Page {
    fn icon(self) -> &'static str {
        match self {
            Page::Home => ph::HOUSE,
            Page::Queue => ph::KANBAN,
            Page::Calendar => ph::CALENDAR_BLANK,
            Page::Todo => ph::LIST_CHECKS,
            Page::Plans => ph::FLAG_BANNER,
            Page::Storyboard => ph::FILM_STRIP,
            Page::Design => ph::PRESENTATION,
            Page::Idea => ph::LIGHTBULB,
            Page::Clients => ph::USERS,
            Page::Earnings => ph::WALLET,
            Page::Library => ph::BOOKS,
            Page::Settings => ph::GEAR,
        }
    }
    fn label(self) -> &'static str {
        match self {
            Page::Home => crate::i18n::tr("Overview"),
            Page::Queue => crate::i18n::tr("Queue"),
            Page::Calendar => crate::i18n::tr("Calendar"),
            Page::Todo => crate::i18n::tr("To do"),
            Page::Plans => crate::i18n::tr("Plans"),
            Page::Storyboard => crate::i18n::tr("Storyboard"),
            Page::Design => crate::i18n::tr("Design"),
            Page::Idea => crate::i18n::tr("Idea board"),
            Page::Clients => crate::i18n::tr("Clients"),
            Page::Earnings => crate::i18n::tr("Earnings"),
            Page::Library => crate::i18n::tr("Library"),
            Page::Settings => crate::i18n::tr("Settings"),
        }
    }
}

/// Lets a page ask to jump somewhere else.
#[derive(Default)]
pub struct Nav {
    pub goto: Option<Page>,
    pub open_project: Option<u64>,
    pub open_storyboard: Option<u64>,
    pub open_deck: Option<u64>,
    pub open_board: Option<u64>,
    pub open_client: Option<u64>,
    /// open a reference window: kind, document, where on screen
    pub pop_ref: Option<(u8, u64, Option<egui::Pos2>)>,
    /// open the share window for a board ("board") or deck ("deck")
    pub share: Option<(&'static str, u64)>,
    /// open or close the brief for a board or deck
    pub brief: Option<(&'static str, u64)>,
    /// play something in this rect: a file:// or player address
    pub player: Option<(egui::Rect, String)>,
}

struct App {
    db: Db,
    media: Media,
    page: Page,
    brief_open: Option<(&'static str, u64, Page)>,
    home: pages::home::State,
    queue: pages::queue::State,
    story: pages::storyboard::State,
    design: pages::design::State,
    idea: pages::idea::State,
    todo: pages::todo::State,
    plans: pages::plans::State,
    clients: pages::clients::State,
    cal: pages::calendar::State,
    earn: pages::earnings::State,
    lib: pages::library::State,
    settings: pages::settings::State,
    last_json: String,
    last_check: Instant,
    error: Option<String>,
    doc_hashes: std::collections::HashMap<u64, u64>,
    last_page: Option<Page>,
    /// `--lang th` shows a language without saving it
    lang_override: Option<String>,
    updater: updater::Updater,
    palette: overlay::Palette,
    /// undo history: whole-data snapshots taken when an edit settles
    undo: Vec<Db>,
    redo: Vec<Db>,
    snap: Db,
    snap_hash: u64,
    backdrop: backdrop::Backdrop,
    logo: Option<egui::TextureHandle>,
    account: account::Account,
    cloud: cloud::Cloud,
    player: player::Player,
    /// last sync problem shown, so it is not repeated every second
    cloud_error_shown: Option<String>,
    /// sign-in screen drafts
    signin_email: String,
    signin_code: String,
    signin_name: String,
    /// `--no-sign-in` (debug builds only) skips the sign-in screen for screenshots
    skip_sign_in: bool,
}

impl App {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        crash::step("window open, loading fonts");
        install(&cc.egui_ctx);
        crash::step("loading your data");
        let (db, error) = Db::load();
        crash::step("data loaded");
        let last_json = if error.is_none() && data::data_file().exists() { db.to_json() } else { String::new() };
        let mut app = Self {
            db,
            media: Media::default(),
            page: Page::Home,
            brief_open: None,
            home: Default::default(),
            queue: Default::default(),
            story: Default::default(),
            design: Default::default(),
            idea: Default::default(),
            todo: Default::default(),
            plans: Default::default(),
            clients: Default::default(),
            cal: Default::default(),
            earn: Default::default(),
            lib: Default::default(),
            settings: Default::default(),
            last_json,
            last_check: Instant::now(),
            error,
            doc_hashes: Default::default(),
            last_page: None,
            lang_override: None,
            updater: updater::Updater::default(),
            palette: overlay::Palette::default(),
            undo: vec![],
            redo: vec![],
            snap: Db::default(),
            snap_hash: 0,
            backdrop: Default::default(),
            account: account::Account::load(&cc.egui_ctx),
            cloud: Default::default(),
            player: Default::default(),
            cloud_error_shown: None,
            signin_email: String::new(),
            signin_code: String::new(),
            signin_name: String::new(),
            skip_sign_in: false,
            logo: image::load_from_memory(include_bytes!("../assets/logo.png")).ok().map(|i| {
                let i = i.to_rgba8();
                let ci = egui::ColorImage::from_rgba_unmultiplied([i.width() as usize, i.height() as usize], i.as_raw());
                cc.egui_ctx.load_texture("logo", ci, egui::TextureOptions::LINEAR)
            }),
        };
        app.touch_docs();
        crash::step("account and data ready");
        // the last start froze before showing anything: leave the floating reference windows closed
        if crash::last_start_failed() {
            app.db.settings.refs.clear();
            crash::step("last start did not finish: opening without reference windows");
        }
        // `lendo --page queue` opens straight on a page
        let args: Vec<String> = std::env::args().collect();
        if let Some(name) = args.iter().position(|a| a == "--page").and_then(|i| args.get(i + 1)) {
            let all = [
                Page::Home,
                Page::Queue,
                Page::Calendar,
                Page::Todo,
                Page::Plans,
                Page::Storyboard,
                Page::Design,
                Page::Idea,
                Page::Clients,
                Page::Earnings,
                Page::Library,
                Page::Settings,
            ];
            if let Some(p) = all.iter().find(|p| format!("{:?}", p).eq_ignore_ascii_case(name)) {
                app.page = *p;
            }
        }
        // `--open` opens the most recent storyboard, deck or board on that page
        if args.iter().any(|a| a == "--open") {
            if let Some(s) = app.db.storyboards.iter().max_by_key(|s| s.updated) {
                app.story.open(s.id);
            }
            if let Some(d) = app.db.decks.iter().max_by_key(|d| d.updated) {
                app.design.open(d.id);
            }
            if let Some(b) = app.db.boards.iter().max_by_key(|b| b.updated) {
                app.idea.open(b.id);
            }
        }
        // test runs: open a Library item's preview by its position
        if let Some(n) = args.iter().position(|a| a == "--lib-item").and_then(|i| args.get(i + 1)).and_then(|v| v.parse::<usize>().ok()) {
            app.lib.selected = app.db.library.get(n).map(|x| x.id);
        }
        app.lang_override = args.iter().position(|a| a == "--lang").and_then(|i| args.get(i + 1)).cloned();
        app.skip_sign_in = cfg!(debug_assertions) && args.iter().any(|a| a == "--no-sign-in");
        app.snap = app.db.clone();
        app.snap_hash = content_hash(&app.db);
        if app.db.settings.check_updates {
            app.updater.check(&cc.egui_ctx);
        }
        app.save(true);
        app
    }

    fn save(&mut self, force: bool) {
        if !force && self.last_check.elapsed() < Duration::from_millis(1500) {
            return;
        }
        self.last_check = Instant::now();
        self.touch_docs();
        let json = self.db.to_json();
        if json != self.last_json {
            match Db::write(&json) {
                Ok(()) => {
                    self.last_json = json;
                }
                Err(e) => self.error = Some(format!("Could not save: {e}")),
            }
        }
    }

    /// Stamp storyboards, decks and boards whose content changed, for the gallery's "Edited" line.
    fn touch_docs(&mut self) {
        use std::hash::{Hash, Hasher};
        let now = data::now_ts();
        let mut seen = std::collections::HashMap::new();
        let old = &self.doc_hashes;
        macro_rules! scan {
            ($list:expr) => {
                for d in $list.iter_mut() {
                    let u = d.updated;
                    d.updated = 0;
                    let j = serde_json::to_string(&*d).unwrap_or_default();
                    d.updated = u;
                    let mut h = std::collections::hash_map::DefaultHasher::new();
                    j.hash(&mut h);
                    let h = h.finish();
                    if old.get(&d.id).is_some_and(|o| *o != h) {
                        d.updated = now;
                    }
                    seen.insert(d.id, h);
                }
            };
        }
        scan!(self.db.storyboards);
        scan!(self.db.decks);
        scan!(self.db.boards);
        self.doc_hashes = seen;
    }

    fn sidebar(&mut self, ui: &mut egui::Ui, nav: &mut Nav) {
        ui.add_space(20.0);
        // the LEN-DO wordmark; clicking it goes home
        ui.horizontal(|ui| {
            ui.add_space(20.0);
            match &self.logo {
                Some(tex) => {
                    let h = 24.0;
                    let size = vec2(tex.size_vec2().x / tex.size_vec2().y * h, h);
                    let (r, resp) = ui.allocate_exact_size(size, Sense::click());
                    let k = anim::flag(ui.ctx(), resp.id, resp.hovered(), anim::FAST);
                    ui.painter().image(tex.id(), r, egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), egui::Color32::WHITE.gamma_multiply(0.88 + 0.12 * k));
                    if resp.on_hover_text(i18n::tr("Overview")).clicked() {
                        nav.goto = Some(Page::Home);
                    }
                }
                None => {
                    ui.label(RichText::new("LenDo").font(fm(17.0)).color(TEXT));
                }
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.add_space(12.0);
                overlay::quick_settings(ui, &mut self.db, nav);
                // quick search
                let (r, resp) = ui.allocate_exact_size(vec2(32.0, 32.0), Sense::click());
                let h = anim::flag(ui.ctx(), resp.id, resp.hovered(), anim::FAST);
                if h > 0.01 {
                    ui.painter().rect_filled(r, cr(8), dim(RAISED, h));
                }
                ui.painter().text(r.center(), Align2::CENTER_CENTER, ph::MAGNIFYING_GLASS, f(17.0), TEXT2);
                if resp.on_hover_text(i18n::tr("Search (Ctrl+K)")).clicked() {
                    self.palette.toggle(ui.ctx());
                }
            });
        });
        ui.add_space(16.0);
        self.profile_row(ui, nav);
        ui.add_space(16.0);

        // the active row's surface slides to wherever the active row is
        let ind_id = egui::Id::new("nav-active");
        if let Some(target) = ui.ctx().data(|d| d.get_temp::<egui::Rect>(ind_id)) {
            let y = anim::value(ui.ctx(), ind_id.with("y"), target.top(), anim::MED);
            let r = egui::Rect::from_min_size(egui::pos2(target.left(), y), target.size());
            ui.painter().rect_filled(r, cr(8), RAISED);
            ui.painter().line_segment(
                [egui::pos2(r.left() + 8.0, r.top() + 0.5), egui::pos2(r.right() - 8.0, r.top() + 0.5)],
                Stroke::new(1.0, Color32Ext::white_a(18)),
            );
        }

        let groups: [(&str, &[Page]); 3] = [
            (crate::i18n::tr("Workspace"), &[Page::Home, Page::Queue, Page::Calendar, Page::Todo, Page::Plans]),
            (crate::i18n::tr("Create"), &[Page::Storyboard, Page::Design, Page::Idea]),
            (crate::i18n::tr("Business"), &[Page::Clients, Page::Earnings, Page::Library]),
        ];
        for (gi, (title, pages)) in groups.iter().enumerate() {
            if gi > 0 {
                ui.add_space(16.0);
            }
            ui.horizontal(|ui| {
                ui.add_space(24.0);
                ui.label(RichText::new(i18n::tr(title)).font(f(12.0)).color(MUTED));
            });
            ui.add_space(4.0);
            for p in pages.iter() {
                self.nav_row(ui, *p);
            }
        }

        // bottom: timer and settings
        ui.with_layout(egui::Layout::bottom_up(egui::Align::Min), |ui| {
            ui.add_space(12.0);
            ui.horizontal(|ui| {
                ui.add_space(24.0);
                ui.label(RichText::new(format!("{} · v{}", i18n::tr("Made by Zuiya Kinjo"), updater::VERSION)).font(f(11.0)).color(MUTED));
            });
            ui.add_space(8.0);
            self.nav_row(ui, Page::Settings);
            ui.add_space(8.0);
            self.timer_box(ui);
            self.update_box(ui);
        });
    }

    /// You, at the top of the sidebar: picture, name and email. Click for your account settings.
    fn profile_row(&mut self, ui: &mut egui::Ui, nav: &mut Nav) {
        let w = ui.available_width();
        let (rect, resp) = ui.allocate_exact_size(vec2(w, 48.0), Sense::click());
        let r = egui::Rect::from_min_max(egui::pos2(rect.left() + 12.0, rect.top()), egui::pos2(rect.right() - 12.0, rect.bottom()));
        let h = anim::flag(ui.ctx(), resp.id, resp.hovered(), anim::FAST);
        if h > 0.01 {
            ui.painter().rect_filled(r, cr(10), dim(CARD, h));
        }
        let name = if self.skip_sign_in && self.account.name().is_empty() { "Preview".to_string() } else { self.account.name() };
        let email = self.account.email();
        avatar(ui.painter(), egui::pos2(r.left() + 24.0, r.center().y), 16.0, self.account.avatar().as_ref(), &name);
        let text_left = r.left() + 48.0;
        let clip = ui.painter().with_clip_rect(egui::Rect::from_min_max(egui::pos2(text_left, r.top()), egui::pos2(r.right() - 8.0, r.bottom())));
        clip.text(egui::pos2(text_left, r.center().y - 8.0), Align2::LEFT_CENTER, &name, fm(13.0), TEXT);
        let sub = if self.account.offline() { format!("{} · {}", email, i18n::tr("offline")) } else { email };
        clip.text(egui::pos2(text_left, r.center().y + 9.0), Align2::LEFT_CENTER, sub, f(11.0), MUTED);
        if resp.on_hover_text(i18n::tr("Your account")).clicked() {
            nav.goto = Some(Page::Settings);
        }
        let account = self.account.clone();
        menu::context(ui, r, "profile-row", |m| {
            if menu::item(m, ph::USER_CIRCLE, i18n::tr("Edit profile")) {
                nav.goto = Some(Page::Settings);
            }
            menu::separator(m);
            if menu::danger(m, ph::SIGN_OUT, i18n::tr("Sign out")) {
                account.sign_out();
            }
        });
    }

    /// Share a board or deck by email: who has access, invite, change roles, stop sharing.
    /// The brief beside a board or design: a few questions anyone with edit access can answer.
    fn brief_window(&mut self, ctx: &egui::Context) {
        let Some((kind, local, page)) = self.brief_open else { return };
        if page != self.page {
            self.brief_open = None;
            return;
        }
        let (brief, cref) = match kind {
            cloud::BOARD => match self.db.boards.iter_mut().find(|b| b.id == local) {
                Some(b) => (&mut b.brief, b.cloud.clone()),
                None => return,
            },
            _ => match self.db.decks.iter_mut().find(|d| d.id == local) {
                Some(d) => (&mut d.brief, d.cloud.clone()),
                None => return,
            },
        };
        let read_only = cref.as_ref().is_some_and(|c| c.role == "view");
        if brief.is_empty() && !read_only {
            *brief = data::default_brief();
        }
        let mut open = true;
        let screen = ctx.screen_rect();
        let mut remove = None;
        egui::Window::new(RichText::new(i18n::tr("Brief")).font(fm(15.0)))
            .id(egui::Id::new("brief-window"))
            .open(&mut open)
            .default_pos(egui::pos2(screen.right() - 400.0, screen.top() + 140.0))
            .default_width(340.0)
            .resizable([false, true])
            .collapsible(false)
            .frame(egui::Frame::popup(&ctx.style()).inner_margin(Margin::same(18)).corner_radius(cr(14)))
            .show(ctx, |ui| {
                ui.set_width(340.0);
                ui.label(RichText::new(if cref.is_some() { i18n::tr("Everyone on this board sees these answers, guests on the link too.") } else { i18n::tr("Share the board to let the client fill these in.") }).font(f(12.0)).color(MUTED));
                ui.add_space(10.0);
                egui::ScrollArea::vertical().max_height(screen.height() * 0.6).auto_shrink([false, true]).show(ui, |ui| {
                    for (i, field) in brief.iter_mut().enumerate() {
                        let builtin_label = data::BRIEF_FIELDS.iter().find(|l| **l == field.label).map(|l| i18n::tr(l));
                        let builtin = builtin_label.is_some();
                        ui.horizontal(|ui| {
                            if builtin || read_only {
                                ui.label(RichText::new(builtin_label.map(String::from).unwrap_or_else(|| field.label.clone())).font(fm(12.0)).color(TEXT2));
                            } else {
                                ui.add(egui::TextEdit::singleline(&mut field.label).font(fm(12.0)).text_color(TEXT2).frame(false).desired_width(240.0));
                            }
                            if !builtin && !read_only {
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    if icon_button(ui, ph::X, i18n::tr("Remove")).clicked() {
                                        remove = Some(i);
                                    }
                                });
                            }
                        });
                        let long = matches!(field.label.as_str(), "Style and mood" | "Notes" | "What it is");
                        let edit = if long { egui::TextEdit::multiline(&mut field.value).desired_rows(3) } else { egui::TextEdit::singleline(&mut field.value) };
                        ui.add(edit.desired_width(f32::INFINITY).margin(vec2(10.0, 7.0)).interactive(!read_only));
                        ui.add_space(8.0);
                    }
                });
                if !read_only && ui.button(format!("{}  {}", ph::PLUS, i18n::tr("Add a question"))).clicked() {
                    brief.push(data::BriefField { label: i18n::tr("New question").into(), value: String::new() });
                }
            });
        if let Some(i) = remove {
            brief.remove(i);
        }
        if !open {
            self.brief_open = None;
        }
    }

    fn share_window(&mut self, ctx: &egui::Context) {
        let Some(dlg) = self.cloud.dialog.as_ref() else { return };
        let (kind, local) = (dlg.kind, dlg.local);
        let (name, cref) = match kind {
            cloud::BOARD => match self.db.boards.iter().find(|b| b.id == local) {
                Some(b) => (b.name.clone(), b.cloud.clone()),
                None => {
                    self.cloud.dialog = None;
                    return;
                }
            },
            _ => match self.db.decks.iter().find(|d| d.id == local) {
                Some(d) => (d.name.clone(), d.cloud.clone()),
                None => {
                    self.cloud.dialog = None;
                    return;
                }
            },
        };
        let is_owner = cref.as_ref().is_none_or(|c| c.role == "owner");
        let my_email = self.account.email();
        let mut close = false;
        let mut invite = false;
        let mut set_role: Option<(String, String)> = None;
        let mut remove: Option<String> = None;
        let mut stop = false;
        let mut make_link = false;
        let mut link_change: Option<(bool, String, bool)> = None;
        let modal = egui::Modal::new(egui::Id::new("share-window")).frame(egui::Frame::popup(&ctx.style()).inner_margin(Margin::same(24)).corner_radius(cr(14))).show(ctx, |ui| {
            ui.set_width(460.0);
            let Some(dlg) = self.cloud.dialog.as_mut() else { return };
            ui.label(RichText::new(i18n::fmt(i18n::tr("Share “{}”"), &[&name])).font(f(20.0)).color(TEXT));
            ui.label(RichText::new(i18n::tr("People you add can open it in LenDo after signing in with that email.")).font(f(13.0)).color(TEXT2));
            ui.add_space(16.0);
            if is_owner {
                ui.horizontal(|ui| {
                    let r = ui.add(egui::TextEdit::singleline(&mut dlg.email).hint_text("colleague@email.com").desired_width(250.0).margin(vec2(10.0, 7.0)));
                    if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                        invite = true;
                    }
                    egui::ComboBox::from_id_salt("share-role").width(100.0).selected_text(if dlg.role == "view" { i18n::tr("Can view") } else { i18n::tr("Can edit") }).show_ui(ui, |ui| {
                        ui.selectable_value(&mut dlg.role, "edit".to_string(), i18n::tr("Can edit"));
                        ui.selectable_value(&mut dlg.role, "view".to_string(), i18n::tr("Can view"));
                    });
                    let ok = dlg.email.contains('@') && !dlg.loading;
                    if ui.add_enabled(ok, egui::Button::new(RichText::new(i18n::tr("Invite")).color(BG_DEEP)).fill(TEXT)).clicked() {
                        invite = true;
                    }
                });
                ui.add_space(4.0);
                ui.label(RichText::new(i18n::tr("LenDo doesn't email them yet, so let them know you shared it.")).font(f(12.0)).color(MUTED));
                if let Some(e) = &dlg.error {
                    ui.add_space(4.0);
                    ui.label(RichText::new(i18n::fmt(i18n::tr("Could not share: {}"), &[e])).font(f(12.0)).color(NEG));
                }
                ui.add_space(12.0);

                // a link for clients: they open it on the website and only type a name
                ui.separator();
                ui.add_space(8.0);
                ui.label(RichText::new(i18n::tr("Client link")).font(fm(13.0)).color(TEXT2));
                ui.add_space(2.0);
                match dlg.link.clone() {
                    None => {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(i18n::tr("Anyone with the link opens it in a browser and types a name. No account needed.")).font(f(12.0)).color(MUTED));
                        });
                        ui.add_space(6.0);
                        if ui.add_enabled(!dlg.loading, egui::Button::new(RichText::new(format!("{}  {}", ph::LINK, i18n::tr("Create link"))))).clicked() {
                            make_link = true;
                        }
                    }
                    Some(l) => {
                        let url = cloud::link_url(&l.token);
                        ui.horizontal(|ui| {
                            let mut on = l.enabled;
                            if ui.checkbox(&mut on, i18n::tr("Link is on")).changed() {
                                link_change = Some((on, l.role.clone(), false));
                            }
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                let mut role = l.role.clone();
                                egui::ComboBox::from_id_salt("link-role").width(100.0).selected_text(if role == "view" { i18n::tr("Can view") } else { i18n::tr("Can edit") }).show_ui(ui, |ui| {
                                    ui.selectable_value(&mut role, "edit".to_string(), i18n::tr("Can edit"));
                                    ui.selectable_value(&mut role, "view".to_string(), i18n::tr("Can view"));
                                });
                                if role != l.role {
                                    link_change = Some((l.enabled, role, false));
                                }
                                ui.label(RichText::new(i18n::tr("Guests")).font(f(12.0)).color(MUTED));
                            });
                        });
                        ui.add_space(4.0);
                        ui.add_enabled_ui(l.enabled, |ui| {
                            ui.horizontal(|ui| {
                                let mut shown = url.clone();
                                ui.add(egui::TextEdit::singleline(&mut shown).font(mono(12.0)).desired_width(340.0).margin(vec2(10.0, 7.0)));
                                if ui.button(format!("{}  {}", ph::COPY, i18n::tr("Copy"))).clicked() {
                                    ui.ctx().copy_text(url.clone());
                                    self.cloud.notice = Some(i18n::tr("Link copied").to_string());
                                }
                            });
                        });
                        ui.add_space(4.0);
                        ui.horizontal(|ui| {
                            let label = if dlg.confirm_reset { i18n::tr("Click again: the old link stops working") } else { i18n::tr("Reset link") };
                            if ui.add(egui::Button::new(RichText::new(label).font(f(12.0)).color(if dlg.confirm_reset { NEG } else { TEXT2 })).frame(false)).clicked() {
                                if dlg.confirm_reset {
                                    dlg.confirm_reset = false;
                                    link_change = Some((l.enabled, l.role.clone(), true));
                                } else {
                                    dlg.confirm_reset = true;
                                }
                            }
                        });
                        if !l.enabled {
                            ui.label(RichText::new(i18n::tr("The link is off. Guests can't open it until you turn it back on.")).font(f(11.0)).color(MUTED));
                        }
                    }
                }
                ui.add_space(12.0);
            }
            if cref.is_some() || !dlg.people.is_empty() {
                ui.label(RichText::new(i18n::tr("People with access")).font(fm(13.0)).color(TEXT2));
                ui.add_space(4.0);
                for p in dlg.people.clone() {
                    ui.horizontal(|ui| {
                        let (r, _) = ui.allocate_exact_size(vec2(32.0, 36.0), Sense::hover());
                        let guest = p.role == "guest";
                        let shown = if p.display_name.is_empty() { p.email.clone() } else { p.display_name.clone() };
                        avatar(ui.painter(), r.center(), 14.0, None, &shown);
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = 0.0;
                            let me = p.email.eq_ignore_ascii_case(&my_email);
                            ui.label(RichText::new(if me { i18n::fmt(i18n::tr("{} (you)"), &[&shown]) } else { shown.clone() }).font(f(13.0)).color(TEXT));
                            if guest {
                                ui.label(RichText::new(i18n::tr("Guest, joined with the link")).font(f(11.0)).color(MUTED));
                            } else if !p.display_name.is_empty() {
                                ui.label(RichText::new(&p.email).font(f(11.0)).color(MUTED));
                            }
                        });
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if p.role == "owner" {
                                ui.label(RichText::new(i18n::tr("Owner")).font(f(12.0)).color(MUTED));
                            } else if guest {
                                if is_owner && icon_button(ui, ph::X, i18n::tr("Remove guest")).clicked() {
                                    remove = Some(p.email.clone());
                                }
                            } else if is_owner {
                                if icon_button(ui, ph::X, i18n::tr("Remove access")).clicked() {
                                    remove = Some(p.email.clone());
                                }
                                let mut role = p.role.clone();
                                egui::ComboBox::from_id_salt(("role", p.email.clone())).width(90.0).selected_text(if role == "view" { i18n::tr("Can view") } else { i18n::tr("Can edit") }).show_ui(ui, |ui| {
                                    ui.selectable_value(&mut role, "edit".to_string(), i18n::tr("Can edit"));
                                    ui.selectable_value(&mut role, "view".to_string(), i18n::tr("Can view"));
                                });
                                if role != p.role {
                                    set_role = Some((p.email.clone(), role));
                                }
                            } else {
                                ui.label(RichText::new(if p.role == "view" { i18n::tr("Can view") } else { i18n::tr("Can edit") }).font(f(12.0)).color(MUTED));
                            }
                        });
                    });
                }
                if dlg.loading {
                    ui.add(egui::Spinner::new().size(14.0));
                }
            }
            ui.add_space(16.0);
            ui.horizontal(|ui| {
                if cref.is_some() {
                    let label = if is_owner {
                        if dlg.confirm_stop { i18n::tr("Click again to stop sharing") } else { i18n::tr("Stop sharing") }
                    } else if dlg.confirm_stop {
                        i18n::tr("Click again to leave")
                    } else {
                        i18n::tr("Leave")
                    };
                    let col = if dlg.confirm_stop { NEG } else { TEXT2 };
                    if ui.add(egui::Button::new(RichText::new(label).color(col)).frame(false)).clicked() {
                        if dlg.confirm_stop {
                            stop = true;
                        } else {
                            dlg.confirm_stop = true;
                        }
                    }
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button(i18n::tr("Done")).clicked() {
                        close = true;
                    }
                });
            });
            if cref.is_some() {
                ui.add_space(4.0);
                ui.label(RichText::new(if is_owner { i18n::tr("Stopping removes the online copy for everyone. Your copy stays here.") } else { i18n::tr("Leaving keeps a copy here that no longer updates.") }).font(f(11.0)).color(MUTED));
            }
        });
        if modal.should_close() {
            close = true;
        }
        if invite {
            self.cloud.invite(ctx, &self.db);
        }
        if make_link {
            self.cloud.make_link(ctx, &self.db);
        }
        if let (Some((on, role, reset)), Some(c)) = (link_change, cref.as_ref()) {
            self.cloud.update_link(ctx, &c.doc, on, &role, reset);
        }
        if let (Some((email, role)), Some(c)) = (set_role, cref.as_ref()) {
            self.cloud.set_role(ctx, &c.doc, &email, &role);
        }
        if let (Some(email), Some(c)) = (remove, cref.as_ref()) {
            self.cloud.remove_person(ctx, &c.doc, &email);
        }
        if stop {
            self.cloud.stop(ctx, &mut self.db, kind, local, &my_email);
        } else if close {
            self.cloud.dialog = None;
        }
    }

    /// Full-window sign-in: email, then a 6-digit code, then a display name the first time.
    fn sign_in_screen(&mut self, ctx: &egui::Context) {
        egui::CentralPanel::default().frame(egui::Frame::NONE.fill(BG_DEEP)).show(ctx, |ui| {
            let full = ui.max_rect();
            let w = 400.0;
            let card = egui::Rect::from_center_size(full.center() - vec2(0.0, 24.0), vec2(w, 420.0));
            let k = anim::enter(ctx, "signin-card", 0.0, anim::SLOW);
            let mut cui = ui.new_child(egui::UiBuilder::new().max_rect(card.translate(vec2(0.0, (1.0 - k) * 12.0))).layout(egui::Layout::top_down(egui::Align::Min)));
            cui.multiply_opacity(k);
            let ui = &mut cui;
            if let Some(tex) = &self.logo {
                let h = 28.0;
                let size = vec2(tex.size_vec2().x / tex.size_vec2().y * h, h);
                let (r, _) = ui.allocate_exact_size(size, Sense::hover());
                ui.painter().image(tex.id(), r, egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), egui::Color32::WHITE);
            }
            ui.add_space(28.0);
            let busy = self.account.busy();
            let step = self.account.step();
            let field = |ui: &mut egui::Ui, value: &mut String, hint: &str, big: bool| {
                ui.add(
                    egui::TextEdit::singleline(value)
                        .hint_text(hint)
                        .desired_width(f32::INFINITY)
                        .font(if big { mono(24.0) } else { f(15.0) })
                        .horizontal_align(if big { egui::Align::Center } else { egui::Align::Min })
                        .margin(vec2(12.0, 10.0)),
                )
            };
            match step {
                account::Step::Email | account::Step::Ready => {
                    ui.label(RichText::new(i18n::tr("Sign in to LenDo")).font(f(24.0)).color(TEXT));
                    ui.add_space(4.0);
                    ui.label(RichText::new(i18n::tr("Your account lets you share boards and designs with clients and colleagues. No password: we email you a 6-digit code.")).font(f(13.0)).color(TEXT2));
                    ui.add_space(20.0);
                    ui.label(RichText::new(i18n::tr("Email")).font(f(12.0)).color(TEXT2));
                    let r = field(ui, &mut self.signin_email, "you@example.com", false);
                    let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                    ui.add_space(12.0);
                    let go = ui.add_enabled_ui(!busy, |ui| ui.add_sized([w, 40.0], egui::Button::new(RichText::new(if busy { i18n::tr("Sending") } else { i18n::tr("Email me a code") }).font(fm(14.0)).color(BG_DEEP)).fill(TEXT))).inner.clicked();
                    if (go || enter) && !busy {
                        self.signin_code.clear();
                        self.account.send_code(ctx, self.signin_email.clone());
                    }
                }
                account::Step::Code(email) => {
                    ui.label(RichText::new(i18n::tr("Check your email")).font(f(24.0)).color(TEXT));
                    ui.add_space(4.0);
                    ui.label(RichText::new(i18n::fmt(i18n::tr("We sent a 6-digit code to {}. It can take a minute, and it may land in spam."), &[&email])).font(f(13.0)).color(TEXT2));
                    ui.add_space(20.0);
                    let r = field(ui, &mut self.signin_code, "000000", true);
                    self.signin_code.retain(|c| c.is_ascii_digit());
                    self.signin_code.truncate(10);
                    if !r.has_focus() && !busy && self.signin_code.is_empty() {
                        r.request_focus();
                    }
                    let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                    ui.add_space(12.0);
                    let ready = self.signin_code.len() >= 6;
                    let go = ui.add_enabled_ui(!busy && ready, |ui| ui.add_sized([w, 40.0], egui::Button::new(RichText::new(if busy { i18n::tr("Checking") } else { i18n::tr("Sign in") }).font(fm(14.0)).color(BG_DEEP)).fill(TEXT))).inner.clicked();
                    if (go || (enter && ready)) && !busy {
                        self.account.verify(ctx, self.signin_code.clone());
                    }
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        if ui.add(egui::Button::new(RichText::new(i18n::tr("Use a different email")).color(TEXT2)).frame(false)).clicked() {
                            self.account.back_to_email();
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.add_enabled(!busy, egui::Button::new(RichText::new(i18n::tr("Send a new code")).color(TEXT2)).frame(false)).clicked() {
                                self.signin_code.clear();
                                self.account.send_code(ctx, email.clone());
                            }
                        });
                    });
                }
                account::Step::Name => {
                    ui.label(RichText::new(i18n::tr("What should people call you?")).font(f(24.0)).color(TEXT));
                    ui.add_space(4.0);
                    ui.label(RichText::new(i18n::tr("Clients and colleagues see this name on shared boards and designs.")).font(f(13.0)).color(TEXT2));
                    ui.add_space(20.0);
                    ui.label(RichText::new(i18n::tr("Display name")).font(f(12.0)).color(TEXT2));
                    let r = field(ui, &mut self.signin_name, "", false);
                    let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                    ui.add_space(12.0);
                    let ok = !self.signin_name.trim().is_empty();
                    let go = ui.add_enabled_ui(!busy && ok, |ui| ui.add_sized([w, 40.0], egui::Button::new(RichText::new(i18n::tr("Continue")).font(fm(14.0)).color(BG_DEEP)).fill(TEXT))).inner.clicked();
                    if (go || (enter && ok)) && !busy {
                        self.account.set_name(ctx, self.signin_name.clone());
                    }
                }
            }
            if let Some(e) = self.account.error() {
                ui.add_space(12.0);
                ui.label(RichText::new(e).font(f(13.0)).color(NEG));
            }
            ui.painter().text(egui::pos2(full.center().x, full.bottom() - 24.0), Align2::CENTER_CENTER, format!("{} · v{}", i18n::tr("Made by Zuiya Kinjo"), updater::VERSION), f(11.0), MUTED);
        });
    }

    /// Shown above the timer when a newer version is on GitHub.
    fn update_box(&mut self, ui: &mut egui::Ui) {
        let state = self.updater.state();
        let (title, sub, progress) = match &state {
            updater::State::Available { version, .. } => (i18n::fmt(i18n::tr("Version {} is ready"), &[version]), i18n::tr("Update now, your data stays as it is").to_string(), None),
            updater::State::Downloading { version, progress } => (i18n::fmt(i18n::tr("Downloading {}"), &[version]), format!("{:.0}%", progress * 100.0), Some(*progress)),
            updater::State::Ready(_) => (i18n::tr("Installing the update").to_string(), i18n::tr("LenDo will open again in a moment").to_string(), Some(1.0)),
            _ => return,
        };
        ui.add_space(8.0);
        let w = ui.available_width() - 24.0;
        ui.horizontal(|ui| {
            ui.add_space(12.0);
            egui::Frame::NONE.fill(CARD).stroke(Stroke::new(1.0, dim(accent(), 0.5))).corner_radius(cr(10)).inner_margin(Margin::same(12)).show(ui, |ui| {
                ui.set_width(w - 24.0);
                ui.vertical(|ui| {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(ph::ARROW_CIRCLE_UP).font(f(16.0)).color(accent()));
                        ui.label(RichText::new(title).font(fm(13.0)).color(TEXT));
                    });
                    ui.label(RichText::new(sub).font(f(12.0)).color(TEXT2));
                    match progress {
                        Some(p) => progress_bar(ui, w - 24.0, p, accent()),
                        None => {
                            ui.add_space(4.0);
                            if primary_button(ui, ph::DOWNLOAD_SIMPLE, i18n::tr("Update")).clicked() {
                                self.updater.download(ui.ctx());
                            }
                        }
                    }
                });
            });
        });
    }

    fn nav_row(&mut self, ui: &mut egui::Ui, p: Page) {
        let w = ui.available_width();
        let (rect, resp) = ui.allocate_exact_size(vec2(w, 34.0), Sense::click());
        let r = egui::Rect::from_min_max(egui::pos2(rect.left() + 12.0, rect.top()), egui::pos2(rect.right() - 12.0, rect.bottom()));
        let on = self.page == p;
        if on {
            ui.ctx().data_mut(|d| d.insert_temp(egui::Id::new("nav-active"), r));
        }
        let hover = anim::flag(ui.ctx(), resp.id, resp.hovered() && !on, anim::FAST);
        if hover > 0.01 {
            ui.painter().rect_filled(r, cr(8), dim(CARD, hover));
        }
        ui.painter().text(egui::pos2(r.left() + 12.0 + 8.0, r.center().y), Align2::CENTER_CENTER, p.icon(), f(17.0), if on { TEXT } else { MUTED });
        ui.painter().text(egui::pos2(r.left() + 40.0, r.center().y), Align2::LEFT_CENTER, i18n::tr(p.label()), f(14.0), if on { TEXT } else { TEXT2 });
        // small counts on the right, quiet mono
        let count = match p {
            Page::Queue => self.db.projects.iter().filter(|x| x.status.active()).count(),
            Page::Todo => self.db.todos.iter().filter(|t| !t.done).count(),
            Page::Plans => self.db.plans.iter().filter(|p| p.status == 0).count(),
            _ => 0,
        };
        if count > 0 {
            ui.painter().text(egui::pos2(r.right() - 10.0, r.center().y), Align2::RIGHT_CENTER, count.to_string(), mono(12.0), MUTED);
        }
        if resp.clicked() {
            self.page = p;
        }
        ui.add_space(2.0);
    }

    fn timer_box(&mut self, ui: &mut egui::Ui) {
        // only while a timer runs; the sidebar needs the room otherwise
        if self.db.timer.is_none() {
            return;
        }
        let w = ui.available_width() - 24.0;
        ui.horizontal(|ui| {
            ui.add_space(12.0);
            egui::Frame::NONE.fill(CARD).stroke(Stroke::new(1.0, HAIR)).corner_radius(cr(10)).inner_margin(Margin::same(12)).show(ui, |ui| {
                ui.set_width(w - 24.0);
                ui.vertical(|ui| match self.db.timer {
                    Some((pid, start)) => {
                        let title = self.db.project_title(Some(pid));
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(fmt_clock(now_ts() - start)).font(mono(18.0)).color(TEXT));
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if icon_button(ui, ph::STOP, i18n::tr("Stop timer")).clicked() {
                                    self.db.stop_timer();
                                }
                            });
                        });
                        ui.label(RichText::new(title).font(f(12.0)).color(TEXT2));
                        ui.ctx().request_repaint_after(Duration::from_millis(500));
                    }
                    None => {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(ph::TIMER).font(f(16.0)).color(MUTED));
                            ui.label(RichText::new(i18n::tr("No timer running")).font(f(13.0)).color(MUTED));
                        });
                        ui.label(RichText::new(i18n::tr("Start one from a project in Queue")).font(f(12.0)).color(MUTED));
                    }
                });
            });
        });
    }

    /// Ctrl+K search, Ctrl+Z / Ctrl+Y undo and redo, Ctrl+1..9 pages.
    fn shortcuts(&mut self, ctx: &egui::Context, nav: &mut Nav) {
        let (k, z, y, shift, nums) = ctx.input(|i| {
            let c = i.modifiers.command;
            let nums: Vec<bool> = [egui::Key::Num1, egui::Key::Num2, egui::Key::Num3, egui::Key::Num4, egui::Key::Num5, egui::Key::Num6, egui::Key::Num7, egui::Key::Num8, egui::Key::Num9]
                .iter()
                .map(|key| c && i.key_pressed(*key))
                .collect();
            (c && i.key_pressed(egui::Key::K), c && i.key_pressed(egui::Key::Z), c && i.key_pressed(egui::Key::Y), i.modifiers.shift, nums)
        });
        if k {
            self.palette.toggle(ctx);
        }
        if self.palette.open || ctx.wants_keyboard_input() {
            return;
        }
        let order = [Page::Home, Page::Queue, Page::Calendar, Page::Todo, Page::Storyboard, Page::Design, Page::Idea, Page::Clients, Page::Earnings];
        for (i, pressed) in nums.iter().enumerate() {
            if *pressed {
                nav.goto = Some(order[i]);
            }
        }
        if z && !shift {
            if let Some(prev) = self.undo.pop() {
                let old = self.swap_history(prev);
                self.redo.push(old);
                overlay::notify(ctx, ph::ARROW_COUNTER_CLOCKWISE, i18n::tr("Undone"));
            } else {
                overlay::notify(ctx, ph::ARROW_COUNTER_CLOCKWISE, i18n::tr("Nothing to undo"));
            }
        }
        if y || (z && shift) {
            if let Some(next) = self.redo.pop() {
                let old = self.swap_history(next);
                self.undo.push(old);
                overlay::notify(ctx, ph::ARROW_CLOCKWISE, i18n::tr("Redone"));
            }
        }
    }

    /// Move to a snapshot. Settings, the timer and logged hours are not part of history and stay as they are.
    fn swap_history(&mut self, to: Db) -> Db {
        let settings = self.db.settings.clone();
        let timer = self.db.timer;
        let logs = self.db.time_logs.clone();
        let next = self.db.next_id;
        let clouds: Vec<(u64, Option<data::CloudRef>)> = self.db.boards.iter().map(|b| (b.id, b.cloud.clone())).chain(self.db.decks.iter().map(|d| (d.id, d.cloud.clone()))).collect();
        // the view stays where it is: undo takes back edits, not scrolling or zooming
        let views: Vec<(u64, [f32; 2], f32)> = self.db.boards.iter().map(|b| (b.id, b.pan, b.zoom)).collect();
        let story_zoom: Vec<(u64, f32)> = self.db.storyboards.iter().map(|s| (s.id, s.zoom)).collect();
        let old = std::mem::replace(&mut self.db, to);
        for b in self.db.boards.iter_mut() {
            if let Some((_, c)) = clouds.iter().find(|(id, _)| *id == b.id) {
                b.cloud = c.clone();
            }
            if let Some((_, pan, zoom)) = views.iter().find(|(id, _, _)| *id == b.id) {
                b.pan = *pan;
                b.zoom = *zoom;
            }
        }
        for s in self.db.storyboards.iter_mut() {
            if let Some((_, z)) = story_zoom.iter().find(|(id, _)| *id == s.id) {
                s.zoom = *z;
            }
        }
        for d in self.db.decks.iter_mut() {
            if let Some((_, c)) = clouds.iter().find(|(id, _)| *id == d.id) {
                d.cloud = c.clone();
            }
        }
        self.db.settings = settings;
        self.db.timer = timer;
        self.db.time_logs = logs;
        self.db.next_id = self.db.next_id.max(next);
        self.snap = self.db.clone();
        self.snap_hash = content_hash(&self.db);
        old
    }

    /// Take a snapshot once an edit has settled: mouse up, nobody typing.
    fn record_undo(&mut self, ctx: &egui::Context) {
        let (down, any_event) = ctx.input(|i| (i.pointer.any_down(), !i.events.is_empty()));
        if down || !any_event || ctx.wants_keyboard_input() {
            return;
        }
        let h = content_hash(&self.db);
        if h != self.snap_hash {
            let prev = std::mem::replace(&mut self.snap, self.db.clone());
            self.undo.push(prev);
            if self.undo.len() > 100 {
                self.undo.remove(0);
            }
            self.redo.clear();
            self.snap_hash = h;
        }
    }

    fn apply_nav(&mut self, nav: Nav) {
        if let Some(p) = nav.goto {
            self.page = p;
        }
        if let Some(id) = nav.open_project {
            self.page = Page::Queue;
            self.queue.selected = Some(id);
        }
        if let Some(id) = nav.open_storyboard {
            self.page = Page::Storyboard;
            self.story.open(id);
        }
        if let Some(id) = nav.open_deck {
            self.page = Page::Design;
            self.design.open(id);
        }
        if let Some(id) = nav.open_board {
            self.page = Page::Idea;
            self.idea.open(id);
        }
        if let Some(id) = nav.open_client {
            self.page = Page::Clients;
            self.clients.selected = Some(id);
        }
    }
}

/// Hash of everything a user edits. Edit timestamps, the running timer and settings are left out,
/// so undo never spends a step on them.
fn content_hash(db: &Db) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut d = db.clone();
    for s in d.storyboards.iter_mut() {
        s.updated = 0;
        s.zoom = 0.0;
    }
    for x in d.decks.iter_mut() {
        x.updated = 0;
        x.cloud = None;
    }
    for b in d.boards.iter_mut() {
        b.updated = 0;
        b.cloud = None;
        b.pan = [0.0, 0.0];
        b.zoom = 0.0;
    }
    d.timer = None;
    d.time_logs.clear();
    d.settings = Default::default();
    d.next_id = 0;
    let mut h = std::collections::hash_map::DefaultHasher::new();
    serde_json::to_string(&d).unwrap_or_default().hash(&mut h);
    h.finish()
}

/// A round profile picture, or the first letter of the name on a quiet disc.
pub fn avatar(pa: &egui::Painter, center: egui::Pos2, radius: f32, tex: Option<&egui::TextureHandle>, name: &str) {
    let r = egui::Rect::from_center_size(center, vec2(radius * 2.0, radius * 2.0));
    match tex {
        Some(t) => {
            pa.add(egui::Shape::Rect(
                egui::epaint::RectShape::filled(r, egui::CornerRadius::same(radius.min(255.0) as u8), egui::Color32::WHITE)
                    .with_texture(t.id(), egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0))),
            ));
        }
        None => {
            pa.circle_filled(center, radius, RAISED_HI);
            let letter = name.chars().next().map(|c| c.to_uppercase().to_string()).unwrap_or_default();
            pa.text(center, Align2::CENTER_CENTER, letter, fm(radius * 0.9), TEXT);
        }
    }
}

/// tiny helper for translucent white
struct Color32Ext;
impl Color32Ext {
    fn white_a(a: u8) -> egui::Color32 {
        egui::Color32::from_white_alpha(a)
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        crash::frame_done();
        i18n::set_lang(self.lang_override.as_deref().unwrap_or(&self.db.settings.language));
        anim::set_motion(self.db.settings.motion);
        if self.page != Page::Storyboard {
            self.story.pause();
        }
        if self.last_page != Some(self.page) {
            self.last_page = Some(self.page);
            anim::bump_visit(ctx);
        }
        self.account.tick();
        self.account.sync_avatar(ctx);
        if !self.skip_sign_in && self.account.step() != account::Step::Ready {
            self.sign_in_screen(ctx);
            let closing = ctx.input(|i| i.viewport().close_requested());
            self.save(closing);
            return;
        }
        cloud::set_current(&self.account);
        live::set_me(&self.account);
        live::sweep();
        self.cloud.tick(ctx, &mut self.db, &mut self.media, &self.account);
        // what others changed goes into the history too, so undo only takes back your own edits
        if !self.cloud.remote.is_empty() {
            let remote = std::mem::take(&mut self.cloud.remote);
            for r in &remote {
                cloud::rebase(&mut self.snap, r);
                for s in self.undo.iter_mut().chain(self.redo.iter_mut()) {
                    cloud::rebase(s, r);
                }
            }
            // the last recorded state now includes their change, so it is not counted as yours
            self.snap_hash = content_hash(&self.snap);
        }
        if let Some(n) = self.cloud.notice.take() {
            overlay::notify(ctx, ph::USERS, n);
        }
        if self.cloud.error != self.cloud_error_shown {
            if let Some(e) = &self.cloud.error {
                overlay::notify(ctx, ph::WARNING, i18n::fmt(i18n::tr("Sharing: {}"), &[e]));
            }
            self.cloud_error_shown = self.cloud.error.clone();
        }
        let presenting = self.page == Page::Design && self.design.presenting();
        let theme = self.db.settings.theme.clone();
        if theme::set_theme(theme.accent, theme.cover) {
            theme::refresh_accent(ctx);
        }
        if !presenting {
            self.backdrop.paint(ctx, &theme);
        }
        let mut nav = Nav::default();
        self.shortcuts(ctx, &mut nav);

        if !presenting {
            egui::SidePanel::left("nav")
                .exact_width(248.0)
                .resizable(false)
                .frame(egui::Frame::NONE.fill(side_bg()).stroke(Stroke::new(1.0, HAIR)))
                .show(ctx, |ui| self.sidebar(ui, &mut nav));
        }

        if let Some(err) = self.error.clone() {
            egui::TopBottomPanel::top("error").frame(egui::Frame::NONE.fill(dim(NEG, 0.18)).inner_margin(Margin::symmetric(24, 8))).show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(err).color(TEXT));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if icon_button(ui, ph::X, crate::i18n::tr("Dismiss")).clicked() {
                            self.error = None;
                        }
                    });
                });
            });
        }

        let full_bleed = matches!(self.page, Page::Idea | Page::Storyboard | Page::Design);
        let margin = if full_bleed { Margin::same(0) } else { Margin::symmetric(32, 28) };
        egui::CentralPanel::default().frame(egui::Frame::NONE.fill(if presenting { BG } else { page_bg() }).inner_margin(margin)).show(ctx, |ui| {
            // each page fades and rises in
            let t = anim::since(ctx, egui::Id::new("page-enter"), self.page as u64, 0.0, anim::MED + 0.04);
            if t < 1.0 {
                ui.multiply_opacity(t);
                if !full_bleed {
                    ui.add_space((1.0 - t) * 10.0);
                }
            }
            let db = &mut self.db;
            let media = &mut self.media;
            match self.page {
                Page::Home => pages::home::show(ui, &mut self.home, db, &mut nav),
                Page::Queue => pages::queue::show(ui, &mut self.queue, db, &mut nav),
                Page::Calendar => pages::calendar::show(ui, &mut self.cal, db, &mut nav),
                Page::Todo => pages::todo::show(ui, &mut self.todo, db, &mut nav),
                Page::Plans => pages::plans::show(ui, &mut self.plans, db, &mut nav),
                Page::Storyboard => pages::storyboard::show(ui, &mut self.story, db, media, &mut nav),
                Page::Design => pages::design::show(ui, &mut self.design, db, media, &mut nav),
                Page::Idea => pages::idea::show(ui, &mut self.idea, db, media, &mut nav),
                Page::Clients => pages::clients::show(ui, &mut self.clients, db, media, &mut nav),
                Page::Earnings => pages::earnings::show(ui, &mut self.earn, db, &mut nav),
                Page::Library => pages::library::show(ui, &mut self.lib, db, media, &mut nav),
                Page::Settings => pages::settings::show(ui, &mut self.settings, db, media, &self.updater, &self.backdrop, &self.account, &mut nav),
            }
        });
        if !presenting {
            self.backdrop.glassify(ctx, &theme);
        }
        refs::show(ctx, &mut self.db, &mut self.media, self.story.now(), &mut nav);
        self.player.show(frame, nav.player.take().filter(|_| matches!(self.page, Page::Library | Page::Idea)));
        if let Some(e) = self.player.error.take() {
            self.error = Some(i18n::fmt(i18n::tr("Could not start the player: {}"), &[&e]));
        }
        if let Some((kind, local)) = nav.share.take() {
            self.cloud.open_dialog(ctx, kind, local, &self.db);
        }
        self.share_window(ctx);
        if let Some(b) = nav.brief.take() {
            self.brief_open = if self.brief_open == Some((b.0, b.1, self.page)) { None } else { Some((b.0, b.1, self.page)) };
        }
        self.brief_window(ctx);
        if let Some((kind, doc, at)) = nav.pop_ref.take() {
            refs::open(ctx, &mut self.db, kind, doc, at);
        }
        if !presenting {
            pages::earnings::ask_due(ctx, &mut self.db);
        }
        self.palette.show(ctx, &self.db, &mut nav);
        self.apply_nav(nav);
        overlay::show_notices(ctx);
        self.record_undo(ctx);

        // the outline of the focused widget, for keyboard users
        let _ = StrokeKind::Inside;

        // a downloaded update: save, start the installer, close
        if let updater::State::Ready(path) = self.updater.state() {
            self.save(true);
            self.story.pause();
            if updater::Updater::launch_installer(&path) {
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            } else {
                self.error = Some(i18n::tr("Could not start the installer. It was saved in your Temp folder.").to_string());
            }
            self.updater = updater::Updater::default();
        }

        let closing = ctx.input(|i| i.viewport().close_requested());
        self.save(closing);
        // check again soon so edits land on disk without waiting for input
        ctx.request_repaint_after(Duration::from_secs(2));
    }
}

fn main() -> eframe::Result {
    crash::install();
    let icon = {
        let img = image::load_from_memory(include_bytes!("../assets/lendo.png")).map(|i| i.thumbnail(128, 128).to_rgba8());
        match img {
            Ok(i) => egui::IconData { width: i.width(), height: i.height(), rgba: i.into_raw() },
            Err(_) => egui::IconData::default(),
        }
    };
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(crate::i18n::tr("LenDo"))
            .with_inner_size([1480.0, 920.0])
            .with_min_inner_size([1100.0, 700.0])
            .with_icon(icon),
        persist_window: true,
        ..Default::default()
    };
    crash::step("opening the window");
    let out = eframe::run_native(crate::i18n::tr("LenDo"), options, Box::new(|cc| Ok(Box::new(App::new(cc)))));
    // the window could not start at all (often the graphics driver): say so instead of vanishing
    if let Err(e) = &out {
        crash::step(&format!("could not open: {e}"));
        let _ = std::fs::write(crash::report_file(), format!("LenDo {} could not open its window: {e}\n", env!("CARGO_PKG_VERSION")));
        crash::tell(&format!(
            "LenDo could not open its window:\n{e}\n\nUpdating the graphics driver usually fixes this. A report was saved to:\n{}",
            crash::report_file().display()
        ));
    }
    out
}
