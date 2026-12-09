//! 文件分析页：CTF 取证流程 —— 类型、头尾、strings、内嵌文件、PNG/JPEG、LSB。

use std::path::PathBuf;

use eframe::egui;

use steg_core::file_forensics::{self, EmbeddedFile, FileReport};

use crate::theme;
use crate::views::{runtime_dir, section_label, show_status};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ForensicsTab {
    Overview,
    Strings,
    Embedded,
    Structure,
    Lsb,
}

impl ForensicsTab {
    fn label(self) -> &'static str {
        match self {
            ForensicsTab::Overview => "概览",
            ForensicsTab::Strings => "Strings",
            ForensicsTab::Embedded => "内嵌文件",
            ForensicsTab::Structure => "PNG / JPEG",
            ForensicsTab::Lsb => "LSB 扫描",
        }
    }
}

pub struct ForensicsView {
    report: Option<FileReport>,
    bytes: Option<Vec<u8>>,
    path: Option<PathBuf>,
    tab: ForensicsTab,
    status: String,
}

impl ForensicsView {
    pub fn new() -> Self {
        Self {
            report: None,
            bytes: None,
            path: None,
            tab: ForensicsTab::Overview,
            status: "打开任意文件开始分析：不信任扩展名，先看魔术字节。".to_string(),
        }
    }

    pub fn ui(&mut self, ui: &mut egui::Ui, _ctx: &egui::Context) {
        theme::page_header(
            ui,
            "文件分析",
            "魔术字节 · 头尾 Hex · strings · 内嵌文件 · PNG Chunk · JPEG 注释 · LSB 扫描",
        );
        ui.horizontal(|ui| {
            if ui.button("打开文件…").clicked() {
                self.open_file();
            }
            if ui
                .add_enabled(self.report.is_some(), theme::secondary_button("重新分析"))
                .clicked()
            {
                self.reanalyze();
            }
            if ui
                .add_enabled(
                    self.report
                        .as_ref()
                        .map(|report| !report.embedded.is_empty())
                        .unwrap_or(false),
                    theme::primary_button("提取内嵌文件"),
                )
                .clicked()
            {
                self.carve_all();
            }
            ui.with_layout(
                egui::Layout::right_to_left(egui::Align::Center),
                |ui| {
                    if let Some(path) = &self.path {
                        ui.label(theme::muted(path.display().to_string()));
                    }
                },
            );
        });
        ui.add_space(6.0);
        let Some(report) = &self.report else {
            theme::floating_card(100).show(ui, |ui| {
                ui.set_min_height((ui.available_height() - 70.0).max(260.0));
                ui.centered_and_justified(|ui| {
                    ui.vertical_centered(|ui| {
                        ui.label(
                            egui::RichText::new("把一个可疑文件拖进来")
                                .font(theme::display(22.0))
                                .color(theme::TEXT_1),
                        );
                        ui.label(theme::muted(
                            "先确定真实类型，再检查文件尾、strings、PNG Chunk 和 LSB。",
                        ));
                        ui.add_space(10.0);
                        if ui.add(theme::primary_button("选择文件")).clicked() {
                            self.open_file();
                        }
                    });
                });
            });
            ui.add_space(4.0);
            show_status(ui, &self.status);
            return;
        };

        theme::floating_card(112).show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                theme::badge(ui, &report.kind, theme::AQUA);
                ui.label(theme::muted(format!("{} 字节", report.size)));
                ui.label(theme::muted(format!("SHA-256 {}", &report.sha256[..24])));
                if !report.embedded.is_empty() {
                    theme::badge(ui, &format!("内嵌 {} 个", report.embedded.len()), theme::WARN);
                }
                if !report.lsb_hits.is_empty() {
                    theme::badge(ui, &format!("LSB 命中 {}", report.lsb_hits.len()), theme::DANGER);
                }
            });
        });
        ui.add_space(6.0);
        theme::floating_card(92).show(ui, |ui| {
            ui.set_min_height(ui.available_height() - 8.0);
            ui.horizontal_wrapped(|ui| {
                for tab in [
                    ForensicsTab::Overview,
                    ForensicsTab::Strings,
                    ForensicsTab::Embedded,
                    ForensicsTab::Structure,
                    ForensicsTab::Lsb,
                ] {
                    if theme::chip(ui, tab.label(), self.tab == tab).clicked() {
                        self.tab = tab;
                    }
                }
            });
            ui.add_space(6.0);
            theme::hairline(ui);
            ui.add_space(6.0);
            let height = (ui.available_height() - 10.0).max(200.0);
            egui::ScrollArea::vertical()
                .max_height(height)
                .show(ui, |ui| match self.tab {
                    ForensicsTab::Overview => overview(ui, report),
                    ForensicsTab::Strings => strings(ui, report),
                    ForensicsTab::Embedded => embedded(ui, report),
                    ForensicsTab::Structure => structure(ui, report),
                    ForensicsTab::Lsb => lsb(ui, report),
                });
        });
        ui.add_space(4.0);
        show_status(ui, &self.status);
    }

    fn open_file(&mut self) {
        let Some(path) = rfd::FileDialog::new().pick_file() else {
            return;
        };
        match std::fs::read(&path) {
            Ok(bytes) => {
                self.report = Some(file_forensics::analyze_bytes(
                    &path.display().to_string(),
                    &bytes,
                ));
                self.bytes = Some(bytes);
                self.path = Some(path);
                self.tab = ForensicsTab::Overview;
                self.status = "分析完成".to_string();
            }
            Err(error) => self.status = format!("错误：{error}"),
        }
    }

    fn reanalyze(&mut self) {
        let (Some(path), Some(bytes)) = (&self.path, &self.bytes) else {
            return;
        };
        self.report = Some(file_forensics::analyze_bytes(
            &path.display().to_string(),
            bytes,
        ));
        self.status = "已重新分析".to_string();
    }

    fn carve_all(&mut self) {
        let (Some(report), Some(bytes)) = (&self.report, &self.bytes) else {
            return;
        };
        let default_dir = runtime_dir().join("carved");
        let dir = rfd::FileDialog::new()
            .set_directory(&default_dir)
            .pick_folder()
            .unwrap_or(default_dir);
        if let Err(error) = std::fs::create_dir_all(&dir) {
            self.status = format!("错误：{error}");
            return;
        }
        let mut count = 0;
        for (index, entry) in report.embedded.iter().enumerate() {
            let data = file_forensics::carve_embedded(bytes, entry);
            let extension = extension_for(&entry.kind);
            let name = format!("{:02}_{:08x}.{}", index + 1, entry.offset, extension);
            let path = dir.join(name);
            if let Err(error) = std::fs::write(&path, data) {
                self.status = format!("错误：{error}");
                return;
            }
            count += 1;
        }
        self.status = format!("已提取 {count} 个内嵌文件到 {}", dir.display());
    }
}

fn extension_for(kind: &str) -> &'static str {
    match kind {
        "PNG" => "png",
        "JPEG" => "jpg",
        "GIF" => "gif",
        "ZIP" => "zip",
        "PDF" => "pdf",
        "RAR" => "rar",
        "7Z" => "7z",
        "BMP" => "bmp",
        "WAV" => "wav",
        _ => "bin",
    }
}

fn overview(ui: &mut egui::Ui, report: &FileReport) {
    section_label(ui, "头 32 字节");
    ui.add(
        egui::Label::new(
            egui::RichText::new(&report.header_hex)
                .font(egui::FontId::monospace(11.0))
                .color(theme::TEXT_2),
        )
        .selectable(true),
    );
    ui.add_space(8.0);
    section_label(ui, "尾 64 字节");
    ui.add(
        egui::Label::new(
            egui::RichText::new(&report.tail_hex)
                .font(egui::FontId::monospace(11.0))
                .color(theme::TEXT_2),
        )
        .selectable(true),
    );
    ui.add_space(8.0);
    ui.label(theme::muted(
        "检查思路：文件尾之后是否还有数据；类型是否与扩展名一致；内嵌文件偏移是否可疑。",
    ));
}

fn strings(ui: &mut egui::Ui, report: &FileReport) {
    if report.strings.is_empty() {
        ui.label(theme::muted("没有长度 >= 4 的可打印字符串。"));
        return;
    }
    ui.horizontal(|ui| {
        ui.label(theme::muted(format!("共 {} 条", report.strings.len())));
        if ui.button("复制全部").clicked() {
            let text = report
                .strings
                .iter()
                .map(|entry| format!("@0x{:08x}  {}\n", entry.offset, entry.text))
                .collect::<String>();
            ui.ctx().copy_text(text);
        }
    });
    for entry in report.strings.iter().take(300) {
        ui.horizontal(|ui| {
            ui.monospace(
                egui::RichText::new(format!("@0x{:08x}", entry.offset))
                    .color(theme::TEXT_4)
                    .size(11.0),
            );
            ui.label(
                egui::RichText::new(&entry.text)
                    .font(egui::FontId::monospace(11.5))
                    .color(theme::TEXT_1),
            );
        });
    }
}

fn embedded(ui: &mut egui::Ui, report: &FileReport) {
    if report.embedded.is_empty() {
        ui.label(theme::muted("没有发现常见内嵌文件签名（PNG/JPEG/ZIP/PDF/RAR/7z/WAV/BMP）。"));
        return;
    }
    egui::Grid::new("embedded_files")
        .striped(true)
        .num_columns(4)
        .show(ui, |ui| {
            ui.label("Offset");
            ui.label("类型");
            ui.label("签名");
            ui.label("长度");
            ui.end_row();
            for entry in &report.embedded {
                ui.monospace(format!("0x{:08x}", entry.offset));
                ui.label(egui::RichText::new(&entry.kind).color(theme::AQUA));
                ui.monospace(&entry.signature);
                ui.label(
                    entry
                        .length
                        .map(|value| value.to_string())
                        .unwrap_or_else(|| "未知".to_string()),
                );
                ui.end_row();
            }
        });
    ui.add_space(4.0);
    ui.label(theme::muted(
        "“提取内嵌文件”会把每一段从偏移处切到已知文件尾，写入运行时目录或自选目录。",
    ));
}

fn structure(ui: &mut egui::Ui, report: &FileReport) {
    if report.png_chunks.is_empty() && report.png_text.is_empty() && report.jpeg_comments.is_empty() {
        ui.label(theme::muted("该文件没有可展示的 PNG Chunk / JPEG COM 结构。"));
        return;
    }
    if !report.png_chunks.is_empty() {
        section_label(ui, "PNG Chunk");
        egui::Grid::new("forensics_png_chunks")
            .striped(true)
            .num_columns(4)
            .show(ui, |ui| {
                ui.label("Offset");
                ui.label("Type");
                ui.label("Length");
                ui.label("状态");
                ui.end_row();
                for chunk in &report.png_chunks {
                    ui.monospace(format!("0x{:08x}", chunk.offset));
                    ui.monospace(&chunk.chunk_type);
                    ui.label(chunk.length.to_string());
                    let status = if !chunk.crc_ok {
                        ("CRC 错误", theme::DANGER)
                    } else if chunk.suspicious {
                        ("可疑辅助块", theme::WARN)
                    } else {
                        ("正常", theme::TEXT_3)
                    };
                    ui.label(egui::RichText::new(status.0).color(status.1));
                    ui.end_row();
                }
            });
        ui.add_space(6.0);
    }
    if !report.png_text.is_empty() {
        section_label(ui, "PNG 文本块");
        for text in &report.png_text {
            ui.horizontal(|ui| {
                theme::badge(ui, &text.keyword, theme::AQUA);
                ui.label(
                    egui::RichText::new(&text.text)
                        .font(egui::FontId::monospace(11.5))
                        .color(theme::TEXT_1),
                );
                if text.compressed {
                    theme::badge(ui, "zlib", theme::TEXT_4);
                }
            });
        }
        ui.add_space(6.0);
    }
    if !report.jpeg_comments.is_empty() {
        section_label(ui, "JPEG COM 注释");
        for comment in &report.jpeg_comments {
            ui.label(
                egui::RichText::new(comment)
                    .font(egui::FontId::monospace(11.5))
                    .color(theme::TEXT_1),
            );
        }
    }
}

fn lsb(ui: &mut egui::Ui, report: &FileReport) {
    if report.lsb_hits.is_empty() {
        ui.label(theme::muted("未在常见 LSB/位平面组合中发现可打印字符串。"));
        return;
    }
    for hit in report.lsb_hits.iter().take(40) {
        ui.horizontal_wrapped(|ui| {
            theme::badge(ui, &hit.label(), theme::AQUA);
            ui.label(theme::muted(format!("偏移 {}", hit.offset)));
            ui.label(
                egui::RichText::new(&hit.preview)
                    .font(egui::FontId::monospace(11.5))
                    .color(theme::TEXT_1),
            );
        });
    }
    ui.add_space(4.0);
    ui.label(theme::muted(
        "扫描了 RGB/R/G/B 的低 1–4 位与 0–7 单 bit 平面；命中不等于一定正确，需结合图像验证。",
    ));
}

#[allow(dead_code)]
fn _embedded_kind(entry: &EmbeddedFile) -> &str {
    &entry.kind
}

impl Default for ForensicsView {
    fn default() -> Self {
        Self::new()
    }
}
