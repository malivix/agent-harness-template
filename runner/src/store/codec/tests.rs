//! Fields go in and come out, and damage is an error.

use super::{ByteReader, ByteWriter, CodecFault};

fn sample() -> Vec<u8> {
    let mut writer = ByteWriter::default();
    writer.u8(7);
    writer.u32(u32::MAX);
    writer.u64(1 << 40);
    writer.i64(-5);
    writer.fixed(&[1, 2, 3]);
    writer.short_text(b"src/a.rs").unwrap();
    writer.into_bytes()
}

type Fields<'a> = (u8, u32, u64, i64, [u8; 3], &'a [u8]);

fn read(bytes: &[u8]) -> Result<Fields<'_>, CodecFault> {
    let mut reader = ByteReader::new(bytes);
    let fields = (
        reader.u8()?,
        reader.u32()?,
        reader.u64()?,
        reader.i64()?,
        reader.fixed()?,
        reader.short_text()?,
    );
    reader.end()?;
    Ok(fields)
}

#[test]
fn fields_come_out_as_they_went_in() {
    let fields = (7, u32::MAX, 1 << 40, -5, [1, 2, 3], &b"src/a.rs"[..]);
    assert_eq!(read(&sample()), Ok(fields));
}

#[test]
fn every_cut_and_every_extra_byte_is_damage() {
    let bytes = sample();
    for length in 0..bytes.len() {
        assert_eq!(read(&bytes[..length]), Err(CodecFault::Damaged), "{length}");
    }
    let longer = [bytes, vec![0]].concat();
    assert_eq!(read(&longer), Err(CodecFault::Damaged));
}

#[test]
fn a_count_larger_than_the_rest_is_damage() {
    let mut writer = ByteWriter::default();
    writer.u32(u32::MAX);
    writer.u64(0);
    let bytes = writer.into_bytes();
    // Room for 4 billion rows would be asked for before the first one is read.
    assert_eq!(ByteReader::new(&bytes).count(8), Err(CodecFault::Damaged));
    let mut fits = ByteWriter::default();
    fits.u32(2);
    fits.fixed(&[0; 16]);
    assert_eq!(ByteReader::new(&fits.into_bytes()).count(8), Ok(2));
}

#[test]
fn a_long_text_is_refused() {
    let mut writer = ByteWriter::default();
    assert_eq!(
        writer.short_text(&vec![0; 65_536]),
        Err(CodecFault::TooLong)
    );
    assert_eq!(writer.short_text(&vec![0; 65_535]), Ok(()));
}
