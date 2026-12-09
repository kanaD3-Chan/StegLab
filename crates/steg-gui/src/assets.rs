//! 内置教学素材生成器：不依赖任何外部图片/音频/文本文件。

use image::RgbaImage;

use steg_core::audio_steg::{synthetic_audio, AudioData};
use steg_core::image_steg::synthetic_carrier;

pub fn test_image() -> RgbaImage {
    synthetic_carrier(512, 512)
}

pub fn test_audio() -> AudioData {
    synthetic_audio(10.0, 44_100, 1)
}

/// 同时包含中文和大量拉丁字母，供 ZWC / 同形字实验使用。
pub fn sample_text() -> String {
    let english = "Steganography is the art and science of hiding a message inside an ordinary carrier. \
The visible text looks completely normal, but invisible Unicode code points and visually identical \
letters can carry a secret binary stream. Inspect every character carefully, compare code points, \
and remember that copying the text into a chat window may preserve the hidden information. ";
    let chinese = "隐写术的目标不是让信息无法阅读，而是让观察者根本不知道信息存在。\
零宽字符不占版面，却真实存在于 UTF-8 字节流中；同形字看起来和拉丁字母一模一样，\
实际码点却属于西里尔或希腊字母。请打开 X 光透视，观察这些肉眼不可见的差异。\n\n";
    let mut text = String::new();
    for _ in 0..6 {
        text.push_str(english);
        text.push_str(chinese);
    }
    text
}

pub fn sample_markdown() -> String {
    let mut text = String::new();
    text.push_str("# StegLab · Markdown 行尾空白实验\n\n");
    text.push_str("这份讲义看起来完全正常。请打开 X 光透视，逐行检查行尾的空白字符。\n\n");
    for index in 1..=90 {
        text.push_str(&format!(
            "- 第 {index:02} 行：隐写分析既需要工具，也需要耐心。\n"
        ));
    }
    text.push_str("\n## 思考题\n\n为什么行尾空格在普通编辑器中几乎不可见？\n");
    text
}
