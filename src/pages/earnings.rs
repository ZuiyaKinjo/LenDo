//! Earnings: what got paid each month, what is still owed, and what an hour is worth.

use crate::Nav;
use crate::data::{Db, Status, fmt_date, fmt_hours, today};
use crate::theme::*;
use chrono::Datelike;
use eframe::egui::{self, Align2, Color32, Rect, RichText, Sense, Stroke, Ui, pos2, vec2};
use egui_phosphor::regular as ph;

#[derive(Default)]
pub struct State {
    year: Option<i32>,
}

pub fn show(ui: &mut Ui, st: &mut State, db: &mut Db, nav: &mut Nav) {
    let t = today();
    let year = *st.year.get_or_insert(t.year());
    let cur = db.settings.currency.clone();

    page_header(ui, crate::i18n::tr("Paid projects by the month they were paid"), &format!("Earnings {year}"), |ui| {
        if icon_button(ui, ph::CARET_RIGHT, crate::i18n::tr("Next year")).clicked() {
            st.year = Some(year + 1);
        }
        if icon_button(ui, ph::CARET_LEFT, crate::i18n::tr("Previous year")).clicked() {
            st.year = Some(year - 1);
        }
    });

    let paid: Vec<_> = db.projects.iter().filter(|p| p.paid && p.paid_on.is_some_and(|d| d.year() == year)).collect();
    let mut months = [0.0f64; 12];
    for p in &paid {
        months[p.paid_on.unwrap().month0() as usize] += db.price_main(p);
    }
    let total: f64 = months.iter().sum();
    let last_year: f64 = db.projects.iter().filter(|p| p.paid && p.paid_on.is_some_and(|d| d.year() == year - 1)).map(|p| db.price_main(p)).sum();
    let owed: Vec<_> = db.projects.iter().filter(|p| !p.paid && p.price > 0.0 && p.status != Status::Inquiry).collect();
    let owed_sum: f64 = owed.iter().map(|p| db.price_main(p)).sum();
    let avg = if paid.is_empty() { 0.0 } else { total / paid.len() as f64 };
    let secs: i64 = paid.iter().map(|p| db.tracked_secs(p.id)).sum();
    let paid_tracked: f64 = paid.iter().filter(|p| db.tracked_secs(p.id) > 0).map(|p| db.price_main(p)).sum();
    let hourly = if secs > 0 { paid_tracked / (secs as f64 / 3600.0) } else { 0.0 };

    egui::ScrollArea::vertical().id_salt("earnings-page").auto_shrink(false).show(ui, |ui| {
        ui.set_max_width(ui.available_width().min(1560.0));
        let gap = 16.0;
        let w = ((ui.available_width().min(1560.0) - gap * 3.0) / 4.0).floor();
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            let diff = total - last_year;
            stat_card(
                ui,
                w,
                crate::i18n::tr("Paid this year"),
                &money(&cur, total),
                &if last_year > 0.0 { crate::i18n::fmt(crate::i18n::tr("{}{} vs {}"), &[&(if diff >= 0.0 { "+" } else { "" }), &(money(&cur, diff)), &(year - 1)]) } else { format!("{} {}", paid.len(), crate::i18n::tr(if paid.len() == 1 { "project" } else { "projects" })) },
                if diff >= 0.0 { POS } else { NEG },
            );
            stat_card(ui, w, crate::i18n::tr("Outstanding"), &money(&cur, owed_sum), &crate::i18n::fmt(crate::i18n::tr("{} {} not paid yet"), &[&(owed.len()), &(crate::i18n::tr(if owed.len() == 1 { "project" } else { "projects" }))]), MUTED);
            stat_card(ui, w, crate::i18n::tr("Average project"), &money(&cur, avg), &format!("from {} paid in {year}", paid.len()), MUTED);
            stat_card(ui, w, crate::i18n::tr("Effective hourly"), &if hourly > 0.0 { money(&cur, hourly) } else { "—".into() }, &crate::i18n::fmt(crate::i18n::tr("{} tracked on paid work"), &[&(fmt_hours(secs))]), MUTED);
        });
        ui.add_space(24.0);

        // main chart + by-client list
        let full = ui.available_width().min(1560.0);
        let chart_w = (full * 0.66).floor();
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 16.0;
            ui.allocate_ui_with_layout(vec2(chart_w, 10.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                panel_frame(24).show(ui, |ui| {
                    ui.set_width(chart_w - 48.0);
                    section_title(ui, crate::i18n::tr("Paid by month"));
                    ui.add_space(16.0);
                    chart(ui, &months, year, &cur);
                });
            });
            let rw = ui.available_width();
            ui.allocate_ui_with_layout(vec2(rw, 10.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                panel_frame(24).show(ui, |ui| {
                    ui.set_width(rw - 48.0);
                    section_title(ui, crate::i18n::tr("By client"));
                    ui.add_space(12.0);
                    let mut by: Vec<(String, u8, f64)> = vec![];
                    for p in &paid {
                        let name = db.client_name(p.client_id);
                        let color = db.client(p.client_id).map(|c| c.color).unwrap_or(7);
                        match by.iter_mut().find(|x| x.0 == name) {
                            Some(x) => x.2 += db.price_main(p),
                            None => by.push((name, color, db.price_main(p))),
                        }
                    }
                    by.sort_by(|a, b| b.2.total_cmp(&a.2));
                    let max = by.first().map(|x| x.2).unwrap_or(1.0).max(1.0);
                    if by.is_empty() {
                        ui.label(label2(crate::i18n::tr("No paid projects this year")));
                    }
                    for (name, color, v) in by {
                        let name_key = name.clone();
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(name).color(TEXT));
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                ui.label(RichText::new(money(&cur, v)).font(mono(13.0)).color(TEXT2));
                            });
                        });
                        let grow = crate::anim::enter(ui.ctx(), &format!("earn-client-{name_key}"), 0.1, crate::anim::SLOW);
                        progress_bar(ui, ui.available_width(), (v / max) as f32 * grow, clip(color));
                        ui.add_space(8.0);
                    }
                });
            });
        });
        ui.add_space(24.0);

        panel_frame(24).show(ui, |ui| {
            ui.set_width(ui.available_width());
            section_title(ui, crate::i18n::tr("Waiting for payment"));
            ui.add_space(8.0);
            if owed.is_empty() {
                ui.label(label2(crate::i18n::tr("Everyone has paid")));
            }
            let mut sorted = owed.clone();
            sorted.sort_by_key(|p| p.deadline);
            let ids: Vec<u64> = sorted.iter().map(|p| p.id).collect();
            for (i, p) in sorted.iter().enumerate() {
                let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 40.0), Sense::click());
                if resp.hovered() {
                    ui.painter().rect_filled(r, cr(8), RAISED);
                }
                let pa = ui.painter();
                pa.circle_filled(pos2(r.left() + 12.0, r.center().y), 4.0, clip(p.color));
                pa.text(pos2(r.left() + 28.0, r.center().y), Align2::LEFT_CENTER, &p.title, f(14.0), TEXT);
                pa.text(pos2(r.left() + r.width() * 0.5, r.center().y), Align2::LEFT_CENTER, db.client_name(p.client_id), f(13.0), TEXT2);
                pa.text(pos2(r.left() + r.width() * 0.72, r.center().y), Align2::LEFT_CENTER, crate::i18n::fmt(crate::i18n::tr("{} · due {}"), &[&(p.status.label()), &(fmt_date(p.deadline))]), f(12.0), MUTED);
                pa.text(pos2(r.right() - 8.0, r.center().y), Align2::RIGHT_CENTER, money(&db.cur_of(p), p.price), mono(13.0), TEXT);
                if resp.clicked() {
                    nav.open_project = Some(ids[i]);
                }
            }
        });
        ui.add_space(32.0);
    });
}

fn chart(ui: &mut Ui, months: &[f64; 12], year: i32, cur: &str) {
    let t = today();
    let h = 300.0;
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), h), Sense::hover());
    let pa = ui.painter_at(rect.expand(4.0));
    let left = 56.0;
    let bottom = 24.0;
    let plot = Rect::from_min_max(pos2(rect.left() + left, rect.top() + 8.0), pos2(rect.right(), rect.bottom() - bottom));
    let max = months.iter().cloned().fold(0.0, f64::max);
    // a round top for the axis
    let step = nice_step(max / 4.0);
    let top = (step * 4.0).max(1.0);
    for k in 0..=4 {
        let v = step * k as f64;
        let y = plot.bottom() - (v / top) as f32 * plot.height();
        pa.line_segment([pos2(plot.left(), y), pos2(plot.right(), y)], Stroke::new(1.0, if k == 0 { HAIR_STRONG } else { HAIR }));
        pa.text(pos2(plot.left() - 10.0, y), Align2::RIGHT_CENTER, money(cur, v), mono(11.0), MUTED);
    }
    let bw = plot.width() / 12.0;
    let hover = ui.ctx().input(|i| i.pointer.hover_pos());
    for (m, v) in months.iter().enumerate() {
        let x = plot.left() + m as f32 * bw;
        let grow = crate::anim::enter(ui.ctx(), &format!("earn-{m}"), m as f32 * 0.03, crate::anim::SLOW);
        let bar_h = (*v / top) as f32 * plot.height() * grow;
        let r = Rect::from_min_max(pos2(x + bw * 0.22, plot.bottom() - bar_h), pos2(x + bw * 0.78, plot.bottom()));
        let is_now = year == t.year() && m as u32 == t.month0();
        let col = if is_now { accent() } else { Color32::from_rgb(0x4a, 0x4a, 0x50) };
        if bar_h > 0.5 {
            pa.rect_filled(r, egui::CornerRadius { nw: 4, ne: 4, sw: 0, se: 0 }, col);
        }
        let name = crate::i18n::date(chrono::NaiveDate::from_ymd_opt(year, m as u32 + 1, 1).unwrap(), "%b");
        pa.text(pos2(x + bw / 2.0, plot.bottom() + 14.0), Align2::CENTER_CENTER, name, f(11.0), if is_now { TEXT } else { MUTED });
        let col_rect = Rect::from_min_max(pos2(x, plot.top()), pos2(x + bw, plot.bottom()));
        if hover.is_some_and(|p| col_rect.contains(p)) {
            pa.rect_filled(col_rect, cr(4), Color32::from_white_alpha(5));
            pa.text(pos2(r.center().x, (r.top() - 12.0).max(plot.top() + 6.0)), Align2::CENTER_CENTER, money(cur, *v), mono(12.0), TEXT);
        }
    }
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
