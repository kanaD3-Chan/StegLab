//! 图像隐写页：LSB、PNG Chunk/EOF、位平面、通道与差分。

use std::sync::mpsc::{channel, Receiver, TryRecvError};
use std::time::Duration;

use eframe::egui;
use image::{DynamicImage, RgbaImage};

use steg_core::image_steg::{
    bit_plane, diff_map,
    lsb::{self as image_lsb, ChannelSelector, LsbOptions},
    png_chunk::{self, PngChunkInfo},
    DiffMode, PlaneChannel,
};
use steg_core::payload::{self, PayloadMode};

use crate::assets;
use crate::theme;
use crate::views::{
    mode_combo, open_dialog, payload_options, read_image, rgba_from_gray, rgba_from_rgb,
    save_dialog, section_label, show_status, show_texture, TextureCache,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ImageMethod {
    Lsb,
    Chunk,
    Eof,
}

impl ImageMethod {
    fn label(self) -> &'static str {
        match self {
            ImageMethod::Lsb => "LSB 最低位",
            ImageMethod::Chunk => "PNG 自定义 Chunk",
            ImageMethod::Eof => "PNG 文件尾附加",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ImageTab {
    Compare,
    BitPlanes,
    Diff,
    Chunks,
}

impl ImageTab {
    fn label(self) -> &'static str {
        match self {
            ImageTab::Compare => "原图 / 载密图",
            ImageTab::BitPlanes => "通道与位平面",
            ImageTab::Diff => "差分",
            ImageTab::Chunks => "PNG 结构",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TaskKind {
    Embed,
    Extract,
}

struct ImageTaskResult {
    kind: TaskKind,
    stego: Option<RgbaImage>,
    stego_png: Option<Vec<u8>>,
    extracted: Option<String>,
    status: String,
    error: Option<String>,
}

impl ImageTaskResult {
    fn empty(kind: TaskKind) -> Self {
        Self {
            kind,
            stego: None,
            stego_png: None,
            extracted: None,
            status: String::new(),
            error: None,
        }
    }

    fn failed(kind: TaskKind, error: impl ToString) -> Self {
        Self {
            error: Some(error.to_string()),
            ..Self::empty(kind)
        }
    }
}

pub struct ImageView {
    carrier: Option<RgbaImage>,
    carrier_png: Option<Vec<u8>>,
    carrier_name: String,
    stego: Option<RgbaImage>,
    stego_png: Option<Vec<u8>>,
    stego_name: String,
    representative_png: Option<Vec<u8>>,
    version: u64,
    extracted: String,
    chunks: Vec<PngChunkInfo>,
    method: ImageMethod,
    bits: u8,
    channels: ChannelSelector,
    seed_enabled: bool,
    seed: u64,
    mode: PayloadMode,
    passphrase: String,
    secret: String,
    chunk_type: String,
    view_tab: ImageTab,
    diff_mode: DiffMode,
    plane_channel: PlaneChannel,
    plane_bit: u8,
    textures: TextureCache,
    busy: bool,
    rx: Option<Receiver<ImageTaskResult>>,
    status: String,
}

impl ImageView {
    pub fn new() -> Self {
        Self {
            carrier: None,
            carrier_png: None,
            carrier_name: String::new(),
            stego: None,
            stego_png: None,
            stego_name: String::new(),
            representative_png: None,
            version: 1,
            extracted: String::new(),
            chunks: Vec::new(),
            method: ImageMethod::Lsb,
            bits: 1,
            channels: ChannelSelector::Rgb,
            seed_enabled: false,
            seed: 2026,
            mode: PayloadMode::Raw,
            passphrase: String::new(),
            secret: "STEG{CTF_DEMO}".to_string(),
            chunk_type: "stEg".to_string(),
            view_tab: ImageTab::Compare,
            diff_mode: DiffMode::Scale16,
            plane_channel: PlaneChannel::R,
            plane_bit: 0,
            textures: TextureCache::default(),
            busy: false,
            rx: None,
            status: "先加载一张图，或在左侧使用内置样例。".to_string(),
        }
    }

    pub fn ui(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        self.poll(ctx);
        theme::page_header(
            ui,
            "图像隐写",
            "LSB 藏入/提取 · PNG Chunk / 文件尾 · 通道与位平面 · 差分对照",
        );
        let height = ui.available_height();
        ui.horizontal(|ui| {
            ui.allocate_ui_with_layout(
                egui::vec2(316.0, height),
                egui::Layout::top_down(egui::Align::Min),
                |ui| self.control_panel(ui, height),
            );
            ui.add_space(10.0);
            let width = ui.available_width();
            ui.allocate_ui_with_layout(
                egui::vec2(width, height),
                egui::Layout::top_down(egui::Align::Min),
                |ui| self.workbench(ui, ctx, height),
            );
        });
    }

    fn poll(&mut self, ctx: &egui::Context) {
        let received = if let Some(rx) = &self.rx {
            match rx.try_recv() {
                Ok(result) => Some(Ok(result)),
                Err(TryRecvError::Empty) => None,
                Err(TryRecvError::Disconnected) => Some(Err(())),
            }
        } else {
            None
        };
        match received {
            Some(Ok(result)) => {
                self.rx = None;
                self.busy = false;
                self.apply(result);
                ctx.request_repaint();
            }
            Some(Err(())) => {
                self.rx = None;
                self.busy = false;
                self.status = "后台任务通道断开".to_string();
            }
            None => {
                if self.busy {
                    ctx.request_repaint_after(Duration::from_millis(80));
                }
            }
        }
    }

    fn apply(&mut self, result: ImageTaskResult) {
        if let Some(error) = result.error {
            self.status = format!("错误：{error}");
            return;
        }
        if result.kind == TaskKind::Embed {
            if let Some(stego) = result.stego {
                self.stego = Some(stego);
                self.stego_name = "载密图（内存）".to_string();
                self.version = self.version.wrapping_add(1);
            }
            if result.stego_png.is_some() {
                self.representative_png = result.stego_png.clone();
            }
            self.stego_png = result.stego_png;
        }
        if let Some(text) = result.extracted {
            self.extracted = text;
        }
        self.refresh_structure();
        self.status = result.status;
    }

    fn refresh_structure(&mut self) {
        if self.representative_png.is_none() {
            self.representative_png = self.stego_png.clone().or_else(|| self.carrier_png.clone());
        }
        if self.representative_png.is_none() {
            if let Some(carrier) = &self.carrier {
                self.representative_png =
                    steg_core::image_steg::encode_png_bytes(carrier).ok();
            }
        }
        self.chunks = self
            .representative_png
            .as_ref()
            .and_then(|bytes| png_chunk::parse_chunks(bytes).ok())
            .unwrap_or_default();
    }

    fn control_panel(&mut self, ui: &mut egui::Ui, height: f32) {
        let card_height = (height - 30.0).max(320.0);
        theme::floating_card(118).show(ui, |ui| {
            ui.set_width(300.0);
            ui.set_min_height(card_height - 32.0);
            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .max_height(card_height - 52.0)
                .show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 5.0;
            ui.horizontal(|ui| {
                if ui.button("内置样例").clicked() {
                    self.load_sample();
                }
                if ui.button("打开图像…").clicked() {
                    self.open_image();
                }
            });
            if !self.carrier_name.is_empty() {
                ui.label(theme::muted(format!("载体：{}", self.carrier_name)));
            }
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                if ui
                    .add_enabled(
                        !self.busy && self.carrier.is_some(),
                        theme::primary_button("嵌入"),
                    )
                    .clicked()
                {
                    self.start_embed();
                }
                if ui
                    .add_enabled(
                        !self.busy && (self.carrier.is_some() || self.stego.is_some()),
                        theme::secondary_button("提取"),
                    )
                    .clicked()
                {
                    self.start_extract();
                }
                if ui
                    .add_enabled(
                        !self.busy && self.stego.is_some(),
                        theme::secondary_button("保存"),
                    )
                    .clicked()
                {
                    self.save_stego();
                }
            });
            ui.horizontal(|ui| {
                if ui.button("清空结果").clicked() {
                    self.stego = None;
                    self.stego_png = None;
                    self.representative_png = None;
                    self.extracted.clear();
                    self.chunks.clear();
                    self.version = self.version.wrapping_add(1);
                }
                show_status(ui, &self.status);
            });
            ui.add_space(4.0);
            ui.separator();
            egui::ComboBox::from_label("算法")
                .selected_text(self.method.label())
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut self.method, ImageMethod::Lsb, "LSB 最低位");
                    ui.selectable_value(&mut self.method, ImageMethod::Chunk, "PNG 自定义 Chunk");
                    ui.selectable_value(&mut self.method, ImageMethod::Eof, "PNG 文件尾附加");
                });
            match self.method {
                ImageMethod::Lsb => {
                    ui.add(egui::Slider::new(&mut self.bits, 1..=4).text("每通道位数"));
                    egui::ComboBox::from_label("通道")
                        .selected_text(self.channels.label())
                        .show_ui(ui, |ui| {
                            for channel in [
                                ChannelSelector::Rgb,
                                ChannelSelector::R,
                                ChannelSelector::G,
                                ChannelSelector::B,
                                ChannelSelector::Rgba,
                            ] {
                                ui.selectable_value(&mut self.channels, channel, channel.label());
                            }
                        });
                    ui.checkbox(&mut self.seed_enabled, "PRNG 采样置乱");
                    if self.seed_enabled {
                        ui.add(egui::DragValue::new(&mut self.seed).prefix("Seed "));
                    }
                }
                ImageMethod::Chunk | ImageMethod::Eof => {
                    ui.add(
                        egui::TextEdit::singleline(&mut self.chunk_type)
                            .hint_text("Chunk 类型，例如 tEXt / stEg")
                            .char_limit(4),
                    );
                    ui.label(theme::muted(if self.method == ImageMethod::Chunk {
                        "插入到最后一个 IDAT 之后、IEND 之前。"
                    } else {
                        "追加在 IEND 之后，看图软件通常仍可打开。"
                    }));
                }
            }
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
            ui.add_space(2.0);
            section_label(ui, "秘密信息 / Flag");
            ui.add(
                egui::TextEdit::multiline(&mut self.secret)
                    .desired_rows(2)
                    .desired_width(f32::INFINITY),
            );
            if let Some(capacity) = self.capacity_text() {
                ui.label(theme::muted(capacity));
            }
            if self.busy {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(theme::muted("后台处理中…"));
                });
            }
            if !self.extracted.is_empty() {
                ui.separator();
                section_label(ui, "提取结果");
                ui.add(
                    egui::TextEdit::multiline(&mut self.extracted)
                        .desired_rows(3)
                        .desired_width(f32::INFINITY),
                );
            }
                });
        });
    }

    fn workbench(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, height: f32) {
        let card_height = (height - 30.0).max(320.0);
        theme::floating_card(92).show(ui, |ui| {
            ui.set_min_height(card_height - 32.0);
            ui.horizontal_wrapped(|ui| {
                for tab in [
                    ImageTab::Compare,
                    ImageTab::BitPlanes,
                    ImageTab::Diff,
                    ImageTab::Chunks,
                ] {
                    if theme::chip(ui, tab.label(), self.view_tab == tab).clicked() {
                        self.view_tab = tab;
                    }
                }
            });
            ui.add_space(8.0);
            if self.carrier.is_none() {
                ui.centered_and_justified(|ui| {
                    ui.label(theme::muted("请先加载图像"));
                });
                return;
            }
            match self.view_tab {
                ImageTab::Compare => self.compare_tab(ui, ctx),
                ImageTab::BitPlanes => self.bitplane_tab(ui, ctx),
                ImageTab::Diff => self.diff_tab(ui, ctx),
                ImageTab::Chunks => self.chunks_tab(ui),
            }
        });
    }

    fn compare_tab(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let available = ui.available_size();
        let cell = egui::vec2((available.x - 20.0) / 2.0, (available.y - 30.0).max(200.0));
        ui.horizontal(|ui| {
            self.image_cell(ui, ctx, true, cell, "原载体");
            ui.add_space(8.0);
            self.image_cell(ui, ctx, false, cell, "载密体");
        });
    }

    fn image_cell(
        &mut self,
        ui: &mut egui::Ui,
        ctx: &egui::Context,
        original: bool,
        max_size: egui::Vec2,
        title: &str,
    ) {
        ui.vertical(|ui| {
            ui.label(
                egui::RichText::new(title)
                    .font(theme::display(14.0))
                    .color(theme::TEXT_1),
            );
            let (image, key, name) = if original {
                (self.carrier.as_ref(), "image_carrier", self.carrier_name.as_str())
            } else {
                (self.stego.as_ref(), "image_stego", self.stego_name.as_str())
            };
            if let Some(image) = image {
                let handle =
                    self.textures
                        .get_or_insert(ctx, key, self.version, || image.clone());
                show_texture(ui, &handle, max_size);
                if !name.is_empty() {
                    ui.label(theme::muted(name));
                }
            } else {
                ui.allocate_ui(max_size, |ui| {
                    ui.centered_and_justified(|ui| {
                        ui.label(theme::muted("尚未生成载密图"));
                    });
                });
            }
        });
    }

    fn bitplane_tab(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        ui.horizontal(|ui| {
            ui.label(theme::muted("通道"));
            for channel in [
                PlaneChannel::R,
                PlaneChannel::G,
                PlaneChannel::B,
                PlaneChannel::Luma,
            ] {
                if theme::chip(ui, channel.label(), self.plane_channel == channel).clicked() {
                    self.plane_channel = channel;
                }
            }
            ui.add_space(8.0);
            ui.add(egui::Slider::new(&mut self.plane_bit, 0..=7).text("放大位"));
        });
        let Some(image) = self.stego.as_ref().or(self.carrier.as_ref()) else {
            return;
        };
        ui.add_space(6.0);
        let thumb = 148.0;
        ui.horizontal_wrapped(|ui| {
            for bit in 0..8u8 {
                ui.vertical(|ui| {
                    let selected = bit == self.plane_bit;
                    ui.label(
                        egui::RichText::new(format!("bit {bit}"))
                            .font(egui::FontId::monospace(11.0))
                            .color(if selected { theme::AQUA } else { theme::TEXT_3 }),
                    );
                    let key = format!("image_plane_{:?}_{bit}", self.plane_channel);
                    let handle = self.textures.get_or_insert(ctx, &key, self.version, || {
                        match bit_plane(image, self.plane_channel, bit) {
                            Ok(gray) => rgba_from_gray(gray),
                            Err(_) => RgbaImage::new(1, 1),
                        }
                    });
                    show_texture(ui, &handle, egui::vec2(thumb, thumb));
                });
            }
        });
        ui.add_space(4.0);
        ui.label(theme::muted(
            "位 0 是 LSB。顺序写入通常会在 bit 0 的顶部/前部留下规则噪点带。",
        ));
    }

    fn diff_tab(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        ui.horizontal(|ui| {
            ui.label(theme::muted("放大模式"));
            for mode in [DiffMode::Scale16, DiffMode::Scale64, DiffMode::Binary] {
                if theme::chip(ui, mode.label(), self.diff_mode == mode).clicked() {
                    self.diff_mode = mode;
                }
            }
        });
        let (Some(carrier), Some(stego)) = (self.carrier.as_ref(), self.stego.as_ref()) else {
            ui.label(theme::muted("生成载密图后显示像素差分。"));
            return;
        };
        let key = format!("image_diff_{:?}", self.diff_mode);
        let handle = self.textures.get_or_insert(ctx, &key, self.version, || {
            diff_map(carrier, stego, self.diff_mode)
                .map(rgba_from_rgb)
                .unwrap_or_else(|_| RgbaImage::new(1, 1))
        });
        let available = ui.available_size();
        show_texture(
            ui,
            &handle,
            egui::vec2(available.x, (available.y - 20.0).max(200.0)),
        );
    }

    fn chunks_tab(&mut self, ui: &mut egui::Ui) {
        if self.chunks.is_empty() {
            ui.label(theme::muted("该文件没有可解析的 PNG Chunk，或尚未加载 PNG。"));
            return;
        }
        egui::ScrollArea::vertical()
            .max_height(ui.available_height() - 70.0)
            .show(ui, |ui| {
                egui::Grid::new("png_chunks")
                    .striped(true)
                    .num_columns(5)
                    .show(ui, |ui| {
                        ui.label("Offset");
                        ui.label("Type");
                        ui.label("Length");
                        ui.label("CRC");
                        ui.label("标记");
                        ui.end_row();
                        for chunk in &self.chunks {
                            ui.monospace(format!("0x{:08x}", chunk.offset));
                            ui.monospace(&chunk.chunk_type);
                            ui.label(chunk.length.to_string());
                            ui.label(if chunk.crc_ok { "OK" } else { "BAD" });
                            if chunk.suspicious {
                                ui.label(
                                    egui::RichText::new("可疑")
                                        .color(theme::DANGER)
                                        .strong(),
                                );
                            } else {
                                ui.label("");
                            }
                            ui.end_row();
                        }
                    });
            });
        ui.horizontal(|ui| {
            ui.label(theme::muted("Chunk 类型"));
            ui.add(egui::TextEdit::singleline(&mut self.chunk_type).char_limit(4));
            if ui.button("提取并解码").clicked() {
                self.extract_named_chunk();
            }
        });
    }

    fn capacity_text(&self) -> Option<String> {
        let carrier = self.carrier.as_ref()?;
        let (width, height) = carrier.dimensions();
        match self.method {
            ImageMethod::Lsb => {
                let capacity = LsbOptions {
                    bits_per_channel: self.bits,
                    channels: self.channels,
                    seed: None,
                    payload: payload_options(self.mode, &self.passphrase),
                }
                .capacity_bytes(width, height);
                Some(format!(
                    "{}×{} · 容量 {} 字节 · {} bit/通道",
                    width, height, capacity, self.bits
                ))
            }
            ImageMethod::Chunk | ImageMethod::Eof => {
                Some(format!("{}×{} · 输出为 PNG 文件", width, height))
            }
        }
    }

    fn load_sample(&mut self) {
        self.carrier = Some(assets::test_image());
        self.carrier_png = None;
        self.carrier_name = "内置 512×512 测试图".to_string();
        self.stego = None;
        self.stego_png = None;
        self.stego_name.clear();
        self.representative_png = None;
        self.extracted.clear();
        self.version = self.version.wrapping_add(1);
        self.refresh_structure();
        self.status = "已加载内置样例。".to_string();
    }

    fn open_image(&mut self) {
        let Some(path) = open_dialog(&[("图像", &["png", "bmp", "jpg", "jpeg"])]) else {
            return;
        };
        match read_image(&path) {
            Ok(image) => {
                let png = if path
                    .extension()
                    .and_then(|value| value.to_str())
                    .map(|value| value.eq_ignore_ascii_case("png"))
                    .unwrap_or(false)
                {
                    std::fs::read(&path).ok()
                } else {
                    None
                };
                self.carrier = Some(image);
                self.carrier_png = png;
                self.carrier_name = path.display().to_string();
                self.stego = None;
                self.stego_png = None;
                self.stego_name.clear();
                self.representative_png = None;
                self.extracted.clear();
                self.version = self.version.wrapping_add(1);
                self.refresh_structure();
                self.status = "图像已加载。".to_string();
            }
            Err(error) => self.status = format!("错误：{error}"),
        }
    }

    fn start_embed(&mut self) {
        let Some(carrier) = self.carrier.clone() else {
            return;
        };
        let secret = self.secret.clone().into_bytes();
        let carrier_png = self.carrier_png.clone();
        let method = self.method;
        let bits = self.bits;
        let channels = self.channels;
        let seed = self.seed_enabled.then_some(self.seed);
        let mode = self.mode;
        let passphrase = self.passphrase.clone();
        let chunk_type = self.chunk_type.clone();
        let (tx, rx) = channel();
        self.rx = Some(rx);
        self.busy = true;
        self.status = "嵌入中…".to_string();
        std::thread::spawn(move || {
            let _ = tx.send(embed_task(
                carrier,
                carrier_png,
                &secret,
                method,
                bits,
                channels,
                seed,
                mode,
                &passphrase,
                &chunk_type,
            ));
        });
    }

    fn start_extract(&mut self) {
        let Some(image) = self.stego.clone().or_else(|| self.carrier.clone()) else {
            return;
        };
        let png = self.stego_png.clone().or_else(|| self.carrier_png.clone());
        let method = self.method;
        let bits = self.bits;
        let channels = self.channels;
        let seed = self.seed_enabled.then_some(self.seed);
        let mode = self.mode;
        let passphrase = self.passphrase.clone();
        let chunk_type = self.chunk_type.clone();
        let (tx, rx) = channel();
        self.rx = Some(rx);
        self.busy = true;
        self.status = "提取中…".to_string();
        std::thread::spawn(move || {
            let _ = tx.send(extract_task(
                image,
                png,
                method,
                bits,
                channels,
                seed,
                mode,
                &passphrase,
                &chunk_type,
            ));
        });
    }

    fn extract_named_chunk(&mut self) {
        let Some(bytes) = &self.representative_png else {
            self.status = "错误：没有 PNG 字节".to_string();
            return;
        };
        let unwrapped = png_chunk::extract_chunk(bytes, self.chunk_type.trim())
            .and_then(|raw| png_chunk::unwrap_chunk_payload(self.chunk_type.trim(), &raw));
        match unwrapped {
            Ok(data) => match payload::decode_with_mode(
                &data,
                self.mode,
                if self.passphrase.is_empty() {
                    None
                } else {
                    Some(self.passphrase.as_str())
                },
            ) {
                Ok(extracted) => {
                    self.extracted = extracted.text_lossy();
                    self.status = format!("提取 Chunk {} · {} 字节", self.chunk_type, data.len());
                }
                Err(error) => self.status = format!("错误：{error}"),
            },
            Err(error) => self.status = format!("错误：{error}"),
        }
    }

    fn save_stego(&mut self) {
        let Some(image) = &self.stego else {
            return;
        };
        let Some(path) = save_dialog(
            "steglab_output.png",
            &[("PNG 图像", &["png"]), ("BMP 图像", &["bmp"])],
        ) else {
            return;
        };
        let result = if matches!(self.method, ImageMethod::Chunk | ImageMethod::Eof) {
            self.stego_png
                .as_ref()
                .map(|bytes| std::fs::write(&path, bytes).map_err(|error| error.to_string()))
                .unwrap_or_else(|| Err("缺少 PNG 字节".to_string()))
        } else {
            DynamicImage::ImageRgba8(image.clone())
                .save(&path)
                .map_err(|error| error.to_string())
        };
        match result {
            Ok(()) => self.status = format!("已保存：{}", path.display()),
            Err(error) => self.status = format!("错误：{error}"),
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn embed_task(
    carrier: RgbaImage,
    carrier_png: Option<Vec<u8>>,
    secret: &[u8],
    method: ImageMethod,
    bits: u8,
    channels: ChannelSelector,
    seed: Option<u64>,
    mode: PayloadMode,
    passphrase: &str,
    chunk_type: &str,
) -> ImageTaskResult {
    let payload_options = payload_options(mode, passphrase);
    let dynamic = DynamicImage::ImageRgba8(carrier.clone());
    let outcome = (|| -> Result<ImageTaskResult, String> {
        let mut result = ImageTaskResult::empty(TaskKind::Embed);
        match method {
            ImageMethod::Lsb => {
                let options = LsbOptions {
                    bits_per_channel: bits,
                    channels,
                    seed,
                    payload: payload_options,
                };
                let stego = image_lsb::embed(&dynamic, secret, &options)
                    .map_err(|error| error.to_string())?;
                result.stego_png = Some(
                    steg_core::image_steg::encode_png_bytes(&stego)
                        .map_err(|error| error.to_string())?,
                );
                result.stego = Some(stego);
                result.status = "LSB 嵌入完成".to_string();
            }
            ImageMethod::Chunk | ImageMethod::Eof => {
                let png = carrier_png
                    .filter(|bytes| png_chunk::parse_chunks(bytes).is_ok())
                    .unwrap_or_else(|| {
                        steg_core::image_steg::encode_png_bytes(&carrier).unwrap_or_default()
                    });
                let encoded = payload::encode(secret, &payload_options);
                let output = if method == ImageMethod::Chunk {
                    let data =
                        png_chunk::wrap_chunk_payload(chunk_type.trim(), "Comment", &encoded)
                            .map_err(|error| error.to_string())?;
                    png_chunk::inject_chunk(&png, chunk_type.trim(), &data)
                        .map_err(|error| error.to_string())?
                } else {
                    png_chunk::append_eof(&png, &encoded)
                        .map_err(|error| error.to_string())?
                };
                let preview = steg_core::image_steg::decode_png_bytes(&output)
                    .map_err(|error| error.to_string())?;
                result.stego = Some(preview);
                result.stego_png = Some(output);
                result.status = format!("已写入 {} 字节", encoded.len());
            }
        }
        Ok(result)
    })();
    outcome.unwrap_or_else(|error| ImageTaskResult::failed(TaskKind::Embed, error))
}

#[allow(clippy::too_many_arguments)]
fn extract_task(
    image: RgbaImage,
    png: Option<Vec<u8>>,
    method: ImageMethod,
    bits: u8,
    channels: ChannelSelector,
    seed: Option<u64>,
    mode: PayloadMode,
    passphrase: &str,
    chunk_type: &str,
) -> ImageTaskResult {
    let payload_options = payload_options(mode, passphrase);
    let dynamic = DynamicImage::ImageRgba8(image.clone());
    let outcome = (|| -> Result<ImageTaskResult, String> {
        let mut result = ImageTaskResult::empty(TaskKind::Extract);
        match method {
            ImageMethod::Lsb => {
                let options = LsbOptions {
                    bits_per_channel: bits,
                    channels,
                    seed,
                    payload: payload_options,
                };
                let extracted = image_lsb::extract(&dynamic, &options)
                    .map_err(|error| error.to_string())?;
                result.extracted = Some(extracted.text_lossy());
                result.status = "LSB 提取完成".to_string();
            }
            ImageMethod::Chunk | ImageMethod::Eof => {
                let bytes = png
                    .filter(|bytes| png_chunk::parse_chunks(bytes).is_ok())
                    .unwrap_or_else(|| {
                        steg_core::image_steg::encode_png_bytes(&image).unwrap_or_default()
                    });
                let data = if method == ImageMethod::Chunk {
                    let raw = png_chunk::extract_chunk(&bytes, chunk_type.trim())
                        .map_err(|error| error.to_string())?;
                    png_chunk::unwrap_chunk_payload(chunk_type.trim(), &raw)
                        .map_err(|error| error.to_string())?
                } else {
                    png_chunk::extract_eof(&bytes).map_err(|error| error.to_string())?
                };
                let extracted = payload::decode_with_mode(
                    &data,
                    mode,
                    if passphrase.is_empty() {
                        None
                    } else {
                        Some(passphrase)
                    },
                )
                .map_err(|error| error.to_string())?;
                result.extracted = Some(extracted.text_lossy());
                result.status = format!("提取 {} 字节", data.len());
            }
        }
        Ok(result)
    })();
    outcome.unwrap_or_else(|error| ImageTaskResult::failed(TaskKind::Extract, error))
}

impl Default for ImageView {
    fn default() -> Self {
        Self::new()
    }
}
