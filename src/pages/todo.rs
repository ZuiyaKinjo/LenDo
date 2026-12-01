//! To do: quick capture, grouped by when it is due. Finished tasks stay on the
//! same page in a Completed group, above or below the rest, and slide there when ticked.

use crate::Nav;
use crate::anim;
use crate::data::{Db, Todo, days_label, fmt_date, today};
use crate::i18n::{fmt, tr};
use crate::theme::*;
use crate::widgets::*;
use chrono::Duration;
use eframe::egui::{self, Align2, Rect, Response, RichText, Sense, Stroke, Ui, pos2, vec2};
use egui_phosphor::regular as ph;

#[derive(Clone, Copy, PartialEq, Eq, Default)]
enum Filter {
    #[default]
    All,
    Today,
}

#[derive(Default)]
pub struct State {
    draft: String,
    draft_due: Option<chrono::NaiveDate>,
    draft_project: Option<u64>,
    draft_priority: u8,
    filter: Filter,
    project: Option<u64>,
    editing: Option<u64>,
    show_all_done: bool,
}

pub fn priority_color(p: u8) -> egui::Color32 {
    match p {
        3 => NEG,
        2 => accent(),
        1 => CLIP[0],
        _ => MUTED,
    }
}

/// Round checkbox; the ring takes the priority color and fills in when done.
pub fn check_circle(ui: &mut Ui, done: bool, priority: u8) -> Response {
    let (r, resp) = ui.allocate_exact_size(vec2(20.0, 20.0), Sense::click());
    let c = r.center();
    let k = anim::flag(ui.ctx(), resp.id.with("done"), done, anim::MED);
    let ring = priority_color(priority);
    ui.painter().circle_stroke(c, 7.5, Stroke::new(1.5, if resp.hovered() && !done { TEXT } else { dim(ring, 1.0 - k * 0.6) }));
    if k > 0.01 {
        ui.painter().circle_filled(c, 8.0 * k, dim(POS, 0.9));
        ui.painter().text(c, Align2::CENTER_CENTER, ph::CHECK, f(11.0 * k.max(0.3)), dim(BG_DEEP, k));
    }
    resp
}

const ROW_H: f32 = 48.0;

pub fn show(ui: &mut Ui, st: &mut State, db: &mut Db, nav: &mut Nav) {
    let t = today();
    let monday = db.settings.week_starts_monday;
    let open_n = db.todos.iter().filter(|x| !x.done).count();
    let week_done = db.todos.iter().filter(|x| x.done && x.done_on.is_some_and(|d| d > t - Duration::days(7))).count();
    page_header(ui, &fmt(tr("{} open · {} done this week"), &[&open_n, &week_done]), tr("To do"), |ui| {
        let mut top = db.settings.todo_done_top;
        if segmented(ui, &mut top, &[(false, tr("Done at bottom")), (true, tr("Done on top"))]) {
            db.settings.todo_done_top = top;
        }
        ui.add_space(8.0);
        segmented(ui, &mut st.filter, &[(Filter::All, tr("All")), (Filter::Today, tr("Today"))]);
        ui.add_space(8.0);
        project_picker(ui, "todo-filter-proj", db, &mut st.project, 200.0);
    });

    egui::ScrollArea::vertical().id_salt("todo-page").auto_shrink(false).show(ui, |ui| {
        ui.set_max_width(ui.available_width().min(920.0));
        // capture
        panel_frame(12).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.add_space(4.0);
                ui.label(RichText::new(ph::PLUS).font(f(16.0)).color(MUTED));
                let resp = ui.add(egui::TextEdit::singleline(&mut st.draft).hint_text(tr("Add a task, press Enter")).frame(false).desired_width(ui.available_width() - 360.0).font(f(15.0)));
                let enter = resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                opt_date_field(ui, "draft-due", &mut st.draft_due, monday);
                project_picker(ui, "draft-proj", db, &mut st.draft_project, 120.0);
                let names = [tr("No priority"), tr("Low"), tr("Medium"), tr("High")];
                egui::ComboBox::from_id_salt("draft-pr").width(90.0).selected_text(names[st.draft_priority as usize]).show_ui(ui, |ui| {
                    for (i, l) in names.iter().enumerate() {
                        ui.selectable_value(&mut st.draft_priority, i as u8, *l);
                    }
                });
                if enter && !st.draft.trim().is_empty() {
                    let id = db.id();
                    db.todos.push(Todo { id, text: st.draft.trim().to_string(), due: st.draft_due, project_id: st.draft_project.or(st.project), priority: st.draft_priority, ..Default::default() });
                    st.draft.clear();
                    resp.request_focus();
                }
            });
        });
        ui.add_space(24.0);

        let proj = st.project;
        let mut idx: Vec<usize> = (0..db.todos.len()).filter(|i| proj.is_none() || db.todos[*i].project_id == proj).collect();
        if st.filter == Filter::Today {
            idx.retain(|i| {
                let x = &db.todos[*i];
                if x.done { x.done_on == Some(t) } else { x.due.is_some_and(|d| d <= t) }
            });
        }
        let open: Vec<usize> = idx.iter().copied().filter(|i| !db.todos[*i].done).collect();
        let mut done: Vec<usize> = idx.iter().copied().filter(|i| db.todos[*i].done).collect();
        done.sort_by_key(|i| std::cmp::Reverse((db.todos[*i].done_on, db.todos[*i].id)));
        let done_total = done.len();
        if !st.show_all_done {
            done.truncate(12);
        }
        let mut open_sorted = open.clone();
        open_sorted.sort_by_key(|i| {
            let x = &db.todos[*i];
            (x.due.unwrap_or(chrono::NaiveDate::MAX), std::cmp::Reverse(x.priority))
        });
        let week = t + Duration::days(7);
        let pick = |f: &dyn Fn(&Todo) -> bool| -> Vec<usize> { open_sorted.iter().copied().filter(|i| f(&db.todos[*i])).collect() };
        let mut groups: Vec<(&'static str, Vec<usize>, bool)> = vec![
            ("Overdue", pick(&|x| x.due.is_some_and(|d| d < t)), false),
            ("Today", pick(&|x| x.due == Some(t)), false),
            ("Next 7 days", pick(&|x| x.due.is_some_and(|d| d > t && d <= week)), false),
            ("Later", pick(&|x| x.due.is_some_and(|d| d > week)), false),
            ("No date", pick(&|x| x.due.is_none()), false),
        ];
        let completed = ("Completed", done, true);
        if db.settings.todo_done_top {
            groups.insert(0, completed);
        } else {
            groups.push(completed);
        }

        let titles: Vec<(u64, String, u8)> = db.projects.iter().map(|p| (p.id, p.title.clone(), p.color)).collect();
        let mut remove: Option<u64> = None;
        let mut duplicate: Option<u64> = None;
        let list_top = ui.cursor().top();
        let mut any = false;
        for (gname, items, is_done) in groups {
            if items.is_empty() {
                continue;
            }
            any = true;
            ui.horizontal(|ui| {
                ui.label(RichText::new(tr(gname)).font(fm(14.0)).color(if gname == "Overdue" { NEG } else if is_done { TEXT2 } else { TEXT }));
                ui.label(meta(if is_done { done_total.to_string() } else { items.len().to_string() }));
                if is_done && done_total > 12 {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.link(RichText::new(if st.show_all_done { tr("Show fewer") } else { tr("Show all") }).color(TEXT2)).clicked() {
                            st.show_all_done = !st.show_all_done;
                        }
                    });
                }
            });
            ui.add_space(4.0);
            for i in items {
                let todo = &mut db.todos[i];
                let w = ui.available_width();
                let editing = st.editing == Some(todo.id);
                let (slot, row_resp) = ui.allocate_exact_size(vec2(w, ROW_H), Sense::click());
                // rows glide to their new place when ticked, reordered or filtered
                let rid = egui::Id::new(("todo-row", todo.id));
                let rel = anim::value(ui.ctx(), rid, slot.top() - list_top, anim::SLOW);
                let appear = anim::value_from(ui.ctx(), rid.with("in"), 0.0, 1.0, anim::MED);
                let row_rect = Rect::from_min_size(pos2(slot.left(), list_top + rel + (1.0 - appear) * 6.0), slot.size());
                // the pointer test covers the row and everything on it, so the trash button
                // does not take the hover away from its own row
                let inside = ui.rect_contains_pointer(row_rect) || row_resp.hovered();
                let hover = anim::flag(ui.ctx(), rid.with("hover"), inside || editing, anim::FAST);
                if hover > 0.01 {
                    ui.painter().rect_filled(row_rect, cr(8), dim(CARD, hover));
                }
                let mut rui = ui.new_child(egui::UiBuilder::new().max_rect(row_rect.shrink2(vec2(12.0, 4.0))).layout(egui::Layout::left_to_right(egui::Align::Center)));
                rui.multiply_opacity(appear * if todo.done { 0.75 } else { 1.0 });
                if check_circle(&mut rui, todo.done, todo.priority).clicked() {
                    todo.done = !todo.done;
                    todo.done_on = if todo.done { Some(t) } else { None };
                }
                rui.add_space(4.0);
                if editing {
                    let r = rui.add(egui::TextEdit::singleline(&mut todo.text).desired_width(rui.available_width() - 360.0).margin(vec2(8.0, 4.0)));
                    if r.lost_focus() {
                        st.editing = None;
                    }
                } else {
                    let mut text = RichText::new(&todo.text).color(if todo.done { MUTED } else { TEXT }).font(f(14.0));
                    if todo.done {
                        text = text.strikethrough();
                    }
                    let resp = rui.add(egui::Label::new(text).truncate().sense(Sense::click()));
                    if resp.double_clicked() {
                        st.editing = Some(todo.id);
                    }
                }
                rui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    // always laid out, only faded, so nothing jumps under the pointer
                    let k = anim::flag(ui.ctx(), rid.with("trash"), inside || editing, anim::FAST);
                    let mut tui = ui.new_child(egui::UiBuilder::new().max_rect(ui.available_rect_before_wrap()).layout(egui::Layout::right_to_left(egui::Align::Center)));
                    tui.multiply_opacity(k);
                    if icon_button(&mut tui, ph::TRASH, tr("Delete")).clicked() && k > 0.5 {
                        remove = Some(todo.id);
                    }
                    ui.add_space(tui.min_rect().width() + 8.0);
                    if editing {
                        opt_date_field(ui, ("due", todo.id), &mut todo.due, monday);
                        let pr = [tr("None"), tr("Low"), tr("Medium"), tr("High")];
                        egui::ComboBox::from_id_salt(("pr", todo.id)).width(80.0).selected_text(pr[todo.priority as usize]).show_ui(ui, |ui| {
                            for (k, l) in pr.iter().enumerate() {
                                ui.selectable_value(&mut todo.priority, k as u8, *l);
                            }
                        });
                    } else {
                        if todo.done {
                            if let Some(d) = todo.done_on {
                                ui.label(RichText::new(fmt(tr("done {}"), &[&fmt_date(d)])).font(f(12.0)).color(MUTED));
                            }
                        } else if let Some(d) = todo.due {
                            let late = d < t;
                            ui.label(RichText::new(if (d - t).num_days().abs() <= 1 { days_label(d) } else { fmt_date(d) }).font(mono(12.0)).color(if late { NEG } else { MUTED }));
                        }
                        if let Some((pid, title, color)) = todo.project_id.and_then(|id| titles.iter().find(|x| x.0 == id)) {
                            let resp = ui.add(egui::Label::new(RichText::new(title).font(f(12.0)).color(TEXT2)).truncate().sense(Sense::click()));
                            let r = resp.rect;
                            ui.painter().circle_filled(pos2(r.left() - 8.0, r.center().y), 3.5, clip(*color));
                            ui.add_space(12.0);
                            if resp.clicked() {
                                nav.open_project = Some(*pid);
                            }
                        }
                    }
                });
                if row_resp.double_clicked() {
                    st.editing = Some(todo.id);
                }
                let id = todo.id;
                crate::menu::context(ui, row_rect, ("todo", id), |m| {
                    if crate::menu::item(m, if todo.done { ph::ARROW_COUNTER_CLOCKWISE } else { ph::CHECK }, if todo.done { tr("Mark as not done") } else { tr("Mark as done") }) {
                        todo.done = !todo.done;
                        todo.done_on = if todo.done { Some(t) } else { None };
                    }
                    if crate::menu::item(m, ph::PENCIL_SIMPLE, tr("Edit")) {
                        st.editing = Some(id);
                    }
                    if crate::menu::item(m, ph::COPY, tr("Duplicate")) {
                        duplicate = Some(id);
                    }
                    crate::menu::separator(m);
                    crate::menu::heading(m, tr("Due"));
                    if crate::menu::item(m, ph::CALENDAR_DOT, tr("Today")) {
                        todo.due = Some(t);
                    }
                    if crate::menu::item(m, ph::CALENDAR_PLUS, tr("Tomorrow")) {
                        todo.due = Some(t + Duration::days(1));
                    }
                    if crate::menu::item(m, ph::CALENDAR_BLANK, tr("Next week")) {
                        todo.due = Some(t + Duration::days(7));
                    }
                    if todo.due.is_some() && crate::menu::item(m, ph::CALENDAR_X, tr("No date")) {
                        todo.due = None;
                    }
                    crate::menu::separator(m);
                    crate::menu::heading(m, tr("Priority"));
                    for (k, l) in [tr("High"), tr("Medium"), tr("Low"), tr("None")].iter().enumerate() {
                        let pr = 3 - k as u8;
                        let mark = if todo.priority == pr { ph::CHECK } else { ph::CIRCLE };
                        if crate::menu::item(m, mark, l) {
                            todo.priority = pr;
                        }
                    }
                    if let Some(pid) = todo.project_id {
                        crate::menu::separator(m);
                        if crate::menu::item(m, ph::KANBAN, tr("Open project")) {
                            nav.open_project = Some(pid);
                        }
                    }
                    crate::menu::separator(m);
                    if crate::menu::danger(m, ph::TRASH, tr("Delete")) {
                        remove = Some(id);
                    }
                });
            }
            ui.add_space(20.0);
        }
        if !any {
            ui.add_space(40.0);
            ui.vertical_centered(|ui| {
                ui.label(RichText::new(if st.filter == Filter::Today { tr("Nothing due today") } else { tr("All clear") }).font(f(18.0)));
                ui.label(label2(tr("Type above and press Enter to add a task")));
            });
        }
        if let Some(id) = remove {
            db.todos.retain(|x| x.id != id);
            crate::overlay::notify(ui.ctx(), ph::TRASH, tr("Task deleted · Ctrl+Z brings it back"));
        }
        if let Some(id) = duplicate {
            if let Some(mut copy) = db.todos.iter().find(|x| x.id == id).cloned() {
                copy.id = db.id();
                copy.done = false;
                copy.done_on = None;
                db.todos.push(copy);
            }
        }
        ui.add_space(16.0);
        ui.label(muted(tr("Double-click a task to edit its text, due date and priority")));
    });
}
