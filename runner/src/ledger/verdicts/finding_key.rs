//! The `FindingKey` type.

use serde::{Deserialize, Serialize};

use crate::engine::answer::Finding;
use crate::measures::MeasureId;

/// The name of a finding that stays when lines move: a hash of its row, file, item and text.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct FindingKey(pub String);

impl FindingKey {
    /// The key of `finding`. Its lines do not count.
    #[must_use]
    pub fn new(row: MeasureId, finding: &Finding) -> Self {
        let path = finding.place.path.as_deref();
        let path = path.map_or(&b""[..], |path| path.as_os_str().as_encoded_bytes());
        let name = finding.place.name.as_deref().unwrap_or("");
        let mut bytes = Vec::new();
        for part in [
            row.0.as_bytes(),
            path,
            name.as_bytes(),
            finding.text.as_bytes(),
        ] {
            bytes.extend_from_slice(&(part.len() as u64).to_le_bytes());
            bytes.extend_from_slice(part);
        }
        Self(crate::sha256::hex(&bytes))
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;
    use std::sync::Arc;

    use super::*;
    use crate::engine::answer::{LineRange, Place};

    #[test]
    fn it_stays_when_lines_move_and_differs_for_another_text() {
        let path: Arc<Path> = Arc::from(Path::new("a.rs"));
        let at = |line, text: &str| {
            let place = Place::lines(&path, LineRange::one(line)).named("total");
            FindingKey::new(MeasureId("near-copies"), &Finding::new(place, text))
        };
        assert_eq!(at(1, "a copy"), at(9, "a copy"));
        assert_ne!(at(1, "a copy"), at(1, "two copies"));
    }
}
