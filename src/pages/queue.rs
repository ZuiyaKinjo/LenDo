//! Queue: every commission on a board by stage, with the project sheet on the right.

use crate::Nav;
use crate::data::{Db, Kind, Project, Status, days_label, fmt_date, fmt_hours, today};
use crate::theme::*;
use crate::widgets::*;
use crate::anim;
use eframe::egui::{self, Align2, Color32, Rect, RichText, Sense, Stroke, StrokeKind, Ui, pos2, vec2};
use egui_phosphor::regular as ph;

#[derive(Default)]
pub struct State {
    pub selected: Option<u64>,
    /// card being dragged: id, grab offset, size
    drag: Option<(u64, egui::Vec2, egui::Vec2)>,
    /// card that was just let go, and where
    dropped: Option<(u64, egui::Pos2)>,
    search: String,
    confirm_delete: bool,
    /// width of the project sheet; drag its left edge to change it
    detail_w: f32,
    /// keeps the sheet drawn while it slides away
    last_shown: Option<u64>,
}

pub fn show(ui: &mut Ui, st: &mut State, db: &mut Db, nav: &mut Nav) {
    page_header(ui, &crate::i18n::fmt(crate::i18n::tr("{} active · {} inquiries"), &[&(db.projects.iter().filter(|p| p.status.active()).count()), &(db.projects.iter().filter(|p| p.status == Status::Inquiry).count())]), crate::i18n::tr("Queue"), |ui| {
        if primary_button(ui, ph::PLUS, crate::i18n::tr("New project")).clicked() {
            let id = db.id();
            db.projects.push(Project { id, color: (id % 8) as u8, ..Default::default() });
            st.selected = Some(id);
        }
        ui.add_sized(vec2(220.0, 34.0), egui::TextEdit::singleline(&mut st.search).hint_text(format!("{}  {}", ph::MAGNIFYING_GLASS, crate::i18n::tr("Search"))).margin(vec2(10.0, 8.0)));
    });

    if st.selected.is_some_and(|id| !db.projects.iter().any(|p| p.id == id)) {
        st.selected = None;
    }

    let avail = ui.available_rect_before_wrap();
    if st.detail_w < 1.0 {
        st.detail_w = 440.0;
    }
    st.detail_w = st.detail_w.clamp(360.0, (avail.width() * 0.6).max(360.0));
    if st.selected.is_some() {
        st.last_shown = st.selected;
    }
    // the sheet slides in from the right and the board makes room
    let open = anim::value(ui.ctx(), egui::Id::new("queue-sheet"), if st.selected.is_some() { 1.0 } else { 0.0 }, anim::MED);
    if open < 0.01 && st.selected.is_none() {
        st.last_shown = None;
    }
    let taken = (st.detail_w + 16.0) * open;
    let board_rect = Rect::from_min_max(avail.min, pos2(avail.right() - taken, avail.bottom()));
    let mut board_ui = ui.new_child(egui::UiBuilder::new().max_rect(board_rect));
    board(&mut board_ui, st, db);

    if let Some(id) = st.last_shown.filter(|id| db.projects.iter().any(|p| p.id == *id)) {
        let left = avail.right() - st.detail_w * open - 16.0 * open + 16.0 * open;
        let r = Rect::from_min_max(pos2(left + (1.0 - open) * 24.0, avail.top()), pos2(left + st.detail_w, avail.bottom()));
        // drag the left edge to resize
        let grip = Rect::from_min_max(pos2(r.left() - 8.0, r.top()), pos2(r.left() + 4.0, r.bottom()));
        let g = ui.interact(grip, ui.id().with("sheet-grip"), Sense::drag());
        let gh = anim::flag(ui.ctx(), g.id, g.hovered() || g.dragged(), anim::FAST);
        if gh > 0.01 {
            ui.painter().rect_filled(Rect::from_center_size(pos2(r.left() - 2.0, r.center().y), vec2(3.0, 48.0)), cr(2), dim(accent(), gh));
        }
        if g.hovered() || g.dragged() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
        }
        if g.dragged() {
            st.detail_w = (st.detail_w - g.drag_delta().x).clamp(360.0, (avail.width() * 0.6).max(360.0));
        }
        let mut dui = ui.new_child(egui::UiBuilder::new().max_rect(r));
        dui.set_clip_rect(Rect::from_min_max(r.min, pos2(avail.right() + 32.0, r.bottom())).intersect(ui.clip_rect()));
        dui.multiply_opacity(open);
        detail(&mut dui, st, db, nav, id);
    }
    ui.allocate_rect(avail, Sense::hover());
}

fn board(ui: &mut Ui, st: &mut State, db: &mut Db) {
    let t = today();
    let q = st.search.to_lowercase();
    let cols = Status::ALL.len() as f32;
    let gap = 12.0;
    let col_w = ((ui.available_width() - gap * (cols - 1.0)) / cols).max(220.0);
    let height = ui.available_height();
    let mut move_to: Option<(u64, Status)> = None;
    let mut card_op: Option<(u64, CardOp)> = None;

    egui::ScrollArea::horizontal().id_salt("queue-h").auto_shrink(false).show(ui, |ui| {
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            for status in Status::ALL {
                let (col_rect, col_resp) = ui.allocate_exact_size(vec2(col_w, height - 8.0), Sense::hover());
                let hovering_drop = col_resp.dnd_hover_payload::<u64>().is_some();
                let hl = anim::flag(ui.ctx(), egui::Id::new(("qcol", status)), hovering_drop, anim::FAST);
                ui.painter().rect_filled(col_rect, cr(14), CARD);
                if hl > 0.01 {
                    ui.painter().rect_filled(col_rect, cr(14), dim(RAISED, hl));
                    ui.painter().rect_stroke(col_rect.shrink(1.0), cr(13), Stroke::new(1.5, dim(accent(), hl * 0.7)), StrokeKind::Inside);
                }
                ui.painter().rect_stroke(col_rect, cr(14), Stroke::new(1.0, HAIR), StrokeKind::Inside);
                if let Some(pid) = col_resp.dnd_release_payload::<u64>() {
                    move_to = Some((*pid, status));
                }

                let items: Vec<usize> = db
                    .projects
                    .iter()
                    .enumerate()
                    .filter(|(_, p)| p.status == status)
                    .filter(|(_, p)| q.is_empty() || p.title.to_lowercase().contains(&q) || db.client_name(p.client_id).to_lowercase().contains(&q))
                    .map(|(i, _)| i)
                    .collect();
                let total: f64 = items.iter().map(|i| db.price_main(&db.projects[*i])).sum();

                let mut cui = ui.new_child(egui::UiBuilder::new().max_rect(col_rect.shrink(12.0)).layout(egui::Layout::top_down(egui::Align::Min)));
                cui.horizontal(|ui| {
                    ui.label(RichText::new(status.label()).font(fm(14.0)).color(TEXT));
                    ui.label(meta(items.len().to_string()));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if total > 0.0 {
                            ui.label(meta(money(&db.settings.currency, total)));
                        }
                    });
                });
                cui.add_space(4.0);
                egui::ScrollArea::vertical().id_salt(("col", status)).auto_shrink(false).show(&mut cui, |ui| {
                    let mut sorted = items.clone();
                    sorted.sort_by_key(|i| db.projects[*i].deadline);
                    let content_top = ui.cursor().top();
                    for i in sorted {
                        let p = &db.projects[i];
                        let sel = st.selected == Some(p.id);
                        let w = ui.available_width();
                        let (slot, resp) = ui.allocate_exact_size(vec2(w, 104.0), Sense::click_and_drag());
                        resp.dnd_set_drag_payload(p.id);
                        let ctx = ui.ctx().clone();
                        let cid = egui::Id::new(("qcard", p.id));
                        if resp.drag_started() {
                            if let Some(ptr) = resp.interact_pointer_pos() {
                                st.drag = Some((p.id, ptr - slot.min, slot.size()));
                            }
                        }
                        let late = p.deadline < t && status.active();
                        let timer = db.timer.is_some_and(|(pid, _)| pid == p.id);
                        let client = db.client_name(p.client_id);
                        if st.drag.is_some_and(|d| d.0 == p.id) {
                            // the gap the card left behind
                            let pa = ui.painter();
                            pa.rect_filled(slot, cr(10), Color32::from_white_alpha(3));
                            pa.extend(dashed_rect(slot.shrink(1.0), dim(TEXT2, 0.35)));
                            continue;
                        }
                        // slide to the slot; a dropped card flies in from where it was let go
                        let rel = anim::value(&ctx, cid.with("rel"), slot.top() - content_top, anim::MED);
                        let mut r = Rect::from_min_size(pos2(slot.left(), content_top + rel), slot.size());
                        if let Some((did, from)) = st.dropped {
                            if did == p.id {
                                match anim::from_mark(&ctx, egui::Id::new("q-drop"), anim::MED) {
                                    Some(k) => r = Rect::from_min_size(anim::lerp_pos(from, slot.min, k), slot.size()),
                                    None => st.dropped = None,
                                }
                            }
                        }
                        let appear = anim::value_from(&ctx, cid.with("in"), 0.0, 1.0, anim::MED);
                        r = r.translate(vec2(0.0, (1.0 - appear) * 8.0));
                        let hover = anim::flag(&ctx, cid.with("hover"), resp.hovered(), anim::FAST);
                        paint_card(&ui.painter().clone(), r, p, &client, &db.cur_of(p), sel, hover, late, timer, appear);
                        if resp.clicked() {
                            st.selected = if sel { None } else { Some(p.id) };
                            st.confirm_delete = false;
                        }
                        let (pid, pstatus) = (p.id, p.status);
                        crate::menu::context(ui, r, ("qcard-menu", pid), |m| {
                            if crate::menu::item(m, ph::SIDEBAR_SIMPLE, crate::i18n::tr("Open details")) {
                                card_op = Some((pid, CardOp::Open));
                            }
                            let label = if timer { crate::i18n::tr("Stop timer") } else { crate::i18n::tr("Start timer") };
                            if crate::menu::item(m, if timer { ph::STOP } else { ph::TIMER }, label) {
                                card_op = Some((pid, CardOp::Timer));
                            }
                            crate::menu::separator(m);
                            crate::menu::heading(m, crate::i18n::tr("Move to"));
                            for s2 in Status::ALL {
                                let icon = if s2 == pstatus { ph::CHECK } else { ph::CIRCLE };
                                if crate::menu::item(m, icon, s2.label()) && s2 != pstatus {
                                    move_to = Some((pid, s2));
                                }
                            }
                            crate::menu::separator(m);
                            if crate::menu::item(m, ph::COPY, crate::i18n::tr("Duplicate")) {
                                card_op = Some((pid, CardOp::Duplicate));
                            }
                            if crate::menu::danger(m, ph::TRASH, crate::i18n::tr("Delete project")) {
                                card_op = Some((pid, CardOp::Delete));
                            }
                        });
                    }
                    if status == Status::Inquiry || status == Status::Queued {
                        let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 36.0), Sense::click());
                        if resp.hovered() {
                            ui.painter().rect_filled(r, cr(8), RAISED);
                        }
                        ui.painter().text(r.center(), Align2::CENTER_CENTER, format!("{}  {}", ph::PLUS, crate::i18n::tr("Add")), f(13.0), TEXT2);
                        if resp.clicked() {
                            let id = db.id();
                            db.projects.push(Project { id, status, color: (id % 8) as u8, ..Default::default() });
                            st.selected = Some(id);
                        }
                    }
                });
            }
        });
    });

    // the lifted card follows the pointer on top of everything
    let (down, ptr) = ui.ctx().input(|i| (i.pointer.primary_down(), i.pointer.interact_pos()));
    if let Some((id, grab, size)) = st.drag {
        let target = ptr.map(|p| p - grab).unwrap_or_default();
        let ghost = anim::pos(ui.ctx(), egui::Id::new("q-ghost"), target, 0.06);
        if down {
            if let Some(p) = db.projects.iter().find(|p| p.id == id) {
                let layer = egui::LayerId::new(egui::Order::Tooltip, egui::Id::new("q-ghost-layer"));
                let pa = ui.ctx().layer_painter(layer);
                let r = Rect::from_min_size(ghost, size).expand(2.0);
                pa.rect_filled(r.translate(vec2(0.0, 10.0)).expand(4.0), cr(14), Color32::from_black_alpha(70));
                paint_card(&pa, r, p, &db.client_name(p.client_id), &db.cur_of(p), true, 1.0, false, false, 1.0);
                ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
            }
        } else {
            st.drag = None;
            st.dropped = Some((id, ghost));
            anim::mark(ui.ctx(), egui::Id::new("q-drop"));
            // do not slide again from the old slot
            anim::reset(ui.ctx(), egui::Id::new(("qcard", id)).with("rel"));
        }
    }

    match card_op {
        Some((id, CardOp::Open)) => st.selected = Some(id),
        Some((id, CardOp::Timer)) => {
            if db.timer.is_some_and(|(pid, _)| pid == id) {
                db.stop_timer();
                crate::overlay::notify(ui.ctx(), ph::STOP, crate::i18n::tr("Timer stopped"));
            } else {
                db.start_timer(id);
                crate::overlay::notify(ui.ctx(), ph::TIMER, crate::i18n::tr("Timer started"));
            }
        }
        Some((id, CardOp::Duplicate)) => {
            if let Some(mut p) = db.projects.iter().find(|p| p.id == id).cloned() {
                p.id = db.id();
                p.title = format!("{} {}", p.title, crate::i18n::tr("copy"));
                st.selected = Some(p.id);
                db.projects.push(p);
            }
        }
        Some((id, CardOp::Delete)) => {
            db.projects.retain(|p| p.id != id);
            if st.selected == Some(id) {
                st.selected = None;
            }
            if db.timer.is_some_and(|(pid, _)| pid == id) {
                db.stop_timer();
            }
            crate::overlay::notify(ui.ctx(), ph::TRASH, crate::i18n::tr("Project deleted · Ctrl+Z brings it back"));
        }
        None => {}
    }

    if let Some((id, status)) = move_to {
        if let Some(p) = db.projects.iter_mut().find(|p| p.id == id) {
            if p.status != status {
                p.status = status;
                if status == Status::Delivered {
                    p.progress = 100;
                }
                crate::overlay::notify(ui.ctx(), ph::KANBAN, crate::i18n::fmt(crate::i18n::tr("Moved to {}"), &[&status.label()]));
            }
        }
    }
}

#[derive(Clone, Copy)]
enum CardOp {
    Open,
    Timer,
    Duplicate,
    Delete,
}

fn dashed_rect(r: Rect, color: Color32) -> Vec<egui::Shape> {
    let pts = [r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom(), r.left_top()];
    egui::Shape::dashed_line(&pts, Stroke::new(1.0, color), 6.0, 5.0)
}

#[allow(clippy::too_many_arguments)]
fn paint_card(pa: &egui::Painter, rect: Rect, p: &Project, client: &str, cur: &str, sel: bool, hover: f32, late: bool, timer: bool, alpha: f32) {
    let a = |c: Color32| dim(c, alpha);
    pa.rect_filled(rect, cr(10), a(BG));
    if hover > 0.01 {
        pa.rect_filled(rect, cr(10), a(dim(RAISED, hover)));
    }
    if sel {
        pa.rect_filled(rect, cr(10), a(RAISED_HI));
    }
    pa.rect_stroke(rect, cr(10), Stroke::new(1.0, if sel { a(dim(accent(), 0.9)) } else { a(HAIR) }), StrokeKind::Inside);
    let c = clip(p.color);
    pa.rect_filled(Rect::from_min_size(pos2(rect.left() + 12.0, rect.top() + 14.0), vec2(8.0, 8.0)), cr(2), a(c));
    let title_clip = pa.with_clip_rect(Rect::from_min_max(rect.min, pos2(rect.right() - 12.0, rect.bottom())).intersect(pa.clip_rect()));
    title_clip.text(pos2(rect.left() + 28.0, rect.top() + 18.0), Align2::LEFT_CENTER, &p.title, fm(14.0), a(TEXT));
    title_clip.text(pos2(rect.left() + 12.0, rect.top() + 40.0), Align2::LEFT_CENTER, format!("{} · {}", client, p.kind.label()), f(12.0), a(TEXT2));
    pa.text(pos2(rect.left() + 12.0, rect.top() + 62.0), Align2::LEFT_CENTER, fmt_date(p.deadline), mono(12.0), a(TEXT));
    pa.text(pos2(rect.left() + 64.0, rect.top() + 62.0), Align2::LEFT_CENTER, days_label(p.deadline), f(12.0), a(if late { NEG } else { MUTED }));
    if p.price > 0.0 {
        let paid = if p.paid { format!(" {}", crate::i18n::tr("paid")) } else { String::new() };
        pa.text(pos2(rect.right() - 12.0, rect.top() + 62.0), Align2::RIGHT_CENTER, format!("{}{}", money(cur, p.price), paid), mono(12.0), a(if p.paid { POS } else { MUTED }));
    }
    let bar = Rect::from_min_size(pos2(rect.left() + 12.0, rect.bottom() - 18.0), vec2(rect.width() - 56.0, 4.0));
    pa.rect_filled(bar, cr(2), a(RAISED_HI));
    let mut fill = bar;
    fill.set_width(bar.width() * p.progress as f32 / 100.0);
    if fill.width() > 0.5 {
        pa.rect_filled(fill, cr(2), a(c));
    }
    pa.text(pos2(rect.right() - 12.0, bar.center().y), Align2::RIGHT_CENTER, format!("{}%", p.progress), mono(11.0), a(MUTED));
    if timer {
        pa.circle_filled(pos2(rect.right() - 16.0, rect.top() + 18.0), 3.5, a(accent()));
    }
}

fn detail(ui: &mut Ui, st: &mut State, db: &mut Db, nav: &mut Nav, id: u64) {
    let monday = db.settings.week_starts_monday;
    let cur = db.settings.currency.clone();
    let tracked = db.tracked_secs(id);
    let running = db.timer.is_some_and(|(p, _)| p == id);
    let clients = db.clients.clone();
    let sb = db.storyboards.iter().find(|s| s.project_id == Some(id)).map(|s| s.id);
    let deck = db.decks.iter().find(|s| s.project_id == Some(id)).map(|s| s.id);
    let board = db.boards.iter().find(|s| s.project_id == Some(id)).map(|s| s.id);
    let todo_count = db.todos.iter().filter(|t| t.project_id == Some(id) && !t.done).count();
    let Some(idx) = db.projects.iter().position(|p| p.id == id) else { return };
    let pcur = db.cur_of(&db.projects[idx]);

    let mut close = false;
    let mut delete = false;
    let mut timer_toggle = false;
    let mut make_sb = false;
    let mut make_deck = false;
    let mut make_board = false;

    panel_frame(20).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.set_min_height(ui.available_height());
        egui::ScrollArea::vertical().id_salt("detail").auto_shrink(false).show(ui, |ui| {
            let p = &mut db.projects[idx];
            ui.horizontal(|ui| {
                ui.label(muted(crate::i18n::tr("Project")));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if icon_button(ui, ph::X, crate::i18n::tr("Close")).clicked() {
                        close = true;
                    }
                });
            });
            ui.add(egui::TextEdit::singleline(&mut p.title).font(fm(20.0)).frame(false).desired_width(f32::INFINITY));
            ui.add_space(8.0);

            // timer
            egui::Frame::NONE.fill(BG).stroke(Stroke::new(1.0, HAIR)).corner_radius(cr(10)).inner_margin(egui::Margin::same(12)).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 2.0;
                        ui.label(muted(crate::i18n::tr("Time tracked")));
                        ui.label(RichText::new(fmt_hours(tracked)).font(mono(16.0)).color(TEXT));
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let label = if running { crate::i18n::tr("Stop") } else { crate::i18n::tr("Start timer") };
                        let icon = if running { ph::STOP } else { ph::PLAY };
                        if ghost_button(ui, icon, label).clicked() {
                            timer_toggle = true;
                        }
                    });
                });
                if p.price > 0.0 && tracked > 600 {
                    ui.label(muted(crate::i18n::fmt(crate::i18n::tr("{} per hour so far"), &[&(money(&pcur, p.price / (tracked as f64 / 3600.0)))])));
                }
            });

            field_label(ui, crate::i18n::tr("Stage"));
            egui::ComboBox::from_id_salt("status").width(ui.available_width()).selected_text(p.status.label()).show_ui(ui, |ui| {
                for s in Status::ALL {
                    ui.selectable_value(&mut p.status, s, s.label());
                }
            });
            if p.status == Status::Delivered && p.progress < 100 {
                p.progress = 100;
            }

            ui.columns(2, |c| {
                field_label(&mut c[0], crate::i18n::tr("Client"));
                let mut cid = p.client_id;
                let w = c[0].available_width();
                egui::ComboBox::from_id_salt("client").width(w).selected_text(clients.iter().find(|x| Some(x.id) == cid).map(|x| x.name.clone()).unwrap_or(crate::i18n::tr("No client").into())).show_ui(&mut c[0], |ui| {
                    ui.selectable_value(&mut cid, None, crate::i18n::tr("No client"));
                    for cl in &clients {
                        ui.selectable_value(&mut cid, Some(cl.id), &cl.name);
                    }
                });
                if cid != p.client_id {
                    p.client_id = cid;
                    if let Some(cl) = clients.iter().find(|x| Some(x.id) == cid) {
                        p.color = cl.color;
                    }
                }
                field_label(&mut c[1], crate::i18n::tr("Type"));
                let w = c[1].available_width();
                egui::ComboBox::from_id_salt("kind").width(w).selected_text(p.kind.label()).show_ui(&mut c[1], |ui| {
                    for k in Kind::ALL {
                        ui.selectable_value(&mut p.kind, k, k.label());
                    }
                });
            });

            ui.columns(2, |c| {
                field_label(&mut c[0], crate::i18n::tr("Start"));
                date_field(&mut c[0], "start", &mut p.start, monday);
                field_label(&mut c[1], crate::i18n::tr("Deadline"));
                date_field(&mut c[1], "deadline", &mut p.deadline, monday);
            });
            if p.deadline < p.start {
                p.deadline = p.start;
            }

            field_label(ui, crate::i18n::tr("Progress"));
            ui.horizontal(|ui| {
                ui.spacing_mut().slider_width = ui.available_width() - 64.0;
                ui.add(egui::Slider::new(&mut p.progress, 0..=100).suffix("%"));
            });

            // price on its own row so the amount never gets squeezed
            field_label(ui, crate::i18n::tr("Price"));
            ui.horizontal(|ui| {
                let mut sym: &'static str = if p.currency.is_empty() { if cur == "$" { "$" } else { "฿" } } else if p.currency == "$" { "$" } else { "฿" };
                if segmented(ui, &mut sym, &[("฿", "฿ THB"), ("$", "$ USD")]) {
                    p.currency = sym.to_string();
                }
                let w = (ui.available_width() - 4.0).max(80.0);
                ui.add_sized(vec2(w, 32.0), egui::DragValue::new(&mut p.price).speed(if sym == "฿" { 100.0 } else { 10.0 }).range(0.0..=100_000_000.0).prefix(format!("{sym} ")).max_decimals(2));
            });
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                let mut paid = p.paid;
                if ui.checkbox(&mut paid, crate::i18n::tr("Paid")).changed() {
                    p.paid = paid;
                    p.paid_on = if paid { Some(today()) } else { None };
                }
                if p.paid {
                    if let Some(mut d) = p.paid_on {
                        ui.label(muted(crate::i18n::tr("on")));
                        if date_field(ui, "paid_on", &mut d, monday) {
                            p.paid_on = Some(d);
                        }
                    }
                }
            });

            field_label(ui, crate::i18n::tr("Song"));
            text_field(ui, &mut p.song, crate::i18n::tr("Song title"));
            ui.columns(2, |c| {
                field_label(&mut c[0], crate::i18n::tr("Song length"));
                let w = c[0].available_width();
                c[0].add_sized(
                    vec2(w, 32.0),
                    egui::DragValue::new(&mut p.length_sec)
                        .range(0..=3600)
                        .custom_formatter(|v, _| {
                            let v = v as u32;
                            format!("{}:{:02}", v / 60, v % 60)
                        })
                        // type 3:30 or 210
                        .custom_parser(|t| {
                            let t = t.trim();
                            match t.split_once(':') {
                                Some((m, s)) => Some(m.trim().parse::<f64>().ok()? * 60.0 + s.trim().parse::<f64>().ok()?),
                                None => t.parse::<f64>().ok(),
                            }
                        }),
                )
                .on_hover_text(crate::i18n::tr("Minutes:seconds, for example 3:30"));
                field_label(&mut c[1], crate::i18n::tr("Revisions used"));
                let w = c[1].available_width();
                c[1].add_sized(vec2(w, 32.0), egui::DragValue::new(&mut p.revisions).range(0..=99));
            });
            field_label(ui, crate::i18n::tr("Color"));
            clip_picker(ui, &mut p.color);

            field_label(ui, crate::i18n::tr("Project folder"));
            ui.horizontal(|ui| {
                ui.add(egui::TextEdit::singleline(&mut p.folder).hint_text("D:\\Projects\\...").desired_width(ui.available_width() - 80.0).margin(vec2(8.0, 6.0)));
                if icon_button(ui, ph::FOLDER_OPEN, crate::i18n::tr("Choose folder")).clicked() {
                    if let Some(dir) = rfd::FileDialog::new().pick_folder() {
                        p.folder = dir.display().to_string();
                    }
                }
                if icon_button(ui, ph::ARROW_RIGHT, crate::i18n::tr("Open in Explorer")).clicked() {
                    open_target(&p.folder);
                }
            });

            field_label(ui, crate::i18n::tr("Notes"));
            text_area(ui, &mut p.notes, crate::i18n::tr("Brief, references, feedback from the client"), 5);

            ui.add_space(12.0);
            hairline_h(ui);
            ui.add_space(12.0);
            ui.label(RichText::new(crate::i18n::tr("Linked work")).font(fm(14.0)));
            ui.add_space(4.0);
            let row = |ui: &mut Ui, icon: &str, label: &str, exists: bool| -> bool {
                let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 34.0), Sense::click());
                if resp.hovered() {
                    ui.painter().rect_filled(r, cr(8), RAISED);
                }
                ui.painter().text(pos2(r.left() + 18.0, r.center().y), Align2::CENTER_CENTER, icon, f(16.0), MUTED);
                ui.painter().text(pos2(r.left() + 36.0, r.center().y), Align2::LEFT_CENTER, label, f(14.0), TEXT);
                ui.painter().text(pos2(r.right() - 8.0, r.center().y), Align2::RIGHT_CENTER, if exists { crate::i18n::tr("Open") } else { crate::i18n::tr("Create") }, f(12.0), TEXT2);
                resp.clicked()
            };
            if row(ui, ph::FILM_STRIP, crate::i18n::tr("Storyboard"), sb.is_some()) {
                make_sb = true;
            }
            if row(ui, ph::PRESENTATION, crate::i18n::tr("Design deck"), deck.is_some()) {
                make_deck = true;
            }
            if row(ui, ph::LIGHTBULB, crate::i18n::tr("Idea board"), board.is_some()) {
                make_board = true;
            }
            if todo_count > 0 {
                ui.label(muted(format!("{todo_count} open tasks linked to this project")));
            }

            ui.add_space(16.0);
            if !st.confirm_delete {
                if ui.add(egui::Button::new(RichText::new(format!("{}  {}", ph::TRASH, crate::i18n::tr("Delete project"))).color(TEXT2)).frame(false)).clicked() {
                    st.confirm_delete = true;
                }
            } else {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(crate::i18n::tr("Delete for good?")).color(NEG));
                    if ui.button(crate::i18n::tr("Delete")).clicked() {
                        delete = true;
                    }
                    if ui.button(crate::i18n::tr("Keep")).clicked() {
                        st.confirm_delete = false;
                    }
                });
            }
        });
    });

    if timer_toggle {
        if running {
            db.stop_timer();
        } else {
            db.start_timer(id);
        }
    }
    let title = db.projects[idx].title.clone();
    if make_sb {
        let sid = sb.unwrap_or_else(|| {
            let sid = db.id();
            let fps = db.settings.default_fps;
            db.storyboards.push(crate::data::Storyboard { id: sid, name: format!("{title} — boards"), project_id: Some(id), fps, ..Default::default() });
            sid
        });
        nav.open_storyboard = Some(sid);
    }
    if make_deck {
        let did = deck.unwrap_or_else(|| crate::pages::design::new_deck(db, &format!("{title} — deck"), Some(id)));
        nav.open_deck = Some(did);
    }
    if make_board {
        let bid = board.unwrap_or_else(|| {
            let bid = db.id();
            db.boards.push(crate::data::IdeaBoard { id: bid, name: format!("{title} — ideas"), project_id: Some(id), ..Default::default() });
            bid
        });
        nav.open_board = Some(bid);
    }
    if close {
        st.selected = None;
    }
    if delete {
        if db.timer.is_some_and(|(p, _)| p == id) {
            db.stop_timer();
        }
        db.projects.retain(|p| p.id != id);
        for t in db.todos.iter_mut().filter(|t| t.project_id == Some(id)) {
            t.project_id = None;
        }
        st.selected = None;
        st.confirm_delete = false;
    }
}
