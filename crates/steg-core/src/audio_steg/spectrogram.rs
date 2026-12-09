//! STFT 语谱图计算、伪彩色渲染，以及“频谱图文字”嵌入 / 解码。
//!
//! 渲染使用从 PSF2 字模提取的 16×16 方块点阵字库（每个源像素水平放大 2 倍）；
//! 嵌入使用 IFFT + Hann 窗重叠相加（ISTFT），把文字映射到指定高频段
//! （默认 13 kHz ~ 18 kHz）。GUI 与 CLI 共用同一套参数，因此既能“肉眼看见”，
//! 也能用程序把位图 OCR 回文字。

use std::f32::consts::PI;

use image::RgbImage;
use rustfft::num_complex::Complex;
use rustfft::FftPlanner;

use crate::audio_steg::font8x16::{candidates, glyph_rows, HEIGHT as FONT_HEIGHT};
use crate::audio_steg::AudioData;
use crate::error::{Result, StegError};

/// 语谱图数据：`magnitudes[frame * height + bin]`。
#[derive(Clone, Debug)]
pub struct Spectrogram {
    pub width: usize,
    pub height: usize,
    pub sample_rate: u32,
    pub fft_size: usize,
    pub hop: usize,
    pub magnitudes: Vec<f32>,
}

impl Spectrogram {
    /// 计算单声道 STFT 幅度谱。
    pub fn compute(samples: &[f32], sample_rate: u32, fft_size: usize, hop: usize) -> Self {
        let fft_size = fft_size.max(64);
        let hop = hop.max(1).min(fft_size);
        let height = fft_size / 2;
        let frames = if samples.len() <= fft_size {
            1
        } else {
            (samples.len() - fft_size) / hop + 1
        };
        let window: Vec<f32> = (0..fft_size)
            .map(|index| {
                0.5 - 0.5 * (2.0 * PI * index as f32 / fft_size as f32).cos()
            })
            .collect();
        let mut planner = FftPlanner::<f32>::new();
        let fft = planner.plan_fft_forward(fft_size);
        let mut buffer = vec![Complex::new(0.0f32, 0.0f32); fft_size];
        let mut magnitudes = vec![0.0f32; frames * height];
        for frame in 0..frames {
            let start = frame * hop;
            for index in 0..fft_size {
                let value = samples.get(start + index).copied().unwrap_or(0.0);
                buffer[index] = Complex::new(value * window[index], 0.0);
            }
            fft.process(&mut buffer);
            for bin in 0..height {
                let value = buffer[bin].norm() * 2.0 / fft_size as f32;
                magnitudes[frame * height + bin] = value;
            }
        }
        Self {
            width: frames,
            height,
            sample_rate,
            fft_size,
            hop,
            magnitudes,
        }
    }

    #[inline]
    pub fn magnitude(&self, frame: usize, bin: usize) -> f32 {
        if frame >= self.width || bin >= self.height {
            return 0.0;
        }
        self.magnitudes[frame * self.height + bin]
    }

    /// 帧中心时间（秒）。
    pub fn frame_center_secs(&self, frame: usize) -> f32 {
        (frame * self.hop + self.fft_size / 2) as f32 / self.sample_rate as f32
    }

    /// 把指定频率范围渲染为 RGB 图像（范围内独立归一化，便于观察高频文字）。
    pub fn render_rgb(&self, low_hz: f32, high_hz: f32) -> RgbImage {
        let nyquist = self.sample_rate as f32 / 2.0;
        let low = low_hz.clamp(0.0, nyquist);
        let high = high_hz.clamp(low + 1.0, nyquist);
        let low_bin = ((low / nyquist) * self.height as f32).floor() as usize;
        let high_bin = (((high / nyquist) * self.height as f32).ceil() as usize)
            .clamp(low_bin + 1, self.height);
        let rows = high_bin - low_bin;
        let mut max_value = 0.0f32;
        for frame in 0..self.width {
            for bin in low_bin..high_bin {
                max_value = max_value.max(self.magnitude(frame, bin));
            }
        }
        let mut image = RgbImage::new(self.width as u32, rows as u32);
        if max_value <= 1e-12 {
            return image;
        }
        let max_db = 20.0 * max_value.log10();
        let floor_db = max_db - 65.0;
        for frame in 0..self.width {
            for (row, bin) in (low_bin..high_bin).enumerate() {
                let value = self.magnitude(frame, bin).max(1e-12);
                let db = 20.0 * value.log10();
                let normalized = ((db - floor_db) / 65.0).clamp(0.0, 1.0);
                let color = inferno(normalized);
                image.put_pixel(frame as u32, row as u32, image::Rgb(color));
            }
        }
        image
    }
}

/// 频谱图文字嵌入参数。
#[derive(Clone, Debug)]
pub struct SpectrogramArtOptions {
    pub fft_size: usize,
    pub hop: usize,
    pub band_low_hz: f32,
    pub band_high_hz: f32,
    pub char_ms: f32,
    /// 叠加信号峰值（0..1），越大越清晰也越容易听见。
    pub amplitude: f32,
    pub offset_secs: f32,
}

impl Default for SpectrogramArtOptions {
    fn default() -> Self {
        Self {
            fft_size: 512,
            hop: 64,
            band_low_hz: 13_000.0,
            band_high_hz: 18_000.0,
            char_ms: 20.0,
            amplitude: 0.15,
            offset_secs: 0.5,
        }
    }
}

/// 16×16 方块字的列步进：16 列字形 + 2 列字符间隔。
const ADVANCE: usize = 18;
/// 字形宽度（源字模 8 列水平放大 2 倍）。
const GLYPH_WIDTH: usize = 16;

/// 渲染后的文字位图（行 0 为最高频）。
struct Bitmap {
    width: usize,
    cells: Vec<bool>,
}

impl Bitmap {
    fn get(&self, row: usize, column: usize) -> bool {
        if row >= FONT_HEIGHT || column >= self.width {
            return false;
        }
        self.cells[row * self.width + column]
    }
}

fn bitmap_for_text(text: &str) -> Result<Bitmap> {
    if text.is_empty() {
        return Err(StegError::InvalidParameter("频谱图文字不能为空".into()));
    }
    let characters: Vec<char> = text.chars().collect();
    for character in &characters {
        if glyph_rows(*character).is_none() {
            return Err(StegError::InvalidParameter(format!(
                "16×16 点阵字库不支持字符 {character:?}（仅支持 ASCII 字母、数字与常见符号）"
            )));
        }
    }
    let width = characters.len() * ADVANCE;
    let mut cells = vec![false; width * FONT_HEIGHT];
    for (index, character) in characters.iter().enumerate() {
        let rows = glyph_rows(*character).expect("前面已校验");
        for row in 0..FONT_HEIGHT {
            for column in 0..GLYPH_WIDTH {
                let source_column = column / 2;
                let bit = (rows[row] >> (7 - source_column)) & 1;
                if bit == 1 {
                    cells[row * width + index * ADVANCE + column] = true;
                }
            }
        }
    }
    Ok(Bitmap { width, cells })
}

fn row_frequency(row: usize, options: &SpectrogramArtOptions) -> f32 {
    let span = options.band_high_hz - options.band_low_hz;
    options.band_high_hz - (row as f32 + 0.5) * span / FONT_HEIGHT as f32
}

fn frequency_to_bin(frequency: f32, fft_size: usize, sample_rate: u32) -> usize {
    ((frequency * fft_size as f32 / sample_rate as f32).round() as usize)
        .clamp(1, fft_size / 2 - 1)
}

/// 把文字叠加到音频高频段。载密音频仍保留原始 WAV 头信息。
pub fn embed_text(
    audio: &mut AudioData,
    text: &str,
    options: &SpectrogramArtOptions,
) -> Result<()> {
    let sample_rate = audio.sample_rate;
    let nyquist = sample_rate as f32 / 2.0;
    if options.band_high_hz >= nyquist - 500.0 || options.band_low_hz <= 0.0 {
        return Err(StegError::InvalidParameter(format!(
            "频段 {:.0}~{:.0} Hz 超出当前采样率 {sample_rate} Hz 的有效范围",
            options.band_low_hz, options.band_high_hz
        )));
    }
    if options.fft_size < 128 || !options.fft_size.is_power_of_two() {
        return Err(StegError::InvalidParameter(
            "STFT 窗长必须是 >=128 的 2 的幂".into(),
        ));
    }
    if !(10.0..=200.0).contains(&options.char_ms) {
        return Err(StegError::InvalidParameter(
            "每个点阵列宽 char_ms 必须在 10..=200 毫秒".into(),
        ));
    }
    let bitmap = bitmap_for_text(text)?;
    let col_samples = (options.char_ms * 0.001 * sample_rate as f32).round().max(16.0) as usize;
    let offset_samples = (options.offset_secs.max(0.0) * sample_rate as f32) as usize;
    let frames_available = audio.frame_count();
    let needed_frames = offset_samples + bitmap.width * col_samples + options.fft_size;
    if needed_frames > frames_available {
        return Err(StegError::InvalidParameter(format!(
            "音频太短：文字约需 {:.2} 秒，当前仅 {:.2} 秒；请加长载体或缩短文字",
            needed_frames as f32 / sample_rate as f32,
            frames_available as f32 / sample_rate as f32
        )));
    }

    let fft_size = options.fft_size;
    let hop = options.hop.clamp(1, fft_size);
    let art_len = needed_frames + fft_size + hop;
    let mut art = vec![0.0f32; art_len];
    let mut norm = vec![0.0f32; art_len];
    let window: Vec<f32> = (0..fft_size)
        .map(|index| 0.5 - 0.5 * (2.0 * PI * index as f32 / fft_size as f32).cos())
        .collect();
    let mut planner = FftPlanner::<f32>::new();
    let inverse = planner.plan_fft_inverse(fft_size);
    let frame_count = art_len / hop + 1;
    let mut spectrum = vec![Complex::new(0.0f32, 0.0f32); fft_size];
    for frame in 0..frame_count {
        let start = frame * hop;
        let center = start + fft_size / 2;
        if center < offset_samples {
            continue;
        }
        let column = (center - offset_samples) / col_samples;
        if column >= bitmap.width {
            continue;
        }
        spectrum.fill(Complex::new(0.0, 0.0));
        for row in 0..FONT_HEIGHT {
            if !bitmap.get(row, column) {
                continue;
            }
            let frequency = row_frequency(row, options);
            let bin = frequency_to_bin(frequency, fft_size, sample_rate);
            // 关键：按全局采样位置设置相位，避免每帧相位归零造成重叠相加抵消。
            let phase = 2.0 * PI * frequency * start as f32 / sample_rate as f32;
            let value = Complex::from_polar(1.0, phase);
            spectrum[bin] = value;
            if bin != 0 && bin < fft_size / 2 {
                spectrum[fft_size - bin] = value.conj();
            }
        }
        inverse.process(&mut spectrum);
        for index in 0..fft_size {
            if start + index >= art_len {
                break;
            }
            let value = spectrum[index].re / fft_size as f32 * window[index];
            art[start + index] += value;
            norm[start + index] += window[index];
        }
    }
    let mut peak = 0.0f32;
    for index in 0..art_len {
        if norm[index] > 1e-5 {
            art[index] /= norm[index];
        }
        peak = peak.max(art[index].abs());
    }
    if peak <= 1e-9 {
        return Err(StegError::Other("频谱图信号生成失败".into()));
    }
    let scale = options.amplitude.clamp(0.01, 0.5) / peak;
    let channels = audio.channels.max(1) as usize;
    for (frame, value) in art.iter().enumerate().take(frames_available.min(art_len)) {
        let add = value * scale;
        for channel in 0..channels {
            let index = frame * channels + channel;
            let mixed = (audio.samples[index] as f32 / 32768.0 + add).clamp(-1.0, 1.0);
            audio.samples[index] = (mixed * 32767.0).round() as i16;
        }
    }
    Ok(())
}

/// 从音频语谱图中解码 16×16 点阵文字（无需教师答案）。
pub fn extract_text(audio: &AudioData, options: &SpectrogramArtOptions) -> Result<String> {
    if options.band_high_hz >= audio.sample_rate as f32 / 2.0 {
        return Err(StegError::InvalidParameter(
            "解码频段超出采样率范围".into(),
        ));
    }
    let mono = audio.mono_f32();
    let decode_hop = 32.min(options.fft_size);
    let spectrogram = Spectrogram::compute(
        &mono,
        audio.sample_rate,
        options.fft_size,
        decode_hop,
    );
    let col_samples = (options.char_ms * 0.001 * audio.sample_rate as f32).round().max(16.0) as usize;
    let offset_samples = (options.offset_secs.max(0.0) * audio.sample_rate as f32) as usize;
    let available = audio.frame_count().saturating_sub(offset_samples + options.fft_size);
    let max_columns = (available / col_samples).clamp(ADVANCE, 480);
    let mut values = vec![vec![0.0f32; FONT_HEIGHT]; max_columns];
    for (column, row_values) in values.iter_mut().enumerate() {
        let cell_start = offset_samples + column * col_samples;
        let low = cell_start + (col_samples as f32 * 0.22) as usize;
        let high = cell_start + (col_samples as f32 * 0.78) as usize;
        for (row, value) in row_values.iter_mut().enumerate() {
            let frequency = row_frequency(row, options);
            let bin = frequency_to_bin(frequency, options.fft_size, audio.sample_rate);
            let mut sum = 0.0f32;
            let mut count = 0usize;
            for frame in 0..spectrogram.width {
                let center = (frame * decode_hop + options.fft_size / 2) as f32;
                if center < low as f32 || center > high as f32 {
                    continue;
                }
                for offset in -1i32..=1 {
                    let actual = bin as i32 + offset;
                    if actual >= 0 {
                        sum += spectrogram.magnitude(frame, actual as usize);
                        count += 1;
                    }
                }
            }
            if count > 0 {
                *value = sum / count as f32;
            }
        }
    }
    let max_value = values
        .iter()
        .flat_map(|row| row.iter())
        .fold(0.0f32, |left, right| left.max(*right));
    if max_value <= 1e-7 {
        return Err(StegError::NoPayload);
    }
    let threshold = max_value * 0.08;
    let cells: Vec<Vec<bool>> = values
        .iter()
        .map(|row| row.iter().map(|value| *value > threshold).collect())
        .collect();

    let mut output = String::new();
    let mut empty_streak = 0usize;
    for group in 0..(max_columns / ADVANCE) {
        let start = group * ADVANCE;
        let any = (0..GLYPH_WIDTH).any(|column| {
            cells[start + column]
                .iter()
                .take(FONT_HEIGHT)
                .any(|value| *value)
        });
        if !any {
            empty_streak += 1;
            if !output.is_empty() {
                output.push(' ');
            }
            if empty_streak >= 2 {
                break;
            }
            continue;
        }
        empty_streak = 0;
        let mut best = ('?', usize::MAX);
        for candidate in candidates() {
            let rows = glyph_rows(candidate).expect("候选字符均在字库内");
            let mut distance = 0usize;
            for row in 0..FONT_HEIGHT {
                for column in 0..GLYPH_WIDTH {
                    let source_column = column / 2;
                    let expected = (rows[row] >> (7 - source_column)) & 1 == 1;
                    let actual = cells[start + column][row];
                    if expected != actual {
                        distance += 1;
                    }
                }
            }
            if distance < best.1 {
                best = (candidate, distance);
            }
        }
        if best.1 > 48 {
            output.push('?');
        } else {
            output.push(best.0);
        }
    }
    let output = output.trim_end().to_string();
    if output.is_empty() || output.chars().all(|character| character == '?') {
        Err(StegError::NoPayload)
    } else {
        Ok(output)
    }
}

fn inferno(t: f32) -> [u8; 3] {
    const STOPS: &[(f32, [u8; 3])] = &[
        (0.00, [0, 0, 4]),
        (0.15, [22, 11, 57]),
        (0.30, [66, 10, 104]),
        (0.45, [106, 23, 110]),
        (0.60, [147, 38, 103]),
        (0.75, [188, 55, 84]),
        (0.90, [221, 81, 58]),
        (1.00, [252, 255, 164]),
    ];
    let value = t.clamp(0.0, 1.0);
    for pair in STOPS.windows(2) {
        let (left_t, left_color) = pair[0];
        let (right_t, right_color) = pair[1];
        if value >= left_t && value <= right_t {
            let local = (value - left_t) / (right_t - left_t);
            let mut color = [0u8; 3];
            for channel in 0..3 {
                color[channel] = (left_color[channel] as f32
                    + (right_color[channel] as f32 - left_color[channel] as f32) * local)
                    .round()
                    .clamp(0.0, 255.0) as u8;
            }
            return color;
        }
    }
    [252, 255, 164]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audio_steg::synthetic_audio;

    #[test]
    fn spectrogram_has_dimensions_and_pixels() {
        let audio = synthetic_audio(0.5, 44100, 1);
        let spectrogram = Spectrogram::compute(&audio.mono_f32(), 44100, 512, 128);
        assert!(spectrogram.width > 10);
        assert_eq!(spectrogram.height, 256);
        let image = spectrogram.render_rgb(0.0, 20_000.0);
        assert_eq!(image.width() as usize, spectrogram.width);
        assert!(image.pixels().any(|pixel| pixel.0 != [0, 0, 0]));
    }

    #[test]
    fn point_font_roundtrip_renders_expected_columns() {
        let bitmap = bitmap_for_text("STEG{1}").unwrap();
        assert_eq!(bitmap.width, 7 * ADVANCE);
        assert!(bitmap.get(2, 5));
    }

    #[test]
    fn spectrogram_text_embed_and_decode() {
        let mut audio = synthetic_audio(5.5, 44100, 1);
        let options = SpectrogramArtOptions {
            offset_secs: 0.2,
            amplitude: 0.18,
            ..Default::default()
        };
        embed_text(&mut audio, "STEG{TEST}", &options).unwrap();
        let decoded = extract_text(&audio, &options).unwrap();
        assert_eq!(decoded, "STEG{TEST}");
    }

    #[test]
    fn unsupported_character_is_rejected() {
        let mut audio = synthetic_audio(1.0, 44100, 1);
        assert!(embed_text(&mut audio, "中文", &SpectrogramArtOptions::default()).is_err());
    }
}
