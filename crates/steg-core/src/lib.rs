//! StegLab 核心算法层。
//!
//! 设计原则：
//! * 核心层不依赖 GUI，也不持有任何 UI 状态；
//! * 所有算法使用纯 Rust 实现，统一返回 [`Result`]；
//! * 图像 / 音频 / 文本三大模态都支持 Raw 与 Framed 两种载荷模式；
//! * 分析函数（位平面、差分、直方图、语谱图、倒谱）只返回数据，由上层决定如何展示。

pub mod audio_steg;
pub mod error;
pub mod file_forensics;
pub mod image_steg;
pub mod payload;
pub mod text_steg;

mod bits;

pub use error::{Result, StegError};
pub use payload::{ExtractedPayload, PayloadMode, PayloadOptions};
