//! The `ByteReader` type.

use super::CodecFault;

/// Reads the fields of a row. Numbers are little endian.
#[derive(Clone, Debug)]
pub struct ByteReader<'a> {
    rest: &'a [u8],
}

impl<'a> ByteReader<'a> {
    /// Starts at the first byte of a row.
    #[must_use]
    pub fn new(row: &'a [u8]) -> Self {
        Self { rest: row }
    }

    /// The next `N` bytes.
    ///
    /// # Errors
    ///
    /// [`CodecFault::Damaged`] when fewer are left. All methods here have this one error.
    pub fn fixed<const N: usize>(&mut self) -> Result<[u8; N], CodecFault> {
        let (bytes, rest) = self.rest.split_first_chunk().ok_or(CodecFault::Damaged)?;
        self.rest = rest;
        Ok(*bytes)
    }

    /// A number of one byte.
    ///
    /// # Errors
    ///
    /// As [`ByteReader::fixed`].
    pub fn u8(&mut self) -> Result<u8, CodecFault> {
        self.fixed().map(u8::from_le_bytes)
    }

    /// A number of four bytes.
    ///
    /// # Errors
    ///
    /// As [`ByteReader::fixed`].
    pub fn u32(&mut self) -> Result<u32, CodecFault> {
        self.fixed().map(u32::from_le_bytes)
    }

    /// A number of eight bytes.
    ///
    /// # Errors
    ///
    /// As [`ByteReader::fixed`].
    pub fn u64(&mut self) -> Result<u64, CodecFault> {
        self.fixed().map(u64::from_le_bytes)
    }

    /// A number of eight bytes with a sign.
    ///
    /// # Errors
    ///
    /// As [`ByteReader::fixed`].
    pub fn i64(&mut self) -> Result<i64, CodecFault> {
        self.fixed().map(i64::from_le_bytes)
    }

    /// The length of a list whose items take `least` bytes or more. It is refused when so many
    /// cannot follow, so a list can be given room before it is read.
    ///
    /// # Errors
    ///
    /// As [`ByteReader::fixed`].
    pub fn count(&mut self, least: usize) -> Result<usize, CodecFault> {
        let count = self.u32()? as usize;
        match count.checked_mul(least) {
            Some(bytes) if bytes <= self.rest.len() => Ok(count),
            _ => Err(CodecFault::Damaged),
        }
    }

    /// Bytes with a length of two bytes before them.
    ///
    /// # Errors
    ///
    /// As [`ByteReader::fixed`].
    pub fn short_text(&mut self) -> Result<&'a [u8], CodecFault> {
        let length = self.fixed().map(u16::from_le_bytes)?;
        let split = self.rest.split_at_checked(usize::from(length));
        let (text, rest) = split.ok_or(CodecFault::Damaged)?;
        self.rest = rest;
        Ok(text)
    }

    /// Checks that nothing is left. Every reader of a row ends with it.
    ///
    /// # Errors
    ///
    /// [`CodecFault::Damaged`] when something is left.
    pub fn end(&self) -> Result<(), CodecFault> {
        if self.rest.is_empty() {
            Ok(())
        } else {
            Err(CodecFault::Damaged)
        }
    }
}
