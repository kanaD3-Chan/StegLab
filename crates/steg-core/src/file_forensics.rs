//! CTF 文件取证：魔术字节、头尾 Hex、strings、内嵌文件、PNG/JPEG 结构、LSB 快速扫描。

use std::io::Read;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::error::{Result, StegError};
use crate::image_steg::png_chunk::{self, PngChunkInfo};
use crate::image_steg::scan_lsb;
use crate::payload::sha256_hex;

/// 一条 strings 结果。
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct FoundString {
    pub offset: usize,
    pub text: String,
}

/// 扫描到的内嵌文件。
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct EmbeddedFile {
    pub offset: usize,
    pub kind: String,
    pub signature: String,
    pub length: Option<usize>,
}

/// PNG 文本块。
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PngTextChunk {
    pub keyword: String,
    pub text: String,
    pub compressed: bool,
}

/// 文件分析报告。
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct FileReport {
    pub name: String,
    pub size: usize,
    pub sha256: String,
    pub kind: String,
    pub header_hex: String,
    pub tail_hex: String,
    pub strings: Vec<FoundString>,
    pub embedded: Vec<EmbeddedFile>,
    pub png_chunks: Vec<PngChunkInfo>,
    pub png_text: Vec<PngTextChunk>,
    pub jpeg_comments: Vec<String>,
    pub lsb_hits: Vec<crate::image_steg::LsbHit>,
}

const SIGNATURES: &[(&str, &[u8])] = &[
    ("PNG", &[0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A]),
    ("JPEG", &[0xFF, 0xD8, 0xFF]),
    ("GIF", b"GIF8"),
    ("ZIP", &[0x50, 0x4B, 0x03, 0x04]),
    ("PDF", b"%PDF"),
    ("RAR", b"Rar!"),
    ("7Z", &[0x37, 0x7A, 0xBC, 0xAF, 0x27, 0x1C]),
    ("BMP", b"BM"),
    ("WAV", b"RIFF"),
];

/// 按魔术字节判断文件类型（不信任扩展名）。
pub fn detect_kind(bytes: &[u8]) -> &'static str {
    if bytes.starts_with(&[0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A]) {
        "PNG 图像"
    } else if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        "JPEG 图像"
    } else if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        "GIF 图像"
    } else if bytes.starts_with(b"PK\x03\x04") || bytes.starts_with(b"PK\x05\x06") {
        "ZIP 压缩包"
    } else if bytes.starts_with(b"%PDF") {
        "PDF 文档"
    } else if bytes.starts_with(b"Rar!") {
        "RAR 压缩包"
    } else if bytes.starts_with(&[0x37, 0x7A, 0xBC, 0xAF, 0x27, 0x1C]) {
        "7z 压缩包"
    } else if bytes.starts_with(b"BM") {
        "BMP 图像"
    } else if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WAVE" {
        "WAV 音频"
    } else if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        "WebP 图像"
    } else if bytes.starts_with(&[0x7F, b'E', b'L', b'F']) {
        "ELF 可执行文件"
    } else if looks_like_text(bytes) {
        "UTF-8 / ASCII 文本"
    } else {
        "未知二进制"
    }
}

fn looks_like_text(bytes: &[u8]) -> bool {
    if bytes.is_empty() {
        return true;
    }
    let sample = &bytes[..bytes.len().min(4096)];
    let printable = sample
        .iter()
        .filter(|byte| {
            **byte == b'\n'
                || **byte == b'\r'
                || **byte == b'\t'
                || (0x20..=0x7E).contains(*byte)
                || **byte >= 0x80
        })
        .count();
    printable * 100 / sample.len() >= 95
}

/// 提取 ASCII strings（长度 >= min_len）。
pub fn extract_strings(bytes: &[u8], min_len: usize, limit: usize) -> Vec<FoundString> {
    let min_len = min_len.max(2);
    let mut out = Vec::new();
    let mut start = 0usize;
    while start < bytes.len() {
        if is_ascii_printable(bytes[start]) {
            let mut end = start;
            while end < bytes.len() && is_ascii_printable(bytes[end]) {
                end += 1;
            }
            if end - start >= min_len {
                out.push(FoundString {
                    offset: start,
                    text: String::from_utf8_lossy(&bytes[start..end]).to_string(),
                });
                if out.len() >= limit {
                    break;
                }
            }
            start = end + 1;
        } else {
            start += 1;
        }
    }
    out
}

fn is_ascii_printable(byte: u8) -> bool {
    (0x20..=0x7E).contains(&byte) || byte == b'\t'
}

/// 扫描文件内部可能嵌套的 PNG/JPEG/ZIP/PDF/RAR 等文件。
pub fn find_embedded(bytes: &[u8]) -> Vec<EmbeddedFile> {
    let mut out = Vec::new();
    for (kind, signature) in SIGNATURES {
        let mut offset = 0usize;
        while offset + signature.len() <= bytes.len() {
            if &bytes[offset..offset + signature.len()] == *signature
                && valid_embedded_signature(kind, &bytes[offset..])
            {
                if offset != 0 {
                    out.push(EmbeddedFile {
                        offset,
                        kind: (*kind).to_string(),
                        signature: signature
                            .iter()
                            .map(|byte| format!("{byte:02X}"))
                            .collect::<Vec<_>>()
                            .join(" "),
                        length: carve_length(kind, &bytes[offset..]),
                    });
                }
                offset += 1;
            } else {
                offset += 1;
            }
        }
    }
    out.sort_by_key(|entry| entry.offset);
    out.dedup_by(|left, right| left.offset == right.offset && left.kind == right.kind);
    out
}

fn valid_embedded_signature(kind: &str, slice: &[u8]) -> bool {
    match kind {
        "BMP" => {
            if slice.len() < 14 {
                return false;
            }
            let file_size = u32::from_le_bytes([slice[2], slice[3], slice[4], slice[5]]) as usize;
            let reserved = u32::from_le_bytes([slice[6], slice[7], slice[8], slice[9]]);
            let data_offset = u32::from_le_bytes([slice[10], slice[11], slice[12], slice[13]]) as usize;
            reserved == 0
                && file_size >= 14
                && file_size <= slice.len()
                && data_offset >= 14
                && data_offset <= file_size
        }
        "WAV" => slice.len() >= 12 && &slice[8..12] == b"WAVE",
        "GIF" => slice.starts_with(b"GIF87a") || slice.starts_with(b"GIF89a"),
        _ => true,
    }
}

/// 从文件字节中切出某个内嵌文件。
pub fn carve_embedded(bytes: &[u8], embedded: &EmbeddedFile) -> Vec<u8> {
    let start = embedded.offset.min(bytes.len());
    let slice = &bytes[start..];
    let length = embedded
        .length
        .unwrap_or(slice.len())
        .min(slice.len());
    slice[..length].to_vec()
}

fn carve_length(kind: &str, slice: &[u8]) -> Option<usize> {
    match kind {
        "PNG" => png_chunk::iend_end(slice).ok(),
        "JPEG" => slice
            .windows(2)
            .position(|window| window == [0xFF, 0xD9])
            .map(|position| position + 2),
        "ZIP" => find_zip_end(slice),
        "PDF" => find_subslice(slice, b"%%EOF").map(|position| position + 5),
        "BMP" => {
            if slice.len() >= 6 {
                let size = u32::from_le_bytes([slice[2], slice[3], slice[4], slice[5]]) as usize;
                (size > 14 && size <= slice.len()).then_some(size)
            } else {
                None
            }
        }
        "WAV" => {
            if slice.len() >= 8 {
                let size = u32::from_le_bytes([slice[4], slice[5], slice[6], slice[7]]) as usize;
                let total = size + 8;
                (total >= 12 && total <= slice.len()).then_some(total)
            } else {
                None
            }
        }
        _ => None,
    }
}

fn find_zip_end(slice: &[u8]) -> Option<usize> {
    if slice.len() < 4 {
        return None;
    }
    let signature = [0x50, 0x4B, 0x05, 0x06];
    for position in (0..=slice.len() - 4).rev() {
        if slice[position..position + 4] == signature {
            let comment_len = if position + 22 <= slice.len() {
                u16::from_le_bytes([slice[position + 20], slice[position + 21]]) as usize
            } else {
                0
            };
            let end = position + 22 + comment_len;
            if end <= slice.len() {
                return Some(end);
            }
        }
    }
    None
}

fn find_subslice(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack
        .windows(needle.len())
        .position(|window| window == needle)
}

/// 提取 PNG tEXt / zTXt / iTXt 文本。
pub fn png_text_chunks(bytes: &[u8]) -> Vec<PngTextChunk> {
    let Ok(chunks) = png_chunk::parse_chunks(bytes) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for chunk in chunks {
        if !matches!(chunk.chunk_type.as_str(), "tEXt" | "zTXt" | "iTXt") {
            continue;
        }
        let data = &bytes[chunk.data_offset..chunk.data_offset + chunk.length as usize];
        if let Some(text) = parse_png_text(&chunk.chunk_type, data) {
            out.push(text);
        }
    }
    out
}

fn parse_png_text(chunk_type: &str, data: &[u8]) -> Option<PngTextChunk> {
    let split = data.iter().position(|byte| *byte == 0)?;
    let keyword = String::from_utf8_lossy(&data[..split]).to_string();
    let rest = &data[split + 1..];
    match chunk_type {
        "tEXt" => Some(PngTextChunk {
            keyword,
            text: String::from_utf8_lossy(rest).to_string(),
            compressed: false,
        }),
        "zTXt" => {
            if rest.len() < 2 {
                return None;
            }
            let compressed = &rest[1..];
            let mut decoder = flate2::read::ZlibDecoder::new(compressed);
            let mut text = String::new();
            decoder.read_to_string(&mut text).ok()?;
            Some(PngTextChunk {
                keyword,
                text,
                compressed: true,
            })
        }
        "iTXt" => {
            if rest.len() < 2 {
                return None;
            }
            let flag = rest[0];
            let mut pieces = rest[2..].splitn(3, |byte| *byte == 0);
            let _language = pieces.next().unwrap_or_default();
            let _translated = pieces.next().unwrap_or_default();
            let text_bytes = pieces.next().unwrap_or_default();
            let text = if flag == 1 {
                let mut decoder = flate2::read::ZlibDecoder::new(text_bytes);
                let mut text = String::new();
                decoder.read_to_string(&mut text).ok()?;
                text
            } else {
                String::from_utf8_lossy(text_bytes).to_string()
            };
            Some(PngTextChunk {
                keyword,
                text,
                compressed: flag == 1,
            })
        }
        _ => None,
    }
}

/// 解析 JPEG COM（0xFF 0xFE）注释段。
pub fn jpeg_comments(bytes: &[u8]) -> Vec<String> {
    if !bytes.starts_with(&[0xFF, 0xD8]) {
        return Vec::new();
    }
    let mut out = Vec::new();
    let mut position = 2usize;
    while position + 1 < bytes.len() {
        if bytes[position] != 0xFF {
            position += 1;
            continue;
        }
        let marker = bytes[position + 1];
        position += 2;
        if matches!(marker, 0xD8 | 0xD9 | 0x01 | 0xD0..=0xD7) {
            if marker == 0xD9 {
                break;
            }
            continue;
        }
        if position + 2 > bytes.len() {
            break;
        }
        let length = u16::from_be_bytes([bytes[position], bytes[position + 1]]) as usize;
        if length < 2 || position + length > bytes.len() {
            break;
        }
        if marker == 0xFE {
            out.push(String::from_utf8_lossy(&bytes[position + 2..position + length]).to_string());
        }
        position += length;
    }
    out
}

/// 完整分析一个文件。
pub fn analyze_bytes(name: &str, bytes: &[u8]) -> FileReport {
    let kind = detect_kind(bytes);
    let png_chunks = if bytes.starts_with(&[0x89, 0x50, 0x4E, 0x47]) {
        png_chunk::parse_chunks(bytes).unwrap_or_default()
    } else {
        Vec::new()
    };
    let png_text = if png_chunks.is_empty() {
        Vec::new()
    } else {
        png_text_chunks(bytes)
    };
    let jpeg_comments = if kind.starts_with("JPEG") {
        jpeg_comments(bytes)
    } else {
        Vec::new()
    };
    let lsb_hits = if kind.starts_with("PNG")
        || kind.starts_with("BMP")
        || kind.starts_with("JPEG")
        || kind.starts_with("WebP")
    {
        image::load_from_memory(bytes)
            .map(|image| scan_lsb(&image.to_rgba8(), 4096))
            .unwrap_or_default()
    } else {
        Vec::new()
    };
    FileReport {
        name: name.to_string(),
        size: bytes.len(),
        sha256: sha256_hex(bytes),
        kind: kind.to_string(),
        header_hex: format_hex("头", bytes, 0, 32),
        tail_hex: format_hex(
            "尾",
            bytes,
            bytes.len().saturating_sub(64),
            bytes.len(),
        ),
        strings: extract_strings(bytes, 4, 400),
        embedded: find_embedded(bytes),
        png_chunks,
        png_text,
        jpeg_comments,
        lsb_hits,
    }
}

/// 读取并分析文件。
pub fn analyze_file(path: &Path) -> Result<FileReport> {
    let bytes = std::fs::read(path).map_err(|error| StegError::io(path, error))?;
    Ok(analyze_bytes(&path.display().to_string(), &bytes))
}

fn format_hex(label: &str, bytes: &[u8], start: usize, end: usize) -> String {
    let end = end.min(bytes.len());
    if start >= end {
        return format!("{label}：<空>");
    }
    let mut lines = Vec::new();
    let mut offset = start;
    while offset < end {
        let chunk_end = (offset + 16).min(end);
        let hex: Vec<String> = bytes[offset..chunk_end]
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect();
        let ascii: String = bytes[offset..chunk_end]
            .iter()
            .map(|byte| {
                if (0x20..=0x7E).contains(byte) {
                    *byte as char
                } else {
                    '.'
                }
            })
            .collect();
        lines.push(format!(
            "{offset:08x}  {:<47}  |{ascii}|",
            hex.join(" ")
        ));
        offset = chunk_end;
    }
    format!("{label}：\n{}", lines.join("\n"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::image_steg::{
        encode_png_bytes, lsb::ChannelSelector, lsb::LsbOptions, synthetic_carrier,
    };
    use crate::payload::PayloadOptions;
    use image::DynamicImage;

    #[test]
    fn detects_common_magic_bytes() {
        assert_eq!(detect_kind(&[0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A]), "PNG 图像");
        assert_eq!(detect_kind(&[0xFF, 0xD8, 0xFF, 0xE0]), "JPEG 图像");
        assert_eq!(detect_kind(b"PK\x03\x04...."), "ZIP 压缩包");
        assert_eq!(detect_kind(b"%PDF-1.7"), "PDF 文档");
        assert_eq!(detect_kind(b"hello world"), "UTF-8 / ASCII 文本");
    }

    #[test]
    fn extracts_strings_with_offsets() {
        let bytes = b"\x00\x01flag{hello_world}\x00another";
        let strings = extract_strings(bytes, 4, 100);
        assert!(strings.iter().any(|entry| entry.text.contains("flag{hello_world}")));
        assert!(strings.iter().any(|entry| entry.text == "another"));
        assert!(strings[0].offset > 0);
    }

    #[test]
    fn finds_and_carves_appended_png() {
        let image = synthetic_carrier(64, 64);
        let png = encode_png_bytes(&image).unwrap();
        let mut carrier = b"cover data".to_vec();
        carrier.extend_from_slice(&png);
        let embedded = find_embedded(&carrier);
        let hit = embedded
            .iter()
            .find(|entry| entry.kind == "PNG")
            .expect("应发现内嵌 PNG");
        assert_eq!(hit.offset, 10);
        let carved = carve_embedded(&carrier, hit);
        assert_eq!(carved, png);
        let report = analyze_bytes("cover.bin", &carrier);
        assert!(report.embedded.iter().any(|entry| entry.kind == "PNG"));
    }

    #[test]
    fn rejects_false_bmp_signature_inside_noise() {
        let bytes = b"BM\xff\xff\xff\xffgarbage-data-that-is-not-a-bmp";
        assert!(!find_embedded(bytes).iter().any(|entry| entry.kind == "BMP"));
    }

    #[test]
    fn parses_png_text_chunk() {
        let image = synthetic_carrier(32, 32);
        let png = encode_png_bytes(&image).unwrap();
        let mut data = b"Comment\x00".to_vec();
        data.extend_from_slice(b"hello steg");
        let injected = png_chunk::inject_chunk(&png, "tEXt", &data).unwrap();
        let texts = png_text_chunks(&injected);
        assert!(texts
            .iter()
            .any(|entry| entry.keyword == "Comment" && entry.text == "hello steg"));
    }

    #[test]
    fn parses_jpeg_comment_segment() {
        let bytes = [
            0xFF, 0xD8, 0xFF, 0xFE, 0x00, 0x05, b'h', b'i', b'!', 0xFF, 0xD9,
        ];
        assert_eq!(jpeg_comments(&bytes), vec!["hi!".to_string()]);
    }

    #[test]
    fn lsb_scan_finds_embedded_flag() {
        let image = synthetic_carrier(256, 256);
        let options = LsbOptions {
            bits_per_channel: 1,
            channels: ChannelSelector::Rgb,
            seed: None,
            payload: PayloadOptions::raw(),
        };
        let stego = crate::image_steg::lsb::embed(
            &DynamicImage::ImageRgba8(image),
            b"STEG{CTF_LSB_SCAN}",
            &options,
        )
        .unwrap();
        let hits = scan_lsb(&stego, 2048);
        assert!(hits
            .iter()
            .any(|hit| hit.preview.contains("STEG{CTF_LSB_SCAN}")));
    }
}
