//! Earnings: one month at a time. What came in, what went out on gear, software and bills,
//! what is left, and how the year is going.

use crate::Nav;
use crate::data::{Db, Expense, Status, fmt_date, today};
use crate::i18n::{fmt, tr};
use crate::theme::*;
use crate::widgets::*;
use chrono::{Datelike, NaiveDate};
use eframe::egui::{self, Align2, Color32, Rect, RichText, Sense, Stroke, Ui, pos2, vec2};
use egui_phosphor::regular as ph;

/// Spending categories with their icons. Stored by their English name.
pub const CATEGORIES: [(&str, &str); 8] = [
    ("Software", ph::APP_WINDOW),
    ("Gear", ph::CAMERA),
    ("Assets", ph::PACKAGE),
    ("Bills", ph::RECEIPT),
    ("Food", ph::FORK_KNIFE),
    ("Transport", ph::CAR),
    ("Fun", ph::GAME_CONTROLLER),
    ("Other", ph::DOTS_THREE),
];

fn cat_label(c: &str) -> &'static str {
    CATEGORIES.iter().find(|x| x.0 == c).map(|x| tr(x.0)).unwrap_or(tr("Other"))
}

fn cat_icon(c: &str) -> &'static str {
    CATEGORIES.iter().find(|x| x.0 == c).map(|x| x.1).unwrap_or(ph::DOTS_THREE)
}

/// Series colors: earned is cobalt, spent is amber. Text stays in text colors.
const EARNED: Color32 = Color32::from_rgb(0x4f, 0x7c, 0xff);
const SPENT: Color32 = Color32::from_rgb(0xf0, 0xa8, 0x3c);

#[derive(Default)]
pub struct State {
    /// first day of the month on screen
    month: Option<NaiveDate>,
    title: String,
    amount: f64,
    currency: String,
    category: String,
    date: Option<NaiveDate>,
    editing: Option<u64>,
    // the "coming up" form
    u_title: String,
    u_amount: f64,
    u_currency: String,
    u_category: String,
    u_every: u32,
    u_date: Option<NaiveDate>,
    u_editing: Option<u64>,
}

fn first_of(d: NaiveDate) -> NaiveDate {
    NaiveDate::from_ymd_opt(d.year(), d.month(), 1).unwrap()
}

fn shift_month(d: NaiveDate, by: i32) -> NaiveDate {
    let m = d.year() * 12 + d.month0() as i32 + by;
    NaiveDate::from_ymd_opt(m.div_euclid(12), m.rem_euclid(12) as u32 + 1, 1).unwrap()
}

fn same_month(a: NaiveDate, b: NaiveDate) -> bool {
    a.year() == b.year() && a.month() == b.month()
}

fn earned_in(db: &Db, m: NaiveDate) -> f64 {
    db.projects.iter().filter(|p| p.paid && p.paid_on.is_some_and(|d| same_month(d, m))).map(|p| db.price_main(p)).sum()
}

fn spent_in(db: &Db, m: NaiveDate) -> f64 {
    db.expenses.iter().filter(|e| same_month(e.date, m)).map(|e| db.to_main(e.amount, &e.currency)).sum()
}

fn change(cur: &str, now: f64, before: f64, label: &str) -> String {
    let d = now - before;
    fmt(tr("{}{} vs {}"), &[&(if d >= 0.0 { "+" } else { "−" }), &money(cur, d.abs()), &label])
}

pub fn show(ui: &mut Ui, st: &mut State, db: &mut Db, nav: &mut Nav) {
    let t = today();
    let month = *st.month.get_or_insert(first_of(t));
    let cur = db.settings.currency.clone();
    if st.currency.is_empty() {
        st.currency = cur.clone();
    }
    if st.category.is_empty() {
        st.category = "Other".into();
    }
    let prev = shift_month(month, -1);
    let month_name = crate::i18n::date(month, "%B %Y");
    let prev_name = crate::i18n::date(prev, "%b");

    page_header(ui, tr("Money in and out, month by month"), &month_name, |ui| {
        if icon_button(ui, ph::CARET_RIGHT, tr("Next month")).clicked() {
            st.month = Some(shift_month(month, 1));
        }
        if !same_month(month, t) && ghost_button(ui, ph::CALENDAR_DOT, tr("This month")).clicked() {
            st.month = Some(first_of(t));
        }
        if icon_button(ui, ph::CARET_LEFT, tr("Previous month")).clicked() {
            st.month = Some(prev);
        }
    });

    let earned = earned_in(db, month);
    let earned_prev = earned_in(db, prev);
    let spent = spent_in(db, month);
    let spent_prev = spent_in(db, prev);
    let n_spent = db.expenses.iter().filter(|e| same_month(e.date, month)).count();
    let owed: Vec<crate::data::Project> = db.projects.iter().filter(|p| !p.paid && p.price > 0.0 && p.status != Status::Inquiry).cloned().collect();
    let owed_sum: f64 = owed.iter().map(|p| db.price_main(p)).sum();
    let budget = db.settings.monthly_budget;

    egui::ScrollArea::vertical().id_salt("earnings-page").auto_shrink(false).show(ui, |ui| {
        let full = ui.available_width().min(1560.0);
        ui.set_max_width(full);
        let gap = 16.0;
        let w = ((full - gap * 3.0) / 4.0).floor();
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            stat_card(ui, w, tr("Earned"), &money(&cur, earned), &change(&cur, earned, earned_prev, &prev_name), if earned >= earned_prev { POS } else { MUTED });
            let spent_note = if budget > 0.0 {
                if spent > budget { fmt(tr("{} over the budget"), &[&money(&cur, spent - budget)]) } else { fmt(tr("{} of {} budget"), &[&format!("{:.0}%", spent / budget * 100.0), &money(&cur, budget)]) }
            } else {
                fmt(tr("{} purchases"), &[&n_spent])
            };
            stat_card(ui, w, tr("Spent"), &money(&cur, spent), &spent_note, if budget > 0.0 && spent > budget { NEG } else { MUTED });
            let left = earned - spent;
            stat_card(ui, w, tr("Left this month"), &format!("{}{}", if left < 0.0 { "−" } else { "" }, money(&cur, left.abs())), &change(&cur, left, earned_prev - spent_prev, &prev_name), if left >= 0.0 { MUTED } else { NEG });
            stat_card(ui, w, tr("Outstanding"), &money(&cur, owed_sum), &fmt(tr("{} {} not paid yet"), &[&owed.len(), &tr(if owed.len() == 1 { "project" } else { "projects" })]), MUTED);
        });
        ui.add_space(24.0);

        // the year chart and the month's spending by category
        let chart_w = (full * 0.66).floor();
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            ui.allocate_ui_with_layout(vec2(chart_w, 10.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                panel_frame(24).show(ui, |ui| {
                    ui.set_width(chart_w - 48.0);
                    let year = month.year();
                    let mut ins = [0.0f64; 12];
                    let mut outs = [0.0f64; 12];
                    for m in 0..12 {
                        let d = NaiveDate::from_ymd_opt(year, m + 1, 1).unwrap();
                        ins[m as usize] = earned_in(db, d);
                        outs[m as usize] = spent_in(db, d);
                    }
                    ui.horizontal(|ui| {
                        section_title(ui, &fmt(tr("Earned and spent in {}"), &[&year]));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            legend(ui, SPENT, tr("Spent"), true);
                            ui.add_space(12.0);
                            legend(ui, EARNED, tr("Earned"), false);
                        });
                    });
                    ui.label(meta(fmt(tr("Year so far: earned {} · spent {}"), &[&money(&cur, ins.iter().sum()), &money(&cur, outs.iter().sum())])));
                    ui.add_space(12.0);
                    if let Some(m) = chart(ui, &ins, &outs, year, month, &cur) {
                        st.month = Some(NaiveDate::from_ymd_opt(year, m as u32 + 1, 1).unwrap());
                    }
                });
            });
            let rw = ui.available_width();
            ui.allocate_ui_with_layout(vec2(rw, 10.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                panel_frame(24).show(ui, |ui| {
                    ui.set_width(rw - 48.0);
                    section_title(ui, tr("Where it went"));
                    ui.add_space(8.0);
                    let mut by: Vec<(&str, f64)> = CATEGORIES.iter().map(|c| (c.0, 0.0)).collect();
                    for e in db.expenses.iter().filter(|e| same_month(e.date, month)) {
                        let v = db.to_main(e.amount, &e.currency);
                        match by.iter_mut().find(|x| x.0 == e.category) {
                            Some(x) => x.1 += v,
                            None => by.last_mut().unwrap().1 += v,
                        }
                    }
                    by.retain(|x| x.1 > 0.0);
                    by.sort_by(|a, b| b.1.total_cmp(&a.1));
                    if by.is_empty() {
                        ui.label(label2(tr("Nothing spent this month")));
                    }
                    let max = by.first().map(|x| x.1).unwrap_or(1.0).max(1.0);
                    for (name, v) in &by {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(cat_icon(name)).font(f(15.0)).color(TEXT2));
                            ui.label(RichText::new(tr(name)).color(TEXT));
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                ui.label(RichText::new(money(&cur, *v)).font(mono(13.0)).color(TEXT2));
                            });
                        });
                        let grow = crate::anim::enter(ui.ctx(), &format!("cat-{name}-{month}"), 0.05, crate::anim::SLOW);
                        progress_bar(ui, ui.available_width(), (v / max) as f32 * grow, SPENT);
                        ui.add_space(6.0);
                    }
                    ui.add_space(12.0);
                    ui.separator();
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(tr("Monthly budget")).color(TEXT2));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.add(egui::DragValue::new(&mut db.settings.monthly_budget).speed(50.0).range(0.0..=10_000_000.0).prefix(format!("{} ", cur)));
                        });
                    });
                    if budget > 0.0 {
                        progress_bar(ui, ui.available_width(), (spent / budget).min(1.0) as f32, if spent > budget { NEG } else { accent() });
                        ui.label(meta(if spent > budget { fmt(tr("{} over"), &[&money(&cur, spent - budget)]) } else { fmt(tr("{} left to spend"), &[&money(&cur, budget - spent)]) }));
                    } else {
                        ui.label(meta(tr("Set a budget to see how much is left to spend")));
                    }
                    // bills still to come this month
                    let due_rest: f64 = db
                        .upcoming
                        .iter()
                        .filter(|u| !u.paused && u.every > 0 && u.due.is_some_and(|d| same_month(d, month) && d >= today().max(month)))
                        .map(|u| db.to_main(u.amount, &u.currency))
                        .sum();
                    if due_rest > 0.0 {
                        ui.add_space(4.0);
                        ui.label(meta(fmt(tr("{} in bills still to come this month"), &[&money(&cur, due_rest)])));
                    }
                });
            });
        });
        ui.add_space(24.0);

        upcoming(ui, st, db);
        ui.add_space(24.0);

        spending(ui, st, db, month);
        ui.add_space(24.0);

        // paid this month and still owed
        let half = ((full - gap) / 2.0).floor();
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            ui.allocate_ui_with_layout(vec2(half, 10.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                panel_frame(24).show(ui, |ui| {
                    ui.set_width(half - 48.0);
                    section_title(ui, tr("Paid this month"));
                    ui.add_space(8.0);
                    let mut paid: Vec<crate::data::Project> = db.projects.iter().filter(|p| p.paid && p.paid_on.is_some_and(|d| same_month(d, month))).cloned().collect();
                    paid.sort_by_key(|p| p.paid_on);
                    if paid.is_empty() {
                        ui.label(label2(tr("No payments this month")));
                    }
                    for p in &paid {
                        project_row(ui, db, p, &p.paid_on.map(fmt_date).unwrap_or_default(), nav);
                    }
                });
            });
            ui.allocate_ui_with_layout(vec2(half, 10.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                panel_frame(24).show(ui, |ui| {
                    ui.set_width(half - 48.0);
                    section_title(ui, tr("Waiting for payment"));
                    ui.add_space(8.0);
                    if owed.is_empty() {
                        ui.label(label2(tr("Everyone has paid")));
                    }
                    let mut sorted = owed.clone();
                    sorted.sort_by_key(|p| p.deadline);
                    for p in &sorted {
                        project_row(ui, db, p, &fmt(tr("due {}"), &[&fmt_date(p.deadline)]), nav);
                    }
                });
            });
        });
        ui.add_space(32.0);
    });
}

fn project_row(ui: &mut Ui, db: &Db, p: &crate::data::Project, when: &str, nav: &mut Nav) {
    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 40.0), Sense::click());
    if resp.hovered() {
        ui.painter().rect_filled(r, cr(8), RAISED);
    }
    let pa = ui.painter();
    pa.circle_filled(pos2(r.left() + 12.0, r.center().y), 4.0, clip(p.color));
    pa.with_clip_rect(r.with_max_x(r.right() - 200.0)).text(pos2(r.left() + 28.0, r.center().y - 7.0), Align2::LEFT_CENTER, &p.title, f(14.0), TEXT);
    pa.text(pos2(r.left() + 28.0, r.center().y + 9.0), Align2::LEFT_CENTER, db.client_name(p.client_id), f(12.0), MUTED);
    pa.text(pos2(r.right() - 120.0, r.center().y), Align2::RIGHT_CENTER, when, f(12.0), MUTED);
    pa.text(pos2(r.right() - 8.0, r.center().y), Align2::RIGHT_CENTER, money(&db.cur_of(p), p.price), mono(13.0), TEXT);
    if resp.clicked() {
        nav.open_project = Some(p.id);
    }
}

/// Add what you bought, and the month's purchases below it.
fn spending(ui: &mut Ui, st: &mut State, db: &mut Db, month: NaiveDate) {
    let monday = db.settings.week_starts_monday;
    let main_cur = db.settings.currency.clone();
    panel_frame(24).show(ui, |ui| {
        ui.set_width(ui.available_width());
        section_title(ui, tr("Spending"));
        ui.add_space(8.0);
        // quick add
        let mut add = false;
        ui.horizontal(|ui| {
            ui.label(RichText::new(ph::SHOPPING_CART).font(f(16.0)).color(MUTED));
            let r = ui.add(egui::TextEdit::singleline(&mut st.title).hint_text(tr("What did you buy")).desired_width((ui.available_width() - 560.0).max(160.0)).margin(vec2(10.0, 6.0)));
            if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                add = true;
            }
            ui.add(egui::DragValue::new(&mut st.amount).speed(10.0).range(0.0..=100_000_000.0).max_decimals(2).prefix(format!("{} ", st.currency)));
            let mut c: &'static str = if st.currency == "$" { "$" } else { "฿" };
            if segmented(ui, &mut c, &[("฿", "฿"), ("$", "$")]) {
                st.currency = c.to_string();
            }
            egui::ComboBox::from_id_salt("exp-cat").width(120.0).selected_text(format!("{}  {}", cat_icon(&st.category), cat_label(&st.category))).show_ui(ui, |ui| {
                for (name, icon) in CATEGORIES {
                    if ui.selectable_label(st.category == name, format!("{icon}  {}", tr(name))).clicked() {
                        st.category = name.to_string();
                    }
                }
            });
            if st.date.is_none() {
                st.date = Some(today());
            }
            opt_date_field(ui, "exp-date", &mut st.date, monday);
            if primary_button(ui, ph::PLUS, tr("Add")).clicked() {
                add = true;
            }
        });
        if add && (!st.title.trim().is_empty() || st.amount > 0.0) {
            let id = db.id();
            let date = st.date.unwrap_or_else(today);
            db.expenses.push(Expense {
                id,
                date,
                title: if st.title.trim().is_empty() { cat_label(&st.category).to_string() } else { st.title.trim().to_string() },
                amount: st.amount,
                currency: if st.currency == main_cur { String::new() } else { st.currency.clone() },
                category: st.category.clone(),
                note: String::new(),
            });
            st.title.clear();
            st.amount = 0.0;
            if !same_month(date, month) {
                st.month = Some(first_of(date));
            }
            crate::overlay::notify(ui.ctx(), ph::SHOPPING_CART, tr("Purchase added"));
        }
        ui.add_space(12.0);

        let mut list: Vec<usize> = (0..db.expenses.len()).filter(|i| same_month(db.expenses[*i].date, month)).collect();
        list.sort_by_key(|i| std::cmp::Reverse((db.expenses[*i].date, db.expenses[*i].id)));
        if list.is_empty() {
            ui.label(label2(tr("Nothing bought this month. Add gear, software, assets or bills above")));
        }
        let mut remove = None;
        let mut copy_today = None;
        for i in list {
            let id = db.expenses[i].id;
            let editing = st.editing == Some(id);
            let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 40.0), Sense::click());
            let h = crate::anim::flag(ui.ctx(), resp.id, resp.hovered() || editing, crate::anim::FAST);
            if h > 0.01 {
                ui.painter().rect_filled(r, cr(8), dim(RAISED, h));
            }
            let e_cur = if db.expenses[i].currency.is_empty() { main_cur.clone() } else { db.expenses[i].currency.clone() };
            if editing {
                let mut eui = ui.new_child(egui::UiBuilder::new().max_rect(r.shrink2(vec2(8.0, 4.0))).layout(egui::Layout::left_to_right(egui::Align::Center)));
                let e = &mut db.expenses[i];
                eui.add(egui::TextEdit::singleline(&mut e.title).desired_width(260.0));
                eui.add(egui::DragValue::new(&mut e.amount).speed(10.0).range(0.0..=100_000_000.0).max_decimals(2).prefix(format!("{e_cur} ")));
                egui::ComboBox::from_id_salt(("exp-cat-edit", id)).width(120.0).selected_text(cat_label(&e.category)).show_ui(&mut eui, |ui| {
                    for (name, icon) in CATEGORIES {
                        if ui.selectable_label(e.category == name, format!("{icon}  {}", tr(name))).clicked() {
                            e.category = name.to_string();
                        }
                    }
                });
                date_field(&mut eui, ("exp-date-edit", id), &mut e.date, monday);
                if eui.button(tr("Done")).clicked() {
                    st.editing = None;
                }
                continue;
            }
            let e = &db.expenses[i];
            let pa = ui.painter();
            pa.text(pos2(r.left() + 12.0, r.center().y), Align2::LEFT_CENTER, crate::i18n::date(e.date, "%b %-d"), mono(12.0), MUTED);
            pa.text(pos2(r.left() + 96.0, r.center().y), Align2::CENTER_CENTER, cat_icon(&e.category), f(16.0), TEXT2);
            pa.with_clip_rect(r.with_max_x(r.right() - 260.0)).text(pos2(r.left() + 116.0, r.center().y), Align2::LEFT_CENTER, &e.title, f(14.0), TEXT);
            pa.text(pos2(r.right() - 160.0, r.center().y), Align2::RIGHT_CENTER, cat_label(&e.category), f(12.0), MUTED);
            pa.text(pos2(r.right() - 12.0, r.center().y), Align2::RIGHT_CENTER, money(&e_cur, e.amount), mono(13.0), TEXT);
            if resp.double_clicked() {
                st.editing = Some(id);
            }
            crate::menu::context(ui, r, ("expense", id), |m| {
                if crate::menu::item(m, ph::PENCIL_SIMPLE, tr("Edit")) {
                    st.editing = Some(id);
                }
                if crate::menu::item(m, ph::COPY, tr("Bought again today")) {
                    copy_today = Some(i);
                }
                crate::menu::separator(m);
                if crate::menu::danger(m, ph::TRASH, tr("Delete")) {
                    remove = Some(id);
                }
            });
        }
        if let Some(i) = copy_today {
            let mut e = db.expenses[i].clone();
            e.id = db.id();
            e.date = today();
            db.expenses.push(e);
        }
        if let Some(id) = remove {
            db.expenses.retain(|e| e.id != id);
            crate::overlay::notify(ui.ctx(), ph::TRASH, tr("Purchase deleted · Ctrl+Z brings it back"));
        }
        ui.add_space(4.0);
        ui.label(muted(tr("Double-click or right-click a purchase to change it")));
    });
}

fn legend(ui: &mut Ui, color: Color32, label: &str, line: bool) {
    ui.label(RichText::new(label).font(f(12.0)).color(TEXT2));
    let (r, _) = ui.allocate_exact_size(vec2(16.0, 12.0), Sense::hover());
    if line {
        ui.painter().line_segment([r.left_center(), r.right_center()], Stroke::new(2.0, color));
        ui.painter().circle_filled(r.center(), 3.5, color);
    } else {
        ui.painter().rect_filled(Rect::from_center_size(r.center(), vec2(10.0, 10.0)), cr(2), color);
    }
}

/// Twelve months: earned as bars, spent as a line on the same money scale.
/// The month on screen is highlighted; clicking a month opens it. Returns the month clicked.
fn chart(ui: &mut Ui, ins: &[f64; 12], outs: &[f64; 12], year: i32, sel: NaiveDate, cur: &str) -> Option<usize> {
    let h = 280.0;
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), h), Sense::click());
    let pa = ui.painter_at(rect.expand(4.0));
    let plot = Rect::from_min_max(pos2(rect.left() + 60.0, rect.top() + 8.0), pos2(rect.right(), rect.bottom() - 24.0));
    let max = ins.iter().chain(outs.iter()).cloned().fold(0.0, f64::max);
    let step = nice_step(max / 4.0);
    let top = (step * 4.0).max(1.0);
    for k in 0..=4 {
        let v = step * k as f64;
        let y = plot.bottom() - (v / top) as f32 * plot.height();
        pa.line_segment([pos2(plot.left(), y), pos2(plot.right(), y)], Stroke::new(1.0, if k == 0 { HAIR_STRONG } else { HAIR }));
        pa.text(pos2(plot.left() - 10.0, y), Align2::RIGHT_CENTER, money(cur, v), mono(11.0), MUTED);
    }
    let bw = plot.width() / 12.0;
    let hover = resp.hover_pos();
    let y_of = |v: f64, grow: f32| plot.bottom() - (v / top) as f32 * plot.height() * grow;
    let mut line = vec![];
    let mut hovered = None;
    for m in 0..12 {
        let x = plot.left() + m as f32 * bw;
        let col_rect = Rect::from_min_max(pos2(x, plot.top()), pos2(x + bw, plot.bottom() + 24.0));
        let is_sel = sel.year() == year && sel.month0() as usize == m;
        let is_hover = hover.is_some_and(|p| col_rect.contains(p));
        if is_hover {
            hovered = Some(m);
        }
        let k = crate::anim::flag(ui.ctx(), egui::Id::new(("earn-col", m)), is_sel || is_hover, crate::anim::FAST);
        if k > 0.01 {
            pa.rect_filled(col_rect.with_max_y(plot.bottom()), cr(6), dim(RAISED, if is_sel { 0.5 } else { 0.3 } * k));
        }
        let grow = crate::anim::enter(ui.ctx(), &format!("earn-{year}-{m}"), m as f32 * 0.03, crate::anim::SLOW);
        let top_y = y_of(ins[m], grow);
        let r = Rect::from_min_max(pos2(x + bw * 0.28, top_y), pos2(x + bw * 0.72, plot.bottom()));
        if plot.bottom() - top_y > 0.5 {
            pa.rect_filled(r, egui::CornerRadius { nw: 4, ne: 4, sw: 0, se: 0 }, if is_sel { EARNED } else { EARNED.gamma_multiply(0.62) });
        }
        line.push(pos2(x + bw / 2.0, y_of(outs[m], grow)));
        let name = crate::i18n::date(NaiveDate::from_ymd_opt(year, m as u32 + 1, 1).unwrap(), "%b");
        pa.text(pos2(x + bw / 2.0, plot.bottom() + 14.0), Align2::CENTER_CENTER, name, f(11.0), if is_sel { TEXT } else { MUTED });
    }
    pa.add(egui::Shape::line(line.clone(), Stroke::new(2.0, SPENT)));
    for p in &line {
        // markers sit on a ring of the surface so they read over bars
        pa.circle_filled(*p, 5.5, CARD);
        pa.circle_filled(*p, 4.0, SPENT);
    }
    if let Some(m) = hovered {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        let name = crate::i18n::date(NaiveDate::from_ymd_opt(year, m as u32 + 1, 1).unwrap(), "%B");
        let lines = [(name, TEXT, None), (format!("{}  {}", tr("Earned"), money(cur, ins[m])), TEXT2, Some((EARNED, false))), (format!("{}  {}", tr("Spent"), money(cur, outs[m])), TEXT2, Some((SPENT, true)))];
        let x = plot.left() + m as f32 * bw + bw / 2.0;
        let tw = 170.0;
        let tip = Rect::from_min_size(pos2((x + 14.0).min(plot.right() - tw), plot.top() + 4.0), vec2(tw, 70.0));
        let tp = ui.ctx().layer_painter(egui::LayerId::new(egui::Order::Tooltip, egui::Id::new("earn-tip")));
        tp.rect(tip, cr(8), RAISED_HI, Stroke::new(1.0, HAIR_STRONG), egui::StrokeKind::Inside);
        for (k, (text, col, mark)) in lines.iter().enumerate() {
            let y = tip.top() + 14.0 + k as f32 * 20.0;
            let mut tx = tip.left() + 12.0;
            if let Some((c, is_line)) = mark {
                if *is_line {
                    tp.circle_filled(pos2(tx + 4.0, y), 3.5, *c);
                } else {
                    tp.rect_filled(Rect::from_center_size(pos2(tx + 4.0, y), vec2(8.0, 8.0)), cr(2), *c);
                }
                tx += 14.0;
            }
            tp.text(pos2(tx, y), Align2::LEFT_CENTER, text, if k == 0 { fm(12.0) } else { mono(12.0) }, *col);
        }
    }
    if resp.clicked() { hovered } else { None }
}

fn nice_step(x: f64) -> f64 {
    if x <= 0.0 {
        return 250.0;
    }
    let p = 10f64.powf(x.log10().floor());
    let n = x / p;
    let m = if n <= 1.0 { 1.0 } else if n <= 2.0 { 2.0 } else if n <= 2.5 { 2.5 } else if n <= 5.0 { 5.0 } else { 10.0 };
    m * p
}

fn every_label(every: u32) -> &'static str {
    match every {
        0 => tr("Once"),
        1 => tr("Every month"),
        3 => tr("Every 3 months"),
        6 => tr("Every 6 months"),
        12 => tr("Every year"),
        _ => tr("Repeats"),
    }
}

/// When something is due, in words: overdue, today, or how far away.
fn due_words(d: NaiveDate) -> (String, Color32) {
    let days = (d - today()).num_days();
    match days {
        n if n < 0 => (fmt(tr("{} days late"), &[&-n]), NEG),
        0 => (tr("Due today").to_string(), accent()),
        1 => (tr("Tomorrow").to_string(), TEXT2),
        n if n <= 14 => (fmt(tr("in {} days"), &[&n]), TEXT2),
        _ => (fmt_date(d), MUTED),
    }
}

/// Subscriptions and bills that repeat, and things you plan to buy. When one comes due,
/// LenDo asks whether you paid it; "Paid" here does the same right away.
fn upcoming(ui: &mut Ui, st: &mut State, db: &mut Db) {
    let monday = db.settings.week_starts_monday;
    let main_cur = db.settings.currency.clone();
    if st.u_currency.is_empty() {
        st.u_currency = main_cur.clone();
    }
    if st.u_category.is_empty() {
        st.u_category = "Software".into();
        st.u_every = 1;
        st.u_date = Some(today());
    }
    let monthly: f64 = db.upcoming.iter().filter(|u| !u.paused && u.every > 0).map(|u| db.to_main(u.amount, &u.currency) / u.every as f64).sum();
    let planned: f64 = db.upcoming.iter().filter(|u| u.every == 0).map(|u| db.to_main(u.amount, &u.currency)).sum();
    panel_frame(24).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            section_title(ui, tr("Coming up"));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(meta(fmt(tr("{} a month in subscriptions · {} planned"), &[&money(&main_cur, monthly), &money(&main_cur, planned)])));
            });
        });
        ui.label(muted(tr("Subscriptions, bills and things you want to buy. On the day, LenDo asks if you paid; a yes goes into spending.")));
        ui.add_space(8.0);

        // add
        let mut add = false;
        ui.horizontal(|ui| {
            ui.label(RichText::new(ph::CALENDAR_PLUS).font(f(16.0)).color(MUTED));
            let r = ui.add(egui::TextEdit::singleline(&mut st.u_title).hint_text(tr("Netflix, rent, a new tablet")).desired_width((ui.available_width() - 700.0).max(160.0)).margin(vec2(10.0, 6.0)));
            if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                add = true;
            }
            ui.add(egui::DragValue::new(&mut st.u_amount).speed(10.0).range(0.0..=100_000_000.0).max_decimals(2).prefix(format!("{} ", st.u_currency)));
            let mut c: &'static str = if st.u_currency == "$" { "$" } else { "฿" };
            if segmented(ui, &mut c, &[("฿", "฿"), ("$", "$")]) {
                st.u_currency = c.to_string();
            }
            egui::ComboBox::from_id_salt("up-every").width(130.0).selected_text(every_label(st.u_every)).show_ui(ui, |ui| {
                for e in [1u32, 3, 6, 12, 0] {
                    if ui.selectable_label(st.u_every == e, every_label(e)).clicked() {
                        st.u_every = e;
                        if e == 0 {
                            st.u_category = "Gear".into();
                        }
                    }
                }
            });
            egui::ComboBox::from_id_salt("up-cat").width(120.0).selected_text(format!("{}  {}", cat_icon(&st.u_category), cat_label(&st.u_category))).show_ui(ui, |ui| {
                for (name, icon) in CATEGORIES {
                    if ui.selectable_label(st.u_category == name, format!("{icon}  {}", tr(name))).clicked() {
                        st.u_category = name.to_string();
                    }
                }
            });
            opt_date_field(ui, "up-date", &mut st.u_date, monday);
            if primary_button(ui, ph::PLUS, tr("Add")).clicked() {
                add = true;
            }
        });
        if add && !st.u_title.trim().is_empty() {
            let id = db.id();
            // a repeating item always needs a date
            let due = if st.u_every > 0 { Some(st.u_date.unwrap_or_else(today)) } else { st.u_date };
            db.upcoming.push(crate::data::Upcoming {
                id,
                title: st.u_title.trim().to_string(),
                amount: st.u_amount,
                currency: if st.u_currency == main_cur { String::new() } else { st.u_currency.clone() },
                category: st.u_category.clone(),
                due,
                every: st.u_every,
                day: due.map(|d| d.day()).unwrap_or(1),
                ..Default::default()
            });
            st.u_title.clear();
            st.u_amount = 0.0;
            crate::overlay::notify(ui.ctx(), ph::CALENDAR_PLUS, tr("Added to coming up"));
        }
        ui.add_space(12.0);

        if db.upcoming.is_empty() {
            ui.label(label2(tr("Nothing coming up. Add a subscription like Adobe or Spotify, rent, or something you are saving for")));
            return;
        }
        let mut pay = None;
        let mut skip = None;
        let mut remove = None;
        for (group, repeating) in [(tr("Repeats"), true), (tr("Want to buy"), false)] {
            let mut list: Vec<usize> = (0..db.upcoming.len()).filter(|i| (db.upcoming[*i].every > 0) == repeating).collect();
            if list.is_empty() {
                continue;
            }
            list.sort_by_key(|i| (db.upcoming[*i].paused, db.upcoming[*i].due.unwrap_or(NaiveDate::MAX)));
            ui.add_space(4.0);
            ui.label(RichText::new(group).font(fm(13.0)).color(TEXT2));
            ui.add_space(2.0);
            for i in list {
                let id = db.upcoming[i].id;
                let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 44.0), Sense::click());
                let inside = ui.rect_contains_pointer(r);
                let h = crate::anim::flag(ui.ctx(), resp.id, inside || st.u_editing == Some(id), crate::anim::FAST);
                if h > 0.01 {
                    ui.painter().rect_filled(r, cr(8), dim(RAISED, h));
                }
                if st.u_editing == Some(id) {
                    let mut eui = ui.new_child(egui::UiBuilder::new().max_rect(r.shrink2(vec2(8.0, 4.0))).layout(egui::Layout::left_to_right(egui::Align::Center)));
                    let u = &mut db.upcoming[i];
                    let u_cur = if u.currency.is_empty() { main_cur.clone() } else { u.currency.clone() };
                    eui.add(egui::TextEdit::singleline(&mut u.title).desired_width(220.0));
                    eui.add(egui::DragValue::new(&mut u.amount).speed(10.0).range(0.0..=100_000_000.0).max_decimals(2).prefix(format!("{u_cur} ")));
                    egui::ComboBox::from_id_salt(("up-every-edit", id)).width(130.0).selected_text(every_label(u.every)).show_ui(&mut eui, |ui| {
                        for e in [1u32, 3, 6, 12, 0] {
                            ui.selectable_value(&mut u.every, e, every_label(e));
                        }
                    });
                    if opt_date_field(&mut eui, ("up-date-edit", id), &mut u.due, monday) {
                        if let Some(d) = u.due {
                            u.day = d.day();
                        }
                        u.snoozed = None;
                    }
                    if eui.button(tr("Done")).clicked() {
                        if u.every > 0 && u.due.is_none() {
                            u.due = Some(today());
                        }
                        st.u_editing = None;
                    }
                    continue;
                }
                let u = &db.upcoming[i];
                let u_cur = if u.currency.is_empty() { main_cur.clone() } else { u.currency.clone() };
                let a = if u.paused { 0.5 } else { 1.0 };
                let pa = ui.painter();
                pa.text(pos2(r.left() + 20.0, r.center().y), Align2::CENTER_CENTER, cat_icon(&u.category), f(16.0), dim(TEXT2, a));
                pa.with_clip_rect(r.with_max_x(r.right() - 420.0)).text(pos2(r.left() + 40.0, r.center().y - 8.0), Align2::LEFT_CENTER, &u.title, f(14.0), dim(TEXT, a));
                let sub = if u.paused { format!("{} · {}", every_label(u.every), tr("Paused")) } else { format!("{} · {}", every_label(u.every), cat_label(&u.category)) };
                pa.text(pos2(r.left() + 40.0, r.center().y + 9.0), Align2::LEFT_CENTER, sub, f(12.0), MUTED);
                let (when, col) = match u.due {
                    Some(d) if !u.paused => due_words(d),
                    Some(d) => (fmt_date(d), MUTED),
                    None => (tr("Some day").to_string(), MUTED),
                };
                pa.text(pos2(r.right() - 300.0, r.center().y), Align2::LEFT_CENTER, when, f(12.0), col);
                pa.text(pos2(r.right() - 108.0, r.center().y), Align2::RIGHT_CENTER, money(&u_cur, u.amount), mono(13.0), dim(TEXT, a));
                // "Paid" sits on the right, always there so it never jumps
                let pr = Rect::from_min_size(pos2(r.right() - 96.0, r.center().y - 14.0), vec2(88.0, 28.0));
                let presp = ui.interact(pr, ui.id().with(("up-paid", id)), Sense::click());
                let ph_ = crate::anim::flag(ui.ctx(), presp.id, presp.hovered(), crate::anim::FAST);
                let pa = ui.painter();
                pa.rect(pr, cr(8), dim(RAISED_HI, 0.5 + 0.5 * ph_), Stroke::new(1.0, HAIR), egui::StrokeKind::Inside);
                pa.text(pr.center(), Align2::CENTER_CENTER, format!("{}  {}", ph::CHECK, if u.every == 0 { tr("Bought") } else { tr("Paid") }), f(12.0), if ph_ > 0.5 { TEXT } else { TEXT2 });
                if presp.clicked() {
                    pay = Some(id);
                }
                if resp.double_clicked() {
                    st.u_editing = Some(id);
                }
                let (paused, every) = (u.paused, u.every);
                crate::menu::context(ui, r, ("upcoming", id), |m| {
                    if crate::menu::item(m, ph::CHECK, if every == 0 { tr("Bought it") } else { tr("Paid it") }) {
                        pay = Some(id);
                    }
                    if every > 0 && crate::menu::item(m, ph::SKIP_FORWARD, tr("Skip this time")) {
                        skip = Some(id);
                    }
                    if crate::menu::item(m, ph::PENCIL_SIMPLE, tr("Edit")) {
                        st.u_editing = Some(id);
                    }
                    if crate::menu::item(m, if paused { ph::PLAY } else { ph::PAUSE }, if paused { tr("Resume") } else { tr("Pause") }) {
                        remove = Some((id, true));
                    }
                    crate::menu::separator(m);
                    if crate::menu::danger(m, ph::TRASH, tr("Delete")) {
                        remove = Some((id, false));
                    }
                });
            }
        }
        if let Some(id) = pay {
            let title = db.upcoming.iter().find(|u| u.id == id).map(|u| u.title.clone()).unwrap_or_default();
            db.pay_upcoming(id);
            crate::overlay::notify(ui.ctx(), ph::CHECK, fmt(tr("{} added to spending"), &[&title]));
        }
        if let Some(id) = skip {
            db.skip_upcoming(id);
        }
        match remove {
            Some((id, true)) => {
                if let Some(u) = db.upcoming.iter_mut().find(|u| u.id == id) {
                    u.paused = !u.paused;
                }
            }
            Some((id, false)) => {
                db.upcoming.retain(|u| u.id != id);
                crate::overlay::notify(ui.ctx(), ph::TRASH, tr("Deleted. Ctrl+Z brings it back"));
            }
            None => {}
        }
        ui.add_space(4.0);
        ui.label(muted(tr("Double-click or right-click an item to change, skip or pause it")));
    });
}

/// Asks about anything due today or earlier, one at a time, wherever you are in LenDo.
/// "I paid it" records the spending and moves it to its next date; "Not yet" asks again tomorrow.
pub fn ask_due(ctx: &egui::Context, db: &mut Db) {
    let t = today();
    let due: Vec<usize> = (0..db.upcoming.len()).filter(|i| db.upcoming[*i].asking(t)).collect();
    let Some(&i) = due.first() else { return };
    let u = db.upcoming[i].clone();
    let cur = if u.currency.is_empty() { db.settings.currency.clone() } else { u.currency.clone() };
    let mut choice: Option<u8> = None;
    let modal = egui::Modal::new(egui::Id::new("upcoming-ask")).frame(egui::Frame::popup(&ctx.style()).inner_margin(egui::Margin::same(24)).corner_radius(cr(14))).show(ctx, |ui| {
        ui.set_width(380.0);
        ui.horizontal(|ui| {
            ui.label(RichText::new(cat_icon(&u.category)).font(f(20.0)).color(TEXT2));
            ui.label(RichText::new(if u.every == 0 { tr("Time to buy this?") } else { tr("Payment due") }).font(f(13.0)).color(MUTED));
            if due.len() > 1 {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(meta(fmt(tr("1 of {}"), &[&due.len()])));
                });
            }
        });
        ui.add_space(8.0);
        ui.label(RichText::new(&u.title).font(f(22.0)).color(TEXT));
        ui.horizontal(|ui| {
            ui.label(RichText::new(money(&cur, u.amount)).font(mono(18.0)).color(TEXT));
            if let Some(d) = u.due {
                let (w, c) = due_words(d);
                ui.label(RichText::new(format!("· {w}")).font(f(13.0)).color(c));
            }
        });
        ui.add_space(4.0);
        ui.label(label2(if u.every == 0 {
            tr("Did you buy it? It will be added to this month's spending.")
        } else {
            tr("Did you pay it? It will be added to this month's spending and come back next time.")
        }));
        ui.add_space(16.0);
        ui.horizontal(|ui| {
            if primary_button(ui, ph::CHECK, if u.every == 0 { tr("I bought it") } else { tr("I paid it") }).clicked() {
                choice = Some(0);
            }
            if ghost_button(ui, ph::CLOCK, tr("Not yet")).clicked() {
                choice = Some(1);
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let skip = if u.every == 0 { tr("Remove it") } else { tr("Skip this time") };
                if ui.link(RichText::new(skip).font(f(12.0)).color(TEXT2)).clicked() {
                    choice = Some(2);
                }
            });
        });
        ui.add_space(4.0);
        ui.label(muted(tr("Not yet asks again tomorrow")));
    });
    if modal.should_close() && choice.is_none() {
        choice = Some(1);
    }
    match choice {
        Some(0) => {
            db.pay_upcoming(u.id);
            crate::overlay::notify(ctx, ph::CHECK, fmt(tr("{} added to spending"), &[&u.title]));
        }
        Some(1) => {
            if let Some(x) = db.upcoming.iter_mut().find(|x| x.id == u.id) {
                x.snoozed = Some(t);
            }
        }
        Some(_) => db.skip_upcoming(u.id),
        None => {}
    }
}
