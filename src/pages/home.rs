//! Overview: four numbers, the production timeline, and what is due next.

use crate::Nav;
use crate::data::{Db, Status, days_label, fmt_date, today};
use crate::theme::*;
use chrono::{Datelike, Duration};
use eframe::egui::{self, Align2, Pos2, Rect, RichText, Sense, Stroke, Ui, pos2, vec2};

#[derive(Default)]
pub struct State {
    pub show_delivered: bool,
}

pub fn show(ui: &mut Ui, st: &mut State, db: &mut Db, nav: &mut Nav) {
    let t = today();
    let cur = db.settings.currency.clone();
    egui::ScrollArea::vertical().id_salt("home-page").auto_shrink(false).show(ui, |ui| {
        ui.set_max_width(ui.available_width().min(1560.0));
        page_header(ui, &crate::i18n::date(t, "%A, %-d %B %Y"), crate::i18n::tr("Studio overview"), |ui| {
            if primary_button(ui, egui_phosphor::regular::PLUS, crate::i18n::tr("New project")).clicked() {
                let id = db.id();
                db.projects.push(crate::data::Project { id, ..Default::default() });
                nav.open_project = Some(id);
            }
        });

        // ---- numbers ----
        let active: Vec<_> = db.projects.iter().filter(|p| p.status.active()).collect();
        let week_end = t + Duration::days(7);
        let due_week = active.iter().filter(|p| p.deadline >= t && p.deadline <= week_end).count();
        let late = active.iter().filter(|p| p.deadline < t).count();
        let open_todos = db.todos.iter().filter(|x| !x.done).count();
        let today_todos = db.todos.iter().filter(|x| !x.done && x.due.is_some_and(|d| d <= t)).count();
        let unpaid: Vec<_> = db.projects.iter().filter(|p| !p.paid && p.price > 0.0 && p.status != Status::Inquiry).collect();
        let unpaid_sum: f64 = unpaid.iter().map(|p| db.price_main(p)).sum();
        let month_paid: f64 = db
            .projects
            .iter()
            .filter(|p| p.paid && p.paid_on.is_some_and(|d| d.year() == t.year() && d.month() == t.month()))
            .map(|p| db.price_main(p))
            .sum();

        let gap = 16.0;
        let w = ((ui.available_width().min(1560.0) - gap * 3.0) / 4.0).floor();
        // figures count up when the page opens
        let k = crate::anim::enter(ui.ctx(), "home-stats", 0.0, crate::anim::SLOW + 0.2);
        let n = |v: usize| ((v as f32 * k).round() as usize).to_string();
        let m = |v: f64| money(&cur, v * k as f64);
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            stat_card(
                ui,
                w,
                crate::i18n::tr("Active projects"),
                &n(active.len()),
                &if late > 0 { crate::i18n::fmt(crate::i18n::tr("{} past deadline"), &[&late]) } else { crate::i18n::fmt(crate::i18n::tr("{} due in the next 7 days"), &[&due_week]) },
                if late > 0 { NEG } else { MUTED },
            );
            stat_card(ui, w, crate::i18n::tr("Open tasks"), &n(open_todos), &crate::i18n::fmt(crate::i18n::tr("{} due today or earlier"), &[&today_todos]), if today_todos > 0 { accent() } else { MUTED });
            stat_card(ui, w, crate::i18n::tr("Waiting for payment"), &m(unpaid_sum), &crate::i18n::fmt(crate::i18n::tr("across {} {}"), &[&(unpaid.len()), &(crate::i18n::tr(if unpaid.len() == 1 { "project" } else { "projects" }))]), MUTED);
            stat_card(ui, w, crate::i18n::tr("Paid this month"), &m(month_paid), &crate::i18n::date(t, "%B %Y"), MUTED);
        });
        ui.add_space(24.0);

        // ---- production timeline ----
        panel_frame(20).show(ui, |ui| {
            ui.horizontal(|ui| {
                section_title(ui, crate::i18n::tr("Production timeline"));
                ui.label(muted(crate::i18n::tr("5 weeks around today")));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.checkbox(&mut st.show_delivered, RichText::new(crate::i18n::tr("Show delivered")).color(TEXT2));
                });
            });
            ui.add_space(12.0);
            timeline(ui, st, db, nav);
        });
        ui.add_space(24.0);

        // ---- due next + today tasks ----
        let full = ui.available_width().min(1560.0);
        let left_w = (full * 0.6).floor();
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 16.0;
            ui.allocate_ui_with_layout(vec2(left_w, 10.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                panel_frame(20).show(ui, |ui| {
                    ui.set_width(left_w - 40.0);
                    section_title(ui, crate::i18n::tr("Next deadlines"));
                    ui.add_space(8.0);
                    let mut list: Vec<_> = db.projects.iter().filter(|p| p.status.active() || p.status == Status::Inquiry).collect();
                    list.sort_by_key(|p| p.deadline);
                    if list.is_empty() {
                        ui.label(label2(crate::i18n::tr("Nothing scheduled. New work shows up here once it is in the queue.")));
                    }
                    for p in list.iter().take(6) {
                        let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 44.0), Sense::click());
                        if resp.hovered() {
                            ui.painter().rect_filled(rect, cr(8), RAISED);
                        }
                        let pa = ui.painter();
                        pa.rect_filled(Rect::from_min_size(pos2(rect.left() + 8.0, rect.top() + 12.0), vec2(3.0, 20.0)), cr(2), clip(p.color));
                        pa.text(pos2(rect.left() + 20.0, rect.top() + 14.0), Align2::LEFT_CENTER, &p.title, f(14.0), TEXT);
                        pa.text(
                            pos2(rect.left() + 20.0, rect.top() + 31.0),
                            Align2::LEFT_CENTER,
                            format!("{} · {} · {}", db.client_name(p.client_id), p.kind.label(), p.status.label()),
                            f(12.0),
                            MUTED,
                        );
                        let late = p.deadline < t;
                        pa.text(pos2(rect.right() - 8.0, rect.top() + 14.0), Align2::RIGHT_CENTER, fmt_date(p.deadline), mono(13.0), TEXT);
                        pa.text(pos2(rect.right() - 8.0, rect.top() + 31.0), Align2::RIGHT_CENTER, days_label(p.deadline), f(12.0), if late { NEG } else { MUTED });
                        if resp.clicked() {
                            nav.open_project = Some(p.id);
                        }
                    }
                });
            });
            let rw = ui.available_width();
            ui.allocate_ui_with_layout(vec2(rw, 10.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                panel_frame(20).show(ui, |ui| {
                    ui.set_width(rw - 40.0);
                    ui.horizontal(|ui| {
                        section_title(ui, crate::i18n::tr("Tasks for today"));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.link(RichText::new(crate::i18n::tr("All tasks")).color(TEXT2)).clicked() {
                                nav.goto = Some(crate::Page::Todo);
                            }
                        });
                    });
                    ui.add_space(8.0);
                    let mut any = false;
                    let titles: Vec<(u64, String)> = db.projects.iter().map(|p| (p.id, p.title.clone())).collect();
                    for todo in db.todos.iter_mut().filter(|x| !x.done && x.due.is_some_and(|d| d <= t)) {
                        any = true;
                        ui.horizontal(|ui| {
                            if crate::pages::todo::check_circle(ui, todo.done, todo.priority).clicked() {
                                todo.done = true;
                                todo.done_on = Some(t);
                            }
                            ui.vertical(|ui| {
                                ui.spacing_mut().item_spacing.y = 2.0;
                                ui.label(RichText::new(&todo.text).color(TEXT));
                                let proj = todo.project_id.and_then(|id| titles.iter().find(|x| x.0 == id)).map(|x| x.1.clone());
                                let late = todo.due.is_some_and(|d| d < t);
                                let mut line = if late { days_label(todo.due.unwrap()) } else { crate::i18n::tr("today").to_string() };
                                if let Some(p) = proj {
                                    line = format!("{line} · {p}");
                                }
                                ui.label(RichText::new(line).font(f(12.0)).color(if late { NEG } else { MUTED }));
                            });
                        });
                        ui.add_space(4.0);
                    }
                    if !any {
                        ui.label(label2(crate::i18n::tr("Nothing due today.")));
                    }
                });
            });
        });
        ui.add_space(32.0);
    });
}

fn timeline(ui: &mut Ui, st: &State, db: &Db, nav: &mut Nav) {
    let t = today();
    // start on the monday of last week
    let start = t - Duration::days(t.weekday().num_days_from_monday() as i64 + 7);
    let days = 35;
    let label_w = 0.0;
    let width = ui.available_width();
    let day_w = (width - label_w) / days as f32;

    let mut list: Vec<_> = db
        .projects
        .iter()
        .filter(|p| p.status != Status::Inquiry && (st.show_delivered || p.status != Status::Delivered))
        .filter(|p| p.deadline >= start && p.start <= start + Duration::days(days))
        .collect();
    list.sort_by_key(|p| p.start);

    let row_h = 44.0;
    let head_h = 40.0;
    let height = head_h + (list.len().max(3) as f32) * (row_h + 8.0) + 8.0;
    let (rect, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
    let pa = ui.painter_at(rect.expand(2.0));
    let x_of = |d: chrono::NaiveDate| rect.left() + label_w + (d - start).num_days() as f32 * day_w;

    // day grid
    for i in 0..=days {
        let d = start + Duration::days(i);
        let x = rect.left() + label_w + i as f32 * day_w;
        let weekend = d.weekday().num_days_from_monday() >= 5;
        if weekend && i < days {
            pa.rect_filled(Rect::from_min_max(pos2(x, rect.top() + head_h), pos2(x + day_w, rect.bottom())), 0.0, egui::Color32::from_rgb(0x1c, 0x1c, 0x1e));
        }
        if d.weekday().num_days_from_monday() == 0 {
            pa.line_segment([pos2(x, rect.top() + head_h - 4.0), pos2(x, rect.bottom())], Stroke::new(1.0, HAIR));
        }
        if i < days {
            let is_t = d == t;
            pa.text(
                pos2(x + day_w / 2.0, rect.top() + 26.0),
                Align2::CENTER_CENTER,
                format!("{:02}", d.day()),
                mono(11.0),
                if is_t { accent() } else if weekend { dim(MUTED, 0.7) } else { MUTED },
            );
        }
    }
    // month labels on the first of the month
    for i in 0..days {
        let d = start + Duration::days(i);
        if d.day() == 1 {
            let x = rect.left() + label_w + i as f32 * day_w;
            pa.text(pos2(x + 2.0, rect.top() + 6.0), Align2::LEFT_CENTER, crate::i18n::date(d, "%B"), f(11.0), TEXT2);
        }
    }

    if start.day() != 1 && (1..days).all(|i| (start + Duration::days(i)).day() != 1 || i > 6) {
        pa.text(pos2(rect.left() + 2.0, rect.top() + 6.0), Align2::LEFT_CENTER, crate::i18n::date(start, "%B"), f(11.0), TEXT2);
    }
    if list.is_empty() {
        pa.text(rect.center(), Align2::CENTER_CENTER, crate::i18n::tr("No projects in this window"), f(14.0), MUTED);
    }

    for (i, p) in list.iter().enumerate() {
        let y = rect.top() + head_h + 8.0 + i as f32 * (row_h + 8.0);
        let x0 = x_of(p.start).max(rect.left());
        let x1 = (x_of(p.deadline) + day_w).min(rect.right());
        if x1 <= x0 {
            continue;
        }
        // bars grow in from their start date, one after another
        let grow = crate::anim::enter(ui.ctx(), &crate::i18n::fmt(crate::i18n::tr("tl-{}"), &[&(p.id)]), i as f32 * 0.05, crate::anim::SLOW);
        let x1 = x0 + (x1 - x0) * grow.max(0.02);
        let bar = Rect::from_min_max(pos2(x0, y), pos2(x1, y + row_h));
        let c = clip(p.color);
        let resp = ui.interact(bar, ui.id().with(("tl", p.id)), Sense::click());
        // the bar: tinted track with the done part solid
        pa.rect_filled(bar, cr(10), dim(c, 0.22));
        let done_w = bar.width() * (p.progress as f32 / 100.0);
        if done_w > 1.0 {
            let mut d = bar;
            d.set_width(done_w.max(20.0).min(bar.width()));
            pa.rect_filled(d, cr(10), c);
        }
        if resp.hovered() {
            pa.rect_stroke(bar, cr(10), Stroke::new(1.0, egui::Color32::from_white_alpha(60)), egui::StrokeKind::Inside);
        }
        let title_w = pa.layout_no_wrap(p.title.clone(), fm(14.0), TEXT).size().x;
        let solid = done_w > title_w + 28.0;
        let txt = if solid { ink_on(c) } else { TEXT };
        let galley_clip = pa.with_clip_rect(bar.shrink(2.0));
        galley_clip.text(pos2(bar.left() + 14.0, bar.center().y), Align2::LEFT_CENTER, &p.title, fm(14.0), txt);
        let meta_text = format!("{}%", p.progress);
        let meta_col = if done_w > bar.width() - 40.0 { ink_on(c) } else { TEXT2 };
        if bar.width() > 240.0 {
            galley_clip.text(pos2(bar.right() - 12.0, bar.center().y), Align2::RIGHT_CENTER, meta_text, mono(12.0), meta_col);
        }
        if resp.clicked() {
            nav.open_project = Some(p.id);
        }
        resp.on_hover_text(format!("{} · {} → {} · {}", db.client_name(p.client_id), fmt_date(p.start), fmt_date(p.deadline), p.status.label()));
    }

    // now
    let now_x = x_of(t) + day_w / 2.0;
    playhead(&pa, now_x, rect.top() + head_h - 6.0, rect.bottom());
    let _ = Pos2::ZERO;
}
