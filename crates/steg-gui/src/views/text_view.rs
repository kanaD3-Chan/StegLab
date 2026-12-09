//! 文本隐写页：零宽字符、同形字、行尾空白、X 光透视与 Hex。

use eframe::egui;

use steg_core::payload::PayloadMode;
use steg_core::text_steg::{
    hex_dump,
    homoglyph::{self, HomoglyphOptions},
    stats,
    whitespace::{self, SnowOptions},
    zwc::{self, zero_width_label, ZwOptions},
};

use crate::assets;
use crate::theme;
use crate::views::{
    mode_combo, open_dialog, payload_options, save_dialog, section_label, show_status,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TextMethod {
    Zwc,
    Homoglyph,
    Whitespace,
}

impl TextMethod {
    fn label(self) -> &'static str {
        match self {
            TextMethod::Zwc => "零宽字符",
            TextMethod::Homoglyph => "Unicode 同形字",
            TextMethod::Whitespace => "行尾空白",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TextTab {
    Stego,
    Xray,
    Hex,
}

impl TextTab {
    fn label(self) -> &'static str {
        match self {
            TextTab::Stego => "载密文本",
            TextTab::Xray => "X 光透视",
            TextTab::Hex => "UTF-8 Hex",
        }
    }
}

pub struct TextView {
    carrier: String,
    secret: String,
    stego: String,
    extracted: String,
    method: TextMethod,
    mode: PayloadMode,
    passphrase: String,
    bits_per_line: u8,
    pad_lines: bool,
    output_tab: TextTab,
    status: String,
}

impl TextView {
    pub fn new() -> Self {
        Self {
            carrier: assets::sample_text(),
            secret: "STEG{T3XT_DEMO}".to_string(),
            stego: String::new(),
            extracted: String::new(),
            method: TextMethod::Zwc,
            mode: PayloadMode::Framed,
            passphrase: String::new(),
            bits_per_line: 8,
            pad_lines: false,
            output_tab: TextTab::Stego,
            status: "内置中英混排载体已就绪。".to_string(),
        }
    }

    pub fn ui(&mut self, ui: &mut egui::Ui, _ctx: &egui::Context) {
        theme::page_header(
            ui,
            "文本隐写",
            "零宽字符 · 同形字 · 行尾空白 · X 光透视 · UTF-8 Hex",
        );
        let height = ui.available_height();
        ui.horizontal(|ui| {
            ui.allocate_ui_with_layout(
                egui::vec2(438.0, height),
                egui::Layout::top_down(egui::Align::Min),
                |ui| self.input_panel(ui, height),
            );
            ui.add_space(10.0);
            let width = ui.available_width();
            ui.allocate_ui_with_layout(
                egui::vec2(width, height),
                egui::Layout::top_down(egui::Align::Min),
                |ui| self.output_panel(ui, height),
            );
        });
    }

    fn input_panel(&mut self, ui: &mut egui::Ui, height: f32) {
        let card_height = (height - 30.0).max(320.0);
        theme::floating_card(118).show(ui, |ui| {
            ui.set_width(422.0);
            ui.set_min_height(card_height - 32.0);
            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .max_height(card_height - 52.0)
                .show(ui, |ui| {
            ui.horizontal(|ui| {
                section_label(ui, "载体文本");
                ui.with_layout(
                    egui::Layout::right_to_left(egui::Align::Center),
                    |ui| {
                        if ui.button("Markdown").clicked() {
                            self.carrier = assets::sample_markdown();
                            self.stego.clear();
                            self.extracted.clear();
                            self.status = "已加载 Markdown 载体".to_string();
                        }
                        if ui.button("内置中文").clicked() {
                            self.carrier = assets::sample_text();
                            self.stego.clear();
                            self.extracted.clear();
                            self.status = "已加载内置载体".to_string();
                        }
                        if ui.button("打开…").clicked() {
                            self.open_text();
                        }
                    },
                );
            });
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                if ui.add(theme::primary_button("嵌入")).clicked() {
                    self.embed();
                }
                if ui.add(theme::secondary_button("从载密文本提取")).clicked() {
                    self.extract();
                }
                show_status(ui, &self.status);
            });
            ui.separator();
            egui::ScrollArea::vertical()
                .max_height(104.0)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.add(
                        egui::TextEdit::multiline(&mut self.carrier)
                            .desired_width(f32::INFINITY),
                    );
                });
            ui.add_space(4.0);
            section_label(ui, "秘密信息 / Flag");
            ui.add_sized(
                [ui.available_width(), 52.0],
                egui::TextEdit::multiline(&mut self.secret)
                    .desired_width(f32::INFINITY),
            );
            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                egui::ComboBox::from_label("算法")
                    .selected_text(self.method.label())
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut self.method, TextMethod::Zwc, "零宽字符");
                        ui.selectable_value(
                            &mut self.method,
                            TextMethod::Homoglyph,
                            "Unicode 同形字",
                        );
                        ui.selectable_value(
                            &mut self.method,
                            TextMethod::Whitespace,
                            "行尾空白",
                        );
                    });
                egui::CollapsingHeader::new("高级封包选项（Framed / 口令）")
                    .default_open(false)
                    .show(ui, |ui| {
                        mode_combo(ui, &mut self.mode);
                        ui.add(
                            egui::TextEdit::singleline(&mut self.passphrase)
                                .hint_text("可选口令")
                                .password(true),
                        );
                    });
            });
            if self.method == TextMethod::Whitespace {
                ui.horizontal(|ui| {
                    ui.add(egui::Slider::new(&mut self.bits_per_line, 1..=8).text("bit/行"));
                    ui.checkbox(&mut self.pad_lines, "容量不足时补空行");
                });
            }
            if !self.extracted.is_empty() {
                ui.separator();
                section_label(ui, "提取结果");
                ui.add(
                    egui::TextEdit::multiline(&mut self.extracted)
                        .desired_rows(2)
                        .desired_width(f32::INFINITY),
                );
            }
                });
        });
    }

    fn output_panel(&mut self, ui: &mut egui::Ui, height: f32) {
        let card_height = (height - 30.0).max(320.0);
        theme::floating_card(92).show(ui, |ui| {
            ui.set_min_height(card_height - 32.0);
            ui.horizontal_wrapped(|ui| {
                for tab in [TextTab::Stego, TextTab::Xray, TextTab::Hex] {
                    if theme::chip(ui, tab.label(), self.output_tab == tab).clicked() {
                        self.output_tab = tab;
                    }
                }
                ui.add_space(8.0);
                if ui
                    .add_enabled(
                        !self.stego.is_empty(),
                        theme::secondary_button("复制载密文本"),
                    )
                    .clicked()
                {
                    self.copy_stego(ui);
                }
                if ui
                    .add_enabled(!self.stego.is_empty(), theme::secondary_button("保存"))
                    .clicked()
                {
                    self.save_text();
                }
            });
            let current = if self.stego.is_empty() {
                self.carrier.as_str()
            } else {
                self.stego.as_str()
            };
            let stats = stats(current);
            ui.horizontal_wrapped(|ui| {
                ui.label(theme::muted(format!(
                    "{} 字符 / {} 字节 / {} 行",
                    stats.chars, stats.bytes, stats.lines
                )));
                ui.add_space(6.0);
                ui.label(
                    egui::RichText::new(format!("零宽 {}", stats.zero_width))
                        .font(egui::FontId::proportional(11.0))
                        .color(theme::AQUA),
                );
                ui.label(
                    egui::RichText::new(format!("同形字 {}", stats.homoglyphs))
                        .font(egui::FontId::proportional(11.0))
                        .color(theme::DANGER),
                );
                ui.label(
                    egui::RichText::new(format!("行尾空白 {}", stats.trailing_ws_lines))
                        .font(egui::FontId::proportional(11.0))
                        .color(theme::WARN),
                );
            });
            ui.add_space(4.0);
            theme::hairline(ui);
            ui.add_space(4.0);
            egui::ScrollArea::both()
                .max_height(ui.available_height() - 10.0)
                .show(ui, |ui| match self.output_tab {
                    TextTab::Stego => {
                        if current.is_empty() {
                            ui.label(theme::muted("（空）"));
                        } else {
                            ui.label(current);
                        }
                    }
                    TextTab::Xray => render_xray(ui, current),
                    TextTab::Hex => {
                        ui.add(
                            egui::Label::new(
                                egui::RichText::new(hex_dump(current))
                                    .font(egui::FontId::monospace(11.5))
                                    .color(theme::TEXT_2),
                            )
                            .selectable(true),
                        );
                    }
                });
        });
    }

    fn options(&self) -> steg_core::payload::PayloadOptions {
        payload_options(self.mode, &self.passphrase)
    }

    fn embed(&mut self) {
        if self.carrier.is_empty() {
            self.status = "错误：载体为空".to_string();
            return;
        }
        let payload = self.options();
        let result = match self.method {
            TextMethod::Zwc => zwc::embed(
                &self.carrier,
                self.secret.as_bytes(),
                &ZwOptions { payload },
            ),
            TextMethod::Homoglyph => homoglyph::embed(
                &self.carrier,
                self.secret.as_bytes(),
                &HomoglyphOptions { payload },
            ),
            TextMethod::Whitespace => whitespace::embed(
                &self.carrier,
                self.secret.as_bytes(),
                &SnowOptions {
                    bits_per_line: self.bits_per_line,
                    pad_lines: self.pad_lines,
                    payload,
                },
            ),
        };
        match result {
            Ok(stego) => {
                self.stego = stego;
                self.output_tab = TextTab::Xray;
                self.status = "嵌入完成。切到 X 光透视查看".to_string();
            }
            Err(error) => self.status = format!("错误：{error}"),
        }
    }

    fn extract(&mut self) {
        let source = if self.stego.is_empty() {
            self.carrier.clone()
        } else {
            self.stego.clone()
        };
        let payload = self.options();
        let result = match self.method {
            TextMethod::Zwc => zwc::extract_with_options(&source, &ZwOptions { payload }),
            TextMethod::Homoglyph => homoglyph::extract_with_options(
                &source,
                &HomoglyphOptions { payload },
            ),
            TextMethod::Whitespace => whitespace::extract_with_options(
                &source,
                &SnowOptions {
                    bits_per_line: self.bits_per_line,
                    pad_lines: false,
                    payload,
                },
            ),
        };
        match result {
            Ok(extracted) => {
                self.extracted = extracted.text_lossy();
                self.output_tab = TextTab::Xray;
                self.status = "提取完成".to_string();
            }
            Err(error) => self.status = format!("错误：{error}"),
        }
    }

    fn open_text(&mut self) {
        let Some(path) = open_dialog(&[("文本", &["txt", "md", "json", "log", "csv"])]) else {
            return;
        };
        match std::fs::read_to_string(&path) {
            Ok(text) => {
                self.carrier = text;
                self.stego.clear();
                self.extracted.clear();
                self.status = format!("已打开 {}", path.display());
            }
            Err(error) => self.status = format!("错误：{error}"),
        }
    }

    fn save_text(&mut self) {
        let text = if self.stego.is_empty() {
            self.carrier.clone()
        } else {
            self.stego.clone()
        };
        let Some(path) = save_dialog("steglab_text.txt", &[("文本", &["txt", "md"])]) else {
            return;
        };
        match std::fs::write(&path, text.as_bytes()) {
            Ok(()) => self.status = format!("已保存 {}", path.display()),
            Err(error) => self.status = format!("错误：{error}"),
        }
    }

    fn copy_stego(&mut self, ui: &egui::Ui) {
        let text = if self.stego.is_empty() {
            self.carrier.clone()
        } else {
            self.stego.clone()
        };
        ui.ctx().copy_text(text);
        self.status = "载密文本已复制到剪贴板".to_string();
    }
}

fn render_xray(ui: &mut egui::Ui, text: &str) {
    if text.is_empty() {
        ui.label(theme::muted("（空）"));
        return;
    }
    for line in text.split('\n') {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            if line.is_empty() {
                ui.label(" ");
                return;
            }
            for character in line.chars() {
                if let Some(label) = zero_width_label(character) {
                    ui.label(
                        egui::RichText::new(label)
                            .font(egui::FontId::monospace(9.5))
                            .color(egui::Color32::WHITE)
                            .background_color(theme::AQUA_DEEP),
                    )
                    .on_hover_text(format!("零宽字符 U+{:04X}", character as u32));
                } else if let Some(info) = homoglyph::info_for(character) {
                    if info.is_lookalike {
                        ui.label(
                            egui::RichText::new(character.to_string())
                                .font(egui::FontId::monospace(13.0))
                                .color(egui::Color32::WHITE)
                                .background_color(theme::DANGER),
                        )
                        .on_hover_text(format!(
                            "视觉 {}；实际 U+{:04X} {}",
                            info.latin, character as u32, info.script
                        ));
                    } else {
                        ui.label(egui::RichText::new(character.to_string()).monospace());
                    }
                } else if character == ' ' {
                    ui.label(
                        egui::RichText::new("·")
                            .font(egui::FontId::monospace(10.0))
                            .color(theme::TEXT_4),
                    );
                } else if character == '\t' {
                    ui.label(
                        egui::RichText::new("→")
                            .font(egui::FontId::monospace(11.0))
                            .color(theme::WARN),
                    );
                } else {
                    ui.label(egui::RichText::new(character.to_string()).monospace());
                }
            }
        });
        ui.add_space(1.0);
    }
}

impl Default for TextView {
    fn default() -> Self {
        Self::new()
    }
}
