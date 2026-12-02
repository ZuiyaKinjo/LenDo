//! Settings: you, money, defaults, and where your data lives.

use crate::Nav;
use crate::data::{Db, backup_dir, data_dir, data_file, media_dir, now_ts};
use crate::theme::*;
use crate::widgets::open_target;
use eframe::egui::{self, RichText, Ui};
use egui_phosphor::regular as ph;

#[derive(Default)]
pub struct State {
    /// display name being edited; None until the field is touched
    name: Option<String>,
    message: Option<String>,
    confirm_reset: bool,
}

pub fn show(ui: &mut Ui, st: &mut State, db: &mut Db, media: &mut crate::media::Media, upd: &crate::updater::Updater, backdrop: &crate::backdrop::Backdrop, account: &crate::account::Account, _nav: &mut Nav) {
    page_header(ui, crate::i18n::tr("Preferences and data"), crate::i18n::tr("Settings"), |_| {});
    egui::ScrollArea::vertical().id_salt("settings-page").auto_shrink(false).show(ui, |ui| {
        ui.set_max_width(ui.available_width().min(720.0));
        account_panel(ui, st, account);
        ui.add_space(16.0);
        panel_frame(24).show(ui, |ui| {
            ui.set_width(ui.available_width());
            section_title(ui, crate::i18n::tr("General"));
            field_label(ui, crate::i18n::tr("Your name"));
            text_field(ui, &mut db.settings.name, crate::i18n::tr("Shown on exported shot lists"));
            ui.columns(2, |c| {
                field_label(&mut c[0], crate::i18n::tr("Main currency"));
                let mut sym: &'static str = if db.settings.currency == "$" { "$" } else { "฿" };
                if segmented(&mut c[0], &mut sym, &[("฿", "฿ Baht"), ("$", "$ US dollar")]) {
                    db.settings.currency = sym.to_string();
                }
                c[0].horizontal(|ui| {
                    ui.label(muted("1 USD ="));
                    ui.add(egui::DragValue::new(&mut db.settings.usd_rate).speed(0.05).range(1.0..=1000.0).max_decimals(2).suffix(" THB"));
                });
                c[0].label(muted(crate::i18n::tr("Used to add up projects priced in different currencies")));
                field_label(&mut c[1], crate::i18n::tr("Default storyboard frame rate"));
                egui::ComboBox::from_id_salt("fps").selected_text(crate::i18n::fmt(crate::i18n::tr("{} fps"), &[&(db.settings.default_fps)])).show_ui(&mut c[1], |ui| {
                    for f in [24, 25, 30, 60] {
                        ui.selectable_value(&mut db.settings.default_fps, f, format!("{f} fps"));
                    }
                });
            });
            field_label(ui, crate::i18n::tr("Language"));
            let mut code: &'static str = if db.settings.language == "th" { "th" } else { "en" };
            if segmented(ui, &mut code, &[("en", crate::i18n::tr("English")), ("th", "ไทย")]) {
                db.settings.language = code.to_string();
            }
            field_label(ui, crate::i18n::tr("Animations"));
            let mut motion = db.settings.motion;
            if segmented(ui, &mut motion, &[(true, crate::i18n::tr("On")), (false, crate::i18n::tr("Off"))]) {
                db.settings.motion = motion;
            }
            field_label(ui, crate::i18n::tr("Week starts on"));
            let mut m = db.settings.week_starts_monday;
            if segmented(ui, &mut m, &[(true, crate::i18n::tr("Monday")), (false, crate::i18n::tr("Sunday"))]) {
                db.settings.week_starts_monday = m;
            }
        });
        ui.add_space(16.0);
        theme_panel(ui, db, media, backdrop);
        ui.add_space(16.0);
        panel_frame(24).show(ui, |ui| {
            ui.set_width(ui.available_width());
            section_title(ui, crate::i18n::tr("Data"));
            ui.add_space(4.0);
            ui.label(label2(crate::i18n::tr("Everything is saved automatically a moment after you change it, and when you close LenDo.")));
            ui.add_space(8.0);
            for (label, path) in [(crate::i18n::tr("Data file"), data_file()), (crate::i18n::tr("Imported images"), media_dir()), (crate::i18n::tr("Backups"), backup_dir())] {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(label).color(TEXT2));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(meta(path.display().to_string()));
                    });
                });
            }
            ui.add_space(12.0);
            ui.horizontal(|ui| {
                if ghost_button(ui, ph::FOLDER_OPEN, crate::i18n::tr("Open data folder")).clicked() {
                    let _ = std::fs::create_dir_all(data_dir());
                    open_target(&data_dir().display().to_string());
                }
                if ghost_button(ui, ph::FLOPPY_DISK, crate::i18n::tr("Back up now")).clicked() {
                    let _ = std::fs::create_dir_all(backup_dir());
                    let name = crate::i18n::fmt(crate::i18n::tr("backup-{}.json"), &[&(chrono::Local::now().format("%Y-%m-%d-%H%M%S"))]);
                    st.message = Some(match std::fs::write(backup_dir().join(&name), db.to_json()) {
                        Ok(()) => format!("Saved {name}"),
                        Err(e) => format!("Backup failed: {e}"),
                    });
                }
                if ghost_button(ui, ph::FILE_ARROW_DOWN, crate::i18n::tr("Restore backup")).clicked() {
                    if let Some(p) = rfd::FileDialog::new().set_directory(backup_dir()).add_filter(crate::i18n::tr("LenDo data"), &["json"]).pick_file() {
                        match std::fs::read_to_string(&p).ok().and_then(|s| serde_json::from_str::<Db>(&s).ok()) {
                            Some(new) => {
                                let _ = std::fs::write(backup_dir().join(crate::i18n::fmt(crate::i18n::tr("before-restore-{}.json"), &[&(now_ts())])), db.to_json());
                                *db = new;
                                st.message = Some(crate::i18n::tr("Backup restored. The previous data was kept in the backups folder.").into());
                            }
                            None => st.message = Some(crate::i18n::tr("That file is not LenDo data").into()),
                        }
                    }
                }
            });
            if let Some(m) = &st.message {
                ui.add_space(8.0);
                ui.label(RichText::new(m).color(TEXT2));
            }
        });
        ui.add_space(16.0);
        panel_frame(24).show(ui, |ui| {
            ui.set_width(ui.available_width());
            section_title(ui, crate::i18n::tr("Updates"));
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.label(label2(crate::i18n::fmt(crate::i18n::tr("You have version {}"), &[&crate::updater::VERSION])));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let busy = upd.busy();
                    if ui.add_enabled(!busy, egui::Button::new(format!("{}  {}", egui_phosphor::regular::ARROW_CIRCLE_UP, crate::i18n::tr("Check for updates")))).clicked() {
                        upd.check(ui.ctx());
                    }
                });
            });
            let (msg, col) = match upd.state() {
                crate::updater::State::Idle => (String::new(), MUTED),
                crate::updater::State::Checking => (crate::i18n::tr("Checking GitHub").to_string(), MUTED),
                crate::updater::State::UpToDate => (crate::i18n::tr("You are on the latest version").to_string(), POS),
                crate::updater::State::Available { version, .. } => (crate::i18n::fmt(crate::i18n::tr("Version {} is ready. Use the Update button in the sidebar."), &[&version]), accent()),
                crate::updater::State::Downloading { progress, .. } => (format!("{:.0}%", progress * 100.0), TEXT2),
                crate::updater::State::Ready(_) => (crate::i18n::tr("Installing the update").to_string(), TEXT2),
                crate::updater::State::Error(e) => (e, NEG),
            };
            if !msg.is_empty() {
                ui.label(RichText::new(msg).color(col));
            }
            ui.checkbox(&mut db.settings.check_updates, crate::i18n::tr("Check for updates when LenDo opens"));
        });
        ui.add_space(16.0);
        panel_frame(24).show(ui, |ui| {
            ui.set_width(ui.available_width());
            section_title(ui, crate::i18n::tr("About"));
            ui.add_space(4.0);
            ui.label(RichText::new(crate::i18n::tr("Made by Zuiya Kinjo")).font(fm(16.0)).color(TEXT));
            ui.label(label2(crate::i18n::tr("LenDo is a workspace for MV and PV editors: queue, storyboards, designs, ideas, clients and money in one place.")));
            ui.add_space(4.0);
            if ui.link(format!("{}  github.com/{}", egui_phosphor::regular::GITHUB_LOGO, crate::updater::REPO)).clicked() {
                crate::widgets::open_target(&format!("https://github.com/{}", crate::updater::REPO));
            }
        });
        ui.add_space(16.0);
        panel_frame(24).show(ui, |ui| {
            ui.set_width(ui.available_width());
            section_title(ui, crate::i18n::tr("Start over"));
            ui.label(label2(crate::i18n::tr("Clears all projects, clients, boards and tasks. A backup is written first.")));
            ui.add_space(8.0);
            if !st.confirm_reset {
                if ghost_button(ui, ph::TRASH, crate::i18n::tr("Clear all data")).clicked() {
                    st.confirm_reset = true;
                }
            } else {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(crate::i18n::tr("This empties LenDo.")).color(NEG));
                    if ui.button(crate::i18n::tr("Clear everything")).clicked() {
                        let _ = std::fs::create_dir_all(backup_dir());
                        let _ = std::fs::write(backup_dir().join(crate::i18n::fmt(crate::i18n::tr("before-clear-{}.json"), &[&(now_ts())])), db.to_json());
                        let settings = db.settings.clone();
                        *db = Db { version: 1, settings, ..Default::default() };
                        st.confirm_reset = false;
                        st.message = Some(crate::i18n::tr("All data cleared").into());
                    }
                    if ui.button(crate::i18n::tr("Cancel")).clicked() {
                        st.confirm_reset = false;
                    }
                });
            }
        });
        ui.add_space(16.0);
        ui.label(muted(crate::i18n::tr("Shortcuts — Storyboard: Space play, arrows step a frame, Delete removes, Ctrl+D duplicates. Idea board: V S T R O F L pick tools, Ctrl+wheel zooms. Design: double-click text to edit, arrows nudge.")));
    });
}

fn color_button(ui: &mut Ui, c: &mut [u8; 3]) -> bool {
    ui.color_edit_button_srgb(c).changed()
}

/// Accent, backdrop (color, gradient, image or GIF), blur and how much the pages cover it.
fn theme_panel(ui: &mut Ui, db: &mut Db, media: &mut crate::media::Media, backdrop: &crate::backdrop::Backdrop) {
    let t = &mut db.settings.theme;
    panel_frame(24).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            section_title(ui, crate::i18n::tr("Theme"));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ghost_button(ui, ph::ARROW_COUNTER_CLOCKWISE, crate::i18n::tr("Reset theme")).clicked() {
                    *t = Default::default();
                }
            });
        });

        field_label(ui, crate::i18n::tr("Accent"));
        ui.horizontal(|ui| {
            let presets: [[u8; 3]; 8] = [ACCENT_DEFAULT, [0x4f, 0x7c, 0xff], [0x2b, 0xb3, 0xa3], [0xe8, 0x6b, 0xa8], [0x8b, 0xc3, 0x4a], [0x9b, 0x7b, 0xf0], [0xf0, 0xa8, 0x3c], [0xe6, 0xe6, 0xe6]];
            for c in presets {
                let (r, resp) = ui.allocate_exact_size(egui::vec2(24.0, 24.0), egui::Sense::click());
                let col = egui::Color32::from_rgb(c[0], c[1], c[2]);
                ui.painter().circle_filled(r.center(), 9.0, col);
                if t.accent == c {
                    ui.painter().circle_stroke(r.center(), 11.5, egui::Stroke::new(1.5, TEXT));
                }
                if resp.clicked() {
                    t.accent = c;
                }
            }
            ui.add_space(8.0);
            color_button(ui, &mut t.accent);
            ui.label(muted(crate::i18n::tr("Custom")));
        });

        field_label(ui, crate::i18n::tr("Background"));
        let mut kind: &'static str = match t.kind.as_str() {
            "gradient" => "gradient",
            "image" => "image",
            _ => "solid",
        };
        if segmented(ui, &mut kind, &[("solid", crate::i18n::tr("Color")), ("gradient", crate::i18n::tr("Gradient")), ("image", crate::i18n::tr("Image or GIF"))]) {
            t.kind = kind.to_string();
            // let the new backdrop show through right away
            t.cover = match kind {
                "solid" => 0.0,
                "gradient" => 0.25,
                _ => 0.45,
            };
        }
        ui.add_space(4.0);
        match kind {
            "gradient" => {
                ui.horizontal(|ui| {
                    color_button(ui, &mut t.color1);
                    ui.label(muted(crate::i18n::tr("From")));
                    ui.add_space(12.0);
                    color_button(ui, &mut t.color2);
                    ui.label(muted(crate::i18n::tr("To")));
                    ui.add_space(12.0);
                    ui.add(egui::Slider::new(&mut t.angle, 0.0..=360.0).suffix("°").text(crate::i18n::tr("Angle")));
                });
            }
            "image" => {
                ui.horizontal(|ui| {
                    if ghost_button(ui, ph::IMAGE, crate::i18n::tr("Choose image or GIF")).clicked() {
                        if let Some(p) = rfd::FileDialog::new().add_filter("Images", &["png", "jpg", "jpeg", "webp", "gif", "bmp"]).pick_file() {
                            if let Some(name) = media.import(&p) {
                                t.image = Some(name);
                            }
                        }
                    }
                    if t.image.is_some() && ghost_button(ui, ph::X, crate::i18n::tr("Remove")).clicked() {
                        t.image = None;
                    }
                    if backdrop.busy() {
                        ui.add(egui::Spinner::new().size(14.0));
                        ui.label(muted(crate::i18n::tr("Preparing")));
                    } else if let Some(e) = &backdrop.error {
                        ui.label(RichText::new(e).color(NEG));
                    } else if let Some(n) = &t.image {
                        ui.label(meta(n.clone()));
                    }
                });
                ui.horizontal(|ui| {
                    color_button(ui, &mut t.color1);
                    ui.label(muted(crate::i18n::tr("Shown while the image loads")));
                });
                ui.add(egui::Slider::new(&mut t.blur, 0.0..=60.0).step_by(1.0).suffix(" px").text(crate::i18n::tr("Background blur")));
                ui.add(egui::Slider::new(&mut t.glass, 0.0..=80.0).step_by(1.0).suffix(" px").text(crate::i18n::tr("Box blur")));
                ui.add(egui::Slider::new(&mut t.darken, 0.0..=0.9).step_by(0.05).custom_formatter(|v, _| format!("{:.0}%", v * 100.0)).text(crate::i18n::tr("Darken")));
            }
            _ => {
                ui.horizontal(|ui| {
                    color_button(ui, &mut t.color1);
                    ui.label(muted(crate::i18n::tr("Page color")));
                });
            }
        }
        ui.add_space(4.0);
        ui.add(egui::Slider::new(&mut t.cover, 0.0..=1.0).step_by(0.05).custom_formatter(|v, _| format!("{:.0}%", v * 100.0)).text(crate::i18n::tr("Page surface")));
        ui.label(muted(crate::i18n::tr("How much of the graphite page covers the background")));
        ui.add_space(4.0);
        ui.add(egui::Slider::new(&mut t.boxes, 0.0..=1.0).step_by(0.01).custom_formatter(|v, _| format!("{:.0}%", v * 100.0)).text(crate::i18n::tr("Boxes")));
        ui.label(muted(crate::i18n::tr("Opacity of cards, panels and toolbars. Over an image, what shows through them is blurred by Box blur.")));
    });
}

/// Your account: picture, display name, email, sign out.
fn account_panel(ui: &mut Ui, st: &mut State, account: &crate::account::Account) {
    panel_frame(24).show(ui, |ui| {
        ui.set_width(ui.available_width());
        section_title(ui, crate::i18n::tr("Account"));
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            let (r, resp) = ui.allocate_exact_size(egui::vec2(72.0, 72.0), egui::Sense::click());
            let name = account.name();
            crate::avatar(ui.painter(), r.center(), 36.0, account.avatar().as_ref(), &name);
            let h = crate::anim::flag(ui.ctx(), resp.id, resp.hovered(), crate::anim::FAST);
            if h > 0.01 {
                ui.painter().circle_filled(r.center(), 36.0, egui::Color32::from_black_alpha((140.0 * h) as u8));
                ui.painter().text(r.center(), egui::Align2::CENTER_CENTER, ph::CAMERA, f(20.0), dim(TEXT, h));
            }
            if resp.on_hover_text(crate::i18n::tr("Change picture")).clicked() {
                if let Some(p) = rfd::FileDialog::new().add_filter("Images", &["png", "jpg", "jpeg", "webp", "bmp", "gif"]).pick_file() {
                    account.set_avatar_from(ui.ctx(), p);
                }
            }
            ui.add_space(12.0);
            ui.vertical(|ui| {
                ui.label(RichText::new(crate::i18n::tr("Display name")).font(f(12.0)).color(TEXT2));
                let draft = st.name.get_or_insert_with(|| name.clone());
                ui.horizontal(|ui| {
                    let r = ui.add(egui::TextEdit::singleline(draft).desired_width(260.0).margin(egui::vec2(10.0, 6.0)));
                    let changed = draft.trim() != name && !draft.trim().is_empty();
                    let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                    if ui.add_enabled(changed && !account.busy(), egui::Button::new(crate::i18n::tr("Save"))).clicked() || (enter && changed) {
                        account.set_name(ui.ctx(), draft.clone());
                    }
                });
                ui.label(meta(account.email()));
            });
        });
        if account.busy() {
            ui.label(muted(crate::i18n::tr("Saving")));
        }
        if let Some(e) = account.error() {
            ui.label(RichText::new(e).color(NEG));
        }
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            ui.label(muted(crate::i18n::tr("Clients and colleagues see your name and picture on shared boards and designs.")));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ghost_button(ui, ph::SIGN_OUT, crate::i18n::tr("Sign out")).clicked() {
                    st.name = None;
                    account.sign_out();
                }
            });
        });
    });
}
