//! The optional partition is a declaration in the hashed example file.
use super::Reason;

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Suite {
    pub cases: Vec<[i32; 2]>,
    blocks: Option<serde_json::Value>,
}

#[derive(Debug)]
pub(in crate::adapters::counted_copy) struct Coverage {
    pub used: u32,
    pub total: u32,
    pub note: Option<String>,
}

impl Suite {
    pub(super) fn parse(text: &[u8]) -> Result<Self, Reason> {
        if text.iter().find(|c| !c.is_ascii_whitespace()) == Some(&b'{') {
            serde_json::from_slice(text).map_err(|_error| Reason::UnknownForm)
        } else {
            let cases = serde_json::from_slice(text).map_err(|_error| Reason::UnknownForm)?;
            Ok(Self {
                cases,
                blocks: None,
            })
        }
    }

    pub(super) fn coverage(&mut self) -> Result<Coverage, Reason> {
        let raw = self.blocks.take().ok_or(Reason::NothingDeclared)?;
        let ranges: Vec<[i32; 2]> =
            serde_json::from_value(raw).map_err(|_error| Reason::UnknownForm)?;
        if ranges.is_empty() {
            return Err(Reason::NothingDeclared);
        }
        if ranges.len() > 256 {
            return Err(Reason::TooLarge);
        }
        let mut ordered: Vec<_> = ranges.iter().copied().enumerate().collect();
        ordered.sort_unstable_by_key(|(_, block)| *block);
        let mut last = None;
        for &(_, [lo, hi]) in &ordered {
            if lo > hi || last.is_some_and(|end| end >= lo) {
                return Err(Reason::UnclearLink);
            }
            last = Some(hi);
        }
        let mut marked = vec![false; ranges.len()];
        for &[x, _] in &self.cases {
            let at = ordered.partition_point(|(_, [_, hi])| *hi < x);
            let &(index, [lo, _]) = ordered.get(at).ok_or(Reason::UnclearLink)?;
            if lo > x {
                return Err(Reason::UnclearLink);
            }
            marked[index] = true;
        }
        let missing: Vec<_> = marked
            .iter()
            .enumerate()
            .filter(|&(_, hit)| !*hit)
            .map(|(i, _)| (i + 1).to_string())
            .collect();
        let count = |n| u32::try_from(n).map_err(|_error| Reason::TooLarge);
        let note = (!missing.is_empty()).then(|| {
            format!(
                "Untested ranges by position in the suite: {}.",
                missing.join(", ")
            )
        });
        Ok(Coverage {
            used: count(ranges.len() - missing.len())?,
            total: count(ranges.len())?,
            note,
        })
    }
}
