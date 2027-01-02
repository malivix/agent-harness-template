//! Observed faults in a fixed release cohort and overlap between independent reviews.
use super::{Answers, MeasureId, View, report};
use crate::engine::answer::{Reason, Rests};
use crate::measures::trends::History;
use std::collections::{BTreeMap, HashMap, HashSet};

pub(super) const BEFORE: MeasureId = MeasureId("defect-removal-efficiency");
pub(super) const LEFT: MeasureId = MeasureId("faults-left-estimate");
const SHARE: &str = "before release";

pub(super) fn before(view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Reason> {
    let set = report(view)?
        .release
        .as_ref()
        .filter(|s| {
            s.complete
                && !s.id.trim().is_empty()
                && s.start < s.shipped
                && s.shipped < s.end
                && s.end <= s.through
        })
        .ok_or(Reason::NotRecorded)?;
    let mut first = HashMap::new();
    for (index, (id, release, at, check)) in set.faults.iter().enumerate() {
        view.work().draw(1)?;
        if id.trim().is_empty() || release != &set.id || check.trim().is_empty() {
            return Err(Reason::NotRecorded);
        }
        let next = (*at, index, check);
        let item = first.entry(id.trim()).or_insert(next);
        if item.2 != check {
            return Err(Reason::NotRecorded);
        }
        if *at < item.0 {
            *item = next;
        }
    }
    let past = view.runs()?.past.as_ref().map_err(|why| *why)?;
    let mut caught = 0u32;
    let mut escaped = 0u32;
    let mut order = Vec::new();
    for (at, index, check) in first.into_values() {
        if !(set.start..set.end).contains(&at) {
            continue;
        }
        if at < set.shipped {
            caught += 1;
        } else {
            escaped += 1;
            order.push((index, check));
        }
    }
    if escaped == 0 {
        return Err(Reason::NotRecorded);
    }
    order.sort_unstable_by_key(|(index, _)| *index);
    for (index, check) in order {
        let linked = past.steps.contains_key(check);
        let step = if linked {
            check.as_str()
        } else {
            "see local record"
        };
        out.completed_test(
            BEFORE,
            &format!("escape {} ({step})", index + 1),
            BTreeMap::from([("record", index + 1), ("known_check", usize::from(linked))]),
        );
    }
    let total = caught + escaped;
    let now = f64::from(caught) / f64::from(total);
    out.looked(BEFORE, u64::from(total));
    let series = History::read(BEFORE, view, [SHARE])?;
    let change = series.with_spread(BEFORE, SHARE, 0.0..=1.0, now);
    out.estimate(BEFORE, (SHARE, now), Rests::OnPlace, format!("Found {caught} of {total} faults before release and {escaped} after it. Window [{}, {}), shipped at {}.{change}",set.start,set.end,set.shipped));
    Ok(())
}

fn distinct(ids: &[String]) -> Result<HashSet<&str>, Reason> {
    let mut found = HashSet::new();
    for id in ids {
        if id.trim().is_empty() {
            return Err(Reason::NotRecorded);
        }
        found.insert(id.trim());
    }
    Ok(found)
}

pub(super) fn left(view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Reason> {
    let reviews = report(view)?
        .reviews
        .as_ref()
        .filter(|s| s.complete && s.independent)
        .ok_or(Reason::NotRecorded)?;
    let [(one, tree, a), (two, other, b)] = &reviews.reads;
    if one.trim().is_empty() || two.trim().is_empty() || one.trim() == two.trim() || tree != other {
        return Err(Reason::NotRecorded);
    }
    super::checked(view, tree)?;
    view.work().draw((a.len() + b.len()) as u64)?;
    let a = distinct(a)?;
    let b = distinct(b)?;
    let both = a.intersection(&b).count();
    if both == 0 {
        return Err(Reason::NotRecorded);
    }
    let seen = a.len() + b.len() - both;
    out.looked(LEFT, seen as u64);
    out.completed_test(
        LEFT,
        "reviews",
        BTreeMap::from([
            ("first", a.len()),
            ("second", b.len()),
            ("both", both),
            ("seen", seen),
        ]),
    );
    let number = |n| {
        u32::try_from(n)
            .map(f64::from)
            .map_err(|_size| Reason::TooLarge)
    };
    // Chapman total minus the union, with the common terms cancelled.
    let missed = number(a.len() - both)? * number(b.len() - both)? / number(both + 1)?;
    let advice = if missed >= 1.0 {
        "Consider another review."
    } else {
        "Even zero cannot rule out missed faults."
    };
    out.estimate(LEFT, ("estimated missed", missed), Rests::OnPlace, format!("The two reviews found {seen} distinct faults, {both} in common. Shared blind spots can lower this estimate. {advice}"));
    Ok(())
}
