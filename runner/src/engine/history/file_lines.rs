//! The `FileLines` type.

/// The changed lines of a file as hashes. Equal hashes are only candidates, and their text is
/// compared.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FileLines {
    /// The lines that were added.
    pub added: Vec<u64>,
    /// The lines that were removed.
    pub removed: Vec<u64>,
}

impl FileLines {
    /// The hash of a line, without its line end. It is stored, so it is the same on each machine
    /// and never changes without a new version of the kind.
    ///
    /// Two different lines of equal length that differ in one group of eight bytes never have the
    /// same hash, because each step can be undone.
    #[must_use]
    pub fn hash(line: &[u8]) -> u64 {
        let line = line.strip_suffix(b"\n").unwrap_or(line);
        let line = line.strip_suffix(b"\r").unwrap_or(line);
        let (groups, rest) = line.as_chunks::<8>();
        let mut last = [0; 8];
        last[..rest.len()].copy_from_slice(rest);
        let start = mix(line.len() as u64);
        let all = groups.iter().chain([&last]);
        all.fold(start, |hash, group| mix(hash ^ u64::from_le_bytes(*group)))
    }
}

/// The last steps of `SplitMix64`: each bit of the input changes about half of the output.
fn mix(mut number: u64) -> u64 {
    number = number.wrapping_add(0x9e37_79b9_7f4a_7c15);
    number = (number ^ (number >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    number = (number ^ (number >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    number ^ (number >> 31)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_hash_never_changes_and_leaves_out_the_line_end() {
        assert_eq!(FileLines::hash(b"let a = 1;"), 15_550_752_877_549_862_810);
        assert_eq!(FileLines::hash(b""), 12_035_550_249_420_947_055);
        for end in [&b"let a = 1;\n"[..], b"let a = 1;\r\n"] {
            assert_eq!(FileLines::hash(end), FileLines::hash(b"let a = 1;"));
        }
    }

    #[test]
    fn near_lines_have_other_hashes() {
        let lines = [
            &b""[..],
            b"\0",
            b"\0\0\0\0\0\0\0\0",
            b"a",
            b"a ",
            b" a",
            b"aaaaaaaa",
            b"aaaaaaaa\0",
            b"aaaaaaaab",
            b"baaaaaaaa",
        ];
        let hashes: std::collections::BTreeSet<u64> =
            lines.iter().map(|line| FileLines::hash(line)).collect();
        assert_eq!(hashes.len(), lines.len());
    }
}
