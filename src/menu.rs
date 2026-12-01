//! Right-click menus that work the same on every page.
//!
//! A page calls [`context`] with the rect of the thing under the pointer. When several
//! rects contain the click (a sticky on the board, a row in a list), the smallest one wins,
//! so the menu is always about the most specific thing. The menu fades in where you clicked
//! and closes on any click, Escape, or once an item ran.

use crate::anim;
use crate::theme::*;
use eframe::egui::{self, Align2, Id, Pos2, Rect, Sense, Ui, pos2, vec2};

#[derive(Clone, Copy)]
struct Open {
    id: Id,
    at: Pos2,
    area: f32,
    frame: u64,
}

fn key() -> Id {
    Id::new("context-menu")
}

/// Offer a right-click menu for `rect`. `id` names the thing; `add` fills the menu.
/// Menu items return true when picked, which closes the menu.
pub fn context(ui: &Ui, rect: Rect, id: impl std::hash::Hash, add: impl FnOnce(&mut Ui)) {
    let ctx = ui.ctx().clone();
    let id = Id::new(("ctx", id));
    let frame = ctx.cumulative_pass_nr();
    let (sec, pos) = ctx.input(|i| (i.pointer.secondary_clicked(), i.pointer.interact_pos()));
    if sec {
        if let Some(p) = pos {
            let visible = rect.contains(p) && ui.clip_rect().contains(p) && ctx.layer_id_at(p).is_none_or(|l| l == ui.layer_id());
            if visible {
                let area = rect.area();
                let prev: Option<Open> = ctx.data(|d| d.get_temp(key()));
                let take = match prev {
                    Some(o) if o.frame == frame => area <= o.area,
                    _ => true,
                };
                if take {
                    ctx.data_mut(|d| d.insert_temp(key(), Open { id, at: p, area, frame }));
                    anim::mark(&ctx, key().with("t"));
                }
            }
        }
    }
    let Some(open) = ctx.data(|d| d.get_temp::<Open>(key())) else { return };
    if open.id != id {
        return;
    }
    let k = anim::from_mark(&ctx, key().with("t"), anim::FAST).unwrap_or(1.0);
    let mut picked = false;
    let resp = egui::Area::new(key().with("area"))
        .order(egui::Order::Foreground)
        .fixed_pos(open.at + vec2(2.0, 2.0 + (1.0 - k) * 4.0))
        .constrain(true)
        .show(&ctx, |ui| {
            ui.multiply_opacity(k);
            egui::Frame::popup(ui.style()).inner_margin(egui::Margin::same(4)).show(ui, |ui| {
                ui.set_width(224.0);
                ui.spacing_mut().item_spacing.y = 0.0;
                ui.data_mut(|d| d.insert_temp(Id::new("menu-picked"), false));
                add(ui);
                picked = ui.data(|d| d.get_temp(Id::new("menu-picked"))).unwrap_or(false);
            });
        });
    let (click, esc) = ctx.input(|i| (i.pointer.any_click(), i.key_pressed(egui::Key::Escape)));
    let fresh = open.frame == frame;
    let outside = click && !fresh && !resp.response.contains_pointer();
    if picked || esc || outside {
        ctx.data_mut(|d| d.remove::<Open>(key()));
    }
}

/// One row in a context menu. Returns true when picked.
pub fn item(ui: &mut Ui, icon: &str, label: &str) -> bool {
    row(ui, icon, label, TEXT, None)
}

/// A row with a shortcut hint on the right.
pub fn item_key(ui: &mut Ui, icon: &str, label: &str, keys: &str) -> bool {
    row(ui, icon, label, TEXT, Some(keys))
}

/// A row that removes something.
pub fn danger(ui: &mut Ui, icon: &str, label: &str) -> bool {
    row(ui, icon, label, NEG, None)
}

fn row(ui: &mut Ui, icon: &str, label: &str, color: egui::Color32, keys: Option<&str>) -> bool {
    let w = ui.available_width();
    let (r, resp) = ui.allocate_exact_size(vec2(w, 32.0), Sense::click());
    let h = anim::flag(ui.ctx(), resp.id, resp.hovered(), anim::FAST);
    if h > 0.01 {
        ui.painter().rect_filled(r, cr(6), dim(RAISED_HI, h));
    }
    let icon_col = if color == TEXT { TEXT2 } else { color };
    ui.painter().text(pos2(r.left() + 18.0, r.center().y), Align2::CENTER_CENTER, icon, f(16.0), icon_col);
    ui.painter().text(pos2(r.left() + 36.0, r.center().y), Align2::LEFT_CENTER, label, f(13.0), color);
    if let Some(k) = keys {
        ui.painter().text(pos2(r.right() - 10.0, r.center().y), Align2::RIGHT_CENTER, k, mono(11.0), MUTED);
    }
    if resp.clicked() {
        picked(ui);
        return true;
    }
    false
}

/// Mark the menu as used so it closes after this frame (for custom rows like swatches).
pub fn picked(ui: &Ui) {
    ui.data_mut(|d| d.insert_temp(Id::new("menu-picked"), true));
}

pub fn separator(ui: &mut Ui) {
    let w = ui.available_width();
    let (r, _) = ui.allocate_exact_size(vec2(w, 9.0), Sense::hover());
    ui.painter().line_segment([pos2(r.left() + 8.0, r.center().y), pos2(r.right() - 8.0, r.center().y)], egui::Stroke::new(1.0, HAIR_STRONG));
}

/// A small muted heading inside a menu.
pub fn heading(ui: &mut Ui, text: &str) {
    let w = ui.available_width();
    let (r, _) = ui.allocate_exact_size(vec2(w, 24.0), Sense::hover());
    ui.painter().text(pos2(r.left() + 10.0, r.center().y + 2.0), Align2::LEFT_CENTER, text, f(11.0), MUTED);
}

/// A row of color dots; returns the index picked.
pub fn swatches(ui: &mut Ui, current: u8) -> Option<u8> {
    let mut out = None;
    ui.horizontal(|ui| {
        ui.add_space(8.0);
        ui.spacing_mut().item_spacing.x = 2.0;
        for (i, c) in CLIP.iter().enumerate() {
            let (r, resp) = ui.allocate_exact_size(vec2(22.0, 28.0), Sense::click());
            ui.painter().circle_filled(r.center(), 7.0, *c);
            if i as u8 == current {
                ui.painter().circle_stroke(r.center(), 9.5, egui::Stroke::new(1.5, TEXT));
            } else if resp.hovered() {
                ui.painter().circle_stroke(r.center(), 9.5, egui::Stroke::new(1.0, TEXT2));
            }
            if resp.clicked() {
                out = Some(i as u8);
            }
        }
    });
    if out.is_some() {
        picked(ui);
    }
    out
}

/// True while any context menu is showing; canvases use it to ignore clicks meant for the menu.
pub fn is_open(ctx: &egui::Context) -> bool {
    ctx.data(|d| d.get_temp::<Open>(key())).is_some()
}
