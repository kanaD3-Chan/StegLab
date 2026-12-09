//! Unicode 同形字替换隐写。
//!
//! 内置 23 组拉丁字母 ↔ 西里尔 / 希腊同形字符映射。每个可替换字符承载 1 bit：
//! 保留拉丁原字表示 0，替换为外观几乎相同的异体字表示 1。

use crate::bits::bit_at;
use crate::error::{Result, StegError};
use crate::payload::{self, ExtractedPayload, PayloadOptions};

/// 同形字映射对。
pub const HOMOGLYPH_PAIRS: &[(char, char, &str)] = &[
    ('a', '\u{0430}', "Cyrillic"), // а
    ('c', '\u{0441}', "Cyrillic"), // с
    ('e', '\u{0435}', "Cyrillic"), // е
    ('i', '\u{0456}', "Cyrillic"), // і
    ('j', '\u{0458}', "Cyrillic"), // ј
    ('o', '\u{043E}', "Cyrillic"), // о
    ('p', '\u{0440}', "Cyrillic"), // р
    ('s', '\u{0455}', "Cyrillic"), // ѕ
    ('x', '\u{0445}', "Cyrillic"), // х
    ('y', '\u{0443}', "Cyrillic"), // у
    ('A', '\u{0410}', "Cyrillic"), // А
    ('B', '\u{0412}', "Cyrillic"), // В
    ('C', '\u{0421}', "Cyrillic"), // С
    ('E', '\u{0415}', "Cyrillic"), // Е
    ('H', '\u{041D}', "Cyrillic"), // Н
    ('K', '\u{041A}', "Cyrillic"), // К
    ('M', '\u{041C}', "Cyrillic"), // М
    ('O', '\u{041E}', "Cyrillic"), // О
    ('P', '\u{0420}', "Cyrillic"), // Р
    ('T', '\u{0422}', "Cyrillic"), // Т
    ('X', '\u{0425}', "Cyrillic"), // Х
    ('v', '\u{03BD}', "Greek"),    // ν
    ('u', '\u{03C5}', "Greek"),    // υ
];

/// 同形字信息（X 光透视与悬停提示）。
#[derive(Clone, Debug)]
pub struct HomoglyphInfo {
    pub latin: char,
    pub lookalike: char,
    pub script: &'static str,
    /// 当前字符本身是否就是异体字。
    pub is_lookalike: bool,
}

/// 同形字参数。
#[derive(Clone, Debug, Default)]
pub struct HomoglyphOptions {
    pub payload: PayloadOptions,
}

/// 拉丁字母对应的异体字。
pub fn homoglyph_for(character: char) -> Option<char> {
    HOMOGLYPH_PAIRS
        .iter()
        .find(|(latin, _, _)| *latin == character)
        .map(|(_, lookalike, _)| *lookalike)
}

/// 异体字对应的拉丁字母。
pub fn latin_for(character: char) -> Option<char> {
    HOMOGLYPH_PAIRS
        .iter()
        .find(|(_, lookalike, _)| *lookalike == character)
        .map(|(latin, _, _)| *latin)
}

/// 查询字符的同形字信息。
pub fn info_for(character: char) -> Option<HomoglyphInfo> {
    for (latin, lookalike, script) in HOMOGLYPH_PAIRS {
        if *latin == character {
            return Some(HomoglyphInfo {
                latin: *latin,
                lookalike: *lookalike,
                script,
                is_lookalike: false,
            });
        }
        if *lookalike == character {
            return Some(HomoglyphInfo {
                latin: *latin,
                lookalike: *lookalike,
                script,
                is_lookalike: true,
            });
        }
    }
    None
}

/// 当前文本的可替换字符数量。
pub fn count_eligible(text: &str) -> usize {
    text.chars()
        .filter(|character| homoglyph_for(*character).is_some() || latin_for(*character).is_some())
        .count()
}

/// 最大容量（字节）。
pub fn capacity_bytes(carrier: &str) -> usize {
    count_eligible(carrier) / 8
}

/// 把载荷逐位映射到可替换字符。
pub fn embed(carrier: &str, data: &[u8], options: &HomoglyphOptions) -> Result<String> {
    let normalized: String = carrier
        .chars()
        .map(|character| latin_for(character).unwrap_or(character))
        .collect();
    let capacity = capacity_bytes(&normalized);
    let encoded = payload::encode(data, &options.payload);
    payload::ensure_capacity(capacity, encoded.len())?;
    let total_bits = encoded.len() * 8;
    let mut bit_index = 0usize;
    let mut output = String::with_capacity(normalized.len());
    for character in normalized.chars() {
        if let Some(lookalike) = homoglyph_for(character) {
            if bit_index < total_bits && bit_at(&encoded, bit_index).unwrap_or(0) == 1 {
                output.push(lookalike);
            } else {
                output.push(character);
            }
            bit_index += 1;
        } else {
            output.push(character);
        }
    }
    Ok(output)
}

/// 从载密文本自动识别载荷模式并恢复。
pub fn extract(text: &str, passphrase: Option<&str>) -> Result<ExtractedPayload> {
    let bytes = collect_payload_bytes(text)?;
    payload::decode(&bytes, passphrase)
}

/// 按已知参数恢复载荷。
pub fn extract_with_options(
    text: &str,
    options: &HomoglyphOptions,
) -> Result<ExtractedPayload> {
    let bytes = collect_payload_bytes(text)?;
    payload::decode_with_mode(
        &bytes,
        options.payload.mode,
        options.payload.passphrase.as_deref(),
    )
}

fn collect_payload_bytes(text: &str) -> Result<Vec<u8>> {
    let mut bits = Vec::new();
    for character in text.chars() {
        if homoglyph_for(character).is_some() {
            bits.push(0u8);
        } else if latin_for(character).is_some() {
            bits.push(1u8);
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

#[cfg(test)]
mod tests {
    use super::*;

    fn long_carrier() -> String {
        "The quick brown fox jumps over the lazy dog. Steganography hides messages in plain sight. "
            .repeat(10)
    }

    #[test]
    fn homoglyph_roundtrip_and_visible_change() {
        let carrier = long_carrier();
        let options = HomoglyphOptions {
            payload: PayloadOptions::framed(),
        };
        let stego = embed(&carrier, b"STEG{HOMOGLYPH}", &options).unwrap();
        assert_ne!(stego, carrier);
        assert!(stego.chars().any(|character| latin_for(character).is_some()));
        let extracted = extract(&stego, None).unwrap();
        assert_eq!(extracted.data, b"STEG{HOMOGLYPH}");
    }

    #[test]
    fn homoglyph_encrypted_roundtrip() {
        let carrier = long_carrier();
        let options = HomoglyphOptions {
            payload: PayloadOptions::framed_with_passphrase("glyph"),
        };
        let stego = embed(&carrier, b"secret bits", &options).unwrap();
        let extracted = extract(&stego, Some("glyph")).unwrap();
        assert_eq!(extracted.data, b"secret bits");
    }

    #[test]
    fn homoglyph_capacity_error() {
        let options = HomoglyphOptions::default();
        assert!(matches!(
            embed("abc", b"too long", &options),
            Err(StegError::Capacity { .. })
        ));
    }

    #[test]
    fn mapping_has_at_least_fifteen_pairs() {
        assert!(HOMOGLYPH_PAIRS.len() >= 15);
        assert_eq!(homoglyph_for('a'), Some('\u{0430}'));
        assert_eq!(latin_for('\u{0430}'), Some('a'));
        assert_eq!(info_for('\u{0430}').unwrap().script, "Cyrillic");
    }
}
