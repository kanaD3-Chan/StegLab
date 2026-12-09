//! 音频隐写页：WAV LSB、STFT 频谱图文字、波形与语谱图。

use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver, TryRecvError};
use std::time::Duration;

use eframe::egui;
use image::RgbaImage;

use steg_core::audio_steg::{
    lsb::{self as audio_lsb, AudioLsbOptions},
    read_wav, spectrogram, write_wav, AudioData, Spectrogram, SpectrogramArtOptions,
};
use steg_core::payload::PayloadMode;

use crate::assets;
use crate::audio_player::AudioPlayer;
use crate::theme;
use crate::views::{
    mode_combo, open_dialog, payload_options, rgba_from_rgb, runtime_dir, save_dialog,
    section_label, show_status, show_texture, TextureCache,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum AudioMethod {
    Lsb,
    Spectrogram,
}

impl AudioMethod {
    fn label(self) -> &'static str {
        match self {
            AudioMethod::Lsb => "WAV 时域 LSB",
            AudioMethod::Spectrogram => "STFT 频谱图文字",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum AudioTab {
    Waveform,
    Spectrogram,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TaskKind {
    Generate,
    Load,
    Embed,
    Extract,
    Analyze,
}

struct AudioTaskResult {
    kind: TaskKind,
    carrier: Option<AudioData>,
    stego: Option<AudioData>,
    full_spec: Option<RgbaImage>,
    high_spec: Option<RgbaImage>,
    extracted: Option<String>,
    status: String,
    error: Option<String>,
}

impl AudioTaskResult {
    fn empty(kind: TaskKind) -> Self {
        Self {
            kind,
            carrier: None,
            stego: None,
            full_spec: None,
            high_spec: None,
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

pub struct AudioView {
    player: AudioPlayer,
    carrier: Option<AudioData>,
    stego: Option<AudioData>,
    carrier_name: String,
    stego_name: String,
    carrier_play_path: Option<PathBuf>,
    stego_play_path: Option<PathBuf>,
    full_spec: Option<RgbaImage>,
    high_spec: Option<RgbaImage>,
    spec_version: u64,
    extracted: String,
    method: AudioMethod,
    secret: String,
    bits: u8,
    seed_enabled: bool,
    seed: u64,
    mode: PayloadMode,
    passphrase: String,
    band_low: f32,
    band_high: f32,
    char_ms: f32,
    offset_secs: f32,
    fft_size: usize,
    high_band_only: bool,
    view_tab: AudioTab,
    textures: TextureCache,
    busy: bool,
    rx: Option<Receiver<AudioTaskResult>>,
    status: String,
}

impl AudioView {
    pub fn new() -> Self {
        Self {
            player: AudioPlayer::new(),
            carrier: None,
            stego: None,
            carrier_name: String::new(),
            stego_name: String::new(),
            carrier_play_path: None,
            stego_play_path: None,
            full_spec: None,
            high_spec: None,
            spec_version: 1,
            extracted: String::new(),
            method: AudioMethod::Lsb,
            secret: "STEG{AUDIO_DEMO}".to_string(),
            bits: 1,
            seed_enabled: false,
            seed: 2026,
            mode: PayloadMode::Framed,
            passphrase: String::new(),
            band_low: 13_000.0,
            band_high: 18_000.0,
            char_ms: 20.0,
            offset_secs: 0.5,
            fft_size: 1024,
            high_band_only: true,
            view_tab: AudioTab::Waveform,
            textures: TextureCache::default(),
            busy: false,
            rx: None,
            status: "生成测试音或打开 WAV。".to_string(),
        }
    }

    pub fn ui(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        self.poll(ctx);
        theme::page_header(
            ui,
            "音频隐写",
            "WAV LSB · STFT 频谱图文字 · 波形 / 语谱图 · 试听",
        );
        let height = ui.available_height();
        ui.horizontal(|ui| {
            ui.allocate_ui_with_layout(
                egui::vec2(324.0, height),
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

    fn apply(&mut self, result: AudioTaskResult) {
        if let Some(error) = result.error {
            self.status = format!("错误：{error}");
            return;
        }
        match result.kind {
            TaskKind::Generate | TaskKind::Load => {
                if let Some(carrier) = result.carrier {
                    self.carrier_play_path = self.write_preview(&carrier, "carrier.wav");
                    self.carrier = Some(carrier);
                }
                self.stego = None;
                self.stego_play_path = None;
                self.stego_name.clear();
                self.extracted.clear();
            }
            TaskKind::Embed => {
                if let Some(stego) = result.stego {
                    self.stego_play_path = self.write_preview(&stego, "stego.wav");
                    self.stego = Some(stego);
                    self.stego_name = "载密音频（内存）".to_string();
                }
            }
            TaskKind::Extract => {
                if let Some(text) = result.extracted {
                    self.extracted = text;
                }
            }
            TaskKind::Analyze => {}
        }
        if let Some(full) = result.full_spec {
            self.full_spec = Some(full);
            self.spec_version = self.spec_version.wrapping_add(1);
        }
        if let Some(high) = result.high_spec {
            self.high_spec = Some(high);
            self.spec_version = self.spec_version.wrapping_add(1);
        }
        self.status = result.status;
    }

    fn write_preview(&self, audio: &AudioData, name: &str) -> Option<PathBuf> {
        let path = runtime_dir().join(name);
        write_wav(&path, audio).ok()?;
        Some(path)
    }

    fn control_panel(&mut self, ui: &mut egui::Ui, height: f32) {
        let card_height = (height - 30.0).max(320.0);
        theme::floating_card(118).show(ui, |ui| {
            ui.set_width(308.0);
            ui.set_min_height(card_height - 32.0);
            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .max_height(card_height - 52.0)
                .show(ui, |ui| {
            ui.horizontal(|ui| {
                if ui.button("生成测试音").clicked() {
                    self.generate_audio();
                }
                if ui.button("打开 WAV…").clicked() {
                    self.open_wav();
                }
            });
            if !self.carrier_name.is_empty() {
                ui.label(theme::muted(format!("载体：{}", self.carrier_name)));
            }
            if let Some(error) = self.player.error() {
                ui.label(
                    egui::RichText::new(error)
                        .font(egui::FontId::proportional(10.5))
                        .color(theme::WARN),
                );
            }
            ui.add_space(6.0);
            egui::ComboBox::from_label("算法")
                .selected_text(self.method.label())
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut self.method, AudioMethod::Lsb, "WAV 时域 LSB");
                    ui.selectable_value(
                        &mut self.method,
                        AudioMethod::Spectrogram,
                        "STFT 频谱图文字",
                    );
                });
            match self.method {
                AudioMethod::Lsb => {
                    ui.add(egui::Slider::new(&mut self.bits, 1..=2).text("最低位数"));
                    ui.checkbox(&mut self.seed_enabled, "PRNG 采样置乱");
                    if self.seed_enabled {
                        ui.add(egui::DragValue::new(&mut self.seed).prefix("Seed "));
                    }
                    mode_combo(ui, &mut self.mode);
                    ui.add(
                        egui::TextEdit::singleline(&mut self.passphrase)
                            .hint_text("可选口令")
                            .password(true),
                    );
                }
                AudioMethod::Spectrogram => {
                    ui.add(
                        egui::Slider::new(&mut self.band_low, 8_000.0..=17_000.0)
                            .text("频段下限 Hz"),
                    );
                    ui.add(
                        egui::Slider::new(&mut self.band_high, 9_000.0..=20_000.0)
                            .text("频段上限 Hz"),
                    );
                    ui.add(
                        egui::Slider::new(&mut self.char_ms, 12.0..=40.0).text("点阵列宽 ms"),
                    );
                    ui.add(
                        egui::Slider::new(&mut self.offset_secs, 0.0..=2.0).text("起始偏移 s"),
                    );
                    ui.label(theme::muted(
                        "文字会被画到高频频段；切到“语谱图”并打开高频放大即可看到。",
                    ));
                }
            }
            ui.add_space(4.0);
            section_label(ui, "秘密信息 / Flag");
            ui.add(
                egui::TextEdit::multiline(&mut self.secret)
                    .desired_rows(2)
                    .desired_width(f32::INFINITY),
            );
            if let Some(capacity) = self.capacity_text() {
                ui.label(theme::muted(capacity));
            }
            ui.add_space(6.0);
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
            });
            ui.horizontal(|ui| {
                if ui
                    .add_enabled(
                        !self.busy && self.stego.is_some(),
                        theme::secondary_button("保存载密 WAV"),
                    )
                    .clicked()
                {
                    self.save_stego();
                }
                if ui.button("■ 停止播放").clicked() {
                    self.player.stop();
                }
            });
            ui.horizontal(|ui| {
                if ui
                    .add_enabled(
                        self.player.is_available() && self.carrier_play_path.is_some(),
                        egui::Button::new("▶ 原音"),
                    )
                    .clicked()
                {
                    if let Some(path) = &self.carrier_play_path {
                        if let Err(error) = self.player.play(path) {
                            self.status = format!("错误：{error}");
                        }
                    }
                }
                if ui
                    .add_enabled(
                        self.player.is_available() && self.stego_play_path.is_some(),
                        egui::Button::new("▶ 载密音"),
                    )
                    .clicked()
                {
                    if let Some(path) = &self.stego_play_path {
                        if let Err(error) = self.player.play(path) {
                            self.status = format!("错误：{error}");
                        }
                    }
                }
            });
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
            ui.separator();
            show_status(ui, &self.status);
                });
        });
    }

    fn workbench(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, height: f32) {
        let card_height = (height - 30.0).max(320.0);
        theme::floating_card(92).show(ui, |ui| {
            ui.set_min_height(card_height - 32.0);
            ui.horizontal_wrapped(|ui| {
                for tab in [AudioTab::Waveform, AudioTab::Spectrogram] {
                    let label = match tab {
                        AudioTab::Waveform => "波形",
                        AudioTab::Spectrogram => "语谱图",
                    };
                    if theme::chip(ui, label, self.view_tab == tab).clicked() {
                        self.view_tab = tab;
                    }
                }
                if self.view_tab == AudioTab::Spectrogram {
                    ui.add_space(6.0);
                    ui.checkbox(&mut self.high_band_only, "高频放大 10–20 kHz");
                    egui::ComboBox::from_id_salt("fft_size")
                        .selected_text(format!("FFT {}", self.fft_size))
                        .show_ui(ui, |ui| {
                            for size in [512usize, 1024, 2048] {
                                ui.selectable_value(
                                    &mut self.fft_size,
                                    size,
                                    format!("FFT {size}"),
                                );
                            }
                        });
                    if ui.button("重算").clicked() {
                        self.start_analyze();
                    }
                }
            });
            ui.add_space(8.0);
            if self.carrier.is_none() && self.stego.is_none() {
                ui.centered_and_justified(|ui| {
                    ui.label(theme::muted("请生成测试音或打开 WAV"));
                });
                return;
            }
            match self.view_tab {
                AudioTab::Waveform => self.waveform_tab(ui),
                AudioTab::Spectrogram => self.spectrogram_tab(ui, ctx),
            }
        });
    }

    fn waveform_tab(&mut self, ui: &mut egui::Ui) {
        if let Some(carrier) = &self.carrier {
            ui.label(
                egui::RichText::new(format!(
                    "原音 · {} Hz · {} 声道 · {:.2}s",
                    carrier.sample_rate,
                    carrier.channels,
                    carrier.duration_secs()
                ))
                .font(theme::display(13.0))
                .color(theme::TEXT_1),
            );
            draw_waveform(ui, carrier, theme::TEXT_3);
        }
        if let Some(stego) = &self.stego {
            ui.label(
                egui::RichText::new("载密音 · 采样最低位发生细微变化")
                    .font(theme::display(13.0))
                    .color(theme::AQUA),
            );
            draw_waveform(ui, stego, theme::AQUA);
        }
    }

    fn spectrogram_tab(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let image = if self.high_band_only {
            self.high_spec.as_ref()
        } else {
            self.full_spec.as_ref()
        };
        let Some(image) = image else {
            ui.label(theme::muted("尚无语谱图，点击“重算”。"));
            return;
        };
        let key = if self.high_band_only {
            "audio_spec_high"
        } else {
            "audio_spec_full"
        };
        let handle = self
            .textures
            .get_or_insert(ctx, key, self.spec_version, || image.clone());
        let available = ui.available_size();
        show_texture(
            ui,
            &handle,
            egui::vec2(available.x, (available.y - 26.0).max(200.0)),
        );
        ui.label(theme::muted(
            "Inferno 伪彩色：越亮能量越强。高频文字通常位于 14–18 kHz 一带。",
        ));
    }

    fn capacity_text(&self) -> Option<String> {
        let audio = self.carrier.as_ref()?;
        match self.method {
            AudioMethod::Lsb => {
                let capacity = AudioLsbOptions {
                    bits_per_sample: self.bits,
                    seed: None,
                    payload: payload_options(self.mode, &self.passphrase),
                }
                .capacity_bytes(audio.samples.len());
                Some(format!(
                    "{} Hz · {} 声道 · 容量 {} 字节",
                    audio.sample_rate, audio.channels, capacity
                ))
            }
            AudioMethod::Spectrogram => Some(format!(
                "频段 {:.0}–{:.0} Hz · 点阵列宽 {:.0} ms",
                self.band_low, self.band_high, self.char_ms
            )),
        }
    }

    fn build_options(&self) -> SpectrogramArtOptions {
        SpectrogramArtOptions {
            fft_size: self.fft_size,
            hop: 64,
            band_low_hz: self.band_low,
            band_high_hz: self.band_high,
            char_ms: self.char_ms,
            amplitude: 0.18,
            offset_secs: self.offset_secs,
        }
    }

    fn generate_audio(&mut self) {
        let fft = self.fft_size;
        let (tx, rx) = channel();
        self.rx = Some(rx);
        self.busy = true;
        self.status = "生成测试音并计算语谱图…".to_string();
        std::thread::spawn(move || {
            let audio = assets::test_audio();
            let (full, high) = build_spectrogram_images(&audio, fft);
            let mut result = AudioTaskResult::empty(TaskKind::Generate);
            result.carrier = Some(audio);
            result.full_spec = Some(full);
            result.high_spec = Some(high);
            result.status = "已生成 10 秒测试音".to_string();
            let _ = tx.send(result);
        });
    }

    fn open_wav(&mut self) {
        let Some(path) = open_dialog(&[("WAV 音频", &["wav"])]) else {
            return;
        };
        let fft = self.fft_size;
        let path_clone = path.clone();
        let (tx, rx) = channel();
        self.rx = Some(rx);
        self.busy = true;
        self.status = "读取 WAV…".to_string();
        std::thread::spawn(move || {
            let outcome = (|| -> Result<AudioTaskResult, String> {
                let audio = read_wav(&path_clone).map_err(|error| error.to_string())?;
                let (full, high) = build_spectrogram_images(&audio, fft);
                let mut result = AudioTaskResult::empty(TaskKind::Load);
                result.carrier = Some(audio);
                result.full_spec = Some(full);
                result.high_spec = Some(high);
                result.status = format!("已加载 {}", path_clone.display());
                Ok(result)
            })();
            let _ = tx.send(
                outcome.unwrap_or_else(|error| AudioTaskResult::failed(TaskKind::Load, error)),
            );
        });
    }

    fn start_embed(&mut self) {
        let Some(carrier) = self.carrier.clone() else {
            return;
        };
        let method = self.method;
        let secret = self.secret.clone();
        let bits = self.bits;
        let seed = self.seed_enabled.then_some(self.seed);
        let mode = self.mode;
        let passphrase = self.passphrase.clone();
        let spec_options = self.build_options();
        let fft = self.fft_size;
        let (tx, rx) = channel();
        self.rx = Some(rx);
        self.busy = true;
        self.status = "音频嵌入中…".to_string();
        std::thread::spawn(move || {
            let outcome = (|| -> Result<AudioTaskResult, String> {
                let payload = payload_options(mode, &passphrase);
                let mut stego = carrier.clone();
                match method {
                    AudioMethod::Lsb => {
                        let options = AudioLsbOptions {
                            bits_per_sample: bits,
                            seed,
                            payload,
                        };
                        stego = audio_lsb::embed(&carrier, secret.as_bytes(), &options)
                            .map_err(|error| error.to_string())?;
                    }
                    AudioMethod::Spectrogram => {
                        spectrogram::embed_text(&mut stego, &secret, &spec_options)
                            .map_err(|error| error.to_string())?;
                    }
                }
                let (full, high) = build_spectrogram_images(&stego, fft);
                let mut result = AudioTaskResult::empty(TaskKind::Embed);
                result.stego = Some(stego);
                result.full_spec = Some(full);
                result.high_spec = Some(high);
                result.status = "音频嵌入完成".to_string();
                Ok(result)
            })();
            let _ = tx.send(
                outcome.unwrap_or_else(|error| AudioTaskResult::failed(TaskKind::Embed, error)),
            );
        });
    }

    fn start_extract(&mut self) {
        let Some(audio) = self.stego.clone().or_else(|| self.carrier.clone()) else {
            return;
        };
        let method = self.method;
        let bits = self.bits;
        let seed = self.seed_enabled.then_some(self.seed);
        let mode = self.mode;
        let passphrase = self.passphrase.clone();
        let spec_options = self.build_options();
        let fft = self.fft_size;
        let (tx, rx) = channel();
        self.rx = Some(rx);
        self.busy = true;
        self.status = "音频提取中…".to_string();
        std::thread::spawn(move || {
            let outcome = (|| -> Result<AudioTaskResult, String> {
                let payload = payload_options(mode, &passphrase);
                let text = match method {
                    AudioMethod::Lsb => {
                        let options = AudioLsbOptions {
                            bits_per_sample: bits,
                            seed,
                            payload,
                        };
                        audio_lsb::extract(&audio, &options)
                            .map_err(|error| error.to_string())?
                            .text_lossy()
                    }
                    AudioMethod::Spectrogram => {
                        spectrogram::extract_text(&audio, &spec_options)
                            .map_err(|error| error.to_string())?
                    }
                };
                let (full, high) = build_spectrogram_images(&audio, fft);
                let mut result = AudioTaskResult::empty(TaskKind::Extract);
                result.extracted = Some(text);
                result.full_spec = Some(full);
                result.high_spec = Some(high);
                result.status = "提取完成".to_string();
                Ok(result)
            })();
            let _ = tx.send(
                outcome.unwrap_or_else(|error| AudioTaskResult::failed(TaskKind::Extract, error)),
            );
        });
    }

    fn start_analyze(&mut self) {
        let Some(audio) = self.stego.clone().or_else(|| self.carrier.clone()) else {
            return;
        };
        let fft = self.fft_size;
        let (tx, rx) = channel();
        self.rx = Some(rx);
        self.busy = true;
        self.status = "重算语谱图…".to_string();
        std::thread::spawn(move || {
            let (full, high) = build_spectrogram_images(&audio, fft);
            let mut result = AudioTaskResult::empty(TaskKind::Analyze);
            result.full_spec = Some(full);
            result.high_spec = Some(high);
            result.status = "语谱图已刷新".to_string();
            let _ = tx.send(result);
        });
    }

    fn save_stego(&mut self) {
        let Some(audio) = self.stego.as_ref().or(self.carrier.as_ref()) else {
            return;
        };
        let Some(path) = save_dialog("steglab_output.wav", &[("WAV 音频", &["wav"])]) else {
            return;
        };
        match write_wav(&path, audio) {
            Ok(()) => self.status = format!("已保存：{}", path.display()),
            Err(error) => self.status = format!("错误：{error}"),
        }
    }
}

fn build_spectrogram_images(audio: &AudioData, fft_size: usize) -> (RgbaImage, RgbaImage) {
    let spectrogram = Spectrogram::compute(&audio.mono_f32(), audio.sample_rate, fft_size, 256);
    let nyquist = audio.sample_rate as f32 / 2.0;
    let full = rgba_from_rgb(spectrogram.render_rgb(0.0, nyquist));
    let high = rgba_from_rgb(spectrogram.render_rgb(10_000.0, nyquist.min(20_000.0)));
    (full, high)
}

fn draw_waveform(ui: &mut egui::Ui, audio: &AudioData, color: egui::Color32) {
    let mono = audio.mono_f32();
    if mono.is_empty() {
        return;
    }
    let width = ui.available_width().max(320.0);
    let (response, painter) =
        ui.allocate_painter(egui::vec2(width, 140.0), egui::Sense::hover());
    let rect = response.rect;
    painter.rect_filled(rect, 8.0, theme::rgba(3, 8, 13, 160));
    let mid = rect.center().y;
    painter.line_segment(
        [egui::pos2(rect.left(), mid), egui::pos2(rect.right(), mid)],
        egui::Stroke::new(1.0_f32, theme::HAIRLINE),
    );
    let columns = rect.width().max(1.0) as usize;
    let half = rect.height() * 0.46;
    for column in 0..columns {
        let start = column * mono.len() / columns;
        let end = ((column + 1) * mono.len() / columns)
            .max(start + 1)
            .min(mono.len());
        let slice = &mono[start..end];
        let min = slice.iter().copied().fold(f32::INFINITY, f32::min);
        let max = slice.iter().copied().fold(f32::NEG_INFINITY, f32::max);
        let x = rect.left() + column as f32;
        painter.line_segment(
            [
                egui::pos2(x, mid - max.clamp(-1.0, 1.0) * half),
                egui::pos2(x, mid - min.clamp(-1.0, 1.0) * half),
            ],
            egui::Stroke::new(1.0_f32, color),
        );
    }
}

impl Default for AudioView {
    fn default() -> Self {
        Self::new()
    }
}
