//! Project gallery shared by Storyboard, Design and Idea board:
//! a row of starting points, then every file as a card with a live preview,
//! what it belongs to, when it changed, and a menu to rename, link, duplicate or delete.

use crate::anim;
use crate::data::Db;
use crate::i18n::{ago, fmt, tr};
use crate::theme::*;
use eframe::egui::{self, Align2, Color32, Rect, RichText, Sense, Stroke, StrokeKind, Ui, pos2, vec2};
use egui_phosphor::regular as ph;

pub struct Card {
    pub id: u64,
    pub title: String,
    pub project: Option<u64>,
    pub updated: i64,
    pub meta: String,
}

pub struct Template {
    pub key: &'static str,
    pub label: &'static str,
    pub icon: &'static str,
    pub color: Color32,
}

pub enum Action {
    Open(u64),
    New(&'static str),
    Rename(u64, String),
    Link(u64, Option<u64>),
    Duplicate(u64),
    Delete(u64),
}

#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub enum Sort {
    #[default]
    Recent,
    Name,
}

#[derive(Default)]
pub struct Gallery {
    search: String,
    sort: Sort,
    project: Option<u64>,
    renaming: Option<(u64, String)>,
    confirm_delete: Option<u64>,
}

#[allow(clippy::too_many_arguments)]
pub fn show(
    ui: &mut Ui,
    g: &mut Gallery,
    db: &Db,
    kind_label: &'static str,
    kind_icon: &'static str,
    title: &'static str,
    templates: &[Template],
    cards: &[Card],
    mut thumb: impl FnMut(&mut Ui, Rect, u64),
) -> Vec<Action> {
    let mut out = vec![];
    let full = ui.available_rect_before_wrap();
    let mut inner = ui.new_child(egui::UiBuilder::new().max_rect(full.shrink2(vec2(32.0, 28.0))).layout(egui::Layout::top_down(egui::Align::Min)));
    let ui = &mut inner;
    let enter = anim::since(ui.ctx(), ui.id().with(("gallery-enter", title)), 0, 0.0, anim::SLOW);

    page_header(ui, &fmt(tr(if cards.len() == 1 { "{} file" } else { "{} files" }), &[&cards.len()]), tr(title), |ui| {
        if primary_button(ui, ph::PLUS, tr("New")).clicked() {
            out.push(Action::New(templates.first().map(|t| t.key).unwrap_or("blank")));
        }
    });

    egui::ScrollArea::vertical().id_salt(("gallery", title)).auto_shrink(false).show(ui, |ui| {
        // starting points
        ui.label(RichText::new(tr("Start something new")).font(fm(15.0)).color(TEXT));
        ui.add_space(12.0);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(12.0, 12.0);
            for (i, t) in templates.iter().enumerate() {
                let (r, resp) = ui.allocate_exact_size(vec2(132.0, 112.0), Sense::click());
                let lift = anim::flag(ui.ctx(), resp.id, resp.hovered(), anim::FAST);
                let a = anim::since(ui.ctx(), ui.id().with(("tpl", title)), 0, i as f32 * 0.04, anim::MED);
                let r = r.translate(vec2(0.0, -2.0 * lift + (1.0 - a) * 8.0));
                let pa = ui.painter();
                let alpha = a;
                pa.rect_filled(r, cr(12), dim(if resp.hovered() { RAISED } else { CARD }, alpha));
                pa.rect_stroke(r, cr(12), Stroke::new(1.0, dim(HAIR, alpha)), StrokeKind::Inside);
                let tile = Rect::from_center_size(pos2(r.center().x, r.top() + 40.0), vec2(48.0, 48.0));
                pa.rect_filled(tile, cr(12), dim(dim(t.color, 0.22), alpha));
                pa.text(tile.center(), Align2::CENTER_CENTER, t.icon, f(24.0), dim(t.color, alpha));
                pa.text(pos2(r.center().x, r.bottom() - 22.0), Align2::CENTER_CENTER, tr(t.label), f(13.0), dim(TEXT, alpha));
                if resp.clicked() {
                    out.push(Action::New(t.key));
                }
            }
        });
        ui.add_space(32.0);

        // files
        ui.horizontal(|ui| {
            ui.label(RichText::new(tr("Your files")).font(fm(15.0)).color(TEXT));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                segmented(ui, &mut g.sort, &[(Sort::Recent, tr("Recent")), (Sort::Name, tr("Name"))]);
                ui.add_space(8.0);
                let current = db.project(g.project).map(|p| p.title.clone()).unwrap_or_else(|| tr("All projects").to_string());
                egui::ComboBox::from_id_salt(("gal-proj", title)).width(180.0).selected_text(current).show_ui(ui, |ui| {
                    ui.selectable_value(&mut g.project, None, tr("All projects"));
                    for p in &db.projects {
                        ui.selectable_value(&mut g.project, Some(p.id), &p.title);
                    }
                });
                ui.add_space(8.0);
                ui.add_sized(vec2(200.0, 32.0), egui::TextEdit::singleline(&mut g.search).hint_text(format!("{}  {}", ph::MAGNIFYING_GLASS, tr("Search"))).margin(vec2(10.0, 7.0)));
            });
        });
        ui.add_space(12.0);

        let q = g.search.to_lowercase();
        let mut list: Vec<&Card> = cards.iter().filter(|c| (q.is_empty() || c.title.to_lowercase().contains(&q)) && (g.project.is_none() || c.project == g.project)).collect();
        match g.sort {
            Sort::Recent => list.sort_by_key(|c| std::cmp::Reverse(c.updated)),
            Sort::Name => list.sort_by_key(|c| c.title.to_lowercase()),
        }
        if list.is_empty() {
            ui.add_space(24.0);
            ui.label(label2(if cards.is_empty() { tr("Nothing here yet. Pick a starting point above.") } else { tr("No files match") }));
        }

        let gap = 20.0;
        let avail = ui.available_width();
        let cols = ((avail + gap) / (248.0 + gap)).floor().max(1.0) as usize;
        let cw = ((avail - gap * (cols as f32 - 1.0)) / cols as f32).floor();
        let th = cw * 9.0 / 16.0;
        let ch = th + 76.0;
        for (row_i, row) in list.chunks(cols).enumerate() {
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                for (col_i, c) in row.iter().enumerate() {
                    let idx = row_i * cols + col_i;
                    let (slot, resp) = ui.allocate_exact_size(vec2(cw, ch), Sense::click());
                    let a = anim::since(ui.ctx(), ui.id().with(("card-in", title)), 0, (idx.min(8)) as f32 * 0.04, anim::MED) * enter.max(0.0001).min(1.0).max(0.0);
                    let lift = anim::flag(ui.ctx(), resp.id, resp.hovered(), anim::FAST);
                    let r = slot.translate(vec2(0.0, (1.0 - a) * 10.0 - 3.0 * lift));
                    let thumb_r = Rect::from_min_size(r.min, vec2(cw, th));
                    {
                        let pa = ui.painter();
                        pa.rect_filled(thumb_r, cr(12), RAISED);
                    }
                    let mut tu = ui.new_child(egui::UiBuilder::new().max_rect(thumb_r));
                    tu.set_opacity(a);
                    tu.set_clip_rect(thumb_r.intersect(ui.clip_rect()));
                    thumb(&mut tu, thumb_r.shrink(1.0), c.id);
                    let pa = ui.painter();
                    pa.rect_stroke(thumb_r, cr(12), Stroke::new(1.0, if resp.hovered() { HAIR_STRONG } else { HAIR }), StrokeKind::Inside);
                    if lift > 0.01 {
                        pa.rect_stroke(thumb_r.expand(2.0), cr(14), Stroke::new(1.5, dim(accent(), lift * 0.8)), StrokeKind::Outside);
                    }
                    let tclip = pa.with_clip_rect(Rect::from_min_max(pos2(r.left(), thumb_r.bottom()), pos2(r.right() - 36.0, r.bottom())));
                    tclip.text(pos2(r.left() + 2.0, thumb_r.bottom() + 20.0), Align2::LEFT_CENTER, &c.title, fm(14.0), dim(TEXT, a));
                    let proj = db.project(c.project).map(|p| p.title.clone());
                    tclip.text(
                        pos2(r.left() + 2.0, thumb_r.bottom() + 42.0),
                        Align2::LEFT_CENTER,
                        format!("{}  {} · {}", kind_icon, tr(kind_label), fmt(tr("Edited {}"), &[&ago(c.updated)])),
                        f(12.0),
                        dim(MUTED, a),
                    );
                    tclip.text(
                        pos2(r.left() + 2.0, thumb_r.bottom() + 60.0),
                        Align2::LEFT_CENTER,
                        match &proj {
                            Some(p) => format!("{} · {}", p, c.meta),
                            None => c.meta.clone(),
                        },
                        f(12.0),
                        dim(TEXT2, a),
                    );
                    if resp.clicked() {
                        out.push(Action::Open(c.id));
                    }
                    crate::menu::context(ui, r, ("gallery-card", c.id), |m| {
                        if crate::menu::item(m, ph::ARROW_SQUARE_OUT, tr("Open")) {
                            out.push(Action::Open(c.id));
                        }
                        if crate::menu::item(m, ph::COPY, tr("Duplicate")) {
                            out.push(Action::Duplicate(c.id));
                        }
                        if c.project.is_some() && crate::menu::item(m, ph::LINK_BREAK, tr("Unlink from project")) {
                            out.push(Action::Link(c.id, None));
                        }
                        crate::menu::separator(m);
                        if crate::menu::danger(m, ph::TRASH, tr("Delete")) {
                            out.push(Action::Delete(c.id));
                            crate::overlay::notify(m.ctx(), ph::TRASH, tr("Deleted. Ctrl+Z brings it back"));
                        }
                    });

                    // the menu
                    let mr = Rect::from_min_size(pos2(r.right() - 34.0, thumb_r.bottom() + 8.0), vec2(32.0, 28.0));
                    let mut mu = ui.new_child(egui::UiBuilder::new().max_rect(mr));
                    mu.menu_button(RichText::new(ph::DOTS_THREE).font(f(18.0)).color(TEXT2), |ui| {
                        ui.set_min_width(220.0);
                        ui.label(muted(tr("Name")));
                        let entry = g.renaming.get_or_insert_with(|| (c.id, c.title.clone()));
                        if entry.0 != c.id {
                            *entry = (c.id, c.title.clone());
                        }
                        let r = ui.text_edit_singleline(&mut entry.1);
                        if r.lost_focus() || r.changed() {
                            out.push(Action::Rename(c.id, entry.1.clone()));
                        }
                        ui.add_space(4.0);
                        ui.menu_button(tr("Link to project"), |ui| {
                            if ui.selectable_label(c.project.is_none(), tr("No project")).clicked() {
                                out.push(Action::Link(c.id, None));
                                ui.close_menu();
                            }
                            for p in &db.projects {
                                if ui.selectable_label(c.project == Some(p.id), &p.title).clicked() {
                                    out.push(Action::Link(c.id, Some(p.id)));
                                    ui.close_menu();
                                }
                            }
                        });
                        if ui.button(tr("Open")).clicked() {
                            out.push(Action::Open(c.id));
                            ui.close_menu();
                        }
                        if ui.button(tr("Duplicate")).clicked() {
                            out.push(Action::Duplicate(c.id));
                            ui.close_menu();
                        }
                        ui.separator();
                        if g.confirm_delete == Some(c.id) {
                            if ui.button(RichText::new(tr("Click again to delete")).color(NEG)).clicked() {
                                out.push(Action::Delete(c.id));
                                g.confirm_delete = None;
                                ui.close_menu();
                            }
                        } else if ui.button(tr("Delete")).clicked() {
                            g.confirm_delete = Some(c.id);
                        }
                    });
                }
            });
            ui.add_space(20.0);
        }
        ui.add_space(24.0);
    });
    out
}

/// Back link shown in an editor's top bar.
pub fn back_button(ui: &mut Ui, label: &'static str) -> bool {
    let text = format!("{}  {}", ph::CARET_LEFT, tr(label));
    ui.add(egui::Button::new(RichText::new(text).color(TEXT2)).frame(false)).clicked()
}

/// "Share" in an editor's top bar. Shows who it is shared with once it is shared.
pub fn share_button(ui: &mut Ui, cloud: Option<&crate::data::CloudRef>) -> egui::Response {
    let label = match cloud {
        Some(c) if c.role == "view" => format!("{}  {}", ph::EYE, tr("View only")),
        Some(c) if c.role != "owner" => format!("{}  {}", ph::USERS, fmt(tr("Shared by {}"), &[&c.owner_name])),
        Some(c) => format!("{}  {}", ph::USERS, fmt(tr("Shared · {}"), &[&(c.members + 1)])),
        None => format!("{}  {}", ph::USER_PLUS, tr("Share")),
    };
    let on = cloud.is_some();
    let b = egui::Button::new(RichText::new(label).font(f(13.0)).color(if on { TEXT } else { TEXT2 })).fill(if on { RAISED_HI } else { RAISED });
    ui.add(b).on_hover_text(tr("Share with people by email"))
}

/// Opens the brief next to the board or design. Shows a dot once something is filled in.
pub fn brief_button(ui: &mut Ui, brief: &[crate::data::BriefField]) -> egui::Response {
    let filled = brief.iter().any(|f| !f.value.trim().is_empty());
    let b = egui::Button::new(RichText::new(format!("{}  {}", ph::CLIPBOARD_TEXT, tr("Brief"))).font(f(13.0)).color(if filled { TEXT } else { TEXT2 })).fill(RAISED);
    let r = ui.add(b).on_hover_text(tr("What the client wants. Guests on the link can fill it in."));
    if filled {
        ui.painter().circle_filled(r.rect.right_top() + egui::vec2(-5.0, 5.0), 3.5, crate::theme::accent());
    }
    r
}

/// Card meta with who it is shared with.
pub fn with_share(meta: String, cloud: Option<&crate::data::CloudRef>) -> String {
    match cloud {
        Some(c) if c.role != "owner" => format!("{meta} · {}", fmt(tr("Shared by {}"), &[&c.owner_name])),
        Some(c) => format!("{meta} · {}", fmt(tr("Shared with {}"), &[&c.members])),
        None => meta,
    }
}
