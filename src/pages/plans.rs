//! Plans: the bigger things a to-do list is too small for. A channel relaunch, a portfolio reel,
//! learning Live2D. Each plan has a target date, notes and steps; a step can go to To do when
//! it is time to do it.

use crate::Nav;
use crate::data::{Db, Plan, PlanStep, Todo, days_label, fmt_date, today};
use crate::i18n::{fmt, tr};
use crate::pages::todo::check_circle;
use crate::theme::*;
use crate::widgets::*;
use eframe::egui::{self, Align2, Rect, RichText, Sense, Stroke, Ui, pos2, vec2};
use egui_phosphor::regular as ph;

#[derive(Clone, Copy, PartialEq, Eq, Default)]
enum Filter {
    #[default]
    Open,
    Done,
    All,
}

#[derive(Default)]
pub struct State {
    selected: Option<u64>,
    filter: Filter,
    draft: String,
    editing_step: Option<u64>,
}

fn status_label(s: u8) -> &'static str {
    match s {
        1 => tr("Paused"),
        2 => tr("Done"),
        _ => tr("Active"),
    }
}

pub fn show(ui: &mut Ui, st: &mut State, db: &mut Db, nav: &mut Nav) {
    let active = db.plans.iter().filter(|p| p.status == 0).count();
    let done = db.plans.iter().filter(|p| p.status == 2).count();
    let mut new_plan = false;
    page_header(ui, &fmt(tr("{} active · {} done"), &[&active, &done]), tr("Plans"), |ui| {
        if primary_button(ui, ph::PLUS, tr("New plan")).clicked() {
            new_plan = true;
        }
        ui.add_space(8.0);
        segmented(ui, &mut st.filter, &[(Filter::All, tr("All")), (Filter::Done, tr("Done")), (Filter::Open, tr("In progress"))]);
    });
    if new_plan {
        let id = db.id();
        let color = (db.plans.len() % 6) as u8;
        db.plans.push(Plan { id, title: tr("Untitled plan").into(), color, ..Default::default() });
        st.selected = Some(id);
        st.filter = Filter::Open;
    }

    if db.plans.is_empty() {
        ui.add_space(64.0);
        ui.vertical_centered(|ui| {
            ui.label(RichText::new(tr("No plans yet")).font(f(22.0)));
            ui.label(label2(tr("Break a bigger goal into steps: a channel relaunch, a showreel, learning a new tool")));
            ui.add_space(16.0);
            if primary_button(ui, ph::PLUS, tr("New plan")).clicked() {
                let id = db.id();
                db.plans.push(Plan { id, title: tr("Untitled plan").into(), ..Default::default() });
                st.selected = Some(id);
            }
        });
        return;
    }

    let avail = ui.available_rect_before_wrap();
    let list_w = 360.0;
    let lr = Rect::from_min_size(avail.min, vec2(list_w, avail.height()));
    let dr = Rect::from_min_max(pos2(avail.left() + list_w + 16.0, avail.top()), pos2(avail.right().min(avail.left() + list_w + 16.0 + 960.0), avail.bottom()));

    // list
    let mut op: Option<(u64, u8)> = None;
    let mut lui = ui.new_child(egui::UiBuilder::new().max_rect(lr));
    egui::ScrollArea::vertical().id_salt("plans-list").auto_shrink(false).show(&mut lui, |ui| {
        let mut order: Vec<usize> = (0..db.plans.len())
            .filter(|i| match st.filter {
                Filter::Open => db.plans[*i].status != 2,
                Filter::Done => db.plans[*i].status == 2,
                Filter::All => true,
            })
            .collect();
        order.sort_by_key(|i| (db.plans[*i].status == 1, db.plans[*i].target.unwrap_or(chrono::NaiveDate::MAX), db.plans[*i].created));
        if order.is_empty() {
            ui.add_space(24.0);
            ui.label(label2(if st.filter == Filter::Done { tr("Nothing finished yet") } else { tr("Everything here is done") }));
        }
        let t = today();
        for (n, i) in order.into_iter().enumerate() {
            let p = &db.plans[i];
            let sel = st.selected == Some(p.id);
            let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 92.0), Sense::click());
            let appear = crate::anim::since(ui.ctx(), egui::Id::new(("plan-in", p.id)), 0, n.min(8) as f32 * 0.03, crate::anim::MED);
            let r = r.translate(vec2(0.0, (1.0 - appear) * 8.0));
            let h = crate::anim::flag(ui.ctx(), resp.id, resp.hovered() || sel, crate::anim::FAST);
            let pa = ui.painter();
            pa.rect_filled(r.shrink2(vec2(0.0, 4.0)), cr(12), CARD);
            if h > 0.01 {
                pa.rect_filled(r.shrink2(vec2(0.0, 4.0)), cr(12), dim(RAISED, h * if sel { 1.0 } else { 0.6 }));
            }
            pa.rect_stroke(r.shrink2(vec2(0.0, 4.0)), cr(12), Stroke::new(1.0, if sel { HAIR_STRONG } else { HAIR }), egui::StrokeKind::Inside);
            let a = appear * if p.status == 1 { 0.6 } else { 1.0 };
            pa.rect_filled(Rect::from_min_size(pos2(r.left() + 12.0, r.top() + 20.0), vec2(3.0, 18.0)), cr(1), dim(clip(p.color), a));
            pa.with_clip_rect(r.shrink(8.0)).text(pos2(r.left() + 24.0, r.top() + 29.0), Align2::LEFT_CENTER, &p.title, fm(15.0), dim(if p.status == 2 { TEXT2 } else { TEXT }, a));
            let steps_done = p.steps.iter().filter(|s| s.done).count();
            let mut sub = fmt(tr("{} of {} steps"), &[&steps_done, &p.steps.len()]);
            if let Some(d) = p.target {
                sub = format!("{sub} · {}", fmt(tr("by {}"), &[&if (d - t).num_days().abs() <= 1 { days_label(d) } else { fmt_date(d) }]));
            }
            if p.status != 0 {
                sub = format!("{sub} · {}", status_label(p.status));
            }
            let late = p.target.is_some_and(|d| d < t) && p.status == 0;
            pa.text(pos2(r.left() + 24.0, r.top() + 50.0), Align2::LEFT_CENTER, sub, f(12.0), dim(if late { NEG } else { MUTED }, a));
            let bar = Rect::from_min_size(pos2(r.left() + 24.0, r.bottom() - 22.0), vec2(r.width() - 48.0, 4.0));
            pa.rect_filled(bar, cr(2), RAISED_HI);
            let k = crate::anim::value(ui.ctx(), egui::Id::new(("plan-prog", p.id)), p.progress(), crate::anim::SLOW);
            if k > 0.0 {
                pa.rect_filled(Rect::from_min_size(bar.min, vec2(bar.width() * k, 4.0)), cr(2), dim(clip(p.color), a));
            }
            if resp.clicked() {
                st.selected = Some(p.id);
                st.editing_step = None;
            }
            let (pid, status) = (p.id, p.status);
            crate::menu::context(ui, r, ("plan-card", pid), |m| {
                if status != 2 && crate::menu::item(m, ph::CHECK_CIRCLE, tr("Mark as done")) {
                    op = Some((pid, 2));
                }
                if status != 0 && crate::menu::item(m, ph::PLAY, tr("Back to active")) {
                    op = Some((pid, 0));
                }
                if status == 0 && crate::menu::item(m, ph::PAUSE_CIRCLE, tr("Pause")) {
                    op = Some((pid, 1));
                }
                if crate::menu::item(m, ph::COPY, tr("Duplicate")) {
                    op = Some((pid, 10));
                }
                crate::menu::separator(m);
                if crate::menu::danger(m, ph::TRASH, tr("Delete plan")) {
                    op = Some((pid, 11));
                }
            });
        }
    });
    match op {
        Some((id, 10)) => {
            if let Some(mut p) = db.plans.iter().find(|p| p.id == id).cloned() {
                p.id = db.id();
                p.title = format!("{} {}", p.title, tr("copy"));
                p.created = crate::data::now_ts();
                for s in p.steps.iter_mut() {
                    s.id = db.id();
                    s.done = false;
                }
                st.selected = Some(p.id);
                db.plans.push(p);
            }
        }
        Some((id, 11)) => {
            db.plans.retain(|p| p.id != id);
            if st.selected == Some(id) {
                st.selected = None;
            }
            crate::overlay::notify(ui.ctx(), ph::TRASH, tr("Plan deleted · Ctrl+Z brings it back"));
        }
        Some((id, s)) => {
            if let Some(p) = db.plans.iter_mut().find(|p| p.id == id) {
                p.status = s;
            }
        }
        None => {}
    }

    // detail
    if st.selected.is_none_or(|id| !db.plans.iter().any(|p| p.id == id)) {
        st.selected = db.plans.iter().find(|p| p.status != 2).or(db.plans.first()).map(|p| p.id);
    }
    let Some(pi) = st.selected.and_then(|id| db.plans.iter().position(|p| p.id == id)) else {
        ui.allocate_rect(avail, Sense::hover());
        return;
    };
    let mut dui = ui.new_child(egui::UiBuilder::new().max_rect(dr));
    let k = crate::anim::since(ui.ctx(), egui::Id::new("plan-detail"), db.plans[pi].id, 0.0, crate::anim::MED);
    dui.multiply_opacity(k);
    egui::ScrollArea::vertical().id_salt("plan-detail-scroll").auto_shrink(false).show(&mut dui, |ui| {
        panel_frame(24).show(ui, |ui| {
            ui.set_width(ui.available_width());
            detail(ui, st, db, pi, nav);
        });
        ui.add_space(24.0);
    });
    ui.allocate_rect(avail, Sense::hover());
}

fn detail(ui: &mut Ui, st: &mut State, db: &mut Db, pi: usize, nav: &mut Nav) {
    let monday = db.settings.week_starts_monday;
    let t = today();
    {
        let p = &mut db.plans[pi];
        ui.add(egui::TextEdit::singleline(&mut p.title).font(f(24.0)).frame(false).desired_width(f32::INFINITY).hint_text(tr("Plan name")));
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            let mut s = p.status;
            if segmented(ui, &mut s, &[(0u8, tr("Active")), (1u8, tr("Paused")), (2u8, tr("Done"))]) {
                p.status = s;
            }
            ui.add_space(12.0);
            ui.label(muted(tr("Target")));
            opt_date_field(ui, ("plan-target", p.id), &mut p.target, monday);
            ui.add_space(8.0);
            clip_picker(ui, &mut p.color);
        });
    }
    ui.horizontal(|ui| {
        ui.label(muted(tr("Project")));
        let mut proj = db.plans[pi].project_id;
        if project_picker(ui, ("plan-proj", db.plans[pi].id), db, &mut proj, 240.0) {
            db.plans[pi].project_id = proj;
        }
        if let Some(pid) = proj {
            if ui.link(RichText::new(tr("Open")).color(TEXT2)).clicked() {
                nav.open_project = Some(pid);
            }
        }
    });
    ui.add_space(16.0);

    // progress
    let p = &db.plans[pi];
    let prog = p.progress();
    let done_n = p.steps.iter().filter(|s| s.done).count();
    ui.horizontal(|ui| {
        ui.label(RichText::new(format!("{:.0}%", prog * 100.0)).font(mono(20.0)).color(TEXT));
        ui.label(meta(fmt(tr("{} of {} steps done"), &[&done_n, &p.steps.len()])));
        if let Some(d) = p.target {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let days = (d - t).num_days();
                let (txt, col) = if p.status == 2 {
                    (tr("Finished").to_string(), POS)
                } else if days < 0 {
                    (fmt(tr("{} days past the target"), &[&-days]), NEG)
                } else {
                    (fmt(tr("{} days left"), &[&days]), TEXT2)
                };
                ui.label(RichText::new(txt).font(f(13.0)).color(col));
            });
        }
    });
    let w = ui.available_width();
    let k = crate::anim::value(ui.ctx(), egui::Id::new(("plan-big", p.id)), prog, crate::anim::SLOW);
    progress_bar(ui, w, k, clip(p.color));
    ui.add_space(20.0);

    // steps
    section_title(ui, tr("Steps"));
    ui.add_space(4.0);
    let pid = p.id;
    let project = p.project_id;
    let mut remove = None;
    let mut to_todo = None;
    let mut swap: Option<(usize, usize)> = None;
    let n = db.plans[pi].steps.len();
    for si in 0..n {
        let s = &mut db.plans[pi].steps[si];
        let sid = s.id;
        let editing = st.editing_step == Some(sid);
        let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 40.0), Sense::click());
        let inside = ui.rect_contains_pointer(r);
        let hk = crate::anim::flag(ui.ctx(), egui::Id::new(("step-h", sid)), inside || editing, crate::anim::FAST);
        if hk > 0.01 {
            ui.painter().rect_filled(r, cr(8), dim(RAISED, hk * 0.7));
        }
        let mut rui = ui.new_child(egui::UiBuilder::new().max_rect(r.shrink2(vec2(10.0, 4.0))).layout(egui::Layout::left_to_right(egui::Align::Center)));
        if check_circle(&mut rui, s.done, 0).clicked() {
            s.done = !s.done;
        }
        rui.add_space(4.0);
        if editing {
            let er = rui.add(egui::TextEdit::singleline(&mut s.text).desired_width(rui.available_width() - 200.0));
            if !er.has_focus() && !er.lost_focus() {
                er.request_focus();
            }
            if er.lost_focus() {
                st.editing_step = None;
            }
        } else {
            let mut text = RichText::new(&s.text).font(f(14.0)).color(if s.done { MUTED } else { TEXT });
            if s.done {
                text = text.strikethrough();
            }
            if rui.add(egui::Label::new(text).truncate().sense(Sense::click())).double_clicked() {
                st.editing_step = Some(sid);
            }
        }
        rui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let mut tui = ui.new_child(egui::UiBuilder::new().max_rect(ui.available_rect_before_wrap()).layout(egui::Layout::right_to_left(egui::Align::Center)));
            tui.multiply_opacity(hk);
            if icon_button(&mut tui, ph::TRASH, tr("Delete")).clicked() && hk > 0.5 {
                remove = Some(sid);
            }
            ui.add_space(tui.min_rect().width() + 4.0);
            opt_date_field(ui, ("step-due", sid), &mut s.due, monday);
        });
        if resp.double_clicked() {
            st.editing_step = Some(sid);
        }
        crate::menu::context(ui, r, ("plan-step", sid), |m| {
            if crate::menu::item(m, if s.done { ph::ARROW_COUNTER_CLOCKWISE } else { ph::CHECK }, if s.done { tr("Mark as not done") } else { tr("Mark as done") }) {
                s.done = !s.done;
            }
            if crate::menu::item(m, ph::PENCIL_SIMPLE, tr("Edit")) {
                st.editing_step = Some(sid);
            }
            if crate::menu::item(m, ph::LIST_CHECKS, tr("Send to To do")) {
                to_todo = Some(si);
            }
            if si > 0 && crate::menu::item(m, ph::ARROW_UP, tr("Move up")) {
                swap = Some((si, si - 1));
            }
            if si + 1 < n && crate::menu::item(m, ph::ARROW_DOWN, tr("Move down")) {
                swap = Some((si, si + 1));
            }
            crate::menu::separator(m);
            if crate::menu::danger(m, ph::TRASH, tr("Delete step")) {
                remove = Some(sid);
            }
        });
    }
    if let Some((a, b)) = swap {
        db.plans[pi].steps.swap(a, b);
    }
    if let Some(si) = to_todo {
        let s = db.plans[pi].steps[si].clone();
        let id = db.id();
        db.todos.push(Todo { id, text: s.text.clone(), due: s.due, project_id: project, priority: 0, ..Default::default() });
        crate::overlay::notify(ui.ctx(), ph::LIST_CHECKS, tr("Added to To do"));
    }
    if let Some(id) = remove {
        db.plans[pi].steps.retain(|s| s.id != id);
    }
    // add a step
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        ui.add_space(12.0);
        ui.label(RichText::new(ph::PLUS).font(f(16.0)).color(MUTED));
        let r = ui.add(egui::TextEdit::singleline(&mut st.draft).hint_text(tr("Add a step, press Enter")).frame(false).desired_width(ui.available_width()).font(f(14.0)));
        if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) && !st.draft.trim().is_empty() {
            let id = db.id();
            db.plans[pi].steps.push(PlanStep { id, text: st.draft.trim().to_string(), ..Default::default() });
            st.draft.clear();
            r.request_focus();
            if db.plans[pi].status == 2 {
                db.plans[pi].status = 0;
            }
        }
    });
    ui.add_space(20.0);

    section_title(ui, tr("Notes"));
    ui.add_space(4.0);
    let p = &mut db.plans[pi];
    ui.add(egui::TextEdit::multiline(&mut p.note).hint_text(tr("Why this matters, links, what done looks like")).desired_width(f32::INFINITY).desired_rows(6).margin(vec2(12.0, 10.0)));
    if p.status != 2 && !p.steps.is_empty() && p.steps.iter().all(|s| s.done) {
        ui.add_space(12.0);
        ui.horizontal(|ui| {
            ui.label(RichText::new(tr("Every step is done")).color(TEXT2));
            if ghost_button(ui, ph::CHECK_CIRCLE, tr("Mark the plan as done")).clicked() {
                p.status = 2;
                crate::overlay::notify(ui.ctx(), ph::CHECK_CIRCLE, tr("Plan done"));
            }
        });
    }
}
