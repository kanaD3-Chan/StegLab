//! 行尾空白隐写（SNOW 风格）。
//!
//! 每行末尾追加空格 `0x20`（bit 0）或制表符 `\t`（bit 1）。默认每行 8 bit，
//! 也支持每行 1/2/4 bit；可选自动补充空行以扩大容量。

use crate::bits::bit_at;
use crate::error::{Result, StegError};
use crate::payload::{self, ExtractedPayload, PayloadOptions};

/// 行尾空白参数。
#[derive(Clone, Debug)]
pub struct SnowOptions {
    /// 每行承载的 bit 数，1..=8。
    pub bits_per_line: u8,
    /// 容量不足时自动追加空行。
    pub pad_lines: bool,
    pub payload: PayloadOptions,
}

impl Default for SnowOptions {
    fn default() -> Self {
        Self {
            bits_per_line: 8,
            pad_lines: false,
            payload: PayloadOptions::default(),
        }
    }
}

/// 语义化别名，便于 GUI / CLI 统一命名。
pub type WhitespaceOptions = SnowOptions;

impl SnowOptions {
    pub fn capacity_bytes(&self, line_count: usize) -> usize {
        line_count * self.bits_per_line.clamp(1, 8) as usize / 8
    }
}

/// 把载荷写入每行末尾。
pub fn embed(carrier: &str, data: &[u8], options: &SnowOptions) -> Result<String> {
    if !(1..=8).contains(&options.bits_per_line) {
        return Err(StegError::InvalidParameter(
            "bits_per_line 必须在 1..=8 之间".into(),
        ));
    }
    let normalized = crate::text_steg::normalize_newlines(carrier);
    let mut lines: Vec<String> = normalized
        .split('\n')
        .map(|line| {
            line.trim_end_matches([' ', '\t']).to_string()
        })
        .collect();
    let bits_per_line = options.bits_per_line as usize;
    let encoded = payload::encode(data, &options.payload);
    let total_bits = encoded.len() * 8;
    let needed_lines = total_bits.div_ceil(bits_per_line);
    if needed_lines > lines.len() {
        if options.pad_lines {
            lines.resize(needed_lines, String::new());
        } else {
            return Err(StegError::Capacity {
                capacity: options.capacity_bytes(lines.len()),
                required: encoded.len(),
            });
        }
    }
    let mut bit_index = 0usize;
    for line in lines.iter_mut().take(needed_lines) {
        for _ in 0..bits_per_line {
            if bit_index >= total_bits {
                break;
            }
            let bit = bit_at(&encoded, bit_index).unwrap_or(0);
            line.push(if bit == 1 { '\t' } else { ' ' });
            bit_index += 1;
        }
    }
    Ok(lines.join("\n"))
}

/// 从每行末尾空白自动识别载荷模式并恢复。
pub fn extract(text: &str, passphrase: Option<&str>) -> Result<ExtractedPayload> {
    let bytes = collect_payload_bytes(text)?;
    payload::decode(&bytes, passphrase)
}

/// 按已知参数恢复载荷。
pub fn extract_with_options(text: &str, options: &SnowOptions) -> Result<ExtractedPayload> {
    let bytes = collect_payload_bytes(text)?;
    payload::decode_with_mode(
        &bytes,
        options.payload.mode,
        options.payload.passphrase.as_deref(),
    )
}

fn collect_payload_bytes(text: &str) -> Result<Vec<u8>> {
    let normalized = crate::text_steg::normalize_newlines(text);
    let mut bits = Vec::new();
    for line in normalized.split('\n') {
        let trimmed = line.trim_end_matches([' ', '\t']);
        let suffix = &line[trimmed.len()..];
        for character in suffix.chars().take(8) {
            bits.push(if character == '\t' { 1u8 } else { 0u8 });
        }
    }
    if bits.is_empty() {
        return Err(StegError::NoPayload);
    }
    let mut bytes = Vec::with_capacity(bits.len() / 8);
    let mut current = 0u8;
    let mut count = 0usize;
    for bit in bits {
        current = (current << 1) | bit;
        count += 1;
        if count == 8 {
            bytes.push(current);
            current = 0;
            count = 0;
        }
    }
    Ok(bytes)
}

/// 统计每行末尾的空白符号数量。
pub fn count_trailing_whitespace(text: &str) -> usize {
    text.split('\n')
        .map(|line| {
            line.chars()
                .rev()
                .take_while(|character| *character == ' ' || *character == '\t')
                .count()
        })
        .sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn carrier() -> String {
        (1..=60)
            .map(|index| format!("第 {index} 行：隐写术课堂实验 Markdown 载体"))
            .collect::<Vec<_>>()
            .join("\n")
    }

    #[test]
    fn snow_roundtrip_raw() {
        let options = SnowOptions {
            bits_per_line: 8,
            pad_lines: false,
            payload: PayloadOptions::raw(),
        };
        let stego = embed(&carrier(), b"STEG{SNOW_TRAIL}", &options).unwrap();
        let extracted = extract(&stego, None).unwrap();
        assert_eq!(extracted.data, b"STEG{SNOW_TRAIL}");
        assert!(count_trailing_whitespace(&stego) >= 8 * 8);
    }

    #[test]
    fn snow_pads_blank_lines_when_needed() {
        let options = SnowOptions {
            bits_per_line: 8,
            pad_lines: true,
            payload: PayloadOptions::raw(),
        };
        let stego = embed("only one line", b"hello", &options).unwrap();
        assert!(stego.split('\n').count() >= 5);
        assert_eq!(extract(&stego, None).unwrap().data, b"hello");
    }

    #[test]
    fn snow_capacity_error_without_padding() {
        let options = SnowOptions::default();
        assert!(matches!(
            embed("one line", b"much too long", &options),
            Err(StegError::Capacity { .. })
        ));
    }

    #[test]
    fn snow_four_bits_per_line_roundtrip() {
        let options = SnowOptions {
            bits_per_line: 4,
            pad_lines: false,
            payload: PayloadOptions::framed_with_passphrase("snow"),
        };
        let stego = embed(&carrier(), b"secret", &options).unwrap();
        let extracted = extract(&stego, Some("snow")).unwrap();
        assert_eq!(extracted.data, b"secret");
    }
}
