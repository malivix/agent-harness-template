//! A list of UTF-8 fields from a dated package record.
use super::{ByteReader, ByteWriter, CodecFault};

/// Encodes the number of fields and each length-prefixed value.
///
/// # Errors
///
/// [`CodecFault::TooLong`] for a field or count that does not fit.
pub fn encode(values: &[String]) -> Result<Vec<u8>, CodecFault> {
    let mut out = ByteWriter::default();
    out.count(values.len())?;
    for value in values {
        out.short_text(value.as_bytes())?;
    }
    Ok(out.into_bytes())
}

/// Reads exactly one record, including empty fields.
///
/// # Errors
///
/// [`CodecFault::Damaged`] for invalid text, padding or an incomplete record.
pub fn decode(row: &[u8]) -> Result<Vec<String>, CodecFault> {
    let mut input = ByteReader::new(row);
    let count = input.count(2)?;
    let mut fields = Vec::new();
    for _ in 0..count {
        let field =
            std::str::from_utf8(input.short_text()?).map_err(|_encoding| CodecFault::Damaged)?;
        fields.push(field.to_owned());
    }
    input.end()?;
    Ok(fields)
}

#[cfg(test)]
mod tests {
    use super::{CodecFault, decode, encode};
    #[test]
    fn list_values_have_exact_boundaries_and_preserve_order() {
        let values = ["one", "", "水", "one"].map(str::to_owned);
        let mut bytes = encode(&values).unwrap();
        assert_eq!(decode(&bytes).unwrap(), values);
        for at in 0..bytes.len() {
            assert!(matches!(decode(&bytes[..at]), Err(CodecFault::Damaged)));
        }
        bytes.push(0);
        assert!(matches!(decode(&bytes), Err(CodecFault::Damaged)));
        assert_eq!(decode(&encode(&[]).unwrap()).unwrap(), Vec::<String>::new());
    }

    #[test]
    fn refuse_bad_text_unbounded_counts_and_oversize_fields() {
        assert!(matches!(
            decode(&[1, 0, 0, 0, 1, 0, 255]),
            Err(CodecFault::Damaged)
        ));
        assert!(matches!(decode(&[255; 4]), Err(CodecFault::Damaged)));
        assert!(matches!(
            encode(&["x".repeat(65536)]),
            Err(CodecFault::TooLong)
        ));
    }
}
