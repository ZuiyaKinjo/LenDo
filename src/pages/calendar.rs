//! Calendar: deadlines, tasks and your own events on one month.

use crate::Nav;
use crate::data::{Db, Event, today};
use crate::theme::*;
use crate::widgets::*;
use chrono::{Datelike, Duration, NaiveDate};
use eframe::egui::{self, Align2, Color32, Rect, RichText, Sense, Stroke, StrokeKind, Ui, pos2, vec2};
use egui_phosphor::regular as ph;

pub struct State {
    month: NaiveDate,
    /// month shown before, to slide the right way
    prev_month: NaiveDate,
    day: NaiveDate,
    draft: String,
    draft_time: String,
    draft_color: u8,
}
impl Default for State {
    fn default() -> Self {
        Self { month: month_start(today()), prev_month: month_start(today()), day: today(), draft: String::new(), draft_time: String::new(), draft_color: 0 }
    }
}

enum Entry {
    Deadline(u64, String, u8),
    Event(u64, String, String, u8),
    Todo(u64, String, bool),
}

fn entries(db: &Db, d: NaiveDate) -> Vec<Entry> {
    let mut v = vec![];
    for p in db.projects.iter().filter(|p| p.deadline == d) {
        v.push(Entry::Deadline(p.id, p.title.clone(), p.color));
    }
    let mut evs: Vec<&Event> = db.events.iter().filter(|e| e.date == Some(d)).collect();
    evs.sort_by(|a, b| a.time.cmp(&b.time));
    for e in evs {
        v.push(Entry::Event(e.id, e.title.clone(), e.time.clone(), e.color));
    }
    for t in db.todos.iter().filter(|t| t.due == Some(d)) {
        v.push(Entry::Todo(t.id, t.text.clone(), t.done));
    }
    v
}

pub fn show(ui: &mut Ui, st: &mut State, db: &mut Db, nav: &mut Nav) {
    let t = today();
    let monday = db.settings.week_starts_monday;
    page_header(ui, crate::i18n::tr("Deadlines, tasks and events"), &crate::i18n::date(st.month, "%B %Y"), |ui| {
        if icon_button(ui, ph::CARET_RIGHT, crate::i18n::tr("Next month")).clicked() {
            st.month = add_months(st.month, 1);
        }
        if ghost_button(ui, "", crate::i18n::tr("Today")).clicked() {
            st.month = month_start(t);
            st.day = t;
        }
        if icon_button(ui, ph::CARET_LEFT, crate::i18n::tr("Previous month")).clicked() {
            st.month = add_months(st.month, -1);
        }
    });

    let avail = ui.available_rect_before_wrap();
    let side_w = 340.0;
    let grid = Rect::from_min_max(avail.min, pos2(avail.right() - side_w - 16.0, avail.bottom() - 8.0));
    let side = Rect::from_min_max(pos2(grid.right() + 16.0, avail.top()), pos2(avail.right(), avail.bottom() - 8.0));

    // grid
    let pa = ui.painter().clone();
    pa.rect_filled(grid, cr(14), CARD);
    pa.rect_stroke(grid, cr(14), Stroke::new(1.0, HAIR), StrokeKind::Inside);
    let names = if monday { [crate::i18n::tr("Mon"), crate::i18n::tr("Tue"), crate::i18n::tr("Wed"), crate::i18n::tr("Thu"), crate::i18n::tr("Fri"), crate::i18n::tr("Sat"), crate::i18n::tr("Sun")] } else { [crate::i18n::tr("Sun"), crate::i18n::tr("Mon"), crate::i18n::tr("Tue"), crate::i18n::tr("Wed"), crate::i18n::tr("Thu"), crate::i18n::tr("Fri"), crate::i18n::tr("Sat")] };
    let head_h = 36.0;
    let cw = grid.width() / 7.0;
    for (i, n) in names.iter().enumerate() {
        pa.text(pos2(grid.left() + i as f32 * cw + 12.0, grid.top() + head_h / 2.0), Align2::LEFT_CENTER, *n, f(12.0), MUTED);
    }
    // the month slides in from the side you moved toward
    let key = st.month.num_days_from_ce() as u64;
    let k = crate::anim::since(ui.ctx(), egui::Id::new("cal-month"), key, 0.0, crate::anim::MED + 0.04);
    let dir = if st.month >= st.prev_month { 1.0 } else { -1.0 };
    if k >= 1.0 {
        st.prev_month = st.month;
    }
    let dx = (1.0 - k) * 32.0 * dir;
    let mut pa = pa.with_clip_rect(grid.shrink(1.0));
    pa.set_opacity(0.2 + 0.8 * k);
    let wd = if monday { st.month.weekday().num_days_from_monday() } else { st.month.weekday().num_days_from_sunday() } as i64;
    let first = st.month - Duration::days(wd);
    let weeks = ((wd + days_in_month(st.month) as i64) as f32 / 7.0).ceil() as i64;
    let ch = (grid.height() - head_h) / weeks as f32;
    for w in 0..weeks {
        for d in 0..7 {
            let day = first + Duration::days(w * 7 + d);
            let r = Rect::from_min_size(pos2(grid.left() + d as f32 * cw + dx, grid.top() + head_h + w as f32 * ch), vec2(cw, ch));
            let resp = ui.interact(r, ui.id().with(("day", day)), Sense::click());
            let inside = day.month() == st.month.month();
            let sel = st.day == day;
            pa.line_segment([r.left_top(), r.right_top()], Stroke::new(1.0, HAIR));
            if d > 0 {
                pa.line_segment([r.left_top(), r.left_bottom()], Stroke::new(1.0, HAIR));
            }
            if sel {
                pa.rect_filled(r.shrink(1.0), cr(4), RAISED);
            } else if resp.hovered() {
                pa.rect_filled(r.shrink(1.0), cr(4), Color32::from_white_alpha(4));
            }
            if day == t {
                // the playhead marks today
                pa.line_segment([pos2(r.left() + 1.0, r.top() + 1.0), pos2(r.right() - 1.0, r.top() + 1.0)], Stroke::new(2.0, accent()));
            }
            pa.text(
                pos2(r.left() + 10.0, r.top() + 16.0),
                Align2::LEFT_CENTER,
                day.day().to_string(),
                mono(12.0),
                if day == t { accent() } else if inside { TEXT } else { dim(MUTED, 0.6) },
            );
            // chips
            let list = entries(db, day);
            let chip_h = 20.0;
            let max = (((r.height() - 32.0) / (chip_h + 2.0)).floor() as usize).max(1);
            let clipped = pa.with_clip_rect(r.shrink(2.0));
            for (k, e) in list.iter().enumerate() {
                if k + 1 == max && list.len() > max {
                    clipped.text(pos2(r.left() + 10.0, r.top() + 30.0 + k as f32 * (chip_h + 2.0) + chip_h / 2.0), Align2::LEFT_CENTER, crate::i18n::fmt(crate::i18n::tr("{} more"), &[&(list.len() - k)]), f(11.0), MUTED);
                    break;
                }
                let cr_ = Rect::from_min_size(pos2(r.left() + 6.0, r.top() + 30.0 + k as f32 * (chip_h + 2.0)), vec2(r.width() - 12.0, chip_h));
                let (label, color, solid) = match e {
                    Entry::Deadline(_, title, c) => (title.clone(), clip(*c), true),
                    Entry::Event(_, title, time, c) => (if time.is_empty() { title.clone() } else { format!("{time} {title}") }, clip(*c), false),
                    Entry::Todo(_, text, done) => (text.clone(), if *done { MUTED } else { TEXT2 }, false),
                };
                if solid {
                    clipped.rect_filled(cr_, cr(4), dim(color, 0.85));
                    clipped.with_clip_rect(cr_.intersect(r)).text(pos2(cr_.left() + 6.0, cr_.center().y), Align2::LEFT_CENTER, label, f(11.0), ink_on(color));
                } else {
                    clipped.circle_filled(pos2(cr_.left() + 6.0, cr_.center().y), 3.0, color);
                    clipped.with_clip_rect(cr_.intersect(r)).text(pos2(cr_.left() + 14.0, cr_.center().y), Align2::LEFT_CENTER, label, f(11.0), if matches!(e, Entry::Todo(_, _, true)) { MUTED } else { TEXT2 });
                }
            }
            if resp.clicked() {
                st.day = day;
                if !inside {
                    st.month = month_start(day);
                }
            }
        }
    }

    // side panel
    let mut sui = ui.new_child(egui::UiBuilder::new().max_rect(side));
    panel_frame(20).show(&mut sui, |ui| {
        ui.set_width(side.width() - 40.0);
        ui.set_min_height(side.height() - 40.0);
        ui.label(muted(crate::i18n::date(st.day, "%A")));
        ui.label(RichText::new(crate::i18n::date(st.day, "%-d %B")).font(f(22.0)));
        ui.add_space(12.0);
        let list = entries(db, st.day);
        if list.is_empty() {
            ui.label(label2(crate::i18n::tr("Nothing on this day")));
        }
        let mut del_event = None;
        let mut toggle_todo = None;
        let mut open_proj = None;
        for (k, e) in list.iter().enumerate() {
            let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 40.0), Sense::click());
            crate::menu::context(ui, r, ("cal-entry", st.day, k), |m| match e {
                Entry::Deadline(id, ..) => {
                    if crate::menu::item(m, ph::KANBAN, crate::i18n::tr("Open project")) {
                        open_proj = Some(*id);
                    }
                }
                Entry::Event(id, ..) => {
                    if crate::menu::danger(m, ph::TRASH, crate::i18n::tr("Delete event")) {
                        del_event = Some(*id);
                    }
                }
                Entry::Todo(id, _, done) => {
                    if crate::menu::item(m, if *done { ph::ARROW_COUNTER_CLOCKWISE } else { ph::CHECK }, if *done { crate::i18n::tr("Mark as not done") } else { crate::i18n::tr("Mark as done") }) {
                        toggle_todo = Some(*id);
                    }
                }
            });
            if resp.hovered() {
                ui.painter().rect_filled(r, cr(8), RAISED);
            }
            let p = ui.painter();
            match e {
                Entry::Deadline(id, title, c) => {
                    p.rect_filled(Rect::from_min_size(pos2(r.left() + 8.0, r.top() + 10.0), vec2(3.0, 20.0)), cr(1), clip(*c));
                    p.text(pos2(r.left() + 20.0, r.center().y - 7.0), Align2::LEFT_CENTER, title, f(14.0), TEXT);
                    p.text(pos2(r.left() + 20.0, r.center().y + 9.0), Align2::LEFT_CENTER, crate::i18n::tr("Deadline"), f(11.0), MUTED);
                    if resp.clicked() {
                        nav.open_project = Some(*id);
                    }
                }
                Entry::Event(id, title, time, c) => {
                    p.circle_filled(pos2(r.left() + 10.0, r.center().y), 4.0, clip(*c));
                    p.text(pos2(r.left() + 20.0, r.center().y - 7.0), Align2::LEFT_CENTER, title, f(14.0), TEXT);
                    p.text(pos2(r.left() + 20.0, r.center().y + 9.0), Align2::LEFT_CENTER, if time.is_empty() { crate::i18n::tr("All day") } else { time }, mono(11.0), MUTED);
                    if resp.hovered() {
                        p.text(pos2(r.right() - 12.0, r.center().y), Align2::RIGHT_CENTER, ph::TRASH, f(15.0), TEXT2);
                    }
                    if resp.clicked() && resp.interact_pointer_pos().is_some_and(|q| q.x > r.right() - 28.0) {
                        del_event = Some(*id);
                    }
                }
                Entry::Todo(id, text, done) => {
                    p.circle_stroke(pos2(r.left() + 10.0, r.center().y), 6.0, Stroke::new(1.5, if *done { MUTED } else { TEXT2 }));
                    if *done {
                        p.text(pos2(r.left() + 10.0, r.center().y), Align2::CENTER_CENTER, ph::CHECK, f(10.0), TEXT2);
                    }
                    p.text(pos2(r.left() + 24.0, r.center().y - 7.0), Align2::LEFT_CENTER, text, f(14.0), if *done { MUTED } else { TEXT });
                    p.text(pos2(r.left() + 24.0, r.center().y + 9.0), Align2::LEFT_CENTER, crate::i18n::tr("Task"), f(11.0), MUTED);
                    if resp.clicked() {
                        toggle_todo = Some(*id);
                    }
                }
            }
        }
        if let Some(id) = del_event {
            db.events.retain(|e| e.id != id);
            crate::overlay::notify(ui.ctx(), ph::TRASH, crate::i18n::tr("Event deleted · Ctrl+Z brings it back"));
        }
        if let Some(id) = open_proj {
            nav.open_project = Some(id);
        }
        if let Some(id) = toggle_todo {
            if let Some(x) = db.todos.iter_mut().find(|x| x.id == id) {
                x.done = !x.done;
                x.done_on = if x.done { Some(t) } else { None };
            }
        }

        ui.add_space(16.0);
        hairline_h(ui);
        ui.add_space(12.0);
        ui.label(RichText::new(crate::i18n::tr("Add event")).font(fm(14.0)));
        field_label(ui, crate::i18n::tr("Title"));
        let resp = text_field(ui, &mut st.draft, crate::i18n::tr("Collab call, premiere, stream"));
        ui.columns(2, |c| {
            field_label(&mut c[0], crate::i18n::tr("Time"));
            c[0].add(egui::TextEdit::singleline(&mut st.draft_time).hint_text("20:00").margin(vec2(8.0, 6.0)));
            field_label(&mut c[1], crate::i18n::tr("Color"));
            let w = c[1].available_width();
            egui::ComboBox::from_id_salt("ev-color").width(w).selected_text(CLIP_NAMES[st.draft_color as usize]).show_ui(&mut c[1], |ui| {
                for i in 0..8u8 {
                    ui.selectable_value(&mut st.draft_color, i, CLIP_NAMES[i as usize]);
                }
            });
        });
        ui.add_space(8.0);
        let enter = resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        if (primary_button(ui, ph::PLUS, &crate::i18n::fmt(crate::i18n::tr("Add to {}"), &[&(crate::data::fmt_date(st.day))])).clicked() || enter) && !st.draft.trim().is_empty() {
            let id = db.id();
            db.events.push(Event { id, title: st.draft.trim().into(), date: Some(st.day), time: st.draft_time.trim().into(), color: st.draft_color, note: String::new() });
            st.draft.clear();
            st.draft_time.clear();
        }
    });
    ui.allocate_rect(avail, Sense::hover());
}
