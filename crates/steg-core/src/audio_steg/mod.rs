//! 音频隐写：WAV 时域 LSB、STFT 频谱图文字，以及波形/语谱图分析。

mod font8x16;
pub mod lsb;
pub mod spectrogram;

pub use lsb::AudioLsbOptions;
pub use spectrogram::{Spectrogram, SpectrogramArtOptions};

use std::f32::consts::PI;
use std::path::Path;

use crate::error::{Result, StegError};

/// 16-bit PCM WAV 内存表示。
#[derive(Clone, Debug)]
pub struct AudioData {
    pub sample_rate: u32,
    pub channels: u16,
    /// 交错排列的 16-bit PCM 采样。
    pub samples: Vec<i16>,
}

impl AudioData {
    pub fn frame_count(&self) -> usize {
        if self.channels == 0 {
            0
        } else {
            self.samples.len() / self.channels as usize
        }
    }

    pub fn duration_secs(&self) -> f64 {
        if self.sample_rate == 0 {
            0.0
        } else {
            self.frame_count() as f64 / self.sample_rate as f64
        }
    }

    /// 混合为单声道 f32（范围约 -1.0..1.0）。
    pub fn mono_f32(&self) -> Vec<f32> {
        let channels = self.channels.max(1) as usize;
        let frames = self.frame_count();
        let mut out = Vec::with_capacity(frames);
        for frame in 0..frames {
            let mut sum = 0.0f32;
            for channel in 0..channels {
                sum += self.samples[frame * channels + channel] as f32 / 32768.0;
            }
            out.push(sum / channels as f32);
        }
        out
    }

    /// 某个通道的 f32 采样（用于播放波形对比）。
    pub fn channel_f32(&self, channel: usize) -> Vec<f32> {
        let channels = self.channels.max(1) as usize;
        let frames = self.frame_count();
        let channel = channel.min(channels - 1);
        (0..frames)
            .map(|frame| self.samples[frame * channels + channel] as f32 / 32768.0)
            .collect()
    }

    pub fn peak(&self) -> f32 {
        self.samples
            .iter()
            .map(|sample| (*sample as f32 / 32768.0).abs())
            .fold(0.0, f32::max)
    }

    pub fn rms(&self) -> f32 {
        if self.samples.is_empty() {
            return 0.0;
        }
        let sum: f64 = self
            .samples
            .iter()
            .map(|sample| {
                let value = *sample as f64 / 32768.0;
                value * value
            })
            .sum();
        (sum / self.samples.len() as f64).sqrt() as f32
    }
}

/// 写入 16-bit PCM WAV。
pub fn write_wav(path: &Path, audio: &AudioData) -> Result<()> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent).map_err(|error| StegError::io(parent, error))?;
        }
    }
    let spec = hound::WavSpec {
        channels: audio.channels.max(1),
        sample_rate: audio.sample_rate.max(8000),
        bits_per_sample: 16,
        sample_format: hound::SampleFormat::Int,
    };
    let mut writer = hound::WavWriter::create(path, spec)
        .map_err(|error| StegError::Audio(format!("创建 WAV 失败：{error}")))?;
    for sample in &audio.samples {
        writer
            .write_sample(*sample)
            .map_err(|error| StegError::Audio(format!("写入 WAV 采样失败：{error}")))?;
    }
    writer
        .finalize()
        .map_err(|error| StegError::Audio(format!("完成 WAV 写入失败：{error}")))?;
    Ok(())
}

/// 读取 16-bit PCM WAV。
pub fn read_wav(path: &Path) -> Result<AudioData> {
    let mut reader = hound::WavReader::open(path)
        .map_err(|error| StegError::Audio(format!("{}：{error}", path.display())))?;
    let spec = reader.spec();
    if spec.sample_format != hound::SampleFormat::Int || spec.bits_per_sample != 16 {
        return Err(StegError::UnsupportedFormat(format!(
            "仅支持 16-bit PCM WAV（当前 {} bit / {:?}）",
            spec.bits_per_sample, spec.sample_format
        )));
    }
    if !(1..=2).contains(&spec.channels) {
        return Err(StegError::UnsupportedFormat(format!(
            "仅支持单声道或双声道（当前 {} 声道）",
            spec.channels
        )));
    }
    let samples = reader
        .samples::<i16>()
        .collect::<std::result::Result<Vec<_>, _>>()
        .map_err(|error| StegError::Audio(format!("读取 WAV 采样失败：{error}")))?;
    Ok(AudioData {
        sample_rate: spec.sample_rate,
        channels: spec.channels,
        samples,
    })
}

/// 生成内置纯净和弦/旋律测试音频（不依赖外部素材，高频段保持干净）。
pub fn synthetic_audio(duration_secs: f32, sample_rate: u32, channels: u16) -> AudioData {
    let sample_rate = sample_rate.clamp(8000, 48_000);
    let channels = channels.clamp(1, 2);
    let duration = duration_secs.max(0.2);
    let frames = (duration * sample_rate as f32).round() as usize;
    let mut samples = Vec::with_capacity(frames * channels as usize);
    let fade_frames = ((0.05 * sample_rate as f32) as usize).max(1);
    let frequencies = [110.0f32, 220.0, 277.183, 329.628, 440.0];
    for frame in 0..frames {
        let time = frame as f32 / sample_rate as f32;
        let mut value = 0.0f32;
        for (index, frequency) in frequencies.iter().enumerate() {
            let amplitude = 0.16 / (1.0 + index as f32 * 0.6);
            let phase = time * frequency * 2.0 * PI + index as f32 * 0.7;
            value += amplitude * phase.sin();
        }
        // 缓慢起伏，听感更像“课堂测试音”
        let envelope = 0.72 + 0.18 * (time * 0.9 * 2.0 * PI).sin();
        // 首尾淡入淡出，避免爆音
        let fade = if frame < fade_frames {
            frame as f32 / fade_frames as f32
        } else if frame + fade_frames > frames {
            (frames - frame) as f32 / fade_frames as f32
        } else {
            1.0
        };
        value *= envelope * fade;
        let base = (value.clamp(-1.0, 1.0) * 32767.0) as i16;
        if channels == 1 {
            samples.push(base);
        } else {
            let pan = (time * 0.35).sin() * 0.12;
            let left = ((value * (1.0 - pan)).clamp(-1.0, 1.0) * 32767.0) as i16;
            let right = ((value * (1.0 + pan)).clamp(-1.0, 1.0) * 32767.0) as i16;
            samples.push(left);
            samples.push(right);
        }
    }
    AudioData {
        sample_rate,
        channels,
        samples,
    }
}

/// 计算载密音频相对原音频的 SNR（dB）。
pub fn snr_db(original: &AudioData, stego: &AudioData) -> Result<f64> {
    if original.samples.len() != stego.samples.len() {
        return Err(StegError::InvalidParameter(
            "SNR 计算要求两段音频采样数一致".into(),
        ));
    }
    let mut signal = 0.0f64;
    let mut noise = 0.0f64;
    for (left, right) in original.samples.iter().zip(stego.samples.iter()) {
        let signal_value = *left as f64;
        let noise_value = (*right as f64) - signal_value;
        signal += signal_value * signal_value;
        noise += noise_value * noise_value;
    }
    if noise == 0.0 {
        return Ok(f64::INFINITY);
    }
    Ok(10.0 * (signal / noise).log10())
}

/// 音频文件扩展名判断。
pub fn is_wav_path(path: &Path) -> bool {
    path.extension()
        .and_then(|value| value.to_str())
        .map(|value| value.eq_ignore_ascii_case("wav"))
        .unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn synthetic_audio_has_expected_shape() {
        let audio = synthetic_audio(1.0, 44100, 2);
        assert_eq!(audio.channels, 2);
        assert_eq!(audio.samples.len(), 44100 * 2);
        assert!((audio.duration_secs() - 1.0).abs() < 0.01);
        assert!(audio.peak() <= 1.0);
        assert!(audio.rms() > 0.01);
    }

    #[test]
    fn wav_write_read_roundtrip() {
        let audio = synthetic_audio(0.3, 22050, 1);
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/test-audio");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("roundtrip.wav");
        write_wav(&path, &audio).unwrap();
        let loaded = read_wav(&path).unwrap();
        assert_eq!(loaded.sample_rate, audio.sample_rate);
        assert_eq!(loaded.channels, audio.channels);
        assert_eq!(loaded.samples, audio.samples);
    }

    #[test]
    fn snr_of_identical_audio_is_infinite() {
        let audio = synthetic_audio(0.2, 16000, 1);
        assert!(snr_db(&audio, &audio).unwrap().is_infinite());
    }
}
