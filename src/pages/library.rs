//! Library: links and files you reach for again and again. Fonts, SFX packs, model sheets, tutorials.

use crate::Nav;
use crate::data::{Db, LibItem};
use crate::theme::*;
use crate::widgets::open_target;
use eframe::egui::{self, Align2, RichText, Sense, Ui, pos2, vec2};
use egui_phosphor::regular as ph;

const TAGS: [&str; 7] = ["Reference", "Fonts", "Music", "SFX", "Assets", "Tutorial", "Tools"];

#[derive(Default)]
pub struct State {
    tag: Option<String>,
    search: String,
    editing: Option<u64>,
}

pub fn show(ui: &mut Ui, st: &mut State, db: &mut Db, _nav: &mut Nav) {
    page_header(ui, &crate::i18n::fmt(crate::i18n::tr("{} saved"), &[&(db.library.len())]), crate::i18n::tr("Library"), |ui| {
        if primary_button(ui, ph::PLUS, crate::i18n::tr("Add link")).clicked() {
            let id = db.id();
            db.library.insert(0, LibItem { id, title: crate::i18n::tr("New link").into(), tag: st.tag.clone().unwrap_or(crate::i18n::tr("Reference").into()), ..Default::default() });
            st.editing = Some(id);
        }
        if ghost_button(ui, ph::FOLDER_OPEN, crate::i18n::tr("Add file")).clicked() {
            if let Some(p) = rfd::FileDialog::new().pick_file() {
                let id = db.id();
                let title = p.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
                db.library.insert(0, LibItem { id, title, target: p.display().to_string(), tag: st.tag.clone().unwrap_or(crate::i18n::tr("Assets").into()), note: String::new() });
            }
        }
        ui.add_sized(vec2(220.0, 34.0), egui::TextEdit::singleline(&mut st.search).hint_text(format!("{}  {}", ph::MAGNIFYING_GLASS, crate::i18n::tr("Search"))).margin(vec2(10.0, 8.0)));
    });

    ui.horizontal_wrapped(|ui| {
        let all = st.tag.is_none();
        if ui.selectable_label(all, crate::i18n::tr("All")).clicked() {
            st.tag = None;
        }
        for t in TAGS {
            let n = db.library.iter().filter(|x| x.tag == t).count();
            if ui.selectable_label(st.tag.as_deref() == Some(t), format!("{t}  {n}")).clicked() {
                st.tag = Some(t.to_string());
            }
        }
    });
    ui.add_space(16.0);

    let q = st.search.to_lowercase();
    let mut remove = None;
    egui::ScrollArea::vertical().id_salt("library-page").auto_shrink(false).show(ui, |ui| {
        ui.set_max_width(ui.available_width().min(1100.0));
        let mut shown = 0;
        for it in db.library.iter_mut() {
            if st.tag.as_ref().is_some_and(|t| &it.tag != t) {
                continue;
            }
            if !q.is_empty() && !it.title.to_lowercase().contains(&q) && !it.target.to_lowercase().contains(&q) && !it.note.to_lowercase().contains(&q) {
                continue;
            }
            shown += 1;
            if st.editing == Some(it.id) {
                panel_frame(16).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    field_label(ui, crate::i18n::tr("Title"));
                    text_field(ui, &mut it.title, crate::i18n::tr("Name"));
                    field_label(ui, crate::i18n::tr("Link or file path"));
                    ui.horizontal(|ui| {
                        ui.add(egui::TextEdit::singleline(&mut it.target).hint_text("https://... or D:\\...").desired_width(ui.available_width() - 40.0).margin(vec2(8.0, 6.0)));
                        if icon_button(ui, ph::FOLDER_OPEN, crate::i18n::tr("Choose file")).clicked() {
                            if let Some(p) = rfd::FileDialog::new().pick_file() {
                                it.target = p.display().to_string();
                            }
                        }
                    });
                    field_label(ui, crate::i18n::tr("Tag"));
                    egui::ComboBox::from_id_salt(("tag", it.id)).selected_text(&it.tag).show_ui(ui, |ui| {
                        for t in TAGS {
                            ui.selectable_value(&mut it.tag, t.to_string(), t);
                        }
                    });
                    field_label(ui, crate::i18n::tr("Note"));
                    text_area(ui, &mut it.note, crate::i18n::tr("License, credit line, where it was used"), 2);
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        if primary_button(ui, "", crate::i18n::tr("Done")).clicked() {
                            st.editing = None;
                        }
                        if ghost_button(ui, ph::TRASH, crate::i18n::tr("Delete")).clicked() {
                            remove = Some(it.id);
                        }
                    });
                });
                ui.add_space(8.0);
                continue;
            }
            let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 56.0), Sense::click());
            if resp.hovered() {
                ui.painter().rect_filled(r, cr(8), CARD);
            }
            let is_url = it.target.starts_with("http");
            let icon = if it.target.is_empty() { ph::BOOKMARK } else if is_url { ph::LINK } else { ph::FOLDER_OPEN };
            let pa = ui.painter();
            pa.text(pos2(r.left() + 20.0, r.center().y), Align2::CENTER_CENTER, icon, f(17.0), MUTED);
            pa.text(pos2(r.left() + 44.0, r.top() + 19.0), Align2::LEFT_CENTER, &it.title, f(14.0), TEXT);
            let sub = if it.note.is_empty() { it.target.clone() } else { format!("{} · {}", it.target, it.note) };
            pa.with_clip_rect(r.shrink2(vec2(0.0, 0.0)).with_max_x(r.right() - 180.0)).text(pos2(r.left() + 44.0, r.top() + 38.0), Align2::LEFT_CENTER, sub, f(12.0), MUTED);
            pa.text(pos2(r.right() - 100.0, r.center().y), Align2::RIGHT_CENTER, &it.tag, f(12.0), TEXT2);
            if resp.hovered() {
                pa.text(pos2(r.right() - 16.0, r.center().y), Align2::RIGHT_CENTER, crate::i18n::tr("Edit"), f(12.0), TEXT2);
            }
            if resp.clicked() {
                if resp.interact_pointer_pos().is_some_and(|p| p.x > r.right() - 60.0) || it.target.is_empty() {
                    st.editing = Some(it.id);
                } else {
                    open_target(&it.target);
                }
            }
            let (iid, target) = (it.id, it.target.clone());
            crate::menu::context(ui, r, ("lib-row", iid), |m| {
                if !target.is_empty() && crate::menu::item(m, if is_url { ph::ARROW_SQUARE_OUT } else { ph::FOLDER_OPEN }, crate::i18n::tr("Open")) {
                    open_target(&target);
                }
                if !target.is_empty() && crate::menu::item(m, ph::CLIPBOARD_TEXT, crate::i18n::tr("Copy link")) {
                    m.ctx().copy_text(target.clone());
                    crate::overlay::notify(m.ctx(), ph::COPY, crate::i18n::tr("Copied"));
                }
                if crate::menu::item(m, ph::PENCIL_SIMPLE, crate::i18n::tr("Edit")) {
                    st.editing = Some(iid);
                }
                crate::menu::separator(m);
                if crate::menu::danger(m, ph::TRASH, crate::i18n::tr("Delete")) {
                    remove = Some(iid);
                }
            });
        }
        if shown == 0 {
            ui.add_space(40.0);
            ui.vertical_centered(|ui| {
                ui.label(RichText::new(crate::i18n::tr("Nothing here yet")).font(f(18.0)));
                ui.label(label2(crate::i18n::tr("Save font sites, SFX packs, model sheets and tutorials you keep coming back to")));
            });
        }
    });
    if let Some(id) = remove {
        db.library.retain(|x| x.id != id);
        st.editing = None;
    }
}
