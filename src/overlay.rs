//! Things that float over every page: short notices after an action, the Ctrl+K
//! quick search, and the quick settings popover behind the gear in the sidebar.

use crate::anim;
use crate::data::Db;
use crate::i18n::tr;
use crate::theme::*;
use crate::{Nav, Page};
use eframe::egui::{self, Align2, Color32, Id, Key, Rect, RichText, Sense, Stroke, StrokeKind, pos2, vec2};
use egui_phosphor::regular as ph;

// ---------- notices ----------

#[derive(Clone)]
struct Notice {
    text: String,
    icon: &'static str,
    at: f64,
}

const NOTICE_LIFE: f64 = 2.6;

/// Show a short notice at the bottom of the window, so actions never pass silently.
pub fn notify(ctx: &egui::Context, icon: &'static str, text: impl Into<String>) {
    let at = ctx.input(|i| i.time);
    let text = text.into();
    ctx.data_mut(|d| {
        let list: &mut Vec<Notice> = d.get_temp_mut_or_default(Id::new("notices"));
        list.retain(|n| n.text != text);
        list.push(Notice { text, icon, at });
        if list.len() > 3 {
            list.remove(0);
        }
    });
    ctx.request_repaint();
}

pub fn show_notices(ctx: &egui::Context) {
    let now = ctx.input(|i| i.time);
    let mut list: Vec<Notice> = ctx.data(|d| d.get_temp(Id::new("notices"))).unwrap_or_default();
    list.retain(|n| now - n.at < NOTICE_LIFE);
    ctx.data_mut(|d| d.insert_temp(Id::new("notices"), list.clone()));
    if list.is_empty() {
        return;
    }
    ctx.request_repaint();
    let screen = ctx.screen_rect();
    let mut y = screen.bottom() - 28.0;
    for n in list.iter().rev() {
        let age = (now - n.at) as f32;
        // rise in, hold, fade out
        let in_k = anim::ease((age / 0.22).min(1.0));
        let out_k = 1.0 - anim::ease(((age - (NOTICE_LIFE as f32 - 0.35)) / 0.35).clamp(0.0, 1.0));
        let k = if anim::motion() { in_k * out_k } else { 1.0 };
        let layer = egui::LayerId::new(egui::Order::Tooltip, Id::new(("notice", n.at.to_bits())));
        let pa = ctx.layer_painter(layer);
        let g = pa.layout_no_wrap(n.text.clone(), f(13.0), TEXT);
        let w = g.size().x + 52.0;
        let h = 40.0;
        let r = Rect::from_min_size(pos2(screen.center().x - w / 2.0 + 124.0, y - h + (1.0 - in_k) * 16.0), vec2(w, h));
        pa.rect_filled(r.translate(vec2(0.0, 6.0)).expand(2.0), cr(12), Color32::from_black_alpha((60.0 * k) as u8));
        pa.rect_filled(r, cr(10), dim(RAISED_HI, k));
        pa.rect_stroke(r, cr(10), Stroke::new(1.0, dim(HAIR_STRONG, k)), StrokeKind::Inside);
        pa.text(pos2(r.left() + 20.0, r.center().y), Align2::CENTER_CENTER, n.icon, f(15.0), dim(accent(), k));
        pa.galley(pos2(r.left() + 36.0, r.center().y - g.size().y / 2.0), g, dim(TEXT, k));
        y -= h + 8.0;
    }
}

// ---------- quick search ----------

#[derive(Default)]
pub struct Palette {
    pub open: bool,
    query: String,
    cursor: usize,
    opened_at: f64,
}

enum Target {
    Page(Page),
    Project(u64),
    Storyboard(u64),
    Deck(u64),
    Board(u64),
    Client(u64),
}

impl Palette {
    pub fn toggle(&mut self, ctx: &egui::Context) {
        self.open = !self.open;
        self.query.clear();
        self.cursor = 0;
        self.opened_at = ctx.input(|i| i.time);
    }

    pub fn show(&mut self, ctx: &egui::Context, db: &Db, nav: &mut Nav) {
        if !self.open {
            return;
        }
        let q = self.query.to_lowercase();
        let mut items: Vec<(&'static str, String, &'static str, Target)> = vec![];
        let pages = [
            (Page::Home, ph::HOUSE),
            (Page::Queue, ph::KANBAN),
            (Page::Calendar, ph::CALENDAR_BLANK),
            (Page::Todo, ph::LIST_CHECKS),
            (Page::Plans, ph::FLAG_BANNER),
            (Page::Storyboard, ph::FILM_STRIP),
            (Page::Design, ph::PRESENTATION),
            (Page::Idea, ph::LIGHTBULB),
            (Page::Clients, ph::USERS),
            (Page::Earnings, ph::WALLET),
            (Page::Library, ph::BOOKS),
            (Page::Settings, ph::GEAR),
        ];
        for (p, icon) in pages {
            items.push((icon, tr(p.label()).to_string(), tr("Page"), Target::Page(p)));
        }
        for p in &db.projects {
            items.push((ph::KANBAN, p.title.clone(), tr("Project"), Target::Project(p.id)));
        }
        for s in &db.storyboards {
            items.push((ph::FILM_STRIP, s.name.clone(), tr("Storyboard"), Target::Storyboard(s.id)));
        }
        for d in &db.decks {
            items.push((ph::PRESENTATION, d.name.clone(), tr("Design"), Target::Deck(d.id)));
        }
        for b in &db.boards {
            items.push((ph::LIGHTBULB, b.name.clone(), tr("Idea board"), Target::Board(b.id)));
        }
        for c in &db.clients {
            items.push((ph::USERS, c.name.clone(), tr("Client"), Target::Client(c.id)));
        }
        let mut list: Vec<_> = items.into_iter().filter(|i| q.is_empty() || i.1.to_lowercase().contains(&q) || i.2.to_lowercase().contains(&q)).collect();
        list.truncate(9);
        self.cursor = self.cursor.min(list.len().saturating_sub(1));

        let (down, up, enter, esc) = ctx.input(|i| (i.key_pressed(Key::ArrowDown), i.key_pressed(Key::ArrowUp), i.key_pressed(Key::Enter), i.key_pressed(Key::Escape)));
        if down {
            self.cursor = (self.cursor + 1).min(list.len().saturating_sub(1));
        }
        if up {
            self.cursor = self.cursor.saturating_sub(1);
        }
        let mut pick: Option<usize> = if enter && !list.is_empty() { Some(self.cursor) } else { None };

        let age = (ctx.input(|i| i.time) - self.opened_at) as f32;
        let k = if anim::motion() { anim::ease((age / 0.18).min(1.0)) } else { 1.0 };
        if k < 1.0 {
            ctx.request_repaint();
        }
        let screen = ctx.screen_rect();
        // dim the app behind
        let back = egui::LayerId::new(egui::Order::Foreground, Id::new("palette-back"));
        ctx.layer_painter(back).rect_filled(screen, 0.0, Color32::from_black_alpha((120.0 * k) as u8));
        let w = 560.0;
        let mut close = esc;
        let area = egui::Area::new(Id::new("palette"))
            .order(egui::Order::Foreground)
            .fixed_pos(pos2(screen.center().x - w / 2.0, screen.top() + 120.0 - (1.0 - k) * 12.0))
            .show(ctx, |ui| {
                ui.set_opacity(k);
                egui::Frame::NONE
                    .fill(CARD)
                    .stroke(Stroke::new(1.0, HAIR_STRONG))
                    .corner_radius(cr(14))
                    .inner_margin(egui::Margin::same(10))
                    .shadow(egui::epaint::Shadow { offset: [0, 12], blur: 32, spread: 0, color: Color32::from_black_alpha(110) })
                    .show(ui, |ui| {
                        ui.set_width(w - 20.0);
                        ui.horizontal(|ui| {
                            ui.add_space(6.0);
                            ui.label(RichText::new(ph::MAGNIFYING_GLASS).font(f(17.0)).color(MUTED));
                            let r = ui.add(egui::TextEdit::singleline(&mut self.query).hint_text(tr("Jump to a page, project, board or client")).frame(false).font(f(16.0)).desired_width(f32::INFINITY));
                            if !r.has_focus() {
                                r.request_focus();
                            }
                            if r.changed() {
                                self.cursor = 0;
                            }
                        });
                        ui.add_space(6.0);
                        hairline_h(ui);
                        ui.add_space(6.0);
                        if list.is_empty() {
                            ui.label(label2(tr("Nothing matches")));
                        }
                        for (i, (icon, title, kind, _)) in list.iter().enumerate() {
                            let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 38.0), Sense::click());
                            if resp.hovered() && ui.input(|i| i.pointer.delta().length() > 0.0) {
                                self.cursor = i;
                            }
                            let on = anim::flag(ui.ctx(), Id::new(("pal-row", i)), self.cursor == i, anim::FAST);
                            if on > 0.01 {
                                ui.painter().rect_filled(r, cr(8), dim(RAISED, on));
                            }
                            ui.painter().text(pos2(r.left() + 18.0, r.center().y), Align2::CENTER_CENTER, *icon, f(16.0), MUTED);
                            ui.painter().with_clip_rect(r.shrink(2.0)).text(pos2(r.left() + 40.0, r.center().y), Align2::LEFT_CENTER, title, f(14.0), TEXT);
                            ui.painter().text(pos2(r.right() - 12.0, r.center().y), Align2::RIGHT_CENTER, *kind, f(12.0), MUTED);
                            if resp.clicked() {
                                pick = Some(i);
                            }
                        }
                        ui.add_space(4.0);
                        ui.label(muted(tr("Enter opens, arrows move, Esc closes")));
                    });
            });
        // a click outside closes it
        if ctx.input(|i| i.pointer.any_click()) && !ctx.input(|i| i.pointer.interact_pos()).is_some_and(|p| area.response.rect.contains(p)) {
            close = true;
        }
        if let Some(i) = pick {
            match list[i].3 {
                Target::Page(p) => nav.goto = Some(p),
                Target::Project(id) => nav.open_project = Some(id),
                Target::Storyboard(id) => nav.open_storyboard = Some(id),
                Target::Deck(id) => nav.open_deck = Some(id),
                Target::Board(id) => nav.open_board = Some(id),
                Target::Client(id) => nav.open_client = Some(id),
            }
            close = true;
        }
        if close {
            self.open = false;
        }
    }
}

// ---------- quick settings ----------

/// The gear next to the logo: the settings people change most, one click away.
pub fn quick_settings(ui: &mut egui::Ui, db: &mut Db, nav: &mut Nav) {
    let (r, resp) = ui.allocate_exact_size(vec2(32.0, 32.0), Sense::click());
    let open_id = Id::new("quick-settings");
    let is_open = ui.memory(|m| m.is_popup_open(open_id));
    let hover = anim::flag(ui.ctx(), resp.id, resp.hovered() || is_open, anim::FAST);
    if hover > 0.01 {
        ui.painter().rect_filled(r, cr(8), dim(RAISED, hover));
    }
    // the gear turns a little when its menu opens
    let turn = anim::flag(ui.ctx(), open_id.with("turn"), is_open, anim::MED);
    let g = ui.painter().layout_no_wrap(ph::GEAR_SIX.to_string(), f(18.0), if is_open { TEXT } else { TEXT2 });
    let mut shape = egui::epaint::TextShape::new(r.center() - g.size() / 2.0, g, TEXT2);
    shape.angle = turn * std::f32::consts::FRAC_PI_3;
    let half = shape.galley.size() / 2.0;
    let rot = egui::emath::Rot2::from_angle(shape.angle);
    shape.pos = r.center() - rot * half;
    ui.painter().add(shape);
    let resp = resp.on_hover_text(tr("Quick settings"));
    if resp.clicked() {
        ui.memory_mut(|m| m.toggle_popup(open_id));
    }
    egui::popup::popup_below_widget(ui, open_id, &resp, egui::PopupCloseBehavior::CloseOnClickOutside, |ui| {
        ui.set_min_width(240.0);
        ui.label(RichText::new(tr("Quick settings")).font(fm(14.0)));
        ui.add_space(4.0);
        field_label(ui, tr("Language"));
        let mut code: &'static str = if db.settings.language == "th" { "th" } else { "en" };
        if segmented(ui, &mut code, &[("en", "English"), ("th", "ไทย")]) {
            db.settings.language = code.to_string();
        }
        field_label(ui, tr("Main currency"));
        let mut sym: &'static str = if db.settings.currency == "$" { "$" } else { "฿" };
        if segmented(ui, &mut sym, &[("฿", "฿ THB"), ("$", "$ USD")]) {
            db.settings.currency = sym.to_string();
        }
        field_label(ui, tr("Animations"));
        let mut motion = db.settings.motion;
        if segmented(ui, &mut motion, &[(true, tr("On")), (false, tr("Off"))]) {
            db.settings.motion = motion;
        }
        field_label(ui, tr("Week starts on"));
        let mut m = db.settings.week_starts_monday;
        if segmented(ui, &mut m, &[(true, tr("Monday")), (false, tr("Sunday"))]) {
            db.settings.week_starts_monday = m;
        }
        ui.add_space(8.0);
        if ui.button(format!("{}  {}", ph::GEAR, tr("All settings"))).clicked() {
            nav.goto = Some(Page::Settings);
            ui.memory_mut(|m| m.close_popup());
        }
        ui.add_space(4.0);
        ui.label(muted(tr("Ctrl+K search · Ctrl+Z undo · Ctrl+1–9 pages")));
    });
}
