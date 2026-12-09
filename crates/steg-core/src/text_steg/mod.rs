//! 文本隐写：零宽字符、Unicode 同形字、行尾空白（SNOW 风格），以及 X 光透视辅助信息。

pub mod homoglyph;
pub mod whitespace;
pub mod zwc;

pub use homoglyph::{HomoglyphInfo, HomoglyphOptions};
pub use whitespace::{SnowOptions, WhitespaceOptions};
pub use zwc::ZwOptions;

use serde::{Deserialize, Serialize};

/// 文本体检统计。
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct TextStats {
    pub chars: usize,
    pub bytes: usize,
    pub zero_width: usize,
    pub homoglyphs: usize,
    pub trailing_ws_lines: usize,
    pub lines: usize,
}

/// 扫描不可见字符 / 同形字 / 行尾空白。
pub fn stats(text: &str) -> TextStats {
    let mut stats = TextStats {
        chars: text.chars().count(),
        bytes: text.len(),
        lines: text.split('\n').count(),
        ..Default::default()
    };
    for character in text.chars() {
        if zwc::is_zero_width(character) {
            stats.zero_width += 1;
        }
        if homoglyph::info_for(character)
            .map(|info| info.is_lookalike)
            .unwrap_or(false)
        {
            stats.homoglyphs += 1;
        }
    }
    for line in text.split('\n') {
        if line
            .chars()
            .last()
            .map(|character| character == ' ' || character == '\t')
            .unwrap_or(false)
        {
            stats.trailing_ws_lines += 1;
        }
    }
    stats
}

/// 生成 UTF-8 Hex Dump（每行 16 字节）。
pub fn hex_dump(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = String::new();
    for (row, chunk) in bytes.chunks(16).enumerate() {
        out.push_str(&format!("{:08x}  ", row * 16));
        for index in 0..16 {
            if let Some(byte) = chunk.get(index) {
                out.push_str(&format!("{byte:02x} "));
            } else {
                out.push_str("   ");
            }
            if index == 7 {
                out.push(' ');
            }
        }
        out.push_str(" |");
        for byte in chunk {
            let character = *byte as char;
            out.push(if character.is_ascii_graphic() || character == ' ' {
                character
            } else {
                '.'
            });
        }
        out.push_str("|\n");
    }
    out
}

/// 把可能包含 CRLF 的文本规范化为 LF（文本隐写统一输出 LF）。
pub fn normalize_newlines(text: &str) -> String {
    text.replace("\r\n", "\n").replace('\r', "\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hex_dump_contains_offsets_and_bytes() {
        let dump = hex_dump("STEG");
        assert!(dump.starts_with("00000000"));
        assert!(dump.contains("53 54 45 47"));
        assert!(dump.contains("|STEG"));
    }

    #[test]
    fn stats_detects_invisible_characters() {
        let text = "a\u{200b}b\u{0430}\nline  \n";
        let stats = stats(text);
        assert_eq!(stats.zero_width, 1);
        assert_eq!(stats.homoglyphs, 1);
        assert_eq!(stats.trailing_ws_lines, 1);
    }
}
