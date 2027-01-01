//! Disable one optional helper at a time for each critical entry that can reach it.
use super::{
    Answers, BTreeMap, BTreeSet, Disable, Finding, Model, OPTIONAL, Place, Reason, View, Work,
};

fn pairs<'a>(model: &Model<'a>, work: &Work) -> Result<BTreeSet<Disable<'a>>, Reason> {
    let mut result = BTreeSet::new();
    for &entry in &model.critical {
        let mut pending = vec![entry];
        let mut seen = BTreeSet::new();
        while let Some(node) = pending.pop() {
            if !seen.insert(node) {
                continue;
            }
            for (&(from, to), call) in model.calls.range((node, "")..) {
                if from != node {
                    break;
                }
                work.draw(1 + (entry.len() + from.len() + to.len()) as u64)?;
                if call.optional {
                    result.insert((entry, from, to));
                }
                pending.push(to);
            }
        }
    }
    Ok(result)
}

pub(super) fn check(
    view: &View<'_>,
    out: &mut Answers<'_>,
    now: &Model<'_>,
    history: &[Model<'_>],
) -> Result<(), Reason> {
    let cases = pairs(now, view.work())?;
    if cases.is_empty() {
        return Err(Reason::NothingDeclared);
    }
    let before = history
        .iter()
        .map(|old| pairs(old, view.work()))
        .collect::<Result<Vec<_>, _>>()?;
    for key in cases {
        let (entry, from, to) = key;
        let name = format!("{entry} via {from} to {to}");
        let place = Place::default().named(&name);
        let Some(failed) = now.blocked.get(&key).and_then(|b| b.failure()) else {
            out.unresolved_item(OPTIONAL, place.gap(Reason::NotReported));
            out.completed_test(OPTIONAL, &name, BTreeMap::from([("unresolved", 1)]));
            continue;
        };
        out.completed_test(
            OPTIONAL,
            &name,
            BTreeMap::from([("tested", 1), ("failed", usize::from(failed))]),
        );
        if failed {
            let earlier = before
                .iter()
                .zip(history)
                .map(|(list, old)| {
                    if list.contains(&key) {
                        old.blocked.get(&key).and_then(|b| b.failure())
                    } else {
                        Some(false)
                    }
                })
                .collect();
            let mut issue = Finding::new(
                place,
                "The critical entry worked normally but failed with this optional helper disabled.",
            );
            issue.at_base = super::super::previous(&issue.place, earlier);
            out.finding(OPTIONAL, issue);
        }
    }
    Ok(())
}
