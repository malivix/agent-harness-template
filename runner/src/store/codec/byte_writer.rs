//! The `ByteWriter` type.

use super::CodecFault;

/// Writes the fields of a row. See [`ByteReader`](super::ByteReader).
#[derive(Clone, Debug, Default)]
pub struct ByteWriter {
    bytes: Vec<u8>,
}

impl ByteWriter {
    /// Bytes of a fixed number.
    pub fn fixed(&mut self, bytes: &[u8]) {
        self.bytes.extend_from_slice(bytes);
    }

    /// A number of one byte.
    pub fn u8(&mut self, number: u8) {
        self.bytes.push(number);
    }

    /// A number of four bytes.
    pub fn u32(&mut self, number: u32) {
        self.fixed(&number.to_le_bytes());
    }

    /// A number of eight bytes.
    pub fn u64(&mut self, number: u64) {
        self.fixed(&number.to_le_bytes());
    }

    /// A number of eight bytes with a sign.
    pub fn i64(&mut self, number: i64) {
        self.fixed(&number.to_le_bytes());
    }

    /// The length of a list.
    ///
    /// # Errors
    ///
    /// [`CodecFault::TooLong`] when it does not fit into four bytes.
    pub fn count(&mut self, count: usize) -> Result<(), CodecFault> {
        let Ok(number) = u32::try_from(count) else {
            return Err(CodecFault::TooLong);
        };
        self.u32(number);
        Ok(())
    }

    /// Bytes with their length before them.
    ///
    /// # Errors
    ///
    /// [`CodecFault::TooLong`] above 65,535 bytes.
    pub fn short_text(&mut self, text: &[u8]) -> Result<(), CodecFault> {
        let Ok(length) = u16::try_from(text.len()) else {
            return Err(CodecFault::TooLong);
        };
        self.fixed(&length.to_le_bytes());
        self.fixed(text);
        Ok(())
    }

    /// The row.
    #[must_use]
    pub fn into_bytes(self) -> Vec<u8> {
        self.bytes
    }
}
