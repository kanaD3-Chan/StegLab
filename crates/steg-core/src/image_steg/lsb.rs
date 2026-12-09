//! 空域 LSB 隐写。
//!
//! 支持每个通道 1..=4 位、多种通道选择，以及可选的密码学伪随机像素索引置乱。
//! 置乱只改变写入顺序，不改变容量；提取时必须使用相同的 Seed 与通道配置。

use image::{DynamicImage, RgbaImage};
use rand::seq::SliceRandom;
use rand::SeedableRng;
use rand_chacha::ChaCha20Rng;
use serde::{Deserialize, Serialize};

use crate::bits::{BitWriter, bit_at};
use crate::error::{Result, StegError};
use crate::payload::{self, ExtractedPayload, PayloadOptions};

/// 通道选择。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ChannelSelector {
    #[default]
    Rgb,
    R,
    G,
    B,
    Rgba,
}

impl ChannelSelector {
    pub fn channels(self) -> &'static [usize] {
        match self {
            ChannelSelector::Rgb => &[0, 1, 2],
            ChannelSelector::R => &[0],
            ChannelSelector::G => &[1],
            ChannelSelector::B => &[2],
            ChannelSelector::Rgba => &[0, 1, 2, 3],
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            ChannelSelector::Rgb => "RGB（三通道）",
            ChannelSelector::R => "仅 R 通道",
            ChannelSelector::G => "仅 G 通道",
            ChannelSelector::B => "仅 B 通道",
            ChannelSelector::Rgba => "RGBA（含 Alpha）",
        }
    }
}

/// LSB 参数。
#[derive(Clone, Debug)]
pub struct LsbOptions {
    /// 每个通道写入的最低位数，1..=4。
    pub bits_per_channel: u8,
    pub channels: ChannelSelector,
    /// `Some(seed)` 时使用 ChaCha20 伪随机置乱写入顺序。
    pub seed: Option<u64>,
    pub payload: PayloadOptions,
}

impl Default for LsbOptions {
    fn default() -> Self {
        Self {
            bits_per_channel: 1,
            channels: ChannelSelector::Rgb,
            seed: None,
            payload: PayloadOptions::default(),
        }
    }
}

impl LsbOptions {
    pub fn capacity_bytes(&self, width: u32, height: u32) -> usize {
        let slots = width as usize * height as usize * self.channels.channels().len();
        slots * self.bits_per_channel.clamp(1, 4) as usize / 8
    }
}

enum SlotOrder {
    Sequential(usize),
    Shuffled(Vec<u32>),
}

impl SlotOrder {
    fn new(total_slots: usize, seed: Option<u64>) -> Self {
        if let Some(seed) = seed {
            let mut order: Vec<u32> = (0..total_slots as u32).collect();
            order.shuffle(&mut ChaCha20Rng::seed_from_u64(seed));
            Self::Shuffled(order)
        } else {
            Self::Sequential(total_slots)
        }
    }

    fn len(&self) -> usize {
        match self {
            SlotOrder::Sequential(len) => *len,
            SlotOrder::Shuffled(order) => order.len(),
        }
    }

    fn get(&self, index: usize) -> usize {
        match self {
            SlotOrder::Sequential(_) => index,
            SlotOrder::Shuffled(order) => order[index] as usize,
        }
    }
}

/// 把载荷嵌入图像，返回 RGBA 载密图。
pub fn embed(carrier: &DynamicImage, data: &[u8], options: &LsbOptions) -> Result<RgbaImage> {
    if !(1..=4).contains(&options.bits_per_channel) {
        return Err(StegError::InvalidParameter(
            "bits_per_channel 必须在 1..=4 之间".into(),
        ));
    }
    let mut image = carrier.to_rgba8();
    let width = image.width();
    let height = image.height();
    let capacity = options.capacity_bytes(width, height);
    let encoded = payload::encode(data, &options.payload);
    payload::ensure_capacity(capacity, encoded.len())?;

    let channels = options.channels.channels();
    let channel_count = channels.len();
    let total_slots = width as usize * height as usize * channel_count;
    let order = SlotOrder::new(total_slots, options.seed);
    let total_bits = encoded.len() * 8;
    let bits_per_channel = options.bits_per_channel as usize;
    let mut bit_index = 0usize;

    'outer: for slot_index in 0..order.len() {
        let slot = order.get(slot_index);
        let pixel_index = slot / channel_count;
        let channel = channels[slot % channel_count];
        let x = (pixel_index % width as usize) as u32;
        let y = (pixel_index / width as usize) as u32;
        let mut pixel = image.get_pixel(x, y).0;
        for bit_offset in 0..bits_per_channel {
            if bit_index >= total_bits {
                image.put_pixel(x, y, image::Rgba(pixel));
                break 'outer;
            }
            let bit = bit_at(&encoded, bit_index).unwrap_or(0);
            if bit == 1 {
                pixel[channel] |= 1 << bit_offset;
            } else {
                pixel[channel] &= !(1 << bit_offset);
            }
            bit_index += 1;
        }
        image.put_pixel(x, y, image::Rgba(pixel));
    }
    Ok(image)
}

/// 从图像提取载荷。需与嵌入端使用相同的 bits / 通道 / Seed。
pub fn extract(carrier: &DynamicImage, options: &LsbOptions) -> Result<ExtractedPayload> {
    if !(1..=4).contains(&options.bits_per_channel) {
        return Err(StegError::InvalidParameter(
            "bits_per_channel 必须在 1..=4 之间".into(),
        ));
    }
    let image = carrier.to_rgba8();
    extract_from_rgba(&image, options)
}

/// 从 RGBA 图像提取载荷。
pub fn extract_from_rgba(image: &RgbaImage, options: &LsbOptions) -> Result<ExtractedPayload> {
    let width = image.width();
    let height = image.height();
    let capacity = options.capacity_bytes(width, height);
    if capacity == 0 {
        return Err(StegError::NoPayload);
    }
    let channels = options.channels.channels();
    let channel_count = channels.len();
    let total_slots = width as usize * height as usize * channel_count;
    let order = SlotOrder::new(total_slots, options.seed);
    let bits_per_channel = options.bits_per_channel as usize;
    let target_bits = capacity * 8;
    let mut writer = BitWriter::with_capacity_bytes(capacity);
    let mut read = 0usize;
    'outer: for slot_index in 0..order.len() {
        let slot = order.get(slot_index);
        let pixel_index = slot / channel_count;
        let channel = channels[slot % channel_count];
        let x = (pixel_index % width as usize) as u32;
        let y = (pixel_index / width as usize) as u32;
        let pixel = image.get_pixel(x, y).0;
        for bit_offset in 0..bits_per_channel {
            if read >= target_bits {
                break 'outer;
            }
            writer.push((pixel[channel] >> bit_offset) & 1);
            read += 1;
        }
    }
    payload::decode_with_mode(
        &writer.finish(),
        options.payload.mode,
        options.payload.passphrase.as_deref(),
    )
}

/// 仅计算容量（供 GUI 实时显示）。
pub fn capacity_for(width: u32, height: u32, bits: u8, channels: ChannelSelector) -> usize {
    LsbOptions {
        bits_per_channel: bits,
        channels,
        seed: None,
        payload: PayloadOptions::default(),
    }
    .capacity_bytes(width, height)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::image_steg::synthetic_carrier;
    use image::DynamicImage;

    fn carrier() -> DynamicImage {
        DynamicImage::ImageRgba8(synthetic_carrier(128, 96))
    }

    #[test]
    fn sequential_raw_roundtrip() {
        let options = LsbOptions {
            bits_per_channel: 1,
            channels: ChannelSelector::Rgb,
            seed: None,
            payload: PayloadOptions::raw(),
        };
        let message = "hello LSB 隐写".as_bytes();
        let image = embed(&carrier(), message, &options).unwrap();
        let extracted = extract(&DynamicImage::ImageRgba8(image), &options).unwrap();
        assert_eq!(extracted.data, message);
    }

    #[test]
    fn shuffled_framed_roundtrip_and_wrong_seed() {
        let options = LsbOptions {
            bits_per_channel: 2,
            channels: ChannelSelector::Rgba,
            seed: Some(20241234),
            payload: PayloadOptions::framed_with_passphrase("class-demo"),
        };
        let image = embed(&carrier(), b"STEG{SHUFFLED_LSB}", &options).unwrap();
        let extracted = extract(&DynamicImage::ImageRgba8(image.clone()), &options).unwrap();
        assert_eq!(extracted.data, b"STEG{SHUFFLED_LSB}");
        assert!(extracted.encrypted);

        let mut wrong = options.clone();
        wrong.seed = Some(1);
        assert!(extract(&DynamicImage::ImageRgba8(image), &wrong).is_err());
    }

    #[test]
    fn capacity_overflow_reports_numbers() {
        let options = LsbOptions {
            bits_per_channel: 1,
            channels: ChannelSelector::R,
            seed: None,
            payload: PayloadOptions::framed(),
        };
        let carrier = DynamicImage::ImageRgba8(image::RgbaImage::new(16, 16));
        let capacity = options.capacity_bytes(16, 16);
        let too_big = vec![b'x'; capacity];
        let error = embed(&carrier, &too_big, &options).unwrap_err();
        match error {
            StegError::Capacity {
                capacity: reported,
                required,
            } => {
                assert_eq!(reported, capacity);
                assert!(required > capacity);
            }
            other => panic!("应返回 Capacity，实际为 {other:?}"),
        }
    }

    #[test]
    fn multi_bit_capacity_formula() {
        assert_eq!(
            capacity_for(100, 50, 1, ChannelSelector::Rgb),
            100 * 50 * 3 / 8
        );
        assert_eq!(
            capacity_for(100, 50, 4, ChannelSelector::Rgba),
            100 * 50 * 4 * 4 / 8
        );
    }
}
