//! 图像分析：8 个位平面、差分热点图、RGB 直方图、MSE / PSNR / SSIM。

use image::{GrayImage, Luma, Rgb, RgbImage, Rgba, RgbaImage};
use serde::{Deserialize, Serialize};

use crate::error::{Result, StegError};
use crate::image_steg::lsb::ChannelSelector;

/// 位平面浏览通道。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PlaneChannel {
    #[default]
    R,
    G,
    B,
    Luma,
}

impl PlaneChannel {
    pub fn label(self) -> &'static str {
        match self {
            PlaneChannel::R => "R 通道",
            PlaneChannel::G => "G 通道",
            PlaneChannel::B => "B 通道",
            PlaneChannel::Luma => "亮度 Y",
        }
    }
}

/// 差分放大模式。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DiffMode {
    #[default]
    Scale16,
    Scale64,
    Binary,
}

impl DiffMode {
    pub fn label(self) -> &'static str {
        match self {
            DiffMode::Scale16 => "×16 灰度放大",
            DiffMode::Scale64 => "×64 灰度放大",
            DiffMode::Binary => "二值高亮",
        }
    }
}

/// 客观失真指标。
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize)]
pub struct ImageMetrics {
    pub mse: f64,
    pub psnr: f64,
    pub ssim: f64,
}

impl ImageMetrics {
    pub fn psnr_label(&self) -> String {
        if self.psnr.is_infinite() {
            "∞ dB（完全一致）".to_string()
        } else {
            format!("{:.2} dB", self.psnr)
        }
    }
}

/// 计算亮度 Y（BT.601）。
pub fn luma(pixel: &Rgba<u8>) -> u8 {
    let value: f32 = 0.299 * pixel[0] as f32 + 0.587 * pixel[1] as f32 + 0.114 * pixel[2] as f32;
    value.round().clamp(0.0, 255.0) as u8
}

/// 生成指定通道、指定位的位平面图：该位为 1 -> 白，0 -> 黑。
pub fn bit_plane(image: &RgbaImage, channel: PlaneChannel, bit: u8) -> Result<GrayImage> {
    if bit > 7 {
        return Err(StegError::InvalidParameter("位平面序号必须在 0..=7".into()));
    }
    let mut out = GrayImage::new(image.width(), image.height());
    for (x, y, pixel) in image.enumerate_pixels() {
        let value = match channel {
            PlaneChannel::R => pixel[0],
            PlaneChannel::G => pixel[1],
            PlaneChannel::B => pixel[2],
            PlaneChannel::Luma => luma(pixel),
        };
        let bit_value = (value >> bit) & 1;
        out.put_pixel(x, y, Luma([if bit_value == 1 { 255 } else { 0 }]));
    }
    Ok(out)
}

/// 生成原图与载密图差分热点图。
pub fn diff_map(original: &RgbaImage, stego: &RgbaImage, mode: DiffMode) -> Result<RgbImage> {
    if original.dimensions() != stego.dimensions() {
        return Err(StegError::InvalidParameter(
            "差分图要求两张图像尺寸一致".into(),
        ));
    }
    let mut out = RgbImage::new(original.width(), original.height());
    for (x, y, left) in original.enumerate_pixels() {
        let right = stego.get_pixel(x, y);
        let diff = (0..3)
            .map(|index| (left[index] as i32 - right[index] as i32).unsigned_abs())
            .max()
            .unwrap_or(0) as u8;
        let rgb = match mode {
            DiffMode::Scale16 => {
                let value = diff.saturating_mul(16);
                [value, value, value]
            }
            DiffMode::Scale64 => {
                let value = diff.saturating_mul(64);
                [value, value, value]
            }
            DiffMode::Binary => {
                if diff > 0 {
                    [255, 48, 48]
                } else {
                    [0, 0, 0]
                }
            }
        };
        out.put_pixel(x, y, Rgb(rgb));
    }
    Ok(out)
}

/// 一次 LSB 快速扫描命中。
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct LsbHit {
    pub channel: String,
    pub bits: u8,
    pub bit_start: u8,
    pub offset: usize,
    pub preview: String,
}

impl LsbHit {
    pub fn label(&self) -> String {
        if self.bits == 1 {
            format!("{} · bit {}", self.channel, self.bit_start)
        } else {
            format!("{} · 低 {} bit", self.channel, self.bits)
        }
    }
}

/// zsteg 风格的轻量 LSB 扫描：尝试 R/G/B/RGB 的 1..4 低位与 0..7 单 bit 平面，
/// 在提取出的字节流里寻找可打印字符串（如 `STEG{...}`）。
pub fn scan_lsb(image: &RgbaImage, max_bytes: usize) -> Vec<LsbHit> {
    let max_bytes = max_bytes.clamp(256, 32_768);
    let channels = [
        (ChannelSelector::Rgb, "RGB"),
        (ChannelSelector::R, "R"),
        (ChannelSelector::G, "G"),
        (ChannelSelector::B, "B"),
    ];
    let mut hits = Vec::new();
    for (selector, label) in channels {
        for bits in 1..=4u8 {
            let bytes = extract_low_bits(image, selector, bits, 0, max_bytes);
            push_string_hits(&mut hits, label, bits, 0, &bytes);
        }
        for plane in 0..=7u8 {
            let bytes = extract_low_bits(image, selector, 1, plane, max_bytes);
            push_string_hits(&mut hits, label, 1, plane, &bytes);
        }
    }
    hits.sort_by(|left, right| {
        flag_like(&right.preview)
            .cmp(&flag_like(&left.preview))
            .then_with(|| left.channel.cmp(&right.channel))
            .then_with(|| left.bits.cmp(&right.bits))
            .then_with(|| left.offset.cmp(&right.offset))
    });
    hits.dedup_by(|left, right| {
        left.channel == right.channel
            && left.bits == right.bits
            && left.bit_start == right.bit_start
            && left.preview == right.preview
    });
    hits.truncate(40);
    hits
}

fn extract_low_bits(
    image: &RgbaImage,
    selector: ChannelSelector,
    bits: u8,
    bit_start: u8,
    max_bytes: usize,
) -> Vec<u8> {
    let channels = selector.channels();
    let target_bits = max_bytes.saturating_mul(8);
    let mut out = Vec::with_capacity(max_bytes);
    let mut current = 0u8;
    let mut count = 0usize;
    'outer: for pixel in image.pixels() {
        for channel in channels {
            let value = pixel[*channel];
            for offset in 0..bits {
                let plane = bit_start + offset;
                if plane > 7 {
                    continue;
                }
                current = (current << 1) | ((value >> plane) & 1);
                count += 1;
                if count == 8 {
                    out.push(current);
                    current = 0;
                    count = 0;
                    if out.len() >= target_bits / 8 {
                        break 'outer;
                    }
                }
            }
        }
    }
    out
}

fn push_string_hits(
    hits: &mut Vec<LsbHit>,
    channel: &str,
    bits: u8,
    bit_start: u8,
    bytes: &[u8],
) {
    let mut start = 0usize;
    while start < bytes.len() {
        if is_printable(bytes[start]) {
            let mut end = start;
            while end < bytes.len() && is_printable(bytes[end]) {
                end += 1;
            }
            let run = &bytes[start..end];
            if run.len() >= 8 {
                let text = String::from_utf8_lossy(run).trim().to_string();
                let unique = run
                    .iter()
                    .copied()
                    .collect::<std::collections::BTreeSet<_>>()
                    .len();
                if text.contains('{') || (unique >= 3 && text.len() >= 16) {
                    hits.push(LsbHit {
                        channel: channel.to_string(),
                        bits,
                        bit_start,
                        offset: start,
                        preview: text.chars().take(80).collect(),
                    });
                }
            }
            start = end + 1;
        } else {
            start += 1;
        }
    }
}

fn is_printable(byte: u8) -> bool {
    (0x20..=0x7e).contains(&byte) || byte == b'\t'
}

fn flag_like(text: &str) -> bool {
    let upper = text.to_ascii_uppercase();
    text.contains('{')
        || upper.contains("STEG{")
        || upper.contains("FLAG{")
        || upper.contains("CTF{")
}

/// 计算某一个通道的 256 级直方图。`channel`：0=R，1=G，2=B，3=亮度。
pub fn channel_histogram(image: &RgbaImage, channel: usize) -> [u32; 256] {
    let mut histogram = [0u32; 256];
    for pixel in image.pixels() {
        let value = match channel {
            0 => pixel[0],
            1 => pixel[1],
            2 => pixel[2],
            _ => luma(pixel),
        };
        histogram[value as usize] += 1;
    }
    histogram
}

/// 计算 MSE / PSNR / 简化滑动窗口 SSIM。
pub fn metrics(original: &RgbaImage, stego: &RgbaImage) -> Result<ImageMetrics> {
    if original.dimensions() != stego.dimensions() {
        return Err(StegError::InvalidParameter(
            "指标计算要求两张图像尺寸一致".into(),
        ));
    }
    let width = original.width() as usize;
    let height = original.height() as usize;
    let pixels = width * height;
    if pixels == 0 {
        return Ok(ImageMetrics {
            mse: 0.0,
            psnr: f64::INFINITY,
            ssim: 1.0,
        });
    }
    let mut squared_error = 0.0f64;
    for (left, right) in original.pixels().zip(stego.pixels()) {
        for channel in 0..3 {
            let difference = left[channel] as f64 - right[channel] as f64;
            squared_error += difference * difference;
        }
    }
    let mse = squared_error / (pixels * 3) as f64;
    let psnr = if mse == 0.0 {
        f64::INFINITY
    } else {
        10.0 * (255.0f64 * 255.0 / mse).log10()
    };

    let left_luma: Vec<f64> = original.pixels().map(|pixel| luma(pixel) as f64).collect();
    let right_luma: Vec<f64> = stego.pixels().map(|pixel| luma(pixel) as f64).collect();
    let ssim = if left_luma == right_luma {
        1.0
    } else {
        ssim_windows(&left_luma, &right_luma, width, height)
    };
    Ok(ImageMetrics { mse, psnr, ssim })
}

fn ssim_windows(left: &[f64], right: &[f64], width: usize, height: usize) -> f64 {
    const C1: f64 = (0.01 * 255.0) * (0.01 * 255.0);
    const C2: f64 = (0.03 * 255.0) * (0.03 * 255.0);
    let window = 8usize;
    let mut total = 0.0f64;
    let mut windows = 0usize;
    let step = window;
    let mut y = 0;
    while y < height {
        let mut x = 0;
        while x < width {
            let x_end = (x + window).min(width);
            let y_end = (y + window).min(height);
            let count = (x_end - x) * (y_end - y);
            if count > 1 {
                let mut mean_left = 0.0;
                let mut mean_right = 0.0;
                for yy in y..y_end {
                    for xx in x..x_end {
                        let index = yy * width + xx;
                        mean_left += left[index];
                        mean_right += right[index];
                    }
                }
                mean_left /= count as f64;
                mean_right /= count as f64;
                let mut var_left = 0.0;
                let mut var_right = 0.0;
                let mut covariance = 0.0;
                for yy in y..y_end {
                    for xx in x..x_end {
                        let index = yy * width + xx;
                        let delta_left = left[index] - mean_left;
                        let delta_right = right[index] - mean_right;
                        var_left += delta_left * delta_left;
                        var_right += delta_right * delta_right;
                        covariance += delta_left * delta_right;
                    }
                }
                let denominator = (count - 1) as f64;
                var_left /= denominator;
                var_right /= denominator;
                covariance /= denominator;
                let numerator =
                    (2.0 * mean_left * mean_right + C1) * (2.0 * covariance + C2);
                let denominator_value =
                    (mean_left * mean_left + mean_right * mean_right + C1)
                        * (var_left + var_right + C2);
                let value = numerator / denominator_value;
                total += value.clamp(-1.0, 1.0);
                windows += 1;
            }
            x += step;
        }
        y += step;
    }
    if windows == 0 {
        1.0
    } else {
        (total / windows as f64).clamp(-1.0, 1.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::image_steg::synthetic_carrier;
    use image::Rgba;

    #[test]
    fn identical_image_metrics_are_perfect() {
        let image = synthetic_carrier(64, 48);
        let metrics = metrics(&image, &image).unwrap();
        assert_eq!(metrics.mse, 0.0);
        assert!(metrics.psnr.is_infinite());
        assert!((metrics.ssim - 1.0).abs() < 1e-9);
    }

    #[test]
    fn one_pixel_change_is_detected() {
        let image = synthetic_carrier(64, 48);
        let mut changed = image.clone();
        changed.put_pixel(10, 10, Rgba([255, 0, 0, 255]));
        let metrics = metrics(&image, &changed).unwrap();
        assert!(metrics.mse > 0.0);
        assert!(metrics.psnr.is_finite());
        assert!(metrics.ssim < 1.0);
    }

    #[test]
    fn bit_plane_shows_lowest_bit() {
        let mut image = RgbaImage::new(2, 1);
        image.put_pixel(0, 0, Rgba([0, 0, 0, 255]));
        image.put_pixel(1, 0, Rgba([1, 0, 0, 255]));
        let plane = bit_plane(&image, PlaneChannel::R, 0).unwrap();
        assert_eq!(plane.get_pixel(0, 0).0[0], 0);
        assert_eq!(plane.get_pixel(1, 0).0[0], 255);
    }

    #[test]
    fn histogram_counts_all_pixels() {
        let image = synthetic_carrier(64, 64);
        let histogram = channel_histogram(&image, 0);
        assert_eq!(histogram.iter().sum::<u32>(), 64 * 64);
    }
}
