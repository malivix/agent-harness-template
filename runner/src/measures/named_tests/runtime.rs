//! Compare test observations only for the same operation and boundary.
use super::{BAD, Comparison, Counts, NamedTest, Reason, issue};
use crate::adapters::Observed;
use crate::adapters::named_tests::samples::{
    ContractSample, DeliverySample, EndSample, FailureSample, Terminal,
};
use crate::config::declared::{BuildInput, TestCheck};
use std::collections::BTreeMap;

fn label(value: &str) -> bool {
    BuildInput::valid_step(value)
}

type Sites<'a> = BTreeMap<&'a std::path::Path, &'a crate::engine::facts::ChangedFile>;
pub(super) fn sites<'a>(
    row: super::MeasureId,
    view: &super::View<'a>,
) -> Result<Sites<'a>, Reason> {
    if row.0 != "every-failure-point" {
        return Ok(Sites::new());
    }
    let files = &view.change()?.files;
    view.work().draw(files.len() as u64)?;
    Ok(files
        .iter()
        .map(|file| (file.path.as_ref(), file))
        .collect())
}

fn check_site(source: &str, path: &str, line: u32, changed: &Sites<'_>) -> Result<(), Reason> {
    if source != path || !BuildInput::path(path) || line == 0 {
        return Err(Reason::UnclearLink);
    }
    let file = changed
        .get(std::path::Path::new(path))
        .ok_or(Reason::UnclearLink)?;
    // A missing text uses an open-ended range. It cannot confirm a line.
    let unavailable = |ranges: &[crate::engine::answer::LineRange]| {
        ranges.last().is_some_and(|range| range.last == u32::MAX)
    };
    if unavailable(&file.added)
        || unavailable(&file.removed)
        || !file.touches(crate::engine::answer::LineRange::one(line))
    {
        return Err(Reason::UnclearLink);
    }
    Ok(())
}

pub(super) fn compare(
    test: &NamedTest,
    observed: &Observed,
    bases: usize,
    changed: &Sites<'_>,
) -> Comparison {
    match (&test.check, observed) {
        (
            TestCheck::ContractViolations { label: key, kind },
            Observed::ContractViolations {
                label: seen,
                kind: form,
                current,
                previous,
            },
        ) if previous.len() == bases
            && key == seen
            && kind == form
            && label(key)
            && matches!(kind.as_str(), "pre" | "post" | "invariant") =>
        {
            contract(test, key, kind, current, previous)
        }
        (
            TestCheck::LeaksAtTestEnd {
                runtime,
                suite,
                grace_ms,
            },
            Observed::LeaksAtTestEnd {
                runtime: engine,
                suite: batch,
                grace_ms: window,
                current,
                previous,
            },
        ) if previous.len() == bases
            && suite == batch
            && label(suite)
            && window == grace_ms
            && runtime == engine
            && matches!(runtime.as_str(), "rust" | "go" | "python" | "typescript") =>
        {
            cleanup(test, runtime, *window, current, previous)
        }
        (
            TestCheck::EveryFailurePoint { site, source },
            Observed::EveryFailurePoint {
                site: seen,
                source: path,
                line,
                current,
                previous,
            },
        ) if previous.len() == bases && site == seen && label(site) => {
            check_site(source, path, *line, changed)?;
            failures(test, site, current, previous)
        }
        (
            TestCheck::ConsumerBadDelivery { events, ordered },
            Observed::ConsumerBadDelivery {
                events: seen,
                ordered: order,
                current,
                previous,
            },
        ) if previous.len() == bases
            && events == seen
            && ordered == order
            && events[0] != events[1]
            && events.iter().all(|id| label(id)) =>
        {
            delivery(
                test,
                if *ordered { Order::Exact } else { Order::Any },
                current,
                previous,
            )
        }
        _ => Err(Reason::UnclearLink),
    }
}

fn contract(
    test: &NamedTest,
    key: &str,
    kind: &str,
    now: &ContractSample,
    previous: &[ContractSample],
) -> Comparison {
    for s in std::iter::once(now).chain(previous) {
        if !s.enabled || s.reached == 0 {
            return Err(Reason::NothingShown);
        }
        if s.violations > s.reached {
            return Err(BAD);
        }
    }
    let counts = Counts::from([
        ("reached", now.reached),
        ("violations", now.violations),
        ("assertions", now.assertions),
    ]);
    let found = (now.violations > 0).then(|| {
        issue(
            test,
            format!(
                "{kind} contract {key} failed {} of {} times",
                now.violations, now.reached
            ),
            previous.iter().map(|s| s.violations > 0),
        )
    });
    Ok((counts, found))
}

fn at_end(sample: &EndSample) -> Result<BTreeMap<&str, usize>, Reason> {
    if sample.tests == 0 {
        return Err(Reason::NothingShown);
    }
    if !sample.live.iter().chain(&sample.finished).all(|s| label(s)) {
        return Err(BAD);
    }
    let mut sites = BTreeMap::new();
    for site in &sample.live {
        *sites.entry(site.as_str()).or_default() += 1;
    }
    Ok(sites)
}

fn cleanup(
    test: &NamedTest,
    runtime: &str,
    window: u32,
    now: &EndSample,
    previous: &[EndSample],
) -> Comparison {
    let sites = at_end(now)?;
    let older = previous.iter().map(at_end).collect::<Result<Vec<_>, _>>()?;
    let mut new = 0;
    let mut first = None;
    for (site, n) in sites {
        let prior = older
            .iter()
            .filter_map(|m| m.get(site))
            .copied()
            .max()
            .unwrap_or(0);
        if n > prior {
            new += n - prior;
            first.get_or_insert(site);
        }
    }
    let counts = Counts::from([
        ("tests", now.tests),
        ("live", now.live.len()),
        ("finished", now.finished.len()),
        ("new", new),
    ]);
    let found=first.map(|site|issue(test,
        format!("{runtime} still has {new} new live objects after {window} ms, including work from {site}"),
        previous.iter().map(|_|false)));
    Ok((counts, found))
}

fn survived(attempts: &str) -> Result<(usize, usize), Reason> {
    let points = attempts.strip_suffix('.').ok_or(Reason::ReportCut)?;
    if points.is_empty() {
        return Err(Reason::NothingShown);
    }
    if !points.bytes().all(|b| matches!(b, b'+' | b'!')) {
        return Err(BAD);
    }
    Ok((points.len(), points.bytes().filter(|b| *b == b'+').count()))
}

fn traversal(sample: &FailureSample) -> Result<(usize, usize, usize), Reason> {
    let (n, once) = survived(&sample.once)?;
    let (m, onward) = survived(&sample.onward)?;
    if m != n {
        return Err(Reason::ReportCut);
    }
    Ok((n, once, onward))
}

fn failures(
    test: &NamedTest,
    site: &str,
    now: &FailureSample,
    previous: &[FailureSample],
) -> Comparison {
    let (n, once, onward) = traversal(now)?;
    let mut before = Vec::new();
    for sample in previous {
        let (old, a, b) = traversal(sample)?;
        before.push(a < old || b < old);
    }
    let counts = Counts::from([
        ("points", n),
        ("survived_once", once),
        ("survived_onward", onward),
    ]);
    let found=(once<n||onward<n).then(||issue(test,
        format!("{site} survived {once} of {n} single failures and {onward} of {n} continuing failures"),before.into_iter()));
    Ok((counts, found))
}

#[derive(Clone, Copy)]
enum Order {
    Exact,
    Any,
}
fn effects(item: &Terminal, ordered: Order) -> Result<Vec<&str>, Reason> {
    if !label(&item.state) || !item.effects.iter().all(|s| label(s)) {
        return Err(BAD);
    }
    let mut result: Vec<_> = item.effects.iter().map(String::as_str).collect();
    if matches!(ordered, Order::Any) {
        result.sort_unstable();
    }
    Ok(result)
}

const SCHEDULES: [&str; 4] = ["duplicate", "swapped", "replay", "poison"];
fn mismatches(s: &DeliverySample, ordered: Order) -> Result<[bool; 4], Reason> {
    let clean = effects(&s.clean, ordered)?;
    let mut failed = [false; 4];
    for (item, slot) in [&s.duplicate, &s.swapped, &s.replay, &s.poison]
        .into_iter()
        .zip(&mut failed)
    {
        *slot = effects(item, ordered)? != clean || item.state != s.clean.state;
    }
    Ok(failed)
}

fn delivery(
    test: &NamedTest,
    ordered: Order,
    now: &DeliverySample,
    previous: &[DeliverySample],
) -> Comparison {
    let failed = mismatches(now, ordered)?;
    let prior = previous
        .iter()
        .map(|s| mismatches(s, ordered))
        .collect::<Result<Vec<_>, _>>()?;
    let mut totals = Counts::from([("schedules", failed.len())]);
    let mut first = None;
    let mut fresh = None;
    for (i, key) in SCHEDULES.into_iter().enumerate() {
        totals.insert(key, usize::from(failed[i]));
        if failed[i] {
            first.get_or_insert(i);
            if prior.iter().all(|old| !old[i]) {
                fresh.get_or_insert(i);
            }
        }
    }
    let found = fresh.or(first).map(|i| {
        issue(
            test,
            format!(
                "{} delivery changed the final state or effects",
                SCHEDULES[i]
            ),
            prior.iter().map(|old| old[i]),
        )
    });
    Ok((totals, found))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::{
        answer::LineRange,
        facts::{ChangeStatus, ChangedFile},
    };

    #[test]
    fn unavailable_lines_on_either_side_do_not_prove_a_changed_call() {
        let all = LineRange {
            first: 1,
            last: u32::MAX,
        };
        for (added, removed, line) in [(all, LineRange::one(1), 999), (LineRange::one(1), all, 1)] {
            let file = ChangedFile {
                path: std::sync::Arc::from(std::path::Path::new("source.rs")),
                old_path: None,
                status: ChangeStatus::Modified,
                added: vec![added],
                removed: vec![removed],
            };
            let paths = Sites::from([(file.path.as_ref(), &file)]);
            assert_eq!(
                check_site("source.rs", "source.rs", line, &paths),
                Err(Reason::UnclearLink)
            );
        }
    }
}
