//! 零宽字符隐写（2 bit / 字符）。
//!
//! `00 -> U+200B`、`01 -> U+200C`、`10 -> U+200D`、`11 -> U+FEFF`。
//! 符号均匀分散到可见字符之间的间隙，复制粘贴后仍然保留。

use crate::error::{Result, StegError};
use crate::payload::{self, ExtractedPayload, PayloadOptions};

/// 零宽字符参数。
#[derive(Clone, Debug, Default)]
pub struct ZwOptions {
    pub payload: PayloadOptions,
}

/// 四种零宽字符。
pub const ZERO_WIDTH_CHARS: [char; 4] = ['\u{200B}', '\u{200C}', '\u{200D}', '\u{FEFF}'];

/// 是否为零宽隐写使用的字符。
pub fn is_zero_width(character: char) -> bool {
    ZERO_WIDTH_CHARS.contains(&character)
}

/// 零宽字符的码点标签（X 光透视显示用）。
pub fn zero_width_label(character: char) -> Option<&'static str> {
    match character {
        '\u{200B}' => Some("[200B·ZWSP]"),
        '\u{200C}' => Some("[200C·ZWNJ]"),
        '\u{200D}' => Some("[200D·ZWJ]"),
        '\u{FEFF}' => Some("[FEFF·BOM]"),
        _ => None,
    }
}

fn symbol_for(bits: u8) -> char {
    ZERO_WIDTH_CHARS[(bits & 0b11) as usize]
}

fn bits_for(symbol: char) -> Option<u8> {
    ZERO_WIDTH_CHARS
        .iter()
        .position(|candidate| *candidate == symbol)
        .map(|index| index as u8)
}

/// 把字节编码为 4 个零宽符号 / 字节（高位 2 bit 在前）。
pub fn encode_symbols(data: &[u8]) -> Vec<char> {
    let mut symbols = Vec::with_capacity(data.len() * 4);
    for byte in data {
        symbols.push(symbol_for(byte >> 6));
        symbols.push(symbol_for((byte >> 4) & 0b11));
        symbols.push(symbol_for((byte >> 2) & 0b11));
        symbols.push(symbol_for(byte & 0b11));
    }
    symbols
}

/// 可见字符间隙数量决定容量：每个间隙最多放 4 个符号（1 字节）。
pub fn capacity_bytes(carrier: &str) -> usize {
    let visible = carrier
        .chars()
        .filter(|character| !is_zero_width(*character))
        .count();
    visible + 1
}

/// 把载荷均匀分散嵌入载体文本。
pub fn embed(carrier: &str, data: &[u8], options: &ZwOptions) -> Result<String> {
    let cleaned: String = carrier
        .chars()
        .filter(|character| !is_zero_width(*character))
        .collect();
    let visible: Vec<char> = cleaned.chars().collect();
    let gaps = visible.len() + 1;
    let capacity = gaps;
    let encoded = payload::encode(data, &options.payload);
    payload::ensure_capacity(capacity, encoded.len())?;
    let symbols = encode_symbols(&encoded);
    let mut gap_symbols: Vec<Vec<char>> = vec![Vec::new(); gaps];
    for (index, symbol) in symbols.iter().enumerate() {
        let gap = index * gaps / symbols.len().max(1);
        gap_symbols[gap].push(*symbol);
    }
    let mut output = String::with_capacity(cleaned.len() + symbols.len());
    for symbol in &gap_symbols[0] {
        output.push(*symbol);
    }
    for (index, character) in visible.iter().enumerate() {
        output.push(*character);
        for symbol in &gap_symbols[index + 1] {
            output.push(*symbol);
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
pub fn extract_with_options(text: &str, options: &ZwOptions) -> Result<ExtractedPayload> {
    let bytes = collect_payload_bytes(text)?;
    payload::decode_with_mode(
        &bytes,
        options.payload.mode,
        options.payload.passphrase.as_deref(),
    )
}

fn collect_payload_bytes(text: &str) -> Result<Vec<u8>> {
    let symbols: Vec<char> = text
        .chars()
        .filter(|character| is_zero_width(*character))
        .collect();
    if symbols.is_empty() {
        return Err(StegError::NoPayload);
    }
    let mut bytes = Vec::with_capacity(symbols.len() / 4);
    let mut current = 0u8;
    let mut count = 0usize;
    for symbol in symbols {
        let bits = bits_for(symbol).ok_or(StegError::NoPayload)?;
        current = (current << 2) | bits;
        count += 1;
        if count == 4 {
            bytes.push(current);
            current = 0;
            count = 0;
        }
    }
    Ok(bytes)
}

/// 统计零宽字符数量（容量预览）。
pub fn count_zero_width(text: &str) -> usize {
    text.chars().filter(|character| is_zero_width(*character)).count()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zwc_raw_roundtrip_keeps_visible_text() {
        let carrier = "隐写术是一门有趣的课程，Steganography is fun. ".repeat(4);
        let options = ZwOptions {
            payload: PayloadOptions::raw(),
        };
        let stego = embed(&carrier, b"STEG{ZWC_OK}", &options).unwrap();
        assert!(stego.contains('隐'));
        assert_eq!(
            stego.chars().filter(|c| !is_zero_width(*c)).collect::<String>(),
            carrier
        );
        let extracted = extract(&stego, None).unwrap();
        assert_eq!(extracted.data, b"STEG{ZWC_OK}");
    }

    #[test]
    fn zwc_encrypted_framed_roundtrip() {
        let carrier = "abcdefghijklmnopqrstuvwxyz".repeat(6);
        let options = ZwOptions {
            payload: PayloadOptions::framed_with_passphrase("zero-width"),
        };
        let stego = embed(&carrier, b"secret", &options).unwrap();
        let extracted = extract(&stego, Some("zero-width")).unwrap();
        assert_eq!(extracted.data, b"secret");
        assert!(matches!(
            extract(&stego, Some("wrong")),
            Err(StegError::DecryptFailed)
        ));
    }

    #[test]
    fn zwc_capacity_error() {
        let carrier = "abc";
        let options = ZwOptions::default();
        assert!(matches!(
            embed(carrier, b"too much payload for tiny carrier", &options),
            Err(StegError::Capacity { .. })
        ));
    }

    #[test]
    fn symbol_mapping_is_stable() {
        assert_eq!(symbol_for(0b00), '\u{200B}');
        assert_eq!(symbol_for(0b01), '\u{200C}');
        assert_eq!(symbol_for(0b10), '\u{200D}');
        assert_eq!(symbol_for(0b11), '\u{FEFF}');
    }
}
