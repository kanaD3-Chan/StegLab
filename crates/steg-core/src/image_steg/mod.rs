//! 图像隐写：空域 LSB、PNG 文件结构层、8×8 DCT 盲水印，以及位平面/差分/直方图/指标分析。

pub mod analysis;
pub mod lsb;
pub mod png_chunk;

pub use analysis::{
    bit_plane, channel_histogram, diff_map, luma, metrics, scan_lsb, DiffMode, ImageMetrics,
    LsbHit, PlaneChannel,
};
pub use lsb::{ChannelSelector, LsbOptions};
pub use png_chunk::{inject_chunk, parse_chunks, PngChunkInfo};

use image::{DynamicImage, ImageFormat, RgbImage, RgbaImage};
use std::io::Cursor;

use crate::error::{Result, StegError};

/// 生成内置彩色教学测试图（512×512 渐变 + 圆环 + 网格），不依赖外部素材。
pub fn synthetic_carrier(width: u32, height: u32) -> RgbaImage {
    let width = width.max(64);
    let height = height.max(64);
    let mut img = RgbaImage::new(width, height);
    let centers = [
        (width as f32 * 0.28, height as f32 * 0.32, width as f32 * 0.16),
        (width as f32 * 0.72, height as f32 * 0.62, width as f32 * 0.22),
        (width as f32 * 0.50, height as f32 * 0.20, width as f32 * 0.10),
    ];
    for y in 0..height {
        for x in 0..width {
            let xf = x as f32;
            let yf = y as f32;
            let mut r = 36.0 + 160.0 * xf / width as f32;
            let mut g = 52.0 + 150.0 * yf / height as f32;
            let mut b = 120.0 + 70.0 * ((xf * 0.02).sin() * 0.5 + 0.5);
            // 圆环
            for (cx, cy, radius) in centers {
                let distance = ((xf - cx).powi(2) + (yf - cy).powi(2)).sqrt();
                let ring = (distance - radius).abs();
                if ring < 3.0 {
                    r += 70.0;
                    g += 45.0;
                    b += 30.0;
                } else if distance < radius {
                    r += 12.0;
                    g += 8.0;
                    b += 18.0;
                }
            }
            // 网格
            if x % 64 == 0 || y % 64 == 0 {
                r = (r * 0.55 + 40.0).min(255.0);
                g = (g * 0.55 + 40.0).min(255.0);
                b = (b * 0.55 + 60.0).min(255.0);
            }
            // 斜向纹理，保证 DCT 有足够中频能量
            let texture = (((x / 4 + y / 4) % 2) as f32) * 8.0;
            img.put_pixel(
                x,
                y,
                image::Rgba([
                    (r + texture).clamp(0.0, 255.0) as u8,
                    (g + texture).clamp(0.0, 255.0) as u8,
                    (b + texture).clamp(0.0, 255.0) as u8,
                    255,
                ]),
            );
        }
    }
    img
}

/// 把任意图像编码为 PNG 字节（PNG Chunk / EOF 算法需要操作文件结构）。
pub fn encode_png_bytes(image: &RgbaImage) -> Result<Vec<u8>> {
    let mut buffer = Vec::new();
    {
        let mut cursor = Cursor::new(&mut buffer);
        DynamicImage::ImageRgba8(image.clone())
            .write_to(&mut cursor, ImageFormat::Png)
            .map_err(|error| StegError::Image(format!("PNG 编码失败：{error}")))?;
    }
    Ok(buffer)
}

/// 从 PNG 字节解码为 RGBA 图像。
pub fn decode_png_bytes(bytes: &[u8]) -> Result<RgbaImage> {
    let image = image::load_from_memory_with_format(bytes, ImageFormat::Png)
        .map_err(|error| StegError::Image(format!("PNG 解码失败：{error}")))?;
    Ok(image.to_rgba8())
}

/// 把任意图像统一转换为 PNG 字节（供 Chunk 算法使用）。
pub fn to_png_bytes(image: &RgbaImage) -> Result<Vec<u8>> {
    encode_png_bytes(image)
}

/// 简易 LSB 异常度：0.0 表示自然图像，越接近 1.0 越像被顺序 LSB 写过。
///
/// 计算三个颜色通道的 LSB 熵与 PoV（成对值）差异；顺序 LSB 会让 LSB 近似均匀，
/// 同时把直方图成对值差异拉平。该指标只用于教学提示，不是严格检测器。
pub fn lsb_anomaly_score(image: &RgbaImage) -> f32 {
    let mut total = 0.0f32;
    for channel in 0..3 {
        let mut histogram = [0u32; 256];
        for pixel in image.pixels() {
            histogram[pixel[channel] as usize] += 1;
        }
        let count: u32 = histogram.iter().sum();
        if count == 0 {
            continue;
        }
        let mut ones = 0u32;
        for (value, amount) in histogram.iter().enumerate() {
            if value & 1 == 1 {
                ones += amount;
            }
        }
        let p = ones as f32 / count as f32;
        let entropy = if p <= 0.0 || p >= 1.0 {
            0.0
        } else {
            -(p * p.log2() + (1.0 - p) * (1.0 - p).log2())
        };
        let mut pair_diff = 0.0f32;
        let mut pair_total = 0.0f32;
        for pair in histogram.as_chunks::<2>().0 {
            pair_diff += (pair[0] as i64 - pair[1] as i64).unsigned_abs() as f32;
            pair_total += (pair[0] + pair[1]) as f32;
        }
        let flatness = if pair_total > 0.0 {
            1.0 - (pair_diff / pair_total).min(1.0)
        } else {
            0.0
        };
        total += entropy * 0.65 + flatness * 0.35;
    }
    (total / 3.0).clamp(0.0, 1.0)
}

/// 读取图像，失败时给出带文件名的中文错误。
pub fn load_image(path: &std::path::Path) -> Result<DynamicImage> {
    image::open(path).map_err(|error| StegError::Image(format!("{}：{error}", path.display())))
}

/// 把 RGB 图像转为 RGBA（分析模块常用）。
pub fn rgb_to_rgba(rgb: &RgbImage) -> RgbaImage {
    let mut out = RgbaImage::new(rgb.width(), rgb.height());
    for (x, y, pixel) in rgb.enumerate_pixels() {
        out.put_pixel(x, y, image::Rgba([pixel[0], pixel[1], pixel[2], 255]));
    }
    out
}
