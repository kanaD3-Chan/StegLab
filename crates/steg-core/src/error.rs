//! 统一错误类型。错误文案面向课堂与学生，尽量说明“发生了什么、该怎么办”。

use std::path::PathBuf;

/// StegLab 统一错误类型。
#[derive(Debug, thiserror::Error)]
pub enum StegError {
    /// 载体容量不足。错误信息必须同时给出最大容量与所需容量。
    #[error("载体容量不足：当前最大容量 {capacity} 字节，所需 {required} 字节")]
    Capacity { capacity: usize, required: usize },

    /// 未找到任何有效载荷。
    #[error("未找到有效载荷：请确认算法、通道、起始位置或口令是否正确")]
    NoPayload,

    /// CRC32 校验失败（未加密载荷）。
    #[error("CRC32 校验失败：载荷已损坏或被截断")]
    CrcMismatch,

    /// 加密载荷解密失败（口令错误或数据损坏）。
    #[error("口令错误或数据已损坏：无法通过认证，请重新输入口令")]
    DecryptFailed,

    /// 不支持的格式。
    #[error("不支持的格式：{0}")]
    UnsupportedFormat(String),

    /// 参数不合法。
    #[error("参数不合法：{0}")]
    InvalidParameter(String),

    /// 载荷封包解析失败。
    #[error("载荷格式错误：{0}")]
    Payload(String),

    /// I/O 错误。
    #[error("文件读写失败（{path}）：{source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },

    /// 图像编解码错误。
    #[error("图像处理失败：{0}")]
    Image(String),

    /// 音频编解码错误。
    #[error("音频处理失败：{0}")]
    Audio(String),

    /// JSON 序列化 / 反序列化错误。
    #[error("JSON 处理失败：{0}")]
    Json(#[from] serde_json::Error),

    /// 其他错误。
    #[error("{0}")]
    Other(String),
}

impl StegError {
    /// 构造带路径的 I/O 错误，保留中文路径信息。
    pub fn io(path: impl Into<PathBuf>, source: std::io::Error) -> Self {
        Self::Io {
            path: path.into(),
            source,
        }
    }
}

impl From<image::ImageError> for StegError {
    fn from(value: image::ImageError) -> Self {
        Self::Image(value.to_string())
    }
}

impl From<hound::Error> for StegError {
    fn from(value: hound::Error) -> Self {
        Self::Audio(value.to_string())
    }
}

/// StegLab 统一 Result 类型。
pub type Result<T> = std::result::Result<T, StegError>;
