//! Colors, fonts and small drawing helpers shared by every page.
//!
//! Direction: a night edit suite. Graphite surfaces stay quiet, the one accent is
//! the ember of a playhead, and color only lives inside clips and charts where it
//! means a project or a client.

use eframe::egui::{
    self, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Margin, Pos2,
    Rect, Response, RichText, Sense, Shape, Stroke, StrokeKind, Ui, Vec2, pos2, vec2,
};
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

// Graphite ramp
pub const BG_DEEP: Color32 = Color32::from_rgb(0x0f, 0x0f, 0x10);
pub const BG: Color32 = Color32::from_rgb(0x14, 0x14, 0x15);
pub const CARD: Color32 = Color32::from_rgb(0x19, 0x19, 0x1b);
pub const RAISED: Color32 = Color32::from_rgb(0x23, 0x23, 0x25);
pub const RAISED_HI: Color32 = Color32::from_rgb(0x2c, 0x2c, 0x2f);
pub const TEXT: Color32 = Color32::from_rgb(0xed, 0xed, 0xed);
pub const TEXT2: Color32 = Color32::from_rgb(0xa1, 0xa1, 0xa6);
pub const MUTED: Color32 = Color32::from_rgb(0x85, 0x85, 0x8b);
/// Primary text at ~8%
pub const HAIR: Color32 = Color32::from_rgba_premultiplied(19, 19, 19, 20);
pub const HAIR_STRONG: Color32 = Color32::from_rgba_premultiplied(33, 33, 33, 36);

/// Playhead ember. Used for the selection, the primary action and "now".
/// Default accent; the live one comes from the theme in Settings.
pub const ACCENT_DEFAULT: [u8; 3] = [0xff, 0x7a, 0x45];
static ACCENT_RGB: AtomicU32 = AtomicU32::new(0xff7a45);
static PANEL_ALPHA: AtomicU32 = AtomicU32::new(0x3f80_0000); // 1.0f32

pub fn accent() -> Color32 {
    let v = ACCENT_RGB.load(Ordering::Relaxed);
    Color32::from_rgb((v >> 16) as u8, (v >> 8) as u8, v as u8)
}
/// Text on an accent fill: dark ink unless the accent itself is dark.
pub fn accent_text() -> Color32 {
    let c = accent();
    let l = 0.2126 * c.r() as f32 + 0.7152 * c.g() as f32 + 0.0722 * c.b() as f32;
    if l > 105.0 { Color32::from_rgb(0x1a, 0x0d, 0x06) } else { Color32::WHITE }
}
/// Apply the theme's accent and surface cover. Returns true when the accent changed.
pub fn set_theme(accent: [u8; 3], cover: f32) -> bool {
    let v = ((accent[0] as u32) << 16) | ((accent[1] as u32) << 8) | accent[2] as u32;
    PANEL_ALPHA.store(cover.clamp(0.0, 1.0).to_bits(), Ordering::Relaxed);
    ACCENT_RGB.swap(v, Ordering::Relaxed) != v
}
fn cover() -> f32 {
    f32::from_bits(PANEL_ALPHA.load(Ordering::Relaxed))
}
/// The page surface: graphite, let through as much as the theme asks so the backdrop shows.
pub fn page_bg() -> Color32 {
    BG.gamma_multiply(cover())
}
/// The sidebar stays a little darker than the page so it still reads as chrome.
pub fn side_bg() -> Color32 {
    BG_DEEP.gamma_multiply(0.55 + 0.45 * cover())
}
pub const POS: Color32 = Color32::from_rgb(0x4c, 0xc3, 0x8a);
pub const NEG: Color32 = Color32::from_rgb(0xe5, 0x48, 0x4d);

/// Clip colors. Each one marks a project or client, never decoration.
pub const CLIP: [Color32; 8] = [
    Color32::from_rgb(0x4f, 0x7c, 0xff), // cobalt
    Color32::from_rgb(0xef, 0x5b, 0x4b), // coral
    Color32::from_rgb(0xf0, 0xa8, 0x3c), // amber
    Color32::from_rgb(0x2b, 0xb3, 0xa3), // teal
    Color32::from_rgb(0xe8, 0x6b, 0xa8), // pink
    Color32::from_rgb(0x8b, 0xc3, 0x4a), // lime
    Color32::from_rgb(0x9b, 0x7b, 0xf0), // lavender
    Color32::from_rgb(0x8a, 0x94, 0xa6), // slate
];
pub const CLIP_NAMES: [&str; 8] = ["Cobalt", "Coral", "Amber", "Teal", "Pink", "Lime", "Lavender", "Slate"];

pub fn clip(i: u8) -> Color32 {
    CLIP[(i as usize) % CLIP.len()]
}

/// Dark text reads better than white on amber, lime and teal.
pub fn ink_on(c: Color32) -> Color32 {
    let l = 0.2126 * c.r() as f32 + 0.7152 * c.g() as f32 + 0.0722 * c.b() as f32;
    if l > 150.0 { Color32::from_rgb(0x14, 0x14, 0x15) } else { Color32::WHITE }
}

pub fn dim(c: Color32, a: f32) -> Color32 {
    c.gamma_multiply(a)
}

pub fn medium() -> FontFamily {
    FontFamily::Name("medium".into())
}

pub fn f(size: f32) -> FontId {
    FontId::proportional(size)
}
pub fn fm(size: f32) -> FontId {
    FontId::new(size, medium())
}
pub fn mono(size: f32) -> FontId {
    FontId::monospace(size)
}

pub fn cr(v: u8) -> CornerRadius {
    CornerRadius::same(v)
}

pub fn install(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    // (file, face inside a .ttc): Windows names first, then the Mac's own fonts
    let mut load = |key: &str, files: &[(&str, u32)]| -> bool {
        for (file, index) in files {
            let path = if file.starts_with('/') { std::path::PathBuf::from(file) } else { std::path::Path::new("C:\\Windows\\Fonts").join(file) };
            if let Ok(bytes) = std::fs::read(path) {
                let mut data = FontData::from_owned(bytes);
                data.index = *index;
                fonts.font_data.insert(key.into(), Arc::new(data));
                return true;
            }
        }
        false
    };
    let ui = load("ui", &[("segoeui.ttf", 0), ("/System/Library/Fonts/HelveticaNeue.ttc", 0), ("/System/Library/Fonts/Helvetica.ttc", 0)]);
    let med = load("ui-medium", &[("seguisb.ttf", 0), ("segoeuib.ttf", 0), ("/System/Library/Fonts/HelveticaNeue.ttc", 1), ("/System/Library/Fonts/Helvetica.ttc", 1)]);
    let thai = load("thai", &[("LeelawUI.ttf", 0), ("/System/Library/Fonts/Thonburi.ttc", 0), ("/System/Library/Fonts/Supplemental/Thonburi.ttc", 0)]);
    let jp = load("jp", &[("YuGothM.ttc", 0), ("meiryo.ttc", 0), ("/System/Library/Fonts/ヒラギノ角ゴシック W3.ttc", 0), ("/System/Library/Fonts/Hiragino Sans GB.ttc", 0)]);
    let mono_ok = load("mono", &[("CascadiaMono.ttf", 0), ("consola.ttf", 0), ("/System/Library/Fonts/Menlo.ttc", 0)]);

    egui_phosphor::add_to_fonts(&mut fonts, egui_phosphor::Variant::Regular);

    let mut prop: Vec<String> = vec![];
    if ui {
        prop.push("ui".into());
    }
    let mut medv: Vec<String> = vec![];
    if med {
        medv.push("ui-medium".into());
    } else if ui {
        medv.push("ui".into());
    }
    let fallbacks: Vec<String> = [("thai", thai), ("jp", jp)]
        .iter()
        .filter(|(_, ok)| *ok)
        .map(|(k, _)| k.to_string())
        .collect();

    let p = fonts.families.entry(FontFamily::Proportional).or_default();
    // keep egui defaults (with phosphor) after ours as a fallback
    let defaults = std::mem::take(p);
    p.extend(prop.iter().cloned());
    p.extend(defaults.iter().cloned());
    p.extend(fallbacks.iter().cloned());

    let mut m = medv.clone();
    m.extend(defaults.iter().cloned());
    m.extend(fallbacks.iter().cloned());
    fonts.families.insert(medium(), m);

    let mo = fonts.families.entry(FontFamily::Monospace).or_default();
    if mono_ok {
        mo.insert(0, "mono".into());
    }
    mo.push("phosphor".into());
    mo.extend(fallbacks.iter().cloned());

    ctx.set_fonts(fonts);
    // Ctrl+= , Ctrl+- and Ctrl+0 zoom the Design canvas, not the whole window
    ctx.options_mut(|o| o.zoom_with_keyboard = false);
    // LenDo is dark on every PC: without this, Windows light mode swaps in egui's light defaults
    ctx.set_theme(egui::ThemePreference::Dark);

    ctx.all_styles_mut(|s| {
        use egui::TextStyle::*;
        s.text_styles = [
            (Heading, f(24.0)),
            (Body, f(14.0)),
            (Button, f(14.0)),
            (Small, f(12.0)),
            (Monospace, mono(13.0)),
        ]
        .into();
        s.spacing.item_spacing = vec2(8.0, 8.0);
        s.spacing.button_padding = vec2(12.0, 6.0);
        s.spacing.interact_size = vec2(32.0, 32.0);
        s.spacing.combo_height = 280.0;
        s.spacing.scroll.bar_width = 6.0;
        s.spacing.scroll.floating = true;
        s.interaction.selectable_labels = false;

        let v = &mut s.visuals;
        *v = egui::Visuals::dark();
        v.panel_fill = BG;
        v.window_fill = CARD;
        v.window_stroke = Stroke::new(1.0, HAIR_STRONG);
        v.window_corner_radius = cr(14);
        v.menu_corner_radius = cr(10);
        v.window_shadow = egui::epaint::Shadow { offset: [0, 8], blur: 24, spread: 0, color: Color32::from_black_alpha(90) };
        v.popup_shadow = egui::epaint::Shadow { offset: [0, 6], blur: 16, spread: 0, color: Color32::from_black_alpha(80) };
        v.extreme_bg_color = BG_DEEP;
        v.faint_bg_color = CARD;
        v.code_bg_color = RAISED;
        accent_visuals(v);
        v.override_text_color = None;

        let w = &mut v.widgets;
        for (st, bg) in [
            (&mut w.noninteractive, CARD),
            (&mut w.inactive, RAISED),
            (&mut w.hovered, RAISED_HI),
            (&mut w.active, Color32::from_rgb(0x34, 0x34, 0x37)),
            (&mut w.open, RAISED_HI),
        ] {
            st.bg_fill = bg;
            st.weak_bg_fill = bg;
            st.corner_radius = cr(8);
            st.bg_stroke = Stroke::new(1.0, HAIR);
            st.expansion = 0.0;
        }
        w.noninteractive.fg_stroke = Stroke::new(1.0, TEXT2);
        w.noninteractive.bg_stroke = Stroke::new(1.0, HAIR);
        w.inactive.fg_stroke = Stroke::new(1.0, TEXT);
        w.hovered.fg_stroke = Stroke::new(1.0, TEXT);
        w.active.fg_stroke = Stroke::new(1.0, TEXT);
        w.open.fg_stroke = Stroke::new(1.0, TEXT);
        w.hovered.bg_stroke = Stroke::new(1.0, HAIR_STRONG);
    });
}

/// Selection, links and the text cursor follow the accent.
fn accent_visuals(v: &mut egui::Visuals) {
    v.hyperlink_color = accent();
    v.selection.bg_fill = dim(accent(), 0.35);
    v.selection.stroke = Stroke::new(1.0, accent());
    v.text_cursor.stroke = Stroke::new(2.0, accent());
}

pub fn refresh_accent(ctx: &egui::Context) {
    ctx.all_styles_mut(|s| accent_visuals(&mut s.visuals));
}

// ---------- building blocks ----------

pub fn card_frame() -> egui::Frame {
    egui::Frame::NONE
        .fill(CARD)
        .stroke(Stroke::new(1.0, HAIR))
        .corner_radius(cr(14))
        .inner_margin(Margin::same(20))
}

pub fn panel_frame(pad: i8) -> egui::Frame {
    egui::Frame::NONE.fill(CARD).stroke(Stroke::new(1.0, HAIR)).corner_radius(cr(14)).inner_margin(Margin::same(pad))
}

/// Page header: a quiet context line, the page title, and room for actions on the right.
pub fn page_header(ui: &mut Ui, context: &str, title: &str, actions: impl FnOnce(&mut Ui)) {
    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 4.0;
            ui.label(RichText::new(context).font(f(13.0)).color(MUTED));
            ui.label(RichText::new(title).font(f(28.0)).color(TEXT));
        });
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            actions(ui);
        });
    });
    ui.add_space(24.0);
}

pub fn section_title(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text).font(fm(15.0)).color(TEXT));
}

pub fn label2(text: impl Into<String>) -> RichText {
    RichText::new(text.into()).color(TEXT2)
}
pub fn muted(text: impl Into<String>) -> RichText {
    RichText::new(text.into()).color(MUTED).font(f(12.0))
}
pub fn meta(text: impl Into<String>) -> RichText {
    RichText::new(text.into()).color(MUTED).font(mono(12.0))
}

/// Off-white primary button with dark text.
pub fn primary_button(ui: &mut Ui, icon: &str, text: &str) -> Response {
    let label = if icon.is_empty() { text.to_string() } else { format!("{icon}  {text}") };
    let b = egui::Button::new(RichText::new(label).color(Color32::from_rgb(0x14, 0x14, 0x15)).font(fm(14.0)))
        .fill(TEXT)
        .stroke(Stroke::NONE)
        .corner_radius(cr(8))
        .min_size(vec2(0.0, 34.0));
    ui.add(b)
}

pub fn ghost_button(ui: &mut Ui, icon: &str, text: &str) -> Response {
    let label = if icon.is_empty() {
        text.to_string()
    } else if text.is_empty() {
        icon.to_string()
    } else {
        format!("{icon}  {text}")
    };
    let b = egui::Button::new(RichText::new(label).color(TEXT).font(f(14.0)))
        .fill(RAISED)
        .stroke(Stroke::new(1.0, HAIR))
        .corner_radius(cr(8))
        .min_size(vec2(34.0, 34.0));
    ui.add(b)
}

pub fn icon_button(ui: &mut Ui, icon: &str, tip: &str) -> Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(32.0, 32.0), Sense::click());
    let resp = resp.on_hover_text(tip);
    if resp.hovered() {
        ui.painter().rect_filled(rect, cr(8), RAISED);
    }
    ui.painter().text(rect.center(), egui::Align2::CENTER_CENTER, icon, f(17.0), if resp.hovered() { TEXT } else { TEXT2 });
    resp
}

/// Segmented control. Returns true when the value changed.
pub fn segmented<T: PartialEq + Copy>(ui: &mut Ui, value: &mut T, options: &[(T, &str)]) -> bool {
    let mut changed = false;
    egui::Frame::NONE.fill(BG_DEEP).stroke(Stroke::new(1.0, HAIR)).corner_radius(cr(8)).inner_margin(Margin::same(2)).show(ui, |ui| {
        ui.spacing_mut().item_spacing.x = 2.0;
        ui.horizontal(|ui| {
            for (v, label) in options {
                let on = *value == *v;
                let galley = ui.painter().layout_no_wrap(label.to_string(), f(13.0), TEXT);
                let size = vec2(galley.size().x + 20.0, 28.0);
                let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
                if on {
                    ui.painter().rect_filled(rect, cr(6), RAISED_HI);
                } else if resp.hovered() {
                    ui.painter().rect_filled(rect, cr(6), CARD);
                }
                ui.painter().text(rect.center(), egui::Align2::CENTER_CENTER, *label, f(13.0), if on { TEXT } else { TEXT2 });
                if resp.clicked() && !on {
                    *value = *v;
                    changed = true;
                }
            }
        });
    });
    changed
}

/// Thin progress bar.
pub fn progress_bar(ui: &mut Ui, width: f32, frac: f32, color: Color32) {
    let (rect, _) = ui.allocate_exact_size(vec2(width, 4.0), Sense::hover());
    ui.painter().rect_filled(rect, cr(2), RAISED_HI);
    let mut fill = rect;
    fill.set_width(rect.width() * frac.clamp(0.0, 1.0));
    if fill.width() > 0.5 {
        ui.painter().rect_filled(fill, cr(2), color);
    }
}

pub fn dot(ui: &mut Ui, color: Color32, size: f32) {
    let (rect, _) = ui.allocate_exact_size(vec2(size, size), Sense::hover());
    ui.painter().circle_filled(rect.center(), size / 2.0, color);
}

/// Pick one of the clip colors.
pub fn clip_picker(ui: &mut Ui, value: &mut u8) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        for i in 0..CLIP.len() as u8 {
            let (rect, resp) = ui.allocate_exact_size(vec2(20.0, 20.0), Sense::click());
            let resp = resp.on_hover_text(CLIP_NAMES[i as usize]);
            ui.painter().circle_filled(rect.center(), 8.0, clip(i));
            if *value == i {
                ui.painter().circle_stroke(rect.center(), 10.0, Stroke::new(1.5, TEXT));
            }
            if resp.clicked() {
                *value = i;
                changed = true;
            }
        }
    });
    changed
}

/// Field label above an input, as used in every inspector.
pub fn field_label(ui: &mut Ui, text: &str) {
    ui.add_space(4.0);
    ui.label(RichText::new(text).font(f(12.0)).color(MUTED));
}

pub fn text_field(ui: &mut Ui, value: &mut String, hint: &str) -> Response {
    ui.add(egui::TextEdit::singleline(value).hint_text(RichText::new(hint).color(MUTED)).desired_width(f32::INFINITY).margin(vec2(8.0, 6.0)))
}

pub fn text_area(ui: &mut Ui, value: &mut String, hint: &str, rows: usize) -> Response {
    ui.add(
        egui::TextEdit::multiline(value)
            .hint_text(RichText::new(hint).color(MUTED))
            .desired_width(f32::INFINITY)
            .desired_rows(rows)
            .margin(vec2(8.0, 6.0)),
    )
}

/// The signature: a playhead. A thin ember line with a small cap, marking "now".
pub fn playhead(painter: &egui::Painter, x: f32, top: f32, bottom: f32) {
    painter.line_segment([pos2(x, top + 6.0), pos2(x, bottom)], Stroke::new(1.5, accent()));
    painter.add(Shape::convex_polygon(
        vec![pos2(x - 5.0, top), pos2(x + 5.0, top), pos2(x + 5.0, top + 4.0), pos2(x, top + 9.0), pos2(x - 5.0, top + 4.0)],
        accent(),
        Stroke::NONE,
    ));
}

pub fn hairline_h(ui: &mut Ui) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.0), Sense::hover());
    ui.painter().rect_filled(rect, 0.0, HAIR);
}

pub fn initials(name: &str) -> String {
    let mut out = String::new();
    for w in name.split_whitespace().take(2) {
        if let Some(c) = w.chars().next() {
            out.extend(c.to_uppercase());
        }
    }
    if out.is_empty() { "?".into() } else { out }
}

pub fn avatar(painter: &egui::Painter, center: Pos2, radius: f32, name: &str, color: Color32) {
    painter.circle_filled(center, radius, color);
    painter.text(center, egui::Align2::CENTER_CENTER, initials(name), fm(radius * 0.8), ink_on(color));
}

pub fn money(currency: &str, v: f64) -> String {
    let neg = v < 0.0;
    let whole = v.abs().round() as i64;
    let s = whole.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    format!("{}{}{}", if neg { "-" } else { "" }, currency, out)
}

/// Stat card: label, big tabular figure, a comparison line.
pub fn stat_card(ui: &mut Ui, width: f32, label: &str, value: &str, note: &str, note_color: Color32) {
    ui.allocate_ui_with_layout(vec2(width, 112.0), egui::Layout::top_down(egui::Align::Min), |ui| {
        panel_frame(20).show(ui, |ui| {
            ui.set_width(width - 40.0);
            ui.set_height(72.0);
            ui.spacing_mut().item_spacing.y = 6.0;
            ui.label(RichText::new(label).font(f(13.0)).color(TEXT2));
            ui.label(RichText::new(value).font(fm(28.0)).color(TEXT));
            ui.label(RichText::new(note).font(f(12.0)).color(note_color));
        });
    });
}

pub fn rect_hair(painter: &egui::Painter, rect: Rect, radius: u8) {
    painter.rect_stroke(rect, cr(radius), Stroke::new(1.0, HAIR), StrokeKind::Inside);
}

pub fn v2(x: f32, y: f32) -> Vec2 {
    vec2(x, y)
}
