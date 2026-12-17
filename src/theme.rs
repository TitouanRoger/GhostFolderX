use eframe::egui::{self, Color32, Rounding, Stroke};
use std::sync::atomic::{AtomicBool, Ordering};

static LIGHT: AtomicBool = AtomicBool::new(false);

pub fn set_light(light: bool) {
    LIGHT.store(light, Ordering::Relaxed);
}

pub fn is_light() -> bool {
    LIGHT.load(Ordering::Relaxed)
}

fn pick(dark: Color32, light: Color32) -> Color32 {
    if is_light() { light } else { dark }
}

pub fn accent() -> Color32 {
    pick(Color32::from_rgb(0x22, 0xe0, 0x6a), Color32::from_rgb(0x12, 0xa1, 0x50))
}

pub fn bg() -> Color32 {
    pick(Color32::from_rgb(0x0b, 0x0f, 0x14), Color32::from_rgb(0xf4, 0xf6, 0xf8))
}

pub fn card() -> Color32 {
    pick(Color32::from_rgb(0x12, 0x18, 0x20), Color32::from_rgb(0xff, 0xff, 0xff))
}

pub fn card_border() -> Color32 {
    pick(Color32::from_rgb(0x1c, 0x26, 0x30), Color32::from_rgb(0xdd, 0xe3, 0xea))
}

pub fn input_bg() -> Color32 {
    pick(Color32::from_rgb(0x0f, 0x15, 0x1c), Color32::from_rgb(0xff, 0xff, 0xff))
}

pub fn button() -> Color32 {
    pick(Color32::from_rgb(0x18, 0x21, 0x2b), Color32::from_rgb(0xee, 0xf1, 0xf5))
}

pub fn border() -> Color32 {
    pick(Color32::from_rgb(0x26, 0x33, 0x40), Color32::from_rgb(0xc7, 0xd0, 0xda))
}

pub fn text() -> Color32 {
    pick(Color32::from_rgb(0xd7, 0xdd, 0xe4), Color32::from_rgb(0x1c, 0x25, 0x30))
}

pub fn subtle() -> Color32 {
    pick(Color32::from_rgb(0x6f, 0x82, 0x94), Color32::from_rgb(0x5d, 0x6b, 0x7a))
}

pub fn danger_color() -> Color32 {
    pick(Color32::from_rgb(0xe5, 0x48, 0x4d), Color32::from_rgb(0xd3, 0x3a, 0x3f))
}

pub fn on_accent() -> Color32 {
    pick(Color32::from_rgb(0x04, 0x21, 0x0f), Color32::from_rgb(0xff, 0xff, 0xff))
}

pub fn strong_text() -> Color32 {
    pick(Color32::WHITE, Color32::from_rgb(0x0b, 0x12, 0x1a))
}

pub fn resolve(setting: &str, ctx: &egui::Context) -> bool {
    match setting {
        "light" => true,
        "system" => ctx.system_theme().map(|t| t == egui::Theme::Light).unwrap_or(false),
        _ => false,
    }
}

pub fn apply(ctx: &egui::Context) {
    let mut v = if is_light() { egui::Visuals::light() } else { egui::Visuals::dark() };
    v.override_text_color = Some(text());
    v.panel_fill = bg();
    v.window_fill = card();
    v.window_stroke = Stroke::new(1.0_f32, border());
    v.window_rounding = Rounding::same(10.0);
    v.extreme_bg_color = input_bg();
    v.faint_bg_color = pick(Color32::from_rgb(0x11, 0x18, 0x20), Color32::from_rgb(0xed, 0xf1, 0xf5));
    v.selection.bg_fill = pick(Color32::from_rgb(0x16, 0x30, 0x1f), Color32::from_rgb(0xe3, 0xf4, 0xea));
    v.selection.stroke = Stroke::new(1.0_f32, accent());
    v.hyperlink_color = accent();
    let r = Rounding::same(5.0);
    for w in [&mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active, &mut v.widgets.open] {
        w.rounding = r;
    }
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, card_border());
    v.widgets.inactive.bg_fill = button();
    v.widgets.inactive.weak_bg_fill = button();
    v.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, border());
    v.widgets.hovered.bg_fill = button();
    v.widgets.hovered.weak_bg_fill = button();
    v.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, accent());
    v.widgets.active.bg_stroke = Stroke::new(1.0_f32, accent());
    v.widgets.noninteractive.rounding = Rounding::same(5.0);
    ctx.set_visuals(v);
    load_fonts(ctx);
    ctx.style_mut(|s| {
        s.spacing.item_spacing = egui::vec2(8.0, 8.0);
        s.spacing.button_padding = egui::vec2(14.0, 7.0);
    });
}

pub fn primary(text: impl Into<String>) -> egui::Button<'static> {
    egui::Button::new(egui::RichText::new(text.into()).color(on_accent()).strong()).fill(accent()).stroke(Stroke::NONE)
}

pub fn danger(text: impl Into<String>) -> egui::Button<'static> {
    egui::Button::new(egui::RichText::new(text.into()).color(Color32::WHITE).strong()).fill(danger_color()).stroke(Stroke::NONE)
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
        accent()
    } else if c >= 60 {
        Color32::from_rgb(0xf0, 0xb4, 0x29)
    } else {
        subtle()
    }
}
