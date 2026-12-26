//! Little-endian primitives for the chunk payload.

use crate::FormatError;

#[derive(Default)]
pub struct Writer {
    pub bytes: Vec<u8>,
}

impl Writer {
    pub fn u8(&mut self, v: u8) {
        self.bytes.push(v);
    }
    pub fn u16(&mut self, v: u16) {
        self.bytes.extend(v.to_le_bytes());
    }
    pub fn i16(&mut self, v: i16) {
        self.bytes.extend(v.to_le_bytes());
    }
    pub fn u32(&mut self, v: u32) {
        self.bytes.extend(v.to_le_bytes());
    }
    pub fn i32(&mut self, v: i32) {
        self.bytes.extend(v.to_le_bytes());
    }
    pub fn u64(&mut self, v: u64) {
        self.bytes.extend(v.to_le_bytes());
    }
    pub fn f32(&mut self, v: f32) {
        self.bytes.extend(v.to_le_bytes());
    }
    pub fn raw(&mut self, v: &[u8]) {
        self.bytes.extend(v);
    }
    pub fn len(&mut self, v: usize) {
        self.u32(u32::try_from(v).expect("section too long"));
    }

    pub fn text(&mut self, v: &str) {
        self.len(v.len());
        self.raw(v.as_bytes());
    }

    /// Zigzag LEB128. Small magnitudes take one byte.
    pub fn var(&mut self, v: i32) {
        let mut z = ((v << 1) ^ (v >> 31)) as u32;
        while z >= 0x80 {
            self.u8(z as u8 | 0x80);
            z >>= 7;
        }
        self.u8(z as u8);
    }

    /// Four-byte tag, length, then the body written by `f`.
    pub fn section(&mut self, tag: &[u8; 4], f: impl FnOnce(&mut Self)) {
        self.raw(tag);
        let at = self.bytes.len();
        self.u32(0);
        f(self);
        let len = (self.bytes.len() - at - 4) as u32;
        self.bytes[at..at + 4].copy_from_slice(&len.to_le_bytes());
    }
}

pub struct Reader<'a> {
    bytes: &'a [u8],
}

type Result<T> = std::result::Result<T, FormatError>;

impl<'a> Reader<'a> {
    pub fn new(bytes: &'a [u8]) -> Self {
        Self { bytes }
    }

    pub fn is_empty(&self) -> bool {
        self.bytes.is_empty()
    }

    pub fn raw(&mut self, n: usize) -> Result<&'a [u8]> {
        if n > self.bytes.len() {
            return Err(FormatError::Truncated);
        }
        let (head, tail) = self.bytes.split_at(n);
        self.bytes = tail;
        Ok(head)
    }

    fn array<const N: usize>(&mut self) -> Result<[u8; N]> {
        Ok(self.raw(N)?.try_into().expect("length checked"))
    }

    pub fn u8(&mut self) -> Result<u8> {
        Ok(self.raw(1)?[0])
    }
    pub fn u16(&mut self) -> Result<u16> {
        Ok(u16::from_le_bytes(self.array()?))
    }
    pub fn i16(&mut self) -> Result<i16> {
        Ok(i16::from_le_bytes(self.array()?))
    }
    pub fn u32(&mut self) -> Result<u32> {
        Ok(u32::from_le_bytes(self.array()?))
    }
    pub fn i32(&mut self) -> Result<i32> {
        Ok(i32::from_le_bytes(self.array()?))
    }
    pub fn u64(&mut self) -> Result<u64> {
        Ok(u64::from_le_bytes(self.array()?))
    }
    pub fn f32(&mut self) -> Result<f32> {
        Ok(f32::from_le_bytes(self.array()?))
    }

    /// Element count, rejected when the remaining bytes cannot hold that many.
    pub fn len(&mut self, min_item_bytes: usize) -> Result<usize> {
        let n = self.u32()? as usize;
        if n.saturating_mul(min_item_bytes) > self.bytes.len() {
            return Err(FormatError::Truncated);
        }
        Ok(n)
    }

    pub fn text(&mut self) -> Result<String> {
        let n = self.len(1)?;
        let bytes = self.raw(n)?.to_vec();
        String::from_utf8(bytes).map_err(|_| FormatError::Invalid("text"))
    }

    pub fn var(&mut self) -> Result<i32> {
        let mut z = 0u32;
        for shift in (0..35).step_by(7) {
            let b = self.u8()?;
            z |= u32::from(b & 0x7f).checked_shl(shift).unwrap_or(0);
            if b & 0x80 == 0 {
                return Ok((z >> 1) as i32 ^ -((z & 1) as i32));
            }
        }
        Err(FormatError::Invalid("varint"))
    }

    pub fn section(&mut self) -> Result<([u8; 4], Reader<'a>)> {
        let tag = self.array()?;
        let len = self.u32()? as usize;
        Ok((tag, Reader::new(self.raw(len)?)))
    }
}
