//! 位流读写辅助。所有隐写算法共用同一套“MSB 优先”的字节到位流约定。

/// 读取字节切片中的第 `bit_index` 位（MSB 优先）。
#[inline]
pub(crate) fn bit_at(data: &[u8], bit_index: usize) -> Option<u8> {
    if bit_index >= data.len() * 8 {
        return None;
    }
    Some((data[bit_index / 8] >> (7 - (bit_index % 8))) & 1)
}

/// 顺序位流写入器（MSB 优先）。
pub(crate) struct BitWriter {
    data: Vec<u8>,
    bit_len: usize,
}

impl BitWriter {
    pub(crate) fn with_capacity_bytes(bytes: usize) -> Self {
        Self {
            data: Vec::with_capacity(bytes),
            bit_len: 0,
        }
    }

    #[inline]
    pub(crate) fn push(&mut self, bit: u8) {
        if self.bit_len.is_multiple_of(8) {
            self.data.push(0);
        }
        if bit & 1 == 1 {
            let shift = 7 - (self.bit_len % 8);
            *self.data.last_mut().expect("刚刚 push 过字节") |= 1 << shift;
        }
        self.bit_len += 1;
    }

    pub(crate) fn finish(self) -> Vec<u8> {
        self.data
    }
}

/// 把字节切片展开为 MSB 优先位流。
#[cfg(test)]
pub(crate) fn bytes_to_bits(bytes: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(bytes.len() * 8);
    for byte in bytes {
        for shift in (0..8).rev() {
            out.push((byte >> shift) & 1);
        }
    }
    out
}

/// 把位流按 MSB 优先打包为字节，末尾不足 8 位补 0。
#[cfg(test)]
pub(crate) fn bits_to_bytes(bits: &[u8]) -> Vec<u8> {
    let mut writer = BitWriter::with_capacity_bytes(bits.len().div_ceil(8));
    for bit in bits {
        writer.push(*bit);
    }
    writer.finish()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bit_roundtrip() {
        let data = b"STEG lab \x00\xff data";
        let bits = bytes_to_bits(data);
        assert_eq!(bits.len(), data.len() * 8);
        assert_eq!(bits_to_bytes(&bits), data);
    }
}
