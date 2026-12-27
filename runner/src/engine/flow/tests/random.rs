//! Random functions of all languages against the slow version.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use super::super::super::facts::{FactSet, KeptFunction, SourceLanguage};
use super::super::super::{DefUse, Work, def_use, flow};
use super::super::{Act, FlowGraph, Layout, lower};
use super::program::{Maker, NAMES, Place, Printer};
use super::slow::{PARAMETER, Seen, run};
use super::source::functions;
use crate::fixture::Random;

/// How many functions of each language every run of the tests reads.
const FEW: u64 = 2_500;
/// The same for the full proof: 100,000 in all four languages.
const ALL: u64 = 25_000;

struct Case {
    text: String,
    function: KeptFunction,
    /// The place at each token.
    places: HashMap<u32, Place>,
    seen: Seen,
}

fn case(language: SourceLanguage, seed: u64) -> Case {
    let mut random = Random::new(seed);
    let body = Maker::new(&mut random, language).function();
    let printed = Printer::print(language, &body);
    let function = functions(language, &printed.text).swap_remove(0);
    let own = std::str::from_utf8(&function.text).unwrap();
    let start = printed.text.find(own).unwrap();
    let at: HashMap<usize, Place> = printed
        .places
        .iter()
        .map(|&(place, offset)| (offset - start, place))
        .collect();
    let tokens = (0..).zip(&function.tokens.start);
    let places = tokens
        .filter_map(|(token, &offset)| Some((token, *at.get(&(offset as usize))?)))
        .collect();
    Case {
        places,
        seen: run(language, &body),
        text: printed.text,
        function,
    }
}

fn check(language: SourceLanguage, count: u64) {
    for seed in 0..count {
        let own = case(language, seed);
        let work = Work::new(10_000_000, None, FactSet::default());
        let graph = flow(&own.function, &work).unwrap();
        let used = def_use(&graph, &own.function, &work).unwrap();
        assert_shape(&graph, &own.text);
        let live = live(&graph);
        assert_reads(&own, &used, &live);
        if !own.seen.has_try {
            assert_eq!(
                follows(&own, &live),
                own.seen.follows,
                "seed {seed}\n{}",
                own.text
            );
        }
    }
}

fn assert_shape(graph: &FlowGraph, text: &str) {
    let last = u32::try_from(graph.blocks.len()).unwrap() - 1;
    assert!(graph.edges.is_sorted(), "{text}");
    for edge in &graph.edges {
        assert!(edge.from < last && edge.to <= last && edge.to > 0, "{text}");
    }
    for block in [0, last] {
        assert!(graph.blocks[block as usize].steps.is_empty(), "{text}");
    }
    let mut steps: Vec<u32> = graph.steps.iter().map(|step| step.0).collect();
    steps.sort_unstable();
    steps.dedup();
    assert_eq!(
        steps.len(),
        graph.steps.len(),
        "a step runs in one block\n{text}"
    );
}

fn live(graph: &FlowGraph) -> BTreeSet<u32> {
    let mut live = BTreeSet::from([0]);
    let mut grew = true;
    while grew {
        let count = live.len();
        for edge in &graph.edges {
            if live.contains(&edge.from) {
                live.insert(edge.to);
            }
        }
        grew = live.len() > count;
    }
    live
}

fn assert_reads(own: &Case, used: &DefUse, live: &BTreeSet<u32>) {
    let text = &own.text;
    let place = |row: u32| {
        let own_definition = used.definitions[row as usize];
        let mut names = own.function.parameters.iter();
        if own_definition.is_parameter {
            PARAMETER + names.position(|&name| name == own_definition.name).unwrap()
        } else {
            own.places[&own_definition.token]
        }
    };
    let work = Work::new(10_000_000, None, FactSet::default());
    let mut found = BTreeSet::new();
    let mut reads = BTreeSet::new();
    for (row, read) in used.reads.iter().enumerate() {
        let definitions = used.definitions_of(row, &work).unwrap();
        if read.is_captured {
            let all = used
                .definitions
                .iter()
                .filter(|other| other.name == read.name);
            assert_eq!(definitions.len(), all.count(), "{text}");
            continue;
        }
        if !live.contains(&read.block) {
            continue;
        }
        let at = own.places[&read.token];
        reads.insert(at);
        found.extend(
            definitions
                .into_iter()
                .map(|definition| (at, place(definition))),
        );
    }
    assert_eq!(NAMES.len(), own.function.parameters.len());
    assert_eq!(reads, own.seen.reads, "the reads that run\n{text}");
    let extra: Vec<_> = found.difference(&own.seen.pairs).collect();
    let missing: Vec<_> = own.seen.pairs.difference(&found).collect();
    assert!(
        extra.is_empty() && missing.is_empty(),
        "too many {extra:?}, missing {missing:?}, places by token {:?}\n{text}",
        own.places.iter().collect::<BTreeMap<_, _>>()
    );
}

/// Which place runs right after which one, from the blocks.
fn follows(own: &Case, live: &BTreeSet<u32>) -> BTreeSet<(Option<Place>, Option<Place>)> {
    let work = Work::new(10_000_000, None, FactSet::default());
    let layout = Layout::new(&own.function);
    let lowered = lower(&layout, &work).unwrap();
    let mut runs: Vec<Vec<Place>> = vec![Vec::new(); lowered.blocks.len()];
    let node = |row: u32| {
        let write = lowered.writes[row as usize];
        own.function.nodes[write.node as usize]
    };
    // A name that its own step writes later, and does not read.
    let only_written: HashSet<u32> = lowered
        .pieces
        .iter()
        .filter_map(|piece| match piece.act {
            Act::Write(row) if node(row).flags == 0 => Some(node(row).token),
            Act::Write(_) | Act::Tokens(..) => None,
        })
        .collect();
    for piece in &lowered.pieces {
        let run = &mut runs[piece.block as usize];
        match piece.act {
            Act::Tokens(first, last) => {
                let tokens = (first..last).filter(|token| !only_written.contains(token));
                run.extend(tokens.filter_map(|token| own.places.get(&token)));
            }
            Act::Write(row) => {
                run.push(own.places[&node(row).token]);
            }
        }
    }
    let mut found = BTreeSet::new();
    for &block in live {
        let run = &runs[block as usize];
        found.extend(run.windows(2).map(|pair| (Some(pair[0]), Some(pair[1]))));
        let first = if block == 0 {
            None
        } else {
            run.last().copied()
        };
        if block > 0 && first.is_none() {
            continue;
        }
        let mut seen = HashSet::new();
        let mut open = vec![block];
        while let Some(from) = open.pop() {
            for edge in lowered.edges.iter().filter(|edge| edge.from == from) {
                if !seen.insert(edge.to) {
                    continue;
                }
                match runs[edge.to as usize].first() {
                    Some(&next) => {
                        found.insert((first, Some(next)));
                    }
                    None if edge.to as usize + 1 == runs.len() => {
                        found.insert((first, None));
                    }
                    None => open.push(edge.to),
                }
            }
        }
    }
    found
}

#[test]
fn rust_equals_the_slow_version() {
    check(SourceLanguage::Rust, FEW);
}

#[test]
fn python_equals_the_slow_version() {
    check(SourceLanguage::Python, FEW);
}

#[test]
fn typescript_equals_the_slow_version() {
    check(SourceLanguage::TypeScript, FEW);
}

#[test]
fn go_equals_the_slow_version() {
    check(SourceLanguage::Go, FEW);
}

#[test]
#[ignore = "the long form; the step runner-test-long runs it"]
fn all_of_rust_equals_the_slow_version() {
    check(SourceLanguage::Rust, ALL);
}

#[test]
#[ignore = "the long form; the step runner-test-long runs it"]
fn all_of_python_equals_the_slow_version() {
    check(SourceLanguage::Python, ALL);
}

#[test]
#[ignore = "the long form; the step runner-test-long runs it"]
fn all_of_typescript_equals_the_slow_version() {
    check(SourceLanguage::TypeScript, ALL);
}

#[test]
#[ignore = "the long form; the step runner-test-long runs it"]
fn all_of_go_equals_the_slow_version() {
    check(SourceLanguage::Go, ALL);
}
