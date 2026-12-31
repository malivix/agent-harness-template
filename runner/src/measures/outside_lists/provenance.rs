//! Count the verified share separately from each build checklist level.
use super::{
    Amount, Answers, BaseValue, MeasureId, NAME, Place, Reason, Rests, Sides, Value, View,
};
use crate::adapters::{ProofStatus as Status, ReleaseProof};
use crate::config::declared::Declared;
use std::collections::{BTreeMap, BTreeSet};
#[cfg(test)]
mod tests;
pub(super) const ROW: MeasureId = MeasureId("slsa-level");

fn labels(bases: &[Declared]) -> Result<BTreeSet<&str>, Reason> {
    let mut previous = None;
    for base in bases {
        let keys = &base.release_artifacts;
        if keys.is_empty() {
            return Err(Reason::NothingDeclared);
        }
        if keys.len() > 8192 {
            return Err(Reason::TooLarge);
        }
        let mut names = BTreeSet::new();
        for name in keys {
            if name.is_empty()
                || name.len() > 128
                || !name.as_bytes()[0].is_ascii_alphanumeric()
                || !name
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"._+-".contains(&b))
                || !names.insert(name.as_str())
            {
                return Err(Reason::UnknownForm);
            }
        }
        if previous.as_ref().is_some_and(|earlier| earlier != &names) {
            return Err(Reason::UnclearLink);
        }
        previous = Some(names);
    }
    previous.ok_or(Reason::NoMergeBase)
}
fn level(out: &mut Answers<'_>, name: &str, n: u8, before: &[Status]) {
    let place = Place::project().named(name);
    let bases = before
        .iter()
        .map(|status| match status {
            Status::Verified(value) => BaseValue::same(Value::count(u64::from(*value))),
            Status::Legacy | Status::Rejected => BaseValue::Absent,
        })
        .collect();
    if before
        .iter()
        .any(|status| !matches!(status, Status::Verified(_)))
    {
        out.informational(ROW, &place);
    }
    out.explain(
        ROW,
        &place,
        format!("verified release, declared build checklist level {n}"),
    );
    out.value(
        ROW,
        place,
        Sides {
            head: Value::count(u64::from(n)),
            bases,
        },
        Rests::OnPlace,
    );
}
fn fraction(count: u32, total: u32) -> Value {
    Value::exact(Amount::Number(f64::from(count) / f64::from(total)))
}
fn show(out: &mut Answers<'_>, items: BTreeMap<String, ReleaseProof>) -> Result<(), Reason> {
    let total = u32::try_from(items.len()).map_err(|_range| Reason::TooLarge)?;
    let count = items
        .values()
        .next()
        .ok_or(Reason::NothingDeclared)?
        .earlier
        .len();
    let mut previous = vec![Some(0_u32); count];
    let mut verified = 0;
    let mut notes = vec![String::new()];
    for (name, proof) in items {
        out.looked(ROW, 1);
        for (sum, status) in previous.iter_mut().zip(&proof.earlier) {
            match status {
                Status::Legacy => *sum = None,
                Status::Verified(_) => *sum = sum.map(|old| old + 1),
                Status::Rejected => {}
            }
        }
        if proof.earlier.contains(&Status::Legacy) {
            notes.push(format!("predates attestations {name}"));
        }
        if proof.earlier.contains(&Status::Rejected) {
            notes.push(format!("earlier release unverified for {name}"));
        }
        if let Status::Verified(n) = proof.now {
            verified += 1;
            level(out, &name, n, &proof.earlier);
        } else {
            notes.push(format!("unverified {name}"));
        }
    }
    let place = Place::project().named("verified share");
    let bases = previous
        .into_iter()
        .map(|sum| sum.map_or(BaseValue::Absent, |n| BaseValue::same(fraction(n, total))))
        .collect();
    notes[0] = format!("verified {verified} of {total} release artifacts");
    out.minimum(ROW, &place, 1.);
    out.explain(ROW, &place, notes.join(", "));
    out.value(
        ROW,
        place,
        Sides {
            head: fraction(verified, total),
            bases,
        },
        Rests::OnPlace,
    );
    Ok(())
}
pub(super) fn answer(view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Reason> {
    let evidence = view.evidence(NAME.0)?;
    out.looked(ROW, 0);
    let bases = view.base_declared()?;
    let expected = labels(bases)?;
    let today = crate::clock::utc_time(crate::clock::now());
    let live = if evidence.tree.is_empty() {
        None
    } else {
        let change = view.change()?;
        let ids = change.bases.as_deref().map_err(|reason| *reason)?;
        if ids.len() != bases.len() {
            return Err(Reason::NoBaseReport);
        }
        Some((
            change.head.as_deref().ok_or(Reason::OtherTree)?,
            ids,
            &today[..10],
        ))
    };
    let mut records = crate::measures::package_records::read(
        evidence,
        ROW,
        &["release".into()],
        Reason::ItemLeftOut,
        |_, fact| ReleaseProof::read(fact, live),
    )?;
    let items = records.remove("release").ok_or(Reason::ItemLeftOut)??;
    if items.keys().map(String::as_str).ne(expected) {
        return Err(Reason::ItemLeftOut);
    }
    for proof in items.values() {
        if proof.earlier.len() != bases.len() {
            return Err(Reason::NoBaseReport);
        }
        view.work()
            .draw(1 + u64::try_from(proof.earlier.len()).map_err(|_range| Reason::TooLarge)?)?;
    }
    show(out, items)
}
