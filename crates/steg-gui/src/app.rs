//! 主框架：左侧导航、玻璃内容区与底部状态条。

use eframe::egui;

use crate::theme;
use crate::views::{
    audio_view::AudioView, forensics_view::ForensicsView, image_view::ImageView,
    text_view::TextView,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Page {
    Image,
    Audio,
    Text,
    Forensics,
}

impl Page {
    fn label(self) -> &'static str {
        match self {
            Page::Image => "图像隐写",
            Page::Audio => "音频隐写",
            Page::Text => "文本隐写",
            Page::Forensics => "文件分析",
        }
    }
}

pub struct StegApp {
    page: Page,
    image: ImageView,
    audio: AudioView,
    text: TextView,
    forensics: ForensicsView,
}

impl StegApp {
    pub fn new() -> Self {
        let page = match std::env::var("STEGLAB_PAGE")
            .unwrap_or_default()
            .to_ascii_lowercase()
            .as_str()
        {
            "audio" => Page::Audio,
            "text" => Page::Text,
            "forensics" | "file" => Page::Forensics,
            _ => Page::Image,
        };
        Self {
            page,
            image: ImageView::new(),
            audio: AudioView::new(),
            text: TextView::new(),
            forensics: ForensicsView::new(),
        }
    }

    fn sidebar(&mut self, ctx: &egui::Context) {
        egui::SidePanel::left("steglab_sidebar")
            .exact_width(theme::SIDEBAR_W)
            .resizable(false)
            .frame(
                egui::Frame::new()
                    .fill(theme::rgba(7, 13, 21, 200))
                    .inner_margin(egui::Margin::same(16)),
            )
            .show(ctx, |ui| {
                theme::brand(ui);
                ui.add_space(22.0);
                if theme::nav_item(ui, theme::NavIcon::Image, "图像隐写", self.page == Page::Image)
                    .clicked()
                {
                    self.page = Page::Image;
                }
                if theme::nav_item(ui, theme::NavIcon::Audio, "音频隐写", self.page == Page::Audio)
                    .clicked()
                {
                    self.page = Page::Audio;
                }
                if theme::nav_item(ui, theme::NavIcon::Text, "文本隐写", self.page == Page::Text)
                    .clicked()
                {
                    self.page = Page::Text;
                }
                if theme::nav_item(
                    ui,
                    theme::NavIcon::File,
                    "文件分析",
                    self.page == Page::Forensics,
                )
                .clicked()
                {
                    self.page = Page::Forensics;
                }

                ui.with_layout(
                    egui::Layout::bottom_up(egui::Align::LEFT),
                    |ui| {
                        ui.add_space(4.0);
                        ui.label(
                            egui::RichText::new("Pure Rust · 离线运行")
                                .font(egui::FontId::proportional(10.0))
                                .color(theme::TEXT_4),
                        );
                        ui.add_space(2.0);
                        ui.label(
                            egui::RichText::new("图像 / 音频 / 文本 / CTF 取证")
                                .font(egui::FontId::proportional(10.0))
                                .color(theme::TEXT_4),
                        );
                        ui.add_space(10.0);
                        theme::hairline(ui);
                        ui.label(
                            egui::RichText::new(format!("当前：{}", self.page.label()))
                                .font(egui::FontId::proportional(10.0))
                                .color(theme::TEXT_3),
                        );
                        ui.label(
                            egui::RichText::new("快捷键 1–4 切换页面")
                                .font(egui::FontId::proportional(10.0))
                                .color(theme::TEXT_4),
                        );
                    },
                );
            });
    }

}

impl eframe::App for StegApp {
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        [0.012, 0.023, 0.035, 1.0]
    }

    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        theme::apply_style(ctx);
        theme::paint_background(ctx);

        ctx.input(|input| {
            if input.key_pressed(egui::Key::Num1) {
                self.page = Page::Image;
            }
            if input.key_pressed(egui::Key::Num2) {
                self.page = Page::Audio;
            }
            if input.key_pressed(egui::Key::Num3) {
                self.page = Page::Text;
            }
            if input.key_pressed(egui::Key::Num4) {
                self.page = Page::Forensics;
            }
        });

        self.sidebar(ctx);

        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(egui::Color32::TRANSPARENT)
                    .inner_margin(egui::Margin::same(theme::MARGIN as i8)),
            )
            .show(ctx, |ui| {
                theme::glass(178, theme::RADIUS_LG).show(ui, |ui| {
                    ui.set_min_height(ui.available_height());
                    match self.page {
                        Page::Image => self.image.ui(ui, ctx),
                        Page::Audio => self.audio.ui(ui, ctx),
                        Page::Text => self.text.ui(ui, ctx),
                        Page::Forensics => self.forensics.ui(ui, ctx),
                    }
                });
            });
    }
}
