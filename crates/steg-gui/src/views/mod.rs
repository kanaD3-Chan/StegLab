pub mod audio_view;
pub mod forensics_view;
pub mod image_view;
pub mod text_view;

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use eframe::egui::{self, ColorImage, Context, TextureHandle, TextureOptions, Vec2};
use image::{RgbImage, RgbaImage};

use steg_core::payload::{PayloadMode, PayloadOptions};

/// 纹理缓存：同 key + version 复用 GPU 纹理，避免每帧重算位平面/频谱图。
#[derive(Default)]
pub struct TextureCache {
    entries: HashMap<String, (u64, TextureHandle)>,
}

impl TextureCache {
    pub fn get_or_insert(
        &mut self,
        ctx: &Context,
        key: &str,
        version: u64,
        make: impl FnOnce() -> RgbaImage,
    ) -> TextureHandle {
        if let Some((cached_version, handle)) = self.entries.get(key) {
            if *cached_version == version {
                return handle.clone();
            }
        }
        let image = make();
        let color = ColorImage::from_rgba_unmultiplied(
            [image.width() as usize, image.height() as usize],
            image.as_raw(),
        );
        let handle = ctx.load_texture(key.to_owned(), color, TextureOptions::LINEAR);
        self.entries
            .insert(key.to_owned(), (version, handle.clone()));
        handle
    }
}

pub fn show_texture(
    ui: &mut egui::Ui,
    handle: &TextureHandle,
    max_size: Vec2,
) -> egui::Response {
    let original = handle.size_vec2();
    if original.x <= 0.0 || original.y <= 0.0 {
        return ui.label("（空图像）");
    }
    let scale = (max_size.x / original.x)
        .min(max_size.y / original.y)
        .max(0.01);
    let size = original * scale;
    ui.add(egui::Image::new(egui::load::SizedTexture::new(
        handle.id(),
        size,
    )))
}

pub fn rgba_from_rgb(rgb: RgbImage) -> RgbaImage {
    let mut out = RgbaImage::new(rgb.width(), rgb.height());
    for (x, y, pixel) in rgb.enumerate_pixels() {
        out.put_pixel(x, y, image::Rgba([pixel[0], pixel[1], pixel[2], 255]));
    }
    out
}

pub fn rgba_from_gray(gray: image::GrayImage) -> RgbaImage {
    let mut out = RgbaImage::new(gray.width(), gray.height());
    for (x, y, pixel) in gray.enumerate_pixels() {
        let value = pixel[0];
        out.put_pixel(x, y, image::Rgba([value, value, value, 255]));
    }
    out
}

pub fn runtime_dir() -> PathBuf {
    let base = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let dir = base.join(".steglab_runtime");
    let _ = std::fs::create_dir_all(&dir);
    dir
}

pub fn save_dialog(default_name: &str, filters: &[(&str, &[&str])]) -> Option<PathBuf> {
    let mut dialog = rfd::FileDialog::new().set_file_name(default_name);
    for (name, extensions) in filters {
        dialog = dialog.add_filter(*name, extensions);
    }
    dialog.save_file()
}

pub fn open_dialog(filters: &[(&str, &[&str])]) -> Option<PathBuf> {
    let mut dialog = rfd::FileDialog::new();
    for (name, extensions) in filters {
        dialog = dialog.add_filter(*name, extensions);
    }
    dialog.pick_file()
}

pub fn read_image(path: &Path) -> Result<RgbaImage, String> {
    image::open(path)
        .map(|image| image.to_rgba8())
        .map_err(|error| format!("读取图像失败：{error}"))
}

pub fn mode_combo(ui: &mut egui::Ui, mode: &mut PayloadMode) {
    egui::ComboBox::from_label("载荷模式")
        .selected_text(match mode {
            PayloadMode::Raw => "Raw 教学裸模式",
            PayloadMode::Framed => "Framed 标准封包",
        })
        .show_ui(ui, |ui| {
            ui.selectable_value(mode, PayloadMode::Raw, "Raw 教学裸模式");
            ui.selectable_value(mode, PayloadMode::Framed, "Framed 标准封包（含 CRC）");
        });
}

pub fn payload_options(mode: PayloadMode, passphrase: &str) -> PayloadOptions {
    PayloadOptions {
        mode,
        passphrase: if passphrase.is_empty() {
            None
        } else {
            Some(passphrase.to_owned())
        },
    }
}

pub fn show_status(ui: &mut egui::Ui, status: &str) {
    let color = if status.starts_with("错误") {
        crate::theme::DANGER
    } else {
        crate::theme::SUCCESS
    };
    ui.label(
        egui::RichText::new(status)
            .font(egui::FontId::proportional(11.0))
            .color(color),
    );
}

pub fn section_label(ui: &mut egui::Ui, text: &str) {
    ui.label(
        egui::RichText::new(text)
            .font(crate::theme::display(14.0))
            .color(crate::theme::TEXT_1),
    );
}


