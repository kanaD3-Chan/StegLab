//! 统一载荷封包（Payload Framing）。
//!
//! * **Raw（教学裸模式）**：直接写入 UTF-8 字节流 + `\0` 结束符。
//! * **Framed（标准安全封包）**：
//!   `[Magic "STEG"(4)] [Version(1)] [Flags(1)] [PayloadLen u32 BE(4)] [CRC32 u32 BE(4)] [Body]`
//!   Flags 最低位表示 Body 是否使用口令派生的 ChaCha20 密钥流加密。
//!
//! CRC32 始终对**明文 Body** 计算，因此口令错误会表现为解密后 CRC 不匹配，
//! 由上层统一转换为 [`StegError::DecryptFailed`]。

use crc32fast::Hasher;
use rand::{RngCore, SeedableRng};
use rand_chacha::ChaCha20Rng;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::error::{Result, StegError};

/// 封包 Magic。
pub const MAGIC: [u8; 4] = *b"STEG";
/// 封包版本。
pub const VERSION: u8 = 1;
/// Framed 头部长度。
pub const HEADER_LEN: usize = 4 + 1 + 1 + 4 + 4;
/// Flags：Body 已加密。
pub const FLAG_ENCRYPTED: u8 = 0x01;

/// 载荷封装模式。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PayloadMode {
    /// 裸字节流 + `\0` 结束符，便于十六进制编辑器手工验证。
    Raw,
    /// 带 Magic / 长度 / CRC / 可选加密的标准封包。
    #[default]
    Framed,
}

impl PayloadMode {
    pub fn label(self) -> &'static str {
        match self {
            PayloadMode::Raw => "Raw 教学裸模式",
            PayloadMode::Framed => "Framed 标准封包",
        }
    }
}

/// 载荷封装参数。
#[derive(Clone, Debug, Default)]
pub struct PayloadOptions {
    pub mode: PayloadMode,
    /// 空字符串等同于未填写口令。
    pub passphrase: Option<String>,
}

impl PayloadOptions {
    pub fn raw() -> Self {
        Self {
            mode: PayloadMode::Raw,
            passphrase: None,
        }
    }

    pub fn framed() -> Self {
        Self {
            mode: PayloadMode::Framed,
            passphrase: None,
        }
    }

    pub fn framed_with_passphrase(passphrase: impl Into<String>) -> Self {
        Self {
            mode: PayloadMode::Framed,
            passphrase: Some(passphrase.into()),
        }
    }

    pub fn has_passphrase(&self) -> bool {
        self.passphrase
            .as_deref()
            .map(|value| !value.is_empty())
            .unwrap_or(false)
    }
}

/// 提取结果。
#[derive(Clone, Debug)]
pub struct ExtractedPayload {
    pub data: Vec<u8>,
    pub mode: PayloadMode,
    pub encrypted: bool,
}

impl ExtractedPayload {
    /// 以 UTF-8 文本预览载荷；非法字节使用替换字符。
    pub fn text_lossy(&self) -> String {
        String::from_utf8_lossy(&self.data).to_string()
    }
}

/// 计算 Framed 模式所需字节数（已知明文长度时）。
pub fn framed_len(plain_len: usize) -> usize {
    HEADER_LEN + plain_len
}

/// 把明文载荷编码为最终写入载体的字节流。
pub fn encode(data: &[u8], options: &PayloadOptions) -> Vec<u8> {
    match options.mode {
        PayloadMode::Raw => {
            let mut out = Vec::with_capacity(data.len() + 1);
            out.extend_from_slice(data);
            out.push(0);
            out
        }
        PayloadMode::Framed => encode_framed(data, options.passphrase.as_deref()),
    }
}

fn encode_framed(data: &[u8], passphrase: Option<&str>) -> Vec<u8> {
    let encrypted = passphrase.map(|value| !value.is_empty()).unwrap_or(false);
    let crc = crc32fast::hash(data);
    let mut flags = 0u8;
    if encrypted {
        flags |= FLAG_ENCRYPTED;
    }
    let body = if encrypted {
        xor_keystream(data, passphrase.expect("encrypted 为真时必然存在口令"))
    } else {
        data.to_vec()
    };
    let mut out = Vec::with_capacity(HEADER_LEN + body.len());
    out.extend_from_slice(&MAGIC);
    out.push(VERSION);
    out.push(flags);
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    out.extend_from_slice(&crc.to_be_bytes());
    out.extend_from_slice(&body);
    out
}

/// 自动识别载荷模式并解码。
///
/// 注意：Raw 模式的 Flag 本身也可能以 `STEG` 开头（例如 `STEG{...}`），
/// 因此只有 “Magic + 合法版本号 + 完整头部” 同时成立时才按 Framed 解析，
/// 否则回退到 Raw 的第一个 `\0` 截断逻辑。
pub fn decode(buffer: &[u8], passphrase: Option<&str>) -> Result<ExtractedPayload> {
    if buffer.len() >= HEADER_LEN && buffer[..4] == MAGIC && buffer[4] == VERSION {
        return decode_framed(buffer, passphrase);
    }
    decode_raw(buffer)
}

/// 按已知的载荷模式解码。提取端如果明确知道 Raw / Framed，应该使用本函数，
/// 避免随机比特流被误当成 Raw 文本。
pub fn decode_with_mode(
    buffer: &[u8],
    mode: PayloadMode,
    passphrase: Option<&str>,
) -> Result<ExtractedPayload> {
    match mode {
        PayloadMode::Raw => decode_raw(buffer),
        PayloadMode::Framed => decode_framed(buffer, passphrase),
    }
}

/// 强制按 Framed 解码。
pub fn decode_framed(buffer: &[u8], passphrase: Option<&str>) -> Result<ExtractedPayload> {
    if buffer.len() < HEADER_LEN {
        return Err(StegError::Payload("数据长度不足，缺少完整的 STEG 头部".into()));
    }
    if buffer[..4] != MAGIC {
        return Err(StegError::Payload("未找到 STEG Magic".into()));
    }
    let version = buffer[4];
    if version != VERSION {
        return Err(StegError::Payload(format!(
            "不支持的封包版本 {version}（当前支持 {VERSION}）"
        )));
    }
    let flags = buffer[5];
    let length = u32::from_be_bytes([buffer[6], buffer[7], buffer[8], buffer[9]]) as usize;
    let expected_crc = u32::from_be_bytes([buffer[10], buffer[11], buffer[12], buffer[13]]);
    let body_start = HEADER_LEN;
    if buffer.len() < body_start + length {
        return Err(StegError::Payload(format!(
            "封包声明 {length} 字节，但载体只剩 {} 字节（数据被截断）",
            buffer.len().saturating_sub(body_start)
        )));
    }
    let encrypted = flags & FLAG_ENCRYPTED != 0;
    let cipher_body = &buffer[body_start..body_start + length];
    let plain = if encrypted {
        let pass = passphrase.ok_or(StegError::DecryptFailed)?;
        if pass.is_empty() {
            return Err(StegError::DecryptFailed);
        }
        xor_keystream(cipher_body, pass)
    } else {
        cipher_body.to_vec()
    };
    let actual_crc = crc32fast::hash(&plain);
    if actual_crc != expected_crc {
        return Err(if encrypted {
            StegError::DecryptFailed
        } else {
            StegError::CrcMismatch
        });
    }
    Ok(ExtractedPayload {
        data: plain,
        mode: PayloadMode::Framed,
        encrypted,
    })
}

/// 按 Raw 模式解码：截取第一个 `\0` 之前的内容。
pub fn decode_raw(buffer: &[u8]) -> Result<ExtractedPayload> {
    let end = buffer
        .iter()
        .position(|byte| *byte == 0)
        .ok_or(StegError::NoPayload)?;
    if end == 0 {
        return Err(StegError::NoPayload);
    }
    Ok(ExtractedPayload {
        data: buffer[..end].to_vec(),
        mode: PayloadMode::Raw,
        encrypted: false,
    })
}

/// 由口令派生 ChaCha20 密钥流并异或。
fn xor_keystream(data: &[u8], passphrase: &str) -> Vec<u8> {
    let mut hasher = Sha256::new();
    hasher.update(passphrase.as_bytes());
    hasher.update(MAGIC);
    let digest = hasher.finalize();
    let mut seed = [0u8; 32];
    seed.copy_from_slice(&digest);
    let mut rng = ChaCha20Rng::from_seed(seed);
    let mut stream = vec![0u8; data.len()];
    rng.fill_bytes(&mut stream);
    data.iter()
        .zip(stream.iter())
        .map(|(left, right)| left ^ right)
        .collect()
}

/// 计算旗标字段（供测试或高级调用方使用）。
pub fn flags_for(options: &PayloadOptions) -> u8 {
    if options.mode == PayloadMode::Framed && options.has_passphrase() {
        FLAG_ENCRYPTED
    } else {
        0
    }
}

/// 计算载荷 SHA-256 十六进制摘要（实验答案校验用）。
pub fn sha256_hex(data: &[u8]) -> String {
    let digest = Sha256::digest(data);
    digest.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// 计算 CRC32 十六进制字符串（方便教学展示）。
pub fn crc32_hex(data: &[u8]) -> String {
    let mut hasher = Hasher::new();
    hasher.update(data);
    format!("{:08x}", hasher.finalize())
}

/// 按载体容量检查载荷长度，失败时返回教学友好的中文错误。
pub fn ensure_capacity(capacity: usize, required: usize) -> Result<()> {
    if required > capacity {
        Err(StegError::Capacity {
            capacity,
            required,
        })
    } else {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn raw_roundtrip_and_terminator() {
        let options = PayloadOptions::raw();
        let encoded = encode("课堂Flag".as_bytes(), &options);
        assert_eq!(*encoded.last().unwrap(), 0);
        let decoded = decode(&encoded, None).unwrap();
        assert_eq!(decoded.data, "课堂Flag".as_bytes());
        assert_eq!(decoded.mode, PayloadMode::Raw);

        let mut with_trailing = encoded.clone();
        with_trailing.extend_from_slice(b"random carrier bits");
        assert_eq!(decode(&with_trailing, None).unwrap().data, "课堂Flag".as_bytes());
    }

    #[test]
    fn framed_roundtrip_header_layout() {
        let options = PayloadOptions::framed();
        let encoded = encode(b"STEG{TEST}", &options);
        assert_eq!(&encoded[0..4], b"STEG");
        assert_eq!(encoded[4], VERSION);
        assert_eq!(encoded[5], 0);
        assert_eq!(
            u32::from_be_bytes([encoded[6], encoded[7], encoded[8], encoded[9]]) as usize,
            b"STEG{TEST}".len()
        );
        let decoded = decode(&encoded, None).unwrap();
        assert_eq!(decoded.data, b"STEG{TEST}");
        assert!(!decoded.encrypted);
    }

    #[test]
    fn encrypted_roundtrip_and_wrong_passphrase() {
        let options = PayloadOptions::framed_with_passphrase("steglab2026");
        let encoded = encode(b"top secret flag", &options);
        assert_eq!(encoded[5] & FLAG_ENCRYPTED, FLAG_ENCRYPTED);
        assert_ne!(&encoded[HEADER_LEN..], b"top secret flag");
        let decoded = decode(&encoded, Some("steglab2026")).unwrap();
        assert_eq!(decoded.data, b"top secret flag");
        assert!(decoded.encrypted);
        assert!(matches!(
            decode(&encoded, Some("wrong")),
            Err(StegError::DecryptFailed)
        ));
        assert!(matches!(
            decode(&encoded, None),
            Err(StegError::DecryptFailed)
        ));
    }

    #[test]
    fn corrupted_payload_reports_crc_or_decrypt_failure() {
        let options = PayloadOptions::framed();
        let mut encoded = encode(b"integrity matters", &options);
        let last = encoded.len() - 1;
        encoded[last] ^= 0x5a;
        assert!(matches!(decode(&encoded, None), Err(StegError::CrcMismatch)));

        let options = PayloadOptions::framed_with_passphrase("pw");
        let mut encoded = encode(b"integrity matters", &options);
        let last = encoded.len() - 1;
        encoded[last] ^= 0x5a;
        assert!(matches!(
            decode(&encoded, Some("pw")),
            Err(StegError::DecryptFailed)
        ));
    }

    #[test]
    fn sha256_matches_known_vector() {
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn capacity_error_contains_numbers() {
        let err = ensure_capacity(10, 12).unwrap_err().to_string();
        assert!(err.contains("10"));
        assert!(err.contains("12"));
    }
}
