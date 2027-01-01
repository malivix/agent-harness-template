//! Dense vectors give every tuple or candidate exactly one position.
use super::{BAD, Finding, NamedTest, Reason, issue};
use crate::adapters::Observed;
use crate::config::declared::TestCheck;

const LIMIT: usize = 1 << 20;
type Counts = std::collections::BTreeMap<&'static str, usize>;
type Comparison = Result<(Counts, Option<Finding>), Reason>;

pub(super) fn compare(test: &NamedTest, observed: &Observed, bases: usize) -> Comparison {
    match (&test.check, observed) {
        (
            TestCheck::FullSmallDomain {
                pure: true,
                arguments,
                allowed,
            },
            Observed::FullSmallDomain {
                arguments: seen,
                vs_bases,
            },
        ) if arguments == seen && vs_bases.len() == bases => {
            full(test, arguments, allowed, vs_bases)
        }
        (
            TestCheck::BoundedExhaustive { candidates },
            Observed::BoundedExhaustive { current, previous },
        ) if previous.len() == bases => bounded(test, candidates, current, previous),
        _ => Err(Reason::UnclearLink),
    }
}

fn product(types: &[String]) -> Result<usize, Reason> {
    let mut total = 1usize;
    for kind in types {
        let n = match kind.as_str() {
            "bool" => 2,
            "unit" => 1,
            "u8" => 256,
            "u16" => 65536,
            "text" | "string" => return Err(Reason::Undefined),
            _ => kind
                .strip_prefix("enum:")
                .and_then(|n| n.parse::<usize>().ok())
                .ok_or(BAD)?,
        };
        if n == 0 {
            return Err(Reason::NothingShown);
        }
        total = total
            .checked_mul(n)
            .filter(|v| *v <= LIMIT)
            .ok_or(Reason::TooLarge)?;
    }
    Ok(total)
}

fn full(
    test: &NamedTest,
    types: &[String],
    allowed: &[usize],
    comparisons: &[String],
) -> Comparison {
    let size = product(types)?;
    if allowed.windows(2).any(|p| p[0] >= p[1]) || allowed.last().is_some_and(|n| *n >= size) {
        return Err(BAD);
    }
    for side in comparisons {
        if side.len() != size {
            return Err(Reason::ReportCut);
        }
        if !side.bytes().all(|b| matches!(b, b'=' | b'!')) {
            return Err(BAD);
        }
    }
    // Each base supplies a separate reference implementation. A tuple
    // matching one reference may still break another.
    let different = |i: usize| comparisons.iter().any(|s| s.as_bytes()[i] == b'!');
    let mut stated = allowed.iter().copied().peekable();
    let mut changes = (0..size).filter(|i| stated.next_if_eq(i).is_none() && different(*i));
    let counts = |failures| {
        Counts::from([
            ("tested", size),
            ("failures", failures),
            ("references", comparisons.len()),
        ])
    };
    let Some(first) = changes.next() else {
        return Ok((counts(0), None));
    };
    let total = 1 + changes.count();
    Ok((
        counts(total),
        Some(issue(
            test,
            format!(
                "{total} unexpected differences in {size} inputs, first at input {}",
                first + 1
            ),
            comparisons.iter().map(|_| false),
        )),
    ))
}

fn sweep(counts: &[usize], sizes: &[String]) -> Result<usize, Reason> {
    if sizes.is_empty() || sizes.len() > counts.len() {
        return Err(Reason::NothingShown);
    }
    let mut valid = 0;
    for (&n, s) in counts.iter().zip(sizes) {
        if s.len() != n {
            return Err(Reason::ReportCut);
        }
        for b in s.bytes() {
            match b {
                b'+' | b'!' => valid += 1,
                b'-' | b'~' => (),
                _ => return Err(BAD),
            }
        }
    }
    if valid == 0 {
        return Err(Reason::NothingShown);
    }
    Ok(valid)
}

fn bounded(
    test: &NamedTest,
    counts: &[usize],
    current: &[String],
    previous: &[Vec<String>],
) -> Comparison {
    if counts.contains(&0) {
        return Err(BAD);
    }
    let tested = sweep(counts, current)?;
    for side in previous {
        sweep(counts, side)?;
    }
    let bound = current.len() - 1;
    let longest = previous
        .iter()
        .map(Vec::len)
        .max()
        .ok_or(Reason::NoMergeBase)?
        - 1;
    let (mut invalid, mut symmetric, mut failures) = (0, 0, 0);
    let mut first = None;
    let mut fresh = None;
    let prior = |size: usize, i: usize| {
        previous
            .iter()
            .map(move |side| side.get(size).is_some_and(|p| p.as_bytes()[i] == b'!'))
    };
    for (size, s) in current.iter().enumerate() {
        for (i, b) in s.bytes().enumerate() {
            match b {
                b'-' => invalid += 1,
                b'~' => symmetric += 1,
                b'!' => {
                    failures += 1;
                    first.get_or_insert((size, i));
                    if fresh.is_none() && !prior(size, i).any(|old| old) {
                        fresh = Some((size, i));
                    }
                }
                _ => (),
            }
        }
    }
    let summary = Counts::from([
        ("size", bound),
        ("tested", tested),
        ("invalid", invalid),
        ("symmetric", symmetric),
        ("failures", failures),
    ]);
    if fresh.is_none() && bound < longest {
        return Ok((
            summary,
            Some(issue(
                test,
                format!(
                    "{tested} structures tested through size {bound}, previously up to {longest}"
                ),
                previous.iter().map(|_| false),
            )),
        ));
    }
    let finding=fresh.or(first).map(|(size,i)|issue(test,format!("counterexample at size {size}, candidate {} of {}, {tested} tested through size {bound}",i+1,current[size].len()),prior(size,i)));
    Ok((summary, finding))
}
