//! An integer comparison can change truth only at its literal and the
//! next integer. Visit one representative of every constant interval.
use super::{
    KeptFunction, NodeKind, Reason, Report, Test, literal, position, relation, single, suite,
};
use std::collections::BTreeSet;

#[derive(Debug)]
pub(in crate::adapters::counted_copy) struct Ledger {
    pub count: u32,
    pub note: String,
}

fn initializer(function: &KeptFunction, at: u32, next: u32) -> Result<i32, Reason> {
    use crate::engine::facts::SourceLanguage::{Go, Rust, TypeScript};
    let tokens = &function.tokens;
    let word = |i: u32| tokens.text(i, &function.text);
    let first = match (function.language, word(at + 1), word(at + 2), word(at + 3)) {
        (_, b"=" | b":=", _, _) => at + 2,
        (Rust, b":", b"i32", b"=") | (TypeScript, b":", b"number", b"=") => at + 4,
        (Go, b"int", b"=", _) => at + 3,
        _ => return Err(Reason::UnknownForm),
    };
    let end = first + if word(first) == b"-" { 2 } else { 1 };
    if function.language == TypeScript
        && end == next
        && word(next) == b"if"
        && tokens.line_of(tokens.start[next as usize])
            > tokens.line_of(tokens.start[(end - 1) as usize])
    {
        return super::integer(&(first..end).map(word).collect::<Vec<_>>());
    }
    literal(function, first)
}

fn series(function: &KeptFunction) -> Result<Vec<Test<'_>>, Reason> {
    use NodeKind::{Assign, Block, Condition, Define, Function, If, Return, Statement};
    let nodes = &function.nodes;
    let kinds: Vec<_> = nodes.iter().take(36).map(|n| n.kind).collect();
    let [Function, Block, Statement, Define, steps @ .., Return] = kinds.as_slice() else {
        return Err(Reason::UnknownForm);
    };
    if steps.len() > 30 || nodes.len() > 35 {
        return Err(Reason::TooLarge);
    }
    if steps.is_empty() || !steps.len().is_multiple_of(5) {
        return Err(Reason::UnknownForm);
    }
    let word = |i: u32| function.tokens.text(i, &function.text);
    let at = nodes[3].token;
    let local = word(at);
    let [param] = *function.parameters else {
        return Err(Reason::UnknownForm);
    };
    let last = nodes[nodes.len() - 1].token;
    if function.tokens.value[at as usize] == param.number()
        || word(last + 1) != local
        || !matches!(word(last + 2), b"" | b"\n" | b"}" | b";" | b"\r\n")
    {
        return Err(Reason::UnknownForm);
    }
    let initial = initializer(function, at, nodes[4].token)?;
    let mut tests = Vec::new();
    for (i, step) in steps.as_chunks::<5>().0.iter().copied().enumerate() {
        let start = 4 + 5 * i;
        let set = nodes[start + 4].token;
        if step != [If, Condition, Block, Statement, Assign]
            || word(set) != local
            || word(set + 1) != b"="
        {
            return Err(Reason::UnknownForm);
        }
        let value = literal(function, set + 2)?;
        tests.push(relation(function, start, [value, initial])?);
    }
    Ok(tests)
}

fn route(tests: &[Test<'_>], x: i32) -> Result<String, Reason> {
    tests
        .iter()
        .map(|test| Ok(if test.takes(x)? { 'T' } else { 'F' }))
        .collect()
}

fn feasible(tests: &[Test<'_>]) -> Result<BTreeSet<String>, Reason> {
    let mut paths = BTreeSet::from([route(tests, i32::MIN)?]);
    for test in tests {
        paths.insert(route(tests, test.value)?);
        if let Some(after) = test.value.checked_add(1) {
            paths.insert(route(tests, after)?);
        }
    }
    Ok(paths)
}

fn sequence(tests: &[Test<'_>], path: &str) -> (Vec<usize>, i32) {
    let mut steps = vec![0];
    let mut value = tests[0].returns[1];
    for (i, (test, side)) in tests.iter().zip(path.bytes()).enumerate() {
        let pos = 1 + 3 * i;
        if side == b'T' {
            steps.extend([pos, pos + 2]);
            value = test.returns[0];
        } else {
            steps.push(pos + 1);
        }
    }
    steps.push(1 + 3 * tests.len());
    (steps, value)
}

pub(in crate::adapters::counted_copy::trace) fn read(
    report: &Report,
    function: &KeptFunction,
    suite: &[u8],
    walks: &[Vec<usize>],
) -> Result<Ledger, Reason> {
    if suite.len() > 65536 || walks.len() > 256 {
        return Err(Reason::TooLarge);
    }
    let (tests, series) = match report.comparison_suite.as_deref() {
        Some("integer-pairs-v1") => (vec![single(function)?], false),
        Some("integer-series-v1") => (series(function)?, true),
        _ => return Err(Reason::NotReported),
    };
    let cases = suite::Suite::parse(suite)?.cases;
    if cases.len() != walks.len() || cases.len() != report.original.tests.len() {
        return Err(Reason::ReportCut);
    }
    let mut open = feasible(&tests)?;
    let impossible = (1usize << tests.len()) - open.len();
    for (i, [x, expected]) in cases.into_iter().enumerate() {
        let call = position(report, i, expected)?;
        let key = route(&tests, x)?;
        let (steps, result) = if series {
            sequence(&tests, &key)
        } else if key == "T" {
            (vec![0, 1, 3], tests[0].returns[0])
        } else {
            (vec![0, 2, 4], tests[0].returns[1])
        };
        if steps != walks[call] || result != expected {
            return Err(Reason::ToolFailed);
        }
        open.remove(&key);
    }
    let count = u32::try_from(open.len()).map_err(|_error| Reason::TooLarge)?;
    let names = open.into_iter().collect::<Vec<_>>().join(", ");
    Ok(Ledger {
        count,
        note: format!(
            "Untested routes in decision order are {names}. Impossible routes excluded: {impossible}."
        ),
    })
}

#[test]
fn interval_representatives_agree_with_every_nearby_integer() {
    let ops = [b"<".as_slice(), b">", b"<=", b">=", b"==", b"!="];
    for a in -3..=3 {
        for b in -3..=3 {
            for op in ops {
                for other in ops {
                    let tests = [
                        Test {
                            line: 1,
                            op,
                            value: a,
                            reversed: false,
                            returns: [1, 0],
                        },
                        Test {
                            line: 2,
                            op: other,
                            value: b,
                            reversed: true,
                            returns: [2, 0],
                        },
                    ];
                    let expected: BTreeSet<_> =
                        (-4..=4).map(|x| route(&tests, x).unwrap()).collect();
                    assert_eq!(feasible(&tests).unwrap(), expected);
                }
            }
        }
    }
}
