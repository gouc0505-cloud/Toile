//! Studio palette: a self-healing cutting mat (green-black) with tailor's-chalk pink accents.

use eframe::egui::{self, Color32, Margin, Stroke, Visuals};

pub const MAT: Color32 = Color32::from_rgb(26, 55, 46);
pub const GRID: Color32 = Color32::from_rgb(34, 70, 58);
pub const GRID5: Color32 = Color32::from_rgb(45, 88, 72);
pub const GRID10: Color32 = Color32::from_rgb(75, 133, 113);
/// Grid numbers along the edges.
pub const RULER: Color32 = GRID10;
pub const PANEL: Color32 = Color32::from_rgb(19, 28, 25);
pub const RAISED: Color32 = Color32::from_rgb(25, 36, 31);
pub const HOVER: Color32 = Color32::from_rgb(34, 48, 42);
pub const LINE: Color32 = Color32::from_rgb(40, 56, 49);
pub const INK: Color32 = Color32::from_rgb(228, 234, 229);
pub const MUTED: Color32 = Color32::from_rgb(141, 158, 150);
pub const ACCENT: Color32 = Color32::from_rgb(255, 95, 150);
/// The selected edge and corner.
pub const PINK: Color32 = ACCENT;
pub const OK: Color32 = Color32::from_rgb(76, 194, 138);
pub const WARN: Color32 = Color32::from_rgb(228, 166, 43);
pub const BAD: Color32 = Color32::from_rgb(240, 106, 106);
/// Constraint markers on the table.
pub const CONSTRAINT: Color32 = Color32::from_rgb(229, 57, 70);
pub const CONSTRAINT_INK: Color32 = Color32::WHITE;
pub const FRONT_FILL: Color32 = Color32::from_rgba_premultiplied(40, 38, 34, 40);
pub const BACK_FILL: Color32 = Color32::from_rgba_premultiplied(28, 33, 38, 36);

pub const SEAM_COLORS: [Color32; 10] = [
    Color32::from_rgb(47, 127, 193),
    Color32::from_rgb(214, 138, 12),
    Color32::from_rgb(129, 80, 208),
    Color32::from_rgb(26, 156, 140),
    Color32::from_rgb(212, 71, 90),
    Color32::from_rgb(95, 143, 36),
    Color32::from_rgb(196, 98, 26),
    Color32::from_rgb(61, 88, 212),
    Color32::from_rgb(164, 63, 160),
    Color32::from_rgb(44, 143, 79),
];

/// Instrument Serif (regular and italic) for titles and the magazine cover, Instrument Sans for
/// small capitals on it (all SIL Open Font License, in assets/fonts).
pub fn serif(size: f32) -> egui::FontId {
    egui::FontId::new(size, egui::FontFamily::Name("serif".into()))
}
pub fn serif_italic(size: f32) -> egui::FontId {
    egui::FontId::new(size, egui::FontFamily::Name("serif-italic".into()))
}
pub fn sans(size: f32) -> egui::FontId {
    egui::FontId::new(size, egui::FontFamily::Name("sans".into()))
}

fn install_fonts(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    for (name, bytes) in [
        ("instrument-serif", &include_bytes!("../assets/fonts/InstrumentSerif-Regular.ttf")[..]),
        ("instrument-serif-italic", &include_bytes!("../assets/fonts/InstrumentSerif-Italic.ttf")[..]),
        ("instrument-sans", &include_bytes!("../assets/fonts/InstrumentSans-Regular.ttf")[..]),
    ] {
        fonts.font_data.insert(name.to_owned(), egui::FontData::from_static(bytes));
    }
    for (family, font) in [("serif", "instrument-serif"), ("serif-italic", "instrument-serif-italic"), ("sans", "instrument-sans")] {
        // fall back on the default fonts for anything these don't have (symbols)
        let mut list = vec![font.to_owned()];
        list.extend(fonts.families.get(&egui::FontFamily::Proportional).cloned().unwrap_or_default());
        fonts.families.insert(egui::FontFamily::Name(family.into()), list);
    }
    ctx.set_fonts(fonts);
}

pub fn apply(ctx: &egui::Context) {
    install_fonts(ctx);
    let mut v = Visuals::dark();
    v.panel_fill = PANEL;
    v.window_fill = RAISED;
    v.extreme_bg_color = Color32::from_rgb(14, 20, 18);
    v.faint_bg_color = RAISED;
    v.selection.bg_fill = ACCENT.gamma_multiply(0.55);
    v.selection.stroke = stroke(1.0, ACCENT);
    v.hyperlink_color = ACCENT;
    v.widgets.noninteractive.bg_stroke = stroke(1.0, LINE);
    v.widgets.noninteractive.fg_stroke = stroke(1.0, INK);
    v.widgets.inactive.bg_fill = RAISED;
    v.widgets.inactive.weak_bg_fill = RAISED;
    v.widgets.hovered.bg_fill = HOVER;
    v.widgets.hovered.weak_bg_fill = HOVER;
    v.widgets.active.bg_fill = ACCENT.gamma_multiply(0.7);
    v.slider_trailing_fill = true;
    ctx.set_visuals(v);
    ctx.style_mut(|s| {
        s.spacing.item_spacing = egui::vec2(8.0, 7.0);
        s.spacing.button_padding = egui::vec2(10.0, 5.0);
        s.spacing.slider_width = 190.0;
    });
}

pub fn panel_frame() -> egui::Frame {
    egui::Frame::none().fill(PANEL).inner_margin(Margin::same(14.0))
}

/// A section title in the side panel: larger, with room above it and a rule underneath, so the
/// sections are easy to tell apart at a glance.
pub fn section(ui: &mut egui::Ui, title: &str) {
    ui.add_space(16.0);
    ui.label(egui::RichText::new(title.to_uppercase()).size(14.0).strong().extra_letter_spacing(1.2).color(ACCENT));
    let r = ui.available_rect_before_wrap();
    ui.painter().hline(r.left()..=r.right(), r.top() + 1.0, Stroke::new(1.5_f32, ACCENT.gamma_multiply(0.45)));
    ui.add_space(8.0);
}

pub fn c32(c: [u8; 3]) -> Color32 {
    Color32::from_rgb(c[0], c[1], c[2])
}

pub fn stroke(width: f32, color: Color32) -> Stroke {
    Stroke::new(width, color)
}
