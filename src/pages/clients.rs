//! Clients: who you work for, how to reach them, and what you have made together.

use crate::Nav;
use crate::data::{Client, Db, Status, fmt_date};
use crate::theme::*;
use crate::widgets::open_target;
use eframe::egui::{self, Align2, Rect, RichText, Sense, Ui, pos2, vec2};
use egui_phosphor::regular as ph;

#[derive(Default)]
pub struct State {
    pub selected: Option<u64>,
    search: String,
    confirm_delete: bool,
}

/// Round profile picture, or initials on the client's color.
pub fn client_avatar(ui: &Ui, media: &mut crate::media::Media, center: egui::Pos2, radius: f32, c: &Client) {
    if let Some(tex) = c.avatar.as_ref().and_then(|n| media.texture(ui.ctx(), n)) {
        let r = egui::Rect::from_center_size(center, vec2(radius * 2.0, radius * 2.0));
        let (dst, uv) = crate::media::fit_rect(r, tex.size_vec2(), true);
        ui.painter().add(egui::Shape::Rect(egui::epaint::RectShape::filled(dst, egui::CornerRadius::same(radius.min(255.0) as u8), egui::Color32::WHITE).with_texture(tex.id(), uv)));
    } else {
        avatar(ui.painter(), center, radius, &c.name, clip(c.color));
    }
}

pub fn show(ui: &mut Ui, st: &mut State, db: &mut Db, media: &mut crate::media::Media, nav: &mut Nav) {
    let cur = db.settings.currency.clone();
    page_header(ui, &crate::i18n::fmt(crate::i18n::tr("{} clients"), &[&(db.clients.len())]), crate::i18n::tr("Clients"), |ui| {
        if primary_button(ui, ph::PLUS, crate::i18n::tr("New client")).clicked() {
            let id = db.id();
            db.clients.push(Client { id, name: crate::i18n::tr("New client").into(), color: (id % 8) as u8, ..Default::default() });
            st.selected = Some(id);
        }
    });
    if st.selected.is_none_or(|id| !db.clients.iter().any(|c| c.id == id)) {
        st.selected = db.clients.first().map(|c| c.id);
    }

    let avail = ui.available_rect_before_wrap();
    let list_w = 320.0;
    let lr = Rect::from_min_size(avail.min, vec2(list_w, avail.height()));
    let dr = Rect::from_min_max(pos2(avail.left() + list_w + 16.0, avail.top()), pos2(avail.right().min(avail.left() + list_w + 16.0 + 900.0), avail.bottom()));

    // list
    let mut client_op: Option<(u64, u8)> = None;
    let mut lui = ui.new_child(egui::UiBuilder::new().max_rect(lr));
    panel_frame(8).show(&mut lui, |ui| {
        ui.set_width(list_w - 16.0);
        ui.set_min_height(lr.height() - 16.0);
        ui.add(egui::TextEdit::singleline(&mut st.search).hint_text(format!("{}  {}", ph::MAGNIFYING_GLASS, crate::i18n::tr("Search"))).desired_width(f32::INFINITY).margin(vec2(10.0, 8.0)));
        ui.add_space(4.0);
        let q = st.search.to_lowercase();
        egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            for c in db.clients.iter().filter(|c| q.is_empty() || c.name.to_lowercase().contains(&q) || c.agency.to_lowercase().contains(&q)) {
                let n_active = db.projects.iter().filter(|p| p.client_id == Some(c.id) && p.status.active()).count();
                let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 52.0), Sense::click());
                let sel = st.selected == Some(c.id);
                if sel {
                    ui.painter().rect_filled(r, cr(8), RAISED);
                } else if resp.hovered() {
                    ui.painter().rect_filled(r, cr(8), BG);
                }
                client_avatar(ui, media, pos2(r.left() + 26.0, r.center().y), 16.0, c);
                ui.painter().text(pos2(r.left() + 52.0, r.top() + 17.0), Align2::LEFT_CENTER, &c.name, f(14.0), TEXT);
                ui.painter().text(pos2(r.left() + 52.0, r.top() + 35.0), Align2::LEFT_CENTER, if c.agency.is_empty() { crate::i18n::tr("Indie") } else { &c.agency }, f(12.0), MUTED);
                if n_active > 0 {
                    ui.painter().text(pos2(r.right() - 12.0, r.center().y), Align2::RIGHT_CENTER, crate::i18n::fmt(crate::i18n::tr("{} active"), &[&n_active]), f(12.0), TEXT2);
                }
                if resp.clicked() {
                    st.selected = Some(c.id);
                    st.confirm_delete = false;
                }
                let cid = c.id;
                crate::menu::context(ui, r, ("client-row", cid), |m| {
                    if crate::menu::item(m, ph::USER, crate::i18n::tr("Open")) {
                        client_op = Some((cid, 0));
                    }
                    if crate::menu::item(m, ph::PLUS, crate::i18n::tr("New project")) {
                        client_op = Some((cid, 1));
                    }
                    crate::menu::separator(m);
                    if crate::menu::danger(m, ph::TRASH, crate::i18n::tr("Delete client")) {
                        client_op = Some((cid, 2));
                    }
                });
            }
        });
    });
    match client_op {
        Some((cid, 0)) => st.selected = Some(cid),
        Some((cid, 1)) => {
            let pid = db.id();
            let color = db.clients.iter().find(|c| c.id == cid).map(|c| c.color).unwrap_or(0);
            db.projects.push(crate::data::Project { id: pid, client_id: Some(cid), color, ..Default::default() });
            nav.open_project = Some(pid);
        }
        Some((cid, _)) => {
            db.clients.retain(|c| c.id != cid);
            for p in db.projects.iter_mut().filter(|p| p.client_id == Some(cid)) {
                p.client_id = None;
            }
            if st.selected == Some(cid) {
                st.selected = None;
            }
            crate::overlay::notify(ui.ctx(), ph::TRASH, crate::i18n::tr("Client deleted · Ctrl+Z brings it back"));
        }
        None => {}
    }

    // detail
    let Some(id) = st.selected else {
        ui.allocate_rect(avail, Sense::hover());
        return;
    };
    let projects: Vec<_> = db.projects.iter().filter(|p| p.client_id == Some(id)).cloned().collect();
    let earned: f64 = projects.iter().filter(|p| p.paid).map(|p| db.price_main(p)).sum();
    let owed: f64 = projects.iter().filter(|p| !p.paid && p.status != Status::Inquiry).map(|p| db.price_main(p)).sum();
    let mut delete = false;

    let mut dui = ui.new_child(egui::UiBuilder::new().max_rect(dr));
    egui::ScrollArea::vertical().id_salt("client-detail").auto_shrink(false).show(&mut dui, |ui| {
        let Some(c) = db.clients.iter_mut().find(|c| c.id == id) else { return };
        panel_frame(24).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                // click the picture to change it
                let (r, resp) = ui.allocate_exact_size(vec2(64.0, 64.0), Sense::click());
                client_avatar(ui, media, r.center(), 32.0, c);
                let hover = crate::anim::flag(ui.ctx(), resp.id, resp.hovered(), crate::anim::FAST);
                if hover > 0.01 {
                    ui.painter().circle_filled(r.center(), 32.0, egui::Color32::from_black_alpha((140.0 * hover) as u8));
                    ui.painter().text(r.center(), egui::Align2::CENTER_CENTER, ph::CAMERA, f(20.0), dim(TEXT, hover));
                }
                let resp = resp.on_hover_text(crate::i18n::tr("Change profile picture"));
                let popup = ui.make_persistent_id(("avatar-menu", c.id));
                if resp.clicked() {
                    ui.memory_mut(|m| m.toggle_popup(popup));
                }
                egui::popup::popup_below_widget(ui, popup, &resp, egui::PopupCloseBehavior::CloseOnClick, |ui| {
                    ui.set_min_width(200.0);
                    if ui.button(format!("{}  {}", ph::IMAGE, crate::i18n::tr("Choose a picture"))).clicked() {
                        if let Some(p) = rfd::FileDialog::new().add_filter(crate::i18n::tr("Images"), &["png", "jpg", "jpeg", "webp", "gif", "bmp"]).pick_file() {
                            if let Some(n) = media.import(&p) {
                                c.avatar = Some(n);
                            }
                        }
                    }
                    if ui.button(format!("{}  {}", ph::CLIPBOARD, crate::i18n::tr("Paste from clipboard"))).clicked() {
                        if let Some(crate::clip::Pasted::Image(n)) = crate::clip::read() {
                            c.avatar = Some(n);
                        }
                    }
                    if c.avatar.is_some() && ui.button(format!("{}  {}", ph::TRASH, crate::i18n::tr("Remove picture"))).clicked() {
                        c.avatar = None;
                    }
                });
                ui.vertical(|ui| {
                    ui.add(egui::TextEdit::singleline(&mut c.name).font(f(24.0)).frame(false).desired_width(400.0));
                    ui.add(egui::TextEdit::singleline(&mut c.agency).hint_text(crate::i18n::tr("Agency or Indie")).frame(false).text_color(TEXT2).desired_width(400.0));
                });
            });
            ui.add_space(16.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 40.0;
                for (label, value) in [(crate::i18n::tr("Projects"), projects.len().to_string()), (crate::i18n::tr("Paid"), money(&cur, earned)), (crate::i18n::tr("Outstanding"), money(&cur, owed))] {
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 2.0;
                        ui.label(muted(label));
                        ui.label(RichText::new(value).font(fm(22.0)));
                    });
                }
            });
        });
        ui.add_space(16.0);
        panel_frame(24).show(ui, |ui| {
            ui.set_width(ui.available_width());
            section_title(ui, crate::i18n::tr("Contact"));
            ui.add_space(4.0);
            let link_row = |ui: &mut Ui, label: &str, value: &mut String, hint: &str, url: Option<String>| {
                field_label(ui, label);
                ui.horizontal(|ui| {
                    ui.add(egui::TextEdit::singleline(value).hint_text(hint).desired_width(ui.available_width() - 40.0).margin(vec2(8.0, 6.0)));
                    let has = url.is_some() && !value.trim().is_empty();
                    if has {
                        if icon_button(ui, ph::LINK, crate::i18n::tr("Open")).clicked() {
                            open_target(url.as_deref().unwrap_or_default());
                        }
                    } else {
                        ui.add_space(32.0);
                    }
                });
            };
            let yt = c.youtube.clone();
            let tw = c.twitter.trim().trim_start_matches('@').to_string();
            link_row(ui, crate::i18n::tr("YouTube"), &mut c.youtube, "https://youtube.com/@...", Some(if yt.starts_with("http") { yt } else { crate::i18n::fmt(crate::i18n::tr("https://youtube.com/{}"), &[&(yt.trim())]) }));
            link_row(ui, crate::i18n::tr("X / Twitter"), &mut c.twitter, "@handle", Some(format!("https://x.com/{tw}")));
            let mail = c.email.clone();
            link_row(ui, crate::i18n::tr("Email"), &mut c.email, "name@example.com", Some(crate::i18n::fmt(crate::i18n::tr("mailto:{}"), &[&(mail.trim())])));
            link_row(ui, crate::i18n::tr("Discord"), &mut c.discord, "username", None);
            field_label(ui, crate::i18n::tr("Rates and terms"));
            text_field(ui, &mut c.rate, crate::i18n::tr("What you charge this client, deposit, revision count"));
            field_label(ui, crate::i18n::tr("Notes"));
            text_area(ui, &mut c.notes, crate::i18n::tr("Model details, preferred style, lore, things to avoid"), 4);
            field_label(ui, crate::i18n::tr("Color"));
            clip_picker(ui, &mut c.color);
        });
        ui.add_space(16.0);
        panel_frame(24).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                section_title(ui, crate::i18n::tr("Projects"));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ghost_button(ui, ph::PLUS, crate::i18n::tr("New project")).clicked() {
                        nav.open_project = Some(u64::MAX);
                    }
                });
            });
            ui.add_space(8.0);
            if projects.is_empty() {
                ui.label(label2(crate::i18n::tr("No projects with this client yet")));
            }
            let mut sorted = projects.clone();
            sorted.sort_by_key(|p| std::cmp::Reverse(p.deadline));
            let curs: Vec<String> = sorted.iter().map(|p| if p.currency.is_empty() { cur.clone() } else { p.currency.clone() }).collect();
            for (p, p_cur) in sorted.iter().zip(curs) {
                let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 40.0), Sense::click());
                if resp.hovered() {
                    ui.painter().rect_filled(r, cr(8), RAISED);
                }
                ui.painter().circle_filled(pos2(r.left() + 12.0, r.center().y), 4.0, clip(p.color));
                ui.painter().text(pos2(r.left() + 28.0, r.center().y), Align2::LEFT_CENTER, &p.title, f(14.0), TEXT);
                ui.painter().text(pos2(r.right() - 220.0, r.center().y), Align2::LEFT_CENTER, p.status.label(), f(12.0), TEXT2);
                ui.painter().text(pos2(r.right() - 120.0, r.center().y), Align2::LEFT_CENTER, fmt_date(p.deadline), mono(12.0), MUTED);
                ui.painter().text(pos2(r.right() - 8.0, r.center().y), Align2::RIGHT_CENTER, money(&p_cur, p.price), mono(12.0), if p.paid { POS } else { MUTED });
                if resp.clicked() {
                    nav.open_project = Some(p.id);
                }
            }
        });
        ui.add_space(16.0);
        if !st.confirm_delete {
            if ui.add(egui::Button::new(RichText::new(format!("{}  {}", ph::TRASH, crate::i18n::tr("Delete client"))).color(TEXT2)).frame(false)).clicked() {
                st.confirm_delete = true;
            }
        } else {
            ui.horizontal(|ui| {
                ui.label(RichText::new(crate::i18n::tr("Delete this client? Their projects stay.")).color(NEG));
                if ui.button(crate::i18n::tr("Delete")).clicked() {
                    delete = true;
                }
                if ui.button(crate::i18n::tr("Keep")).clicked() {
                    st.confirm_delete = false;
                }
            });
        }
        ui.add_space(24.0);
    });

    // "New project" from a client: create it pre-filled
    if nav.open_project == Some(u64::MAX) {
        let pid = db.id();
        let color = db.clients.iter().find(|c| c.id == id).map(|c| c.color).unwrap_or(0);
        db.projects.push(crate::data::Project { id: pid, client_id: Some(id), color, ..Default::default() });
        nav.open_project = Some(pid);
    }
    if delete {
        db.clients.retain(|c| c.id != id);
        for p in db.projects.iter_mut().filter(|p| p.client_id == Some(id)) {
            p.client_id = None;
        }
        st.selected = None;
        st.confirm_delete = false;
    }
    ui.allocate_rect(avail, Sense::hover());
}
