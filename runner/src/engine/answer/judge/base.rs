//! What the merge bases say about one finding or one value.

use super::super::{
    BaseCoverage, BaseMatch, BaseValue, Claim, Finding, Newness, PairKind, Place, Reason, Rests,
};
use super::gaps::SideGaps;

/// The base values after what was not read at each base. A value that the unit left out is
/// unknown and not "absent", because an absent one would make the item new.
pub(super) fn base_values(
    values: Vec<BaseValue>,
    bases: &[SideGaps<'_>],
    place: &Place,
    rests: Rests,
) -> Vec<BaseValue> {
    if bases.is_empty() {
        return vec![BaseValue::Unknown(Reason::NoMergeBase)];
    }
    let missing = std::iter::repeat_with(|| BaseValue::Unknown(Reason::NotReported));
    let values = values.into_iter().chain(missing);
    bases
        .iter()
        .zip(values)
        .map(|(base, value)| weakened(value, base, place, rests))
        .collect()
}

fn weakened(base_value: BaseValue, base: &SideGaps<'_>, place: &Place, rests: Rests) -> BaseValue {
    let SideGaps { side, gaps } = base;
    let reason = || {
        let first = side.gaps().first();
        first.map_or(Reason::PartUnread, |gap| gap.reason)
    };
    match base_value {
        BaseValue::Known { value, .. } if !value.amount.is_defined() => {
            BaseValue::Unknown(Reason::Undefined)
        }
        BaseValue::Known { value, pair, path } => {
            let is_whole = match (rests, &path) {
                (Rests::OnScope, _) => side.is_whole(),
                (Rests::CheckedScope, _) => side.is_read(),
                // The lines of the base differ from those of the head, so each gap of the file
                // counts.
                (Rests::OnPlace, Some(old)) => !gaps.touch(Some(old), None),
                // Nobody said where it came from.
                (Rests::OnPlace, None) if pair == PairKind::Moved => side.gaps().is_empty(),
                (Rests::OnPlace, None) => !gaps.touch(place.path.as_ref(), None),
            };
            let left = if is_whole {
                Some(value)
            } else {
                value.with_part_missing()
            };
            match left {
                Some(rest) => BaseValue::Known {
                    value: rest,
                    pair,
                    path,
                },
                None => BaseValue::Unknown(reason()),
            }
        }
        BaseValue::Absent if !side.is_read() => BaseValue::Unknown(reason()),
        BaseValue::Absent | BaseValue::Unknown(_) => base_value,
    }
}

/// Whether the change brought the finding.
///
/// | At the base | Result |
/// | --- | --- |
/// | it was there, at one merge base or more | old |
/// | it was not there, and the whole scope was read and linked at each merge base | new |
/// | anything else | not known |
///
/// For an absence row "not there" rests on a certain user or on an item that did not exist, and no
/// unclear link can change that. A weighed row has said itself which gap can hide this finding.
pub(super) fn newness(
    (claim, is_weighed): (Claim, bool),
    finding: &Finding,
    bases: &BaseCoverage,
) -> Newness {
    let sides = match bases {
        BaseCoverage::NotNeeded => return Newness::NotAsked,
        BaseCoverage::Unknown(reason) => Err(*reason),
        BaseCoverage::Known(sides) if sides.is_empty() => Err(Reason::NoMergeBase),
        BaseCoverage::Known(sides) => Ok(sides),
    };
    // One look is enough: nothing that was not read takes it away.
    if finding.at_base.contains(&BaseMatch::There) {
        return Newness::Old;
    }
    let open = |reason| Newness::NotKnown(finding.place.gap(reason));
    let sides = match sides {
        Ok(sides) => sides,
        Err(reason) => return open(reason),
    };
    for (index, side) in sides.iter().enumerate() {
        match finding.at_base.get(index) {
            None => return open(Reason::NotReported),
            Some(BaseMatch::NotKnown(gap)) => return Newness::NotKnown(gap.clone()),
            Some(BaseMatch::NotThere) if is_weighed => {}
            // The partner can stand in a file that was not read, or behind a link that leads
            // nowhere.
            Some(BaseMatch::NotThere | BaseMatch::There) => {
                if !side.is_read() {
                    let gap = side.gaps().first().cloned();
                    return gap.map_or_else(|| open(Reason::PartUnread), Newness::NotKnown);
                }
                if claim == Claim::Presence && !side.is_linked() {
                    return open(Reason::UnclearLink);
                }
            }
        }
    }
    Newness::New
}
