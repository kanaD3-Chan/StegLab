//! WAV 时域 LSB 隐写（16-bit PCM，最低 1..=2 位）。

use rand::seq::SliceRandom;
use rand::SeedableRng;
use rand_chacha::ChaCha20Rng;

use crate::audio_steg::{snr_db, AudioData};
use crate::bits::{bit_at, BitWriter};
use crate::error::{Result, StegError};
use crate::payload::{self, ExtractedPayload, PayloadOptions};

/// 音频 LSB 参数。
#[derive(Clone, Debug)]
pub struct AudioLsbOptions {
    /// 每个采样写入的最低位数量，1..=2。
    pub bits_per_sample: u8,
    /// `Some(seed)` 时对采样索引做伪随机置乱。
    pub seed: Option<u64>,
    pub payload: PayloadOptions,
}

impl Default for AudioLsbOptions {
    fn default() -> Self {
        Self {
            bits_per_sample: 1,
            seed: None,
            payload: PayloadOptions::default(),
        }
    }
}

impl AudioLsbOptions {
    pub fn capacity_bytes(&self, sample_count: usize) -> usize {
        sample_count * self.bits_per_sample.clamp(1, 2) as usize / 8
    }
}

fn order(sample_count: usize, seed: Option<u64>) -> Vec<usize> {
    match seed {
        Some(seed) => {
            let mut indices: Vec<u32> = (0..sample_count as u32).collect();
            indices.shuffle(&mut ChaCha20Rng::seed_from_u64(seed));
            indices.into_iter().map(|value| value as usize).collect()
        }
        None => (0..sample_count).collect(),
    }
}

/// 嵌入载荷，返回新的音频数据（保留采样率、声道数与 WAV 头语义）。
pub fn embed(audio: &AudioData, data: &[u8], options: &AudioLsbOptions) -> Result<AudioData> {
    if !(1..=2).contains(&options.bits_per_sample) {
        return Err(StegError::InvalidParameter(
            "bits_per_sample 必须在 1..=2 之间".into(),
        ));
    }
    let capacity = options.capacity_bytes(audio.samples.len());
    let encoded = payload::encode(data, &options.payload);
    payload::ensure_capacity(capacity, encoded.len())?;
    let mut output = audio.clone();
    let indices = order(output.samples.len(), options.seed);
    let bits_per_sample = options.bits_per_sample as usize;
    let total_bits = encoded.len() * 8;
    let mut bit_index = 0usize;
    for sample_index in indices {
        if bit_index >= total_bits {
            break;
        }
        let mut sample = output.samples[sample_index] as u16;
        for offset in 0..bits_per_sample {
            if bit_index >= total_bits {
                break;
            }
            let bit = bit_at(&encoded, bit_index).unwrap_or(0);
            if bit == 1 {
                sample |= 1 << offset;
            } else {
                sample &= !(1 << offset);
            }
            bit_index += 1;
        }
        output.samples[sample_index] = sample as i16;
    }
    Ok(output)
}

/// 从音频提取载荷。
pub fn extract(audio: &AudioData, options: &AudioLsbOptions) -> Result<ExtractedPayload> {
    if !(1..=2).contains(&options.bits_per_sample) {
        return Err(StegError::InvalidParameter(
            "bits_per_sample 必须在 1..=2 之间".into(),
        ));
    }
    let capacity = options.capacity_bytes(audio.samples.len());
    if capacity == 0 {
        return Err(StegError::NoPayload);
    }
    let indices = order(audio.samples.len(), options.seed);
    let bits_per_sample = options.bits_per_sample as usize;
    let target_bits = capacity * 8;
    let mut writer = BitWriter::with_capacity_bytes(capacity);
    let mut read = 0usize;
    for sample_index in indices {
        if read >= target_bits {
            break;
        }
        let sample = audio.samples[sample_index] as u16;
        for offset in 0..bits_per_sample {
            if read >= target_bits {
                break;
            }
            writer.push(((sample >> offset) & 1) as u8);
            read += 1;
        }
    }
    payload::decode_with_mode(
        &writer.finish(),
        options.payload.mode,
        options.payload.passphrase.as_deref(),
    )
}

/// 嵌入后 SNR（dB）。
pub fn embed_with_snr(
    audio: &AudioData,
    data: &[u8],
    options: &AudioLsbOptions,
) -> Result<(AudioData, f64)> {
    let output = embed(audio, data, options)?;
    let snr = snr_db(audio, &output)?;
    Ok((output, snr))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audio_steg::synthetic_audio;

    #[test]
    fn audio_lsb_sequential_roundtrip() {
        let audio = synthetic_audio(0.5, 44100, 1);
        let options = AudioLsbOptions {
            bits_per_sample: 1,
            seed: None,
            payload: PayloadOptions::raw(),
        };
        let stego = embed(&audio, b"echo of bits", &options).unwrap();
        assert_eq!(extract(&stego, &options).unwrap().data, b"echo of bits");
        assert!(snr_db(&audio, &stego).unwrap() > 40.0);
    }

    #[test]
    fn audio_lsb_shuffled_encrypted_roundtrip() {
        let audio = synthetic_audio(0.6, 22050, 2);
        let options = AudioLsbOptions {
            bits_per_sample: 2,
            seed: Some(7),
            payload: PayloadOptions::framed_with_passphrase("wave-pass"),
        };
        let stego = embed(&audio, b"STEG{WAV_SHUFFLE}", &options).unwrap();
        let extracted = extract(&stego, &options).unwrap();
        assert_eq!(extracted.data, b"STEG{WAV_SHUFFLE}");
        assert!(extracted.encrypted);
    }

    #[test]
    fn audio_capacity_error() {
        let audio = synthetic_audio(0.1, 8000, 1);
        let options = AudioLsbOptions::default();
        let capacity = options.capacity_bytes(audio.samples.len());
        let data = vec![b'x'; capacity];
        assert!(matches!(
            embed(&audio, &data, &options),
            Err(StegError::Capacity { .. })
        ));
    }
}
