//! 视觉系统：深色玻璃 + Aqua 强调色，参考 Spatial Aero Minimalism。

use std::sync::Arc;

use eframe::egui::{
    self, Color32, Context, FontData, FontDefinitions, FontFamily, FontId, Frame, Mesh, Response,
    RichText, Sense, Stroke, TextStyle, Vec2,
};
use egui::epaint::Vertex;

pub const AQUA: Color32 = Color32::from_rgb(64, 231, 217);
pub const AQUA_DEEP: Color32 = Color32::from_rgb(11, 143, 137);
pub const AQUA_SOFT: Color32 = Color32::from_rgb(132, 240, 230);
pub const TEXT_1: Color32 = rgba(255, 255, 255, 246);
pub const TEXT_2: Color32 = rgba(214, 232, 244, 190);
pub const TEXT_3: Color32 = rgba(178, 203, 222, 140);
pub const TEXT_4: Color32 = rgba(154, 181, 204, 92);
pub const HAIRLINE: Color32 = rgba(255, 255, 255, 22);
pub const HAIRLINE_STRONG: Color32 = rgba(255, 255, 255, 40);
pub const DANGER: Color32 = Color32::from_rgb(255, 118, 118);
pub const SUCCESS: Color32 = Color32::from_rgb(126, 226, 168);
pub const WARN: Color32 = Color32::from_rgb(255, 206, 110);

pub const RADIUS_SM: u8 = 9;
pub const RADIUS_MD: u8 = 12;
pub const RADIUS_LG: u8 = 18;
pub const SIDEBAR_W: f32 = 232.0;
pub const MARGIN: f32 = 14.0;

pub const fn rgba(r: u8, g: u8, b: u8, a: u8) -> Color32 {
    Color32::from_rgba_premultiplied(
        (r as u32 * a as u32 / 255) as u8,
        (g as u32 * a as u32 / 255) as u8,
        (b as u32 * a as u32 / 255) as u8,
        a,
    )
}

pub fn with_alpha(color: Color32, alpha: u8) -> Color32 {
    if color.a() == 0 {
        return Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), alpha);
    }
    let factor = alpha as f32 / color.a() as f32;
    Color32::from_rgba_premultiplied(
        (color.r() as f32 * factor).round().clamp(0.0, 255.0) as u8,
        (color.g() as f32 * factor).round().clamp(0.0, 255.0) as u8,
        (color.b() as f32 * factor).round().clamp(0.0, 255.0) as u8,
        alpha,
    )
}

const FAMILY_DISPLAY: &str = "steg-display";
const FAMILY_LIGHT: &str = "steg-light";

pub fn display(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(FAMILY_DISPLAY.into()))
}

pub fn light(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(FAMILY_LIGHT.into()))
}

fn try_load(path: &str) -> Option<FontData> {
    std::fs::read(path)
        .ok()
        .map(FontData::from_owned)
}

pub fn setup(ctx: &Context) {
    let mut fonts = FontDefinitions::default();
    let defaults = fonts
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();

    let regular = try_load(r"C:\Windows\Fonts\segoeui.ttf");
    let bold = try_load(r"C:\Windows\Fonts\segoeuib.ttf");
    let light = try_load(r"C:\Windows\Fonts\segoeuil.ttf");
    let cjk = try_load(r"C:\Windows\Fonts\msyh.ttc")
        .or_else(|| try_load(r"C:\Windows\Fonts\simhei.ttf"))
        .or_else(|| try_load(r"C:\Windows\Fonts\simsun.ttc"));

    let mut proportional: Vec<String> = Vec::new();
    if let Some(font) = regular {
        fonts.font_data.insert("steg_regular".into(), Arc::new(font));
        proportional.push("steg_regular".into());
    }
    if let Some(font) = cjk.clone() {
        fonts.font_data.insert("steg_cjk".into(), Arc::new(font));
        proportional.push("steg_cjk".into());
    }
    proportional.extend(defaults.iter().cloned());

    let mut display_family: Vec<String> = Vec::new();
    if let Some(font) = bold {
        fonts.font_data.insert("steg_bold".into(), Arc::new(font));
        display_family.push("steg_bold".into());
    }
    if let Some(font) = cjk.clone() {
        fonts.font_data.insert("steg_cjk_bold".into(), Arc::new(font));
        display_family.push("steg_cjk_bold".into());
    }
    display_family.extend(proportional.iter().cloned());

    let mut light_family: Vec<String> = Vec::new();
    if let Some(font) = light {
        fonts.font_data.insert("steg_light".into(), Arc::new(font));
        light_family.push("steg_light".into());
    }
    if let Some(font) = cjk {
        fonts.font_data.insert("steg_cjk_light".into(), Arc::new(font));
        light_family.push("steg_cjk_light".into());
    }
    light_family.extend(proportional.iter().cloned());

    fonts
        .families
        .insert(FontFamily::Proportional, proportional.clone());
    fonts
        .families
        .insert(FontFamily::Name(FAMILY_DISPLAY.into()), display_family);
    fonts
        .families
        .insert(FontFamily::Name(FAMILY_LIGHT.into()), light_family);
    if let Some(mono) = fonts.families.get(&FontFamily::Monospace).cloned() {
        let mut mono_family = mono;
        if let Some(cjk_font) = proportional.get(1) {
            mono_family.push(cjk_font.clone());
        }
        fonts.families.insert(FontFamily::Monospace, mono_family);
    }
    ctx.set_fonts(fonts);
    apply_style(ctx);
}

/// 每帧强制重新应用自定义深色视觉，避免 eframe 跟随系统主题把 TextEdit 重置成白底。
pub fn apply_style(ctx: &Context) {
    let mut visuals = egui::Visuals::dark();
    visuals.panel_fill = Color32::TRANSPARENT;
    visuals.window_fill = rgba(8, 14, 22, 245);
    visuals.extreme_bg_color = rgba(10, 18, 27, 245);
    visuals.faint_bg_color = rgba(255, 255, 255, 12);
    visuals.override_text_color = Some(TEXT_1);
    visuals.widgets.noninteractive.bg_stroke = Stroke::NONE;
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, TEXT_2);
    visuals.widgets.inactive.bg_fill = rgba(255, 255, 255, 10);
    visuals.widgets.inactive.weak_bg_fill = rgba(255, 255, 255, 8);
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, HAIRLINE);
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, TEXT_2);
    visuals.widgets.hovered.bg_fill = rgba(255, 255, 255, 22);
    visuals.widgets.hovered.weak_bg_fill = rgba(255, 255, 255, 16);
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, with_alpha(AQUA, 90));
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, TEXT_1);
    visuals.widgets.active.bg_fill = rgba(255, 255, 255, 30);
    visuals.widgets.active.weak_bg_fill = rgba(255, 255, 255, 24);
    visuals.widgets.active.bg_stroke = Stroke::new(1.0_f32, AQUA);
    visuals.selection.bg_fill = rgba(64, 231, 217, 64);
    visuals.selection.stroke = Stroke::new(1.0_f32, AQUA);
    visuals.window_shadow = egui::epaint::Shadow::NONE;
    visuals.popup_shadow = egui::epaint::Shadow::NONE;
    visuals.widgets.noninteractive.corner_radius = egui::CornerRadius::same(RADIUS_SM);
    visuals.widgets.inactive.corner_radius = egui::CornerRadius::same(RADIUS_SM);
    visuals.widgets.hovered.corner_radius = egui::CornerRadius::same(RADIUS_SM);
    visuals.widgets.active.corner_radius = egui::CornerRadius::same(RADIUS_SM);
    ctx.set_visuals(visuals);

    ctx.style_mut(|style| {
        style.spacing.item_spacing = egui::vec2(8.0, 8.0);
        style.spacing.button_padding = egui::vec2(12.0, 7.0);
        style.spacing.scroll = egui::style::ScrollStyle::thin();
        style.animation_time = 0.15;
        style.interaction.tooltip_delay = 0.45;
        style.interaction.selectable_labels = false;
        style.text_styles.insert(TextStyle::Heading, display(22.0));
        style.text_styles.insert(TextStyle::Body, FontId::proportional(13.5));
        style.text_styles.insert(TextStyle::Button, FontId::proportional(13.0));
        style.text_styles.insert(TextStyle::Small, FontId::proportional(11.0));
        style.text_styles.insert(TextStyle::Monospace, FontId::monospace(12.0));
    });
}

/// 程序化环境壁纸：冷色渐变 + 三团离焦光晕。
pub fn paint_background(ctx: &Context) {
    let rect = ctx.screen_rect();
    let painter = ctx.layer_painter(egui::LayerId::background());
    gradient_rect(
        &painter,
        rect,
        Color32::from_rgb(8, 16, 26),
        Color32::from_rgb(7, 12, 19),
    );
    glow(
        &painter,
        egui::pos2(rect.left() + rect.width() * 0.18, rect.top() + rect.height() * 0.12),
        rect.width() * 0.42,
        rgba(28, 170, 180, 36),
    );
    glow(
        &painter,
        egui::pos2(rect.right() - rect.width() * 0.12, rect.top() + rect.height() * 0.58),
        rect.width() * 0.38,
        rgba(52, 94, 190, 30),
    );
    glow(
        &painter,
        egui::pos2(rect.left() + rect.width() * 0.46, rect.bottom() + 40.0),
        rect.width() * 0.46,
        rgba(19, 92, 112, 24),
    );
    // 上方冷色薄雾，给玻璃面板提供折射感。
    painter.rect_filled(
        egui::Rect::from_min_max(
            egui::pos2(rect.left(), rect.top()),
            egui::pos2(rect.right(), rect.top() + 150.0),
        ),
        0.0,
        rgba(90, 160, 180, 10),
    );
}

fn gradient_rect(painter: &egui::Painter, rect: egui::Rect, top: Color32, bottom: Color32) {
    let mut mesh = Mesh::default();
    mesh.vertices.push(Vertex {
        pos: rect.left_top(),
        uv: egui::epaint::WHITE_UV,
        color: top,
    });
    mesh.vertices.push(Vertex {
        pos: rect.right_top(),
        uv: egui::epaint::WHITE_UV,
        color: top,
    });
    mesh.vertices.push(Vertex {
        pos: rect.right_bottom(),
        uv: egui::epaint::WHITE_UV,
        color: bottom,
    });
    mesh.vertices.push(Vertex {
        pos: rect.left_bottom(),
        uv: egui::epaint::WHITE_UV,
        color: bottom,
    });
    mesh.indices.extend_from_slice(&[0, 1, 2, 0, 2, 3]);
    painter.add(egui::Shape::mesh(mesh));
}

fn glow(painter: &egui::Painter, center: egui::Pos2, radius: f32, color: Color32) {
    let mut mesh = Mesh::default();
    mesh.vertices.push(Vertex {
        pos: center,
        uv: egui::epaint::WHITE_UV,
        color,
    });
    let segments = 64usize;
    for index in 0..=segments {
        let angle = std::f32::consts::TAU * index as f32 / segments as f32;
        mesh.vertices.push(Vertex {
            pos: center + egui::vec2(angle.cos(), angle.sin()) * radius,
            uv: egui::epaint::WHITE_UV,
            color: Color32::TRANSPARENT,
        });
        if index > 0 {
            mesh.indices
                .extend_from_slice(&[0, index as u32, index as u32 + 1]);
        }
    }
    painter.add(egui::Shape::mesh(mesh));
}

pub fn glass(alpha: u8, radius: u8) -> Frame {
    Frame::new()
        .fill(rgba(8, 15, 24, alpha))
        .stroke(Stroke::new(1.0_f32, HAIRLINE))
        .corner_radius(egui::CornerRadius::same(radius))
        .inner_margin(egui::Margin::same(16))
}

pub fn floating_card(alpha: u8) -> Frame {
    Frame::new()
        .fill(rgba(11, 19, 29, alpha))
        .stroke(Stroke::new(1.0_f32, HAIRLINE))
        .corner_radius(egui::CornerRadius::same(RADIUS_MD))
        .inner_margin(egui::Margin::same(14))
}

pub fn hairline(ui: &mut egui::Ui) {
    let width = ui.available_width();
    let (response, painter) =
        ui.allocate_painter(Vec2::new(width, 1.0), Sense::hover());
    painter.rect_filled(response.rect, 0.0, HAIRLINE);
}

pub fn page_header(ui: &mut egui::Ui, title: &str, subtitle: &str) {
    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.label(RichText::new(title).font(display(26.0)).color(TEXT_1));
            ui.label(RichText::new(subtitle).font(light(12.5)).color(TEXT_3));
        });
    });
    ui.add_space(8.0);
    hairline(ui);
    ui.add_space(10.0);
}

pub fn badge(ui: &mut egui::Ui, text: &str, color: Color32) {
    let response = ui.add(
        egui::Button::new(
            RichText::new(text)
                .font(FontId::proportional(11.0))
                .color(color),
        )
        .fill(with_alpha(color, 22))
        .stroke(Stroke::new(1.0_f32, with_alpha(color, 60)))
        .corner_radius(egui::CornerRadius::same(7)),
    );
    response.on_hover_text(text);
}

pub fn chip(ui: &mut egui::Ui, text: &str, selected: bool) -> Response {
    let fill = if selected {
        rgba(64, 231, 217, 34)
    } else {
        rgba(255, 255, 255, 10)
    };
    let stroke = if selected {
        Stroke::new(1.0_f32, with_alpha(AQUA, 150))
    } else {
        Stroke::new(1.0_f32, HAIRLINE)
    };
    let color = if selected { AQUA_SOFT } else { TEXT_2 };
    ui.add(
        egui::Button::new(RichText::new(text).color(color).font(FontId::proportional(12.5)))
            .fill(fill)
            .stroke(stroke)
            .corner_radius(egui::CornerRadius::same(RADIUS_SM)),
    )
}

pub fn primary_button(text: &str) -> egui::Button<'static> {
    egui::Button::new(
        RichText::new(text)
            .color(Color32::from_rgb(4, 22, 22))
            .font(FontId::proportional(13.0))
            .strong(),
    )
    .fill(AQUA)
    .stroke(Stroke::new(1.0_f32, with_alpha(Color32::WHITE, 120)))
    .corner_radius(egui::CornerRadius::same(RADIUS_SM))
}

pub fn secondary_button(text: &str) -> egui::Button<'static> {
    egui::Button::new(RichText::new(text).color(TEXT_1).font(FontId::proportional(13.0)))
        .fill(rgba(255, 255, 255, 12))
        .stroke(Stroke::new(1.0_f32, HAIRLINE_STRONG))
        .corner_radius(egui::CornerRadius::same(RADIUS_SM))
}

pub enum NavIcon {
    Image,
    Audio,
    Text,
    File,
}

pub fn nav_item(ui: &mut egui::Ui, icon: NavIcon, label: &str, selected: bool) -> Response {
    let width = ui.available_width();
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, 44.0), Sense::click());
    let hovered = ui
        .ctx()
        .animate_bool_with_time(response.id.with("hover"), response.hovered(), 0.12);
    let painter = ui.painter();
    if selected {
        painter.rect_filled(rect, RADIUS_SM as f32, rgba(64, 231, 217, 28));
        painter.rect_filled(
            egui::Rect::from_min_size(rect.left_top(), Vec2::new(2.5, rect.height())),
            2.0,
            AQUA,
        );
    } else if hovered > 0.0 {
        painter.rect_filled(
            rect,
            RADIUS_SM as f32,
            rgba(255, 255, 255, (hovered * 18.0) as u8),
        );
    }
    let icon_rect =
        egui::Rect::from_center_size(egui::pos2(rect.left() + 23.0, rect.center().y), Vec2::splat(17.0));
    draw_icon(
        painter,
        icon,
        icon_rect,
        if selected { AQUA } else { TEXT_3 },
    );
    painter.text(
        egui::pos2(rect.left() + 46.0, rect.center().y),
        egui::Align2::LEFT_CENTER,
        label,
        FontId::proportional(14.0),
        if selected { TEXT_1 } else { TEXT_2 },
    );
    response
}

pub fn brand(ui: &mut egui::Ui) {
    ui.horizontal(|ui| {
        let (rect, _) = ui.allocate_exact_size(Vec2::splat(38.0), Sense::hover());
        let painter = ui.painter();
        let center = rect.center();
        let points = [
            center + egui::vec2(0.0, -13.0),
            center + egui::vec2(13.0, 0.0),
            center + egui::vec2(0.0, 13.0),
            center + egui::vec2(-13.0, 0.0),
        ];
        painter.add(egui::Shape::convex_polygon(
            points.to_vec(),
            rgba(64, 231, 217, 34),
            Stroke::new(1.0_f32, AQUA),
        ));
        painter.circle_filled(center, 3.5, AQUA);
        ui.vertical(|ui| {
            ui.label(RichText::new("StegLab").font(display(20.0)).color(TEXT_1));
            ui.label(
                RichText::new("STEGO TOOLKIT")
                    .font(FontId::proportional(9.0))
                    .color(TEXT_4),
            );
        });
    });
}

fn draw_icon(painter: &egui::Painter, icon: NavIcon, rect: egui::Rect, color: Color32) {
    let stroke = Stroke::new(1.5_f32, color);
    match icon {
        NavIcon::Image => {
            painter.rect_stroke(rect, 2.0, stroke, egui::StrokeKind::Inside);
            painter.circle_filled(
                egui::pos2(rect.left() + rect.width() * 0.32, rect.top() + rect.height() * 0.32),
                1.8,
                color,
            );
            painter.line_segment(
                [
                    egui::pos2(rect.left() + 2.0, rect.bottom() - 4.0),
                    egui::pos2(rect.center().x, rect.top() + rect.height() * 0.52),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    egui::pos2(rect.center().x, rect.top() + rect.height() * 0.52),
                    egui::pos2(rect.right() - 2.0, rect.bottom() - 4.0),
                ],
                stroke,
            );
        }
        NavIcon::Audio => {
            let bars = [0.25f32, 0.55, 0.85, 0.45, 0.7];
            for (index, height) in bars.iter().enumerate() {
                let x = rect.left() + 2.0 + index as f32 * 3.1;
                let half = rect.height() * height * 0.5;
                painter.line_segment(
                    [
                        egui::pos2(x, rect.center().y - half),
                        egui::pos2(x, rect.center().y + half),
                    ],
                    Stroke::new(1.6_f32, color),
                );
            }
        }
        NavIcon::Text => {
            for index in 0..3 {
                let y = rect.top() + 4.0 + index as f32 * 5.0;
                let end = if index == 2 {
                    rect.left() + rect.width() * 0.65
                } else {
                    rect.right() - 2.0
                };
                painter.line_segment(
                    [egui::pos2(rect.left() + 2.0, y), egui::pos2(end, y)],
                    stroke,
                );
            }
        }
        NavIcon::File => {
            let mut points = vec![
                egui::pos2(rect.left() + 3.0, rect.top() + 1.0),
                egui::pos2(rect.right() - 6.0, rect.top() + 1.0),
                egui::pos2(rect.right() - 1.0, rect.top() + 6.0),
                egui::pos2(rect.right() - 1.0, rect.bottom() - 1.0),
                egui::pos2(rect.left() + 3.0, rect.bottom() - 1.0),
            ];
            points.push(points[0]);
            painter.add(egui::Shape::closed_line(points, stroke));
            painter.line_segment(
                [
                    egui::pos2(rect.right() - 6.0, rect.top() + 1.0),
                    egui::pos2(rect.right() - 6.0, rect.top() + 6.0),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    egui::pos2(rect.right() - 6.0, rect.top() + 6.0),
                    egui::pos2(rect.right() - 1.0, rect.top() + 6.0),
                ],
                stroke,
            );
        }
    }
}

pub fn muted(text: impl Into<String>) -> RichText {
    RichText::new(text.into()).font(FontId::proportional(11.5)).color(TEXT_3)
}
