//! Inputs shared across pages: date picker, project and client pickers.

use crate::data::{Db, today};
use crate::theme::*;
use chrono::{Datelike, Duration, NaiveDate};
use eframe::egui::{self, Align2, PopupCloseBehavior, RichText, Sense, Stroke, Ui, vec2};
use egui_phosphor::regular as ph;

pub fn month_start(d: NaiveDate) -> NaiveDate {
    NaiveDate::from_ymd_opt(d.year(), d.month(), 1).unwrap()
}
pub fn add_months(d: NaiveDate, n: i32) -> NaiveDate {
    let m0 = d.year() * 12 + d.month() as i32 - 1 + n;
    NaiveDate::from_ymd_opt(m0.div_euclid(12), (m0.rem_euclid(12) + 1) as u32, 1).unwrap()
}
pub fn days_in_month(d: NaiveDate) -> u32 {
    (add_months(month_start(d), 1) - month_start(d)).num_days() as u32
}

/// Small month grid used inside popups. Returns a picked date.
fn mini_calendar(ui: &mut Ui, id: egui::Id, selected: Option<NaiveDate>, monday: bool) -> Option<NaiveDate> {
    let mut view: NaiveDate = ui.data(|d| d.get_temp(id)).unwrap_or_else(|| month_start(selected.unwrap_or_else(today)));
    let mut picked = None;
    ui.set_width(7.0 * 32.0);
    ui.horizontal(|ui| {
        if icon_button(ui, ph::CARET_LEFT, crate::i18n::tr("Previous month")).clicked() {
            view = add_months(view, -1);
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if icon_button(ui, ph::CARET_RIGHT, crate::i18n::tr("Next month")).clicked() {
                view = add_months(view, 1);
            }
            ui.centered_and_justified(|ui| ui.label(RichText::new(crate::i18n::date(view, "%B %Y")).font(fm(14.0))));
        });
    });
    let names = if monday { [crate::i18n::tr("Mo"), crate::i18n::tr("Tu"), crate::i18n::tr("We"), crate::i18n::tr("Th"), crate::i18n::tr("Fr"), crate::i18n::tr("Sa"), crate::i18n::tr("Su")] } else { [crate::i18n::tr("Su"), crate::i18n::tr("Mo"), crate::i18n::tr("Tu"), crate::i18n::tr("We"), crate::i18n::tr("Th"), crate::i18n::tr("Fr"), crate::i18n::tr("Sa")] };
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        for n in names {
            let (r, _) = ui.allocate_exact_size(vec2(32.0, 20.0), Sense::hover());
            ui.painter().text(r.center(), Align2::CENTER_CENTER, n, f(11.0), MUTED);
        }
    });
    let wd = if monday { view.weekday().num_days_from_monday() } else { view.weekday().num_days_from_sunday() } as i64;
    let first = view - Duration::days(wd);
    ui.spacing_mut().item_spacing.y = 0.0;
    for w in 0..6 {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            for dd in 0..7 {
                let day = first + Duration::days(w * 7 + dd);
                let (r, resp) = ui.allocate_exact_size(vec2(32.0, 30.0), Sense::click());
                let inside = day.month() == view.month();
                let is_sel = selected == Some(day);
                if is_sel {
                    ui.painter().rect_filled(r.shrink(2.0), cr(6), accent());
                } else if resp.hovered() {
                    ui.painter().rect_filled(r.shrink(2.0), cr(6), RAISED_HI);
                }
                let col = if is_sel { accent_text() } else if day == today() { accent() } else if inside { TEXT } else { dim(MUTED, 0.6) };
                ui.painter().text(r.center(), Align2::CENTER_CENTER, day.day().to_string(), f(13.0), col);
                if resp.clicked() {
                    picked = Some(day);
                }
            }
        });
    }
    ui.data_mut(|d| d.insert_temp(id, view));
    picked
}

/// A button showing the date; opens a month picker. Returns true when changed.
pub fn date_field(ui: &mut Ui, id_salt: impl std::hash::Hash, value: &mut NaiveDate, monday: bool) -> bool {
    let mut opt = Some(*value);
    let ch = date_field_inner(ui, id_salt, &mut opt, false, monday);
    if let Some(v) = opt {
        *value = v;
    }
    ch
}

pub fn opt_date_field(ui: &mut Ui, id_salt: impl std::hash::Hash, value: &mut Option<NaiveDate>, monday: bool) -> bool {
    date_field_inner(ui, id_salt, value, true, monday)
}

fn date_field_inner(ui: &mut Ui, id_salt: impl std::hash::Hash, value: &mut Option<NaiveDate>, optional: bool, monday: bool) -> bool {
    let id = ui.make_persistent_id(id_salt);
    let popup_id = id.with("popup");
    let text = match value {
        Some(d) => crate::i18n::date(*d, "%a, %b %-d %Y"),
        None => crate::i18n::tr("No date").into(),
    };
    let resp = ui.add(
        egui::Button::new(RichText::new(format!("{}  {}", ph::CALENDAR_BLANK, text)).color(if value.is_some() { TEXT } else { MUTED }))
            .fill(RAISED)
            .stroke(Stroke::new(1.0, HAIR))
            .corner_radius(cr(8))
            .min_size(vec2(0.0, 32.0)),
    );
    if resp.clicked() {
        ui.memory_mut(|m| m.toggle_popup(popup_id));
    }
    let mut changed = false;
    egui::popup::popup_below_widget(ui, popup_id, &resp, PopupCloseBehavior::CloseOnClickOutside, |ui| {
        ui.add_space(4.0);
        if let Some(d) = mini_calendar(ui, id.with("view"), *value, monday) {
            *value = Some(d);
            changed = true;
            ui.memory_mut(|m| m.close_popup());
        }
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            if ui.small_button(crate::i18n::tr("Today")).clicked() {
                *value = Some(today());
                changed = true;
                ui.memory_mut(|m| m.close_popup());
            }
            if optional && ui.small_button(crate::i18n::tr("Clear")).clicked() {
                *value = None;
                changed = true;
                ui.memory_mut(|m| m.close_popup());
            }
        });
    });
    changed
}

pub fn project_picker(ui: &mut Ui, id_salt: impl std::hash::Hash, db: &Db, value: &mut Option<u64>, width: f32) -> bool {
    let mut changed = false;
    let current = db.project(*value).map(|p| p.title.clone()).unwrap_or_else(|| crate::i18n::tr("No project").into());
    egui::ComboBox::from_id_salt(id_salt).width(width).selected_text(current).show_ui(ui, |ui| {
        changed |= ui.selectable_value(value, None, crate::i18n::tr("No project")).changed();
        for p in &db.projects {
            changed |= ui.selectable_value(value, Some(p.id), &p.title).changed();
        }
    });
    changed
}

pub fn client_picker(ui: &mut Ui, id_salt: impl std::hash::Hash, db: &Db, value: &mut Option<u64>, width: f32) -> bool {
    let mut changed = false;
    let current = db.client(*value).map(|c| c.name.clone()).unwrap_or_else(|| crate::i18n::tr("No client").into());
    egui::ComboBox::from_id_salt(id_salt).width(width).selected_text(current).show_ui(ui, |ui| {
        changed |= ui.selectable_value(value, None, crate::i18n::tr("No client")).changed();
        for c in &db.clients {
            changed |= ui.selectable_value(value, Some(c.id), &c.name).changed();
        }
    });
    changed
}

/// Open a URL or a file path with the system handler.
pub fn open_target(target: &str) {
    let t = target.trim();
    if t.is_empty() {
        return;
    }
    let _ = std::process::Command::new(if cfg!(target_os = "macos") { "open" } else { "explorer" }).arg(t).spawn();
}
