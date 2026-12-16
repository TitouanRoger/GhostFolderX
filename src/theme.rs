use eframe::egui::{self, Color32, Rounding, Stroke};

pub const ACCENT: Color32 = Color32::from_rgb(0x22, 0xe0, 0x6a);
pub const BG: Color32 = Color32::from_rgb(0x0b, 0x0f, 0x14);
pub const CARD: Color32 = Color32::from_rgb(0x12, 0x18, 0x20);
pub const CARD_BORDER: Color32 = Color32::from_rgb(0x1c, 0x26, 0x30);
pub const INPUT_BG: Color32 = Color32::from_rgb(0x0f, 0x15, 0x1c);
pub const BUTTON: Color32 = Color32::from_rgb(0x18, 0x21, 0x2b);
pub const BORDER: Color32 = Color32::from_rgb(0x26, 0x33, 0x40);
pub const TEXT: Color32 = Color32::from_rgb(0xd7, 0xdd, 0xe4);
pub const SUBTLE: Color32 = Color32::from_rgb(0x6f, 0x82, 0x94);
pub const DANGER: Color32 = Color32::from_rgb(0xe5, 0x48, 0x4d);
pub const ON_ACCENT: Color32 = Color32::from_rgb(0x04, 0x21, 0x0f);

pub fn apply(ctx: &egui::Context) {
    let mut v = egui::Visuals::dark();
    v.override_text_color = Some(TEXT);
    v.panel_fill = BG;
    v.window_fill = CARD;
    v.window_stroke = Stroke::new(1.0_f32, BORDER);
    v.window_rounding = Rounding::same(10.0);
    v.extreme_bg_color = INPUT_BG;
    v.faint_bg_color = Color32::from_rgb(0x11, 0x18, 0x20);
    v.selection.bg_fill = Color32::from_rgb(0x16, 0x30, 0x1f);
    v.selection.stroke = Stroke::new(1.0_f32, ACCENT);
    v.hyperlink_color = ACCENT;
    let r = Rounding::same(5.0);
    for w in [&mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active, &mut v.widgets.open] {
        w.rounding = r;
    }
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, CARD_BORDER);
    v.widgets.inactive.bg_fill = BUTTON;
    v.widgets.inactive.weak_bg_fill = BUTTON;
    v.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, BORDER);
    v.widgets.hovered.bg_fill = BUTTON;
    v.widgets.hovered.weak_bg_fill = BUTTON;
    v.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, ACCENT);
    v.widgets.active.bg_stroke = Stroke::new(1.0_f32, ACCENT);
    v.widgets.noninteractive.rounding = Rounding::same(5.0);
    ctx.set_visuals(v);
    load_fonts(ctx);
    ctx.style_mut(|s| {
        s.spacing.item_spacing = egui::vec2(8.0, 8.0);
        s.spacing.button_padding = egui::vec2(14.0, 7.0);
    });
}

pub fn primary(text: impl Into<String>) -> egui::Button<'static> {
    egui::Button::new(egui::RichText::new(text.into()).color(ON_ACCENT).strong()).fill(ACCENT).stroke(Stroke::NONE)
}

pub fn danger(text: impl Into<String>) -> egui::Button<'static> {
    egui::Button::new(egui::RichText::new(text.into()).color(Color32::WHITE).strong()).fill(DANGER).stroke(Stroke::NONE)
}

fn load_fonts(ctx: &egui::Context) {
    let dir = std::env::var("WINDIR").unwrap_or_else(|_| r"C:\Windows".into());
    let read = |f: &str| std::fs::read(std::path::Path::new(&dir).join("Fonts").join(f)).ok();
    let mut fonts = egui::FontDefinitions::default();
    let mut added = Vec::new();
    for (name, file) in [("segoeui", "segoeui.ttf"), ("seguisym", "seguisym.ttf")] {
        if let Some(bytes) = read(file) {
            fonts.font_data.insert(name.into(), egui::FontData::from_owned(bytes));
            added.push(name.to_string());
        }
    }
    if added.is_empty() {
        return;
    }
    for fam in [egui::FontFamily::Proportional, egui::FontFamily::Monospace] {
        let prop = matches!(fam, egui::FontFamily::Proportional);
        let list = fonts.families.entry(fam).or_default();
        for (i, n) in added.iter().enumerate() {
            if prop && i == 0 {
                list.insert(0, n.clone());
            } else {
                list.push(n.clone());
            }
        }
    }
    ctx.set_fonts(fonts);
}

pub fn confidence_color(c: i32) -> Color32 {
    if c >= 80 {
        ACCENT
    } else if c >= 60 {
        Color32::from_rgb(0xf0, 0xb4, 0x29)
    } else {
        SUBTLE
    }
}
