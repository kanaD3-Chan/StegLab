//! PNG 文件结构层隐写：自定义辅助 Chunk 注入与 IEND 尾部附加（EOF Append）。
//!
//! 不依赖 `png` crate 的 Chunk 写入 API，直接按 PNG 规范处理：
//! `[Length u32 BE][Type 4B][Data][CRC32 u32 BE]`，CRC 覆盖 Type + Data。

use std::io::{Read, Write};

use serde::{Deserialize, Serialize};

use crate::error::{Result, StegError};

/// PNG 文件签名。
pub const PNG_SIGNATURE: [u8; 8] = [137, 80, 78, 71, 13, 10, 26, 10];

/// PNG Chunk 结构信息。
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PngChunkInfo {
    /// Chunk 起始偏移（Length 字段）。
    pub offset: usize,
    /// Data 起始偏移。
    pub data_offset: usize,
    /// Data 长度。
    pub length: u32,
    /// 四字符类型。
    pub chunk_type: String,
    /// CRC 是否合法。
    pub crc_ok: bool,
    /// 是否为非标准 / 可疑隐藏块。
    pub suspicious: bool,
}

impl PngChunkInfo {
    pub fn end_offset(&self) -> usize {
        self.offset + 12 + self.length as usize
    }
}

/// 解析 PNG 所有 Chunk，遇到 IEND 停止。
pub fn parse_chunks(bytes: &[u8]) -> Result<Vec<PngChunkInfo>> {
    if bytes.len() < 8 || bytes[..8] != PNG_SIGNATURE {
        return Err(StegError::InvalidParameter(
            "不是合法的 PNG 文件（签名不匹配）".into(),
        ));
    }
    let mut chunks = Vec::new();
    let mut offset = 8usize;
    while offset + 12 <= bytes.len() {
        let length = u32::from_be_bytes([
            bytes[offset],
            bytes[offset + 1],
            bytes[offset + 2],
            bytes[offset + 3],
        ]);
        let type_bytes = &bytes[offset + 4..offset + 8];
        let chunk_type = String::from_utf8_lossy(type_bytes).to_string();
        let data_offset = offset + 8;
        let data_len = length as usize;
        if data_offset + data_len + 4 > bytes.len() {
            return Err(StegError::Payload(format!(
                "PNG Chunk {chunk_type} 被截断：声明 {length} 字节，文件实际不足"
            )));
        }
        let stored_crc = u32::from_be_bytes([
            bytes[data_offset + data_len],
            bytes[data_offset + data_len + 1],
            bytes[data_offset + data_len + 2],
            bytes[data_offset + data_len + 3],
        ]);
        let mut crc_hasher = crc32fast::Hasher::new();
        crc_hasher.update(type_bytes);
        crc_hasher.update(&bytes[data_offset..data_offset + data_len]);
        let actual_crc = crc_hasher.finalize();
        chunks.push(PngChunkInfo {
            offset,
            data_offset,
            length,
            chunk_type: chunk_type.clone(),
            crc_ok: stored_crc == actual_crc,
            suspicious: is_suspicious(&chunk_type),
        });
        offset = data_offset + data_len + 4;
        if chunk_type == "IEND" {
            break;
        }
    }
    if chunks.is_empty() {
        return Err(StegError::Payload("PNG 中没有任何 Chunk".into()));
    }
    Ok(chunks)
}

/// 是否为非标准 / 可疑块。标准元数据块不标红，自定义私有块与未知块标红。
pub fn is_suspicious(chunk_type: &str) -> bool {
    const KNOWN: &[&str] = &[
        "IHDR", "PLTE", "IDAT", "IEND", "tRNS", "gAMA", "cHRM", "sRGB", "iCCP", "sBIT",
        "bKGD", "hIST", "pHYs", "tIME", "tEXt", "zTXt", "iTXt", "eXIf",
    ];
    if chunk_type == "stEg" {
        return true;
    }
    !KNOWN.contains(&chunk_type)
}

/// IEND 块结束位置（即 PNG 逻辑文件末尾）。
pub fn iend_end(bytes: &[u8]) -> Result<usize> {
    let chunks = parse_chunks(bytes)?;
    let last = chunks
        .iter()
        .find(|chunk| chunk.chunk_type == "IEND")
        .ok_or_else(|| StegError::Payload("PNG 缺少 IEND 块".into()))?;
    Ok(last.end_offset())
}

/// 在最后一个 IDAT 之后、IEND 之前注入自定义 Chunk。
pub fn inject_chunk(png_bytes: &[u8], chunk_type: &str, data: &[u8]) -> Result<Vec<u8>> {
    validate_chunk_type(chunk_type)?;
    let chunks = parse_chunks(png_bytes)?;
    if data.len() > u32::MAX as usize {
        return Err(StegError::InvalidParameter("Chunk 数据超过 4 GiB".into()));
    }
    let iend = chunks
        .iter()
        .find(|chunk| chunk.chunk_type == "IEND")
        .ok_or_else(|| StegError::Payload("PNG 缺少 IEND 块".into()))?;
    let insert_at = chunks
        .iter()
        .filter(|chunk| chunk.chunk_type == "IDAT")
        .map(PngChunkInfo::end_offset)
        .next_back()
        .unwrap_or(iend.offset)
        .min(iend.offset);

    let mut new_chunk = Vec::with_capacity(12 + data.len());
    new_chunk.extend_from_slice(&(data.len() as u32).to_be_bytes());
    new_chunk.extend_from_slice(chunk_type.as_bytes());
    new_chunk.extend_from_slice(data);
    let mut hasher = crc32fast::Hasher::new();
    hasher.update(chunk_type.as_bytes());
    hasher.update(data);
    new_chunk.extend_from_slice(&hasher.finalize().to_be_bytes());

    let mut out = Vec::with_capacity(png_bytes.len() + new_chunk.len());
    out.extend_from_slice(&png_bytes[..insert_at]);
    out.extend_from_slice(&new_chunk);
    out.extend_from_slice(&png_bytes[insert_at..]);
    Ok(out)
}

/// 按 PNG 规范包装文本块载荷。自定义块（如 stEg）直接返回原始字节。
pub fn wrap_chunk_payload(chunk_type: &str, keyword: &str, payload: &[u8]) -> Result<Vec<u8>> {
    let keyword = if keyword.is_empty() { "Comment" } else { keyword };
    match chunk_type {
        "tEXt" => {
            let mut data = Vec::with_capacity(keyword.len() + 1 + payload.len());
            data.extend_from_slice(keyword.as_bytes());
            data.push(0);
            data.extend_from_slice(payload);
            Ok(data)
        }
        "zTXt" => {
            let mut encoder =
                flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
            encoder
                .write_all(payload)
                .map_err(|error| StegError::Payload(format!("zTXt 压缩失败：{error}")))?;
            let compressed = encoder
                .finish()
                .map_err(|error| StegError::Payload(format!("zTXt 压缩失败：{error}")))?;
            let mut data = Vec::with_capacity(keyword.len() + 2 + compressed.len());
            data.extend_from_slice(keyword.as_bytes());
            data.push(0);
            data.push(0);
            data.extend_from_slice(&compressed);
            Ok(data)
        }
        "iTXt" => {
            let mut data = Vec::with_capacity(keyword.len() + 5 + payload.len());
            data.extend_from_slice(keyword.as_bytes());
            data.push(0);
            data.push(0);
            data.push(0);
            data.push(0);
            data.push(0);
            data.extend_from_slice(payload);
            Ok(data)
        }
        _ => Ok(payload.to_vec()),
    }
}

/// 从 PNG 文本块中解出实际文本；自定义块直接返回原始字节。
pub fn unwrap_chunk_payload(chunk_type: &str, data: &[u8]) -> Result<Vec<u8>> {
    match chunk_type {
        "tEXt" => {
            let split = data
                .iter()
                .position(|byte| *byte == 0)
                .ok_or_else(|| StegError::Payload("tEXt 块缺少 keyword 分隔符".into()))?;
            Ok(data[split + 1..].to_vec())
        }
        "zTXt" => {
            let split = data
                .iter()
                .position(|byte| *byte == 0)
                .ok_or_else(|| StegError::Payload("zTXt 块缺少 keyword 分隔符".into()))?;
            if split + 2 > data.len() {
                return Err(StegError::Payload("zTXt 块缺少压缩数据".into()));
            }
            let mut decoder = flate2::read::ZlibDecoder::new(&data[split + 2..]);
            let mut out = Vec::new();
            decoder
                .read_to_end(&mut out)
                .map_err(|error| StegError::Payload(format!("zTXt 解压失败：{error}")))?;
            Ok(out)
        }
        "iTXt" => {
            let split = data
                .iter()
                .position(|byte| *byte == 0)
                .ok_or_else(|| StegError::Payload("iTXt 块缺少 keyword 分隔符".into()))?;
            let rest = &data[split + 1..];
            if rest.len() < 2 {
                return Err(StegError::Payload("iTXt 块过短".into()));
            }
            let compressed = rest[0] == 1;
            let mut pieces = rest[2..].splitn(3, |byte| *byte == 0);
            let _language = pieces.next().unwrap_or_default();
            let _translated = pieces.next().unwrap_or_default();
            let text = pieces.next().unwrap_or_default();
            if compressed {
                let mut decoder = flate2::read::ZlibDecoder::new(text);
                let mut out = Vec::new();
                decoder
                    .read_to_end(&mut out)
                    .map_err(|error| StegError::Payload(format!("iTXt 解压失败：{error}")))?;
                Ok(out)
            } else {
                Ok(text.to_vec())
            }
        }
        _ => Ok(data.to_vec()),
    }
}

/// 在 IEND 之后附加任意字节。
pub fn append_eof(png_bytes: &[u8], data: &[u8]) -> Result<Vec<u8>> {
    let end = iend_end(png_bytes)?;
    let mut out = Vec::with_capacity(end + data.len());
    out.extend_from_slice(&png_bytes[..end]);
    out.extend_from_slice(data);
    Ok(out)
}

/// 提取指定类型的 Chunk 数据（返回第一个匹配项）。
pub fn extract_chunk(png_bytes: &[u8], chunk_type: &str) -> Result<Vec<u8>> {
    let chunks = parse_chunks(png_bytes)?;
    let chunk = chunks
        .iter()
        .find(|chunk| chunk.chunk_type == chunk_type)
        .ok_or(StegError::NoPayload)?;
    Ok(png_bytes[chunk.data_offset..chunk.data_offset + chunk.length as usize].to_vec())
}

/// 提取 IEND 之后附加的数据。
pub fn extract_eof(png_bytes: &[u8]) -> Result<Vec<u8>> {
    let end = iend_end(png_bytes)?;
    if png_bytes.len() <= end {
        return Err(StegError::NoPayload);
    }
    Ok(png_bytes[end..].to_vec())
}

fn validate_chunk_type(chunk_type: &str) -> Result<()> {
    let bytes = chunk_type.as_bytes();
    if bytes.len() != 4 || !bytes.iter().all(|byte| byte.is_ascii_alphabetic()) {
        return Err(StegError::InvalidParameter(
            "Chunk 类型必须是 4 个 ASCII 字母（例如 stEg 或 tEXt）".into(),
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::image_steg::synthetic_carrier;
    use image::DynamicImage;

    fn png() -> Vec<u8> {
        let image = synthetic_carrier(64, 64);
        let mut bytes = Vec::new();
        let mut cursor = std::io::Cursor::new(&mut bytes);
        DynamicImage::ImageRgba8(image)
            .write_to(&mut cursor, image::ImageFormat::Png)
            .unwrap();
        bytes
    }

    #[test]
    fn parse_real_png_has_standard_chunks() {
        let chunks = parse_chunks(&png()).unwrap();
        assert_eq!(chunks[0].chunk_type, "IHDR");
        assert!(chunks.iter().any(|chunk| chunk.chunk_type == "IDAT"));
        assert_eq!(chunks.last().unwrap().chunk_type, "IEND");
        assert!(chunks.iter().all(|chunk| chunk.crc_ok));
        assert!(!chunks.iter().any(|chunk| chunk.suspicious));
    }

    #[test]
    fn inject_and_extract_custom_chunk_keeps_image_valid() {
        let original = png();
        let hidden = b"STEG{PNG_CHUNK}";
        let injected = inject_chunk(&original, "stEg", hidden).unwrap();
        assert_eq!(extract_chunk(&injected, "stEg").unwrap(), hidden);
        let chunks = parse_chunks(&injected).unwrap();
        let custom = chunks
            .iter()
            .find(|chunk| chunk.chunk_type == "stEg")
            .unwrap();
        assert!(custom.crc_ok);
        assert!(custom.suspicious);
        // 仍然可以被图像解码器正常打开
        let decoded = crate::image_steg::decode_png_bytes(&injected).unwrap();
        assert_eq!(decoded.dimensions(), (64, 64));
    }

    #[test]
    fn text_chunk_payload_roundtrip() {
        for chunk_type in ["tEXt", "zTXt", "iTXt"] {
            let payload = b"STEG{PNG_TEXT_PAYLOAD}";
            let wrapped = wrap_chunk_payload(chunk_type, "Comment", payload).unwrap();
            assert_eq!(unwrap_chunk_payload(chunk_type, &wrapped).unwrap(), payload);
        }
        let custom = b"raw custom payload";
        assert_eq!(
            wrap_chunk_payload("stEg", "Comment", custom).unwrap(),
            custom
        );
        assert_eq!(
            unwrap_chunk_payload("stEg", custom).unwrap(),
            custom
        );
    }

    #[test]
    fn eof_append_and_extract() {
        let original = png();
        let hidden = b"STEG{EOF_TAIL}";
        let appended = append_eof(&original, hidden).unwrap();
        assert_eq!(extract_eof(&appended).unwrap(), hidden);
        let decoded = crate::image_steg::decode_png_bytes(&appended).unwrap();
        assert_eq!(decoded.dimensions(), (64, 64));
    }

    #[test]
    fn missing_chunk_is_reported() {
        assert!(matches!(
            extract_chunk(&png(), "stEg"),
            Err(StegError::NoPayload)
        ));
    }
}
