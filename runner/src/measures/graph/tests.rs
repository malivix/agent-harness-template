//! The rows about the import graph against their plain definitions, on many small made projects.

mod architecture;
mod centrality;
mod cochange;
mod cut;
mod instability;
mod layers;
mod structure;
mod ways;

use std::collections::{BTreeMap, BTreeSet};
use std::sync::LazyLock;

use crate::engine::answer::{Amount, Bound, Finding, Newness, Outcome};
use crate::fixture::Random;
use crate::measures::{Catalog, UNITS};
use crate::parsers::facts::{Beside, Case};

/// The projects for each test. Each has up to 9 modules.
const ROUNDS: u64 = 300;

type Edges = BTreeSet<(usize, usize)>;

/// A made project at both sides, and its imports.
struct Made {
    count: usize,
    head: Edges,
    base: Edges,
}

impl Made {
    /// The head is the base with a few imports more and a few less.
    fn new(seed: u64) -> Self {
        let mut random = Random::new(seed);
        let mut below = |limit: usize| random.below(u32::try_from(limit).unwrap()) as usize;
        let count = 2 + below(8);
        let mut pair = |most: usize| -> Edges {
            let pairs = (0..below(most)).map(|_| (below(count), below(count)));
            pairs.filter(|(from, to)| from != to).collect()
        };
        let base = pair(count * 2);
        let (more, less) = (pair(4), pair(count * 2));
        let kept = base.iter().filter(|edge| !less.contains(edge));
        let head = kept.chain(&more).copied().collect();
        Self { count, head, base }
    }

    fn case(&self) -> Case {
        let files = |edges: &Edges| -> BTreeMap<String, String> {
            let text = |own: usize| {
                let targets = edges.iter().filter(|(from, _)| *from == own);
                let lines = targets.map(|(_, to)| format!("import m{to}\n"));
                lines.collect::<String>()
            };
            (0..self.count).map(|own| (path(own), text(own))).collect()
        };
        Case {
            files: files(&self.head),
            base: Some(files(&self.base)),
            ..Case::default()
        }
    }
}

fn graph(n: usize, edges: &[(usize, usize)]) -> Case {
    Made {
        count: n,
        head: edges.iter().copied().collect(),
        base: BTreeSet::default(),
    }
    .case()
}

fn path(module: usize) -> String {
    format!("m{module}.py")
}

/// `table[a][b]`: a leads to b over one import or more. Warshall's three loops.
fn ways(count: usize, edges: &Edges) -> Vec<Vec<bool>> {
    let mut table = vec![vec![false; count]; count];
    for &(from, to) in edges {
        table[from][to] = true;
    }
    for middle in 0..count {
        for from in 0..count {
            for to in 0..count {
                table[from][to] |= table[from][middle] && table[middle][to];
            }
        }
    }
    table
}

/// All modules that lead to `module` and back, with itself. Empty without a cycle.
fn group(ways: &[Vec<bool>], module: usize) -> BTreeSet<usize> {
    let all = 0..ways.len();
    all.filter(|&other| ways[module][other] && ways[other][module])
        .collect()
}

fn outcome(row: &str, case: &Case) -> Outcome {
    static CATALOG: LazyLock<Catalog> = LazyLock::new(|| Catalog::load().unwrap());
    let row = CATALOG.find(row).unwrap();
    let unit = UNITS.iter().map(|entry| entry.unit);
    let unit = unit.into_iter().find(|unit| unit.name() == row.unit);
    case.judge(row, unit.unwrap(), Beside::NOTHING)
        .unwrap()
        .outcome
}

fn found(outcome: Outcome) -> Vec<(Finding, Newness)> {
    match outcome {
        Outcome::Found { rows, .. } => rows,
        Outcome::Clear { .. } | Outcome::NotHere => Vec::new(),
        other @ (Outcome::Unchanged { .. } | Outcome::NoneNew { .. } | Outcome::Unknown { .. }) => {
            panic!("{other:?}")
        }
    }
}

fn count_of(finding: &Finding) -> u64 {
    match finding.sides.head.amount {
        Amount::Count(count) => count,
        other @ (Amount::Share { .. } | Amount::Number(_) | Amount::Yes(_)) => panic!("{other:?}"),
    }
}

fn path_of(finding: &Finding) -> String {
    let path = finding.place.path.as_ref();
    path.map_or_default(|path| crate::walk::path_text(path))
}

/// The module of a finding.
fn module_of(finding: &Finding) -> usize {
    let path = path_of(finding);
    let number = path.trim_start_matches('m').trim_end_matches(".py");
    number.parse().unwrap()
}

#[test]
fn average_reach_counts_each_module_once_including_itself() {
    for seed in 0..ROUNDS {
        let made = Made::new(seed);
        let average = |edges| {
            let mut table = ways(made.count, edges);
            for (i, row) in table.iter_mut().enumerate() {
                row[i] = true;
            }
            let pairs = table.iter().flatten().filter(|&&reached| reached).count();
            let number = |n| f64::from(u32::try_from(n).unwrap());
            Amount::Number(number(pairs) / number(made.count))
        };
        let rows = found(outcome("reach-acd", &made.case()));
        assert_eq!(rows.len(), 1, "seed {seed}");
        let sides = &rows[0].0.sides;
        assert_eq!(sides.head.amount, average(&made.head));
        assert_eq!(sides.bases.len(), 1);
        let crate::engine::answer::BaseValue::Known { value, .. } = sides.bases[0] else {
            panic!("missing base for seed {seed}");
        };
        assert_eq!(value.amount, average(&made.base));
    }
}

#[test]
fn reaching_a_chain_from_a_shared_leaf_changes_the_average() {
    use crate::engine::answer::{Comparison, Direction};
    let chain = Made {
        count: 53,
        base: (0..49)
            .map(|i| (i, i + 1))
            .chain([(50, 52), (51, 52)])
            .collect(),
        head: Edges::new(),
    };
    let mut case = chain.case();
    case.files = case.base.clone().unwrap();
    case.files.insert(path(52), "import m0\n".into());
    let rows = found(outcome("reach-acd", &case));
    let sides = &rows[0].0.sides;
    assert_eq!(
        sides.head.amount,
        Amount::Number((1275.0 + 5.0 + 150.0) / 53.0)
    );
    assert_eq!(sides.compare(Direction::Above), Comparison::Worse);

    case.files = case.base.clone().unwrap();
    case.files.insert(path(53), "import m52\n".into());
    let control = found(outcome("reach-acd", &case));
    assert_eq!(
        control[0].0.sides.compare(Direction::Above),
        Comparison::NotWorse
    );
}

#[test]
fn a_missing_target_on_either_side_leaves_average_reach_open() {
    let open = [("a.ts", "import { x } from './gone'; x();\n")];
    let closed = [("a.ts", "export const x = 1;\n")];
    for case in [changed(&open, &closed), changed(&closed, &open)] {
        assert!(matches!(
            outcome("reach-acd", &case),
            Outcome::Unknown { .. }
        ));
    }
}

#[test]
fn average_reach_runs_only_on_request() {
    use crate::measures::{RunWhen, run};
    let catalog = Catalog::load().unwrap();
    let row = catalog.find("reach-acd").unwrap();
    assert!(!run::is_due(row, RunWhen::Verify));
    assert!(run::is_due(row, RunWhen::Schedule));
}

#[test]
fn a_new_cycle_is_a_group_with_two_modules_that_were_in_none_together() {
    let mut new_ones = 0;
    for seed in 0..ROUNDS {
        let made = Made::new(seed);
        let (now, then) = (ways(made.count, &made.head), ways(made.count, &made.base));
        let groups: BTreeSet<_> = (0..made.count).map(|module| group(&now, module)).collect();
        let groups = groups.into_iter().filter(|group| !group.is_empty());
        let mut expected: BTreeMap<BTreeSet<usize>, bool> = BTreeMap::new();
        for group in groups {
            let mut pairs = group
                .iter()
                .flat_map(|a| group.iter().map(move |b| (*a, *b)));
            let is_new = pairs.any(|(a, b)| a != b && !(then[a][b] && then[b][a]));
            expected.insert(group, is_new);
        }
        let mut got = BTreeMap::new();
        for (finding, newness) in found(outcome("new-dependency-cycle", &made.case())) {
            let own = module_of(&finding);
            let own_group = group(&now, own);
            assert_eq!(count_of(&finding), own_group.len() as u64, "seed {seed}");
            if newness == Newness::New {
                new_ones += 1;
                // The line is an import of the change that closed the circle.
                let line = finding.place.lines.unwrap().first as usize;
                let targets: Vec<_> = made.head.iter().filter(|edge| edge.0 == own).collect();
                let edge = *targets[line - 1];
                assert!(own_group.contains(&edge.1), "seed {seed}");
                assert!(!made.base.contains(&edge), "seed {seed}");
                assert!(
                    !(then[edge.0][edge.1] && then[edge.1][edge.0]),
                    "seed {seed}"
                );
            }
            assert!(got.insert(own_group, newness == Newness::New).is_none());
        }
        assert_eq!(got, expected, "seed {seed}");
    }
    assert!(new_ones > 40, "{new_ones} new cycles prove little");
}

#[test]
fn the_way_back_is_a_shortest_one() {
    for seed in 0..ROUNDS {
        let made = Made::new(seed);
        for (finding, newness) in found(outcome("new-dependency-cycle", &made.case())) {
            if newness != Newness::New {
                continue;
            }
            let (own, line) = (module_of(&finding), finding.place.lines.unwrap().first);
            let mut targets = made.head.iter().filter(|edge| edge.0 == own);
            let start = targets.nth(line as usize - 1).unwrap().1;
            // Each round adds the modules that are one import further.
            let mut reached = BTreeSet::from([start]);
            let mut steps = 0;
            while !reached.contains(&own) {
                let next = made.head.iter().filter(|edge| reached.contains(&edge.0));
                let next: Vec<_> = next.map(|edge| edge.1).collect();
                reached.extend(next);
                steps += 1;
            }
            let (_, way) = finding.text.split_once("back to it ").unwrap();
            let way: Vec<&str> = match way.strip_prefix("over ") {
                Some(over) => over.split(", ").collect(),
                None => Vec::new(),
            };
            let named = (steps - 1).min(super::cycles::NAMED);
            assert_eq!(way.len(), named, "seed {seed}: {}", finding.text);
            let mut at = start;
            for name in way {
                let name = name.split(' ').next().unwrap();
                let next = (0..made.count)
                    .find(|&module| path(module) == name)
                    .unwrap();
                assert!(
                    made.head.contains(&(at, next)),
                    "seed {seed}: {}",
                    finding.text
                );
                at = next;
            }
            assert!(
                steps > named + 1 || made.head.contains(&(at, own)),
                "seed {seed}"
            );
        }
    }
}

#[test]
fn the_values_are_those_of_the_plain_definitions() {
    for seed in 0..ROUNDS {
        let made = Made::new(seed);
        let now = ways(made.count, &made.head);
        let largest = (0..made.count).map(|module| group(&now, module).len());
        let got = found(outcome("largest-cyclic-group", &made.case()));
        assert_eq!(
            count_of(&got[0].0),
            largest.max().unwrap() as u64,
            "seed {seed}"
        );
        let changed = |module: usize| {
            let of = |edges: &Edges| -> Vec<_> {
                edges
                    .iter()
                    .filter(|edge| edge.0 == module)
                    .copied()
                    .collect()
            };
            of(&made.head) != of(&made.base)
        };
        let changed: Vec<usize> = (0..made.count).filter(|&module| changed(module)).collect();
        if changed.is_empty() {
            continue;
        }
        let values = |row: &str| -> Vec<(usize, u64)> {
            let rows = found(outcome(row, &made.case()));
            rows.iter()
                .map(|(own, _)| (module_of(own), count_of(own)))
                .collect()
        };
        let users = |module: usize| {
            let users = (0..made.count).filter(|&user| user != module && now[user][module]);
            (module, users.count() as u64)
        };
        let reach: Vec<_> = changed.iter().map(|&module| users(module)).collect();
        assert_eq!(values("reach-of-change"), reach, "seed {seed}");
        let needs = |module: usize| {
            let needs = made.head.iter().filter(|edge| edge.0 == module);
            (module, needs.count() as u64)
        };
        let fan_out: Vec<_> = changed.iter().map(|&module| needs(module)).collect();
        assert_eq!(values("fan-in-fan-out"), fan_out, "seed {seed}");
    }
}

#[test]
fn a_link_is_forbidden_when_it_goes_up_the_layers() {
    for seed in 0..ROUNDS {
        let made = Made::new(seed);
        let mut random = Random::new(seed ^ 0xabcd);
        let layer: Vec<u32> = (0..made.count).map(|_| random.below(3)).collect();
        let list = |own: u32| {
            let files = (0..made.count).filter(|&module| layer[module] == own);
            let names: Vec<_> = files.map(|module| format!("'{}'", path(module))).collect();
            format!("[{}]", names.join(", "))
        };
        let mut case = made.case();
        let text = format!(
            "[layers]\norder = [{}, {}, {}]\n",
            list(0),
            list(1),
            list(2)
        );
        for files in [Some(&mut case.files), case.base.as_mut()] {
            files
                .unwrap()
                .insert("harness/declared.toml".to_owned(), text.clone());
        }
        let is_up = |edge: &&(usize, usize)| layer[edge.1] < layer[edge.0];
        let expected: Vec<_> = made.head.iter().filter(is_up).copied().collect();
        let mut got = Vec::new();
        for (finding, newness) in found(outcome("forbidden-link", &case)) {
            if path_of(&finding).split('.').next_back() == Some("toml") {
                assert!(
                    finding.text.starts_with("no file is in"),
                    "{}",
                    finding.text
                );
                continue;
            }
            let own = module_of(&finding);
            let mut targets = made.head.iter().filter(|edge| edge.0 == own);
            let line = finding.place.lines.unwrap().first as usize;
            let edge = *targets.nth(line - 1).unwrap();
            assert_eq!(
                newness == Newness::New,
                !made.base.contains(&edge),
                "seed {seed}"
            );
            got.push(edge);
        }
        assert_eq!(got, expected, "seed {seed}");
    }
}

/// A project of two files that import each other, in a form that a test then damages.
fn circle(second: &str) -> Case {
    let files = [("a.py", "import b\n"), ("b.py", second)];
    let files = files.map(|(path, text)| (path.to_owned(), text.to_owned()));
    Case {
        files: files.clone().into(),
        base: Some(files.into()),
        ..Case::default()
    }
}

#[test]
fn a_file_or_an_import_that_is_not_understood_is_never_clear() {
    for damage in ["import a\n\"\"\"", "import a.b.c\n", "from a import (\n"] {
        let case = circle(damage);
        for row in ["new-dependency-cycle", "largest-cyclic-group"] {
            match outcome(row, &case) {
                Outcome::Unknown { .. } | Outcome::NoneNew { .. } => {}
                Outcome::Found { bound, .. } => assert_eq!(bound, Bound::AtLeast, "{damage}"),
                other @ (Outcome::Clear { .. } | Outcome::Unchanged { .. } | Outcome::NotHere) => {
                    panic!("{row} {damage}: {other:?}")
                }
            }
        }
    }
    let without = outcome("forbidden-link", &circle("import a\n"));
    assert!(matches!(without, Outcome::Unknown { .. }), "{without:?}");
}

/// One name leads to each file with a `declare module` for it, and a compiler reads those files
/// without loading one.
#[test]
fn a_declared_module_of_typescript_closes_no_circle() {
    let declared = |name: &str| {
        let text = "declare module \"plug\" {\n  import { app } from \"./app\";\n  \
                    export const x: typeof app;\n}\n";
        (name.to_owned(), text.to_owned())
    };
    let app = "import { x } from \"plug\";\nexport const app = x;\n";
    let case = Case {
        files: [
            ("src/app.ts".to_owned(), app.to_owned()),
            declared("src/one.d.ts"),
            declared("src/two.ts"),
        ]
        .into(),
        base: Some(
            [(
                "src/app.ts".to_owned(),
                "export const app = 1;\n".to_owned(),
            )]
            .into(),
        ),
        ..Case::default()
    };
    let got = outcome("new-dependency-cycle", &case);
    assert_eq!(found(got), []);
}

/// A part of Rust that uses names of the module around it closes no circle, and two parts beside
/// each other do.
#[test]
fn a_part_of_rust_can_use_names_of_the_whole() {
    let of = |second: &str| {
        let root = "mod one;\nmod two;\nuse crate::one::One;\npub struct Error(One);\n";
        let files = [
            ("Cargo.toml", "[package]\nname = \"demo\"\n"),
            ("src/lib.rs", root),
            (
                "src/one.rs",
                "use crate::Error;\nuse crate::two::Two;\npub struct One;\n",
            ),
            ("src/two.rs", second),
        ];
        let files = files.map(|(path, text)| (path.to_owned(), text.to_owned()));
        let case = Case {
            files: files.into(),
            base: Some([("src/lib.rs".to_owned(), String::new())].into()),
            ..Case::default()
        };
        // A circle inside of a crate is no finding, whatever it is made of.
        let new = found(outcome("new-dependency-cycle", &case)).len();
        let largest = found(outcome("largest-cyclic-group", &case));
        (new, largest.first().map(|(own, _)| count_of(own)))
    };
    assert_eq!(of("use crate::Error;\npub struct Two;\n"), (0, Some(0)));
    assert_eq!(of("use crate::one::One;\npub struct Two;\n"), (0, Some(2)));
}

/// The compiler takes an import away that brings only types, also without the word `type`.
#[test]
fn an_import_of_types_alone_closes_no_circle_when_it_is_loaded() {
    let of_kind = |kind: &str, second: &str, brought: &str| {
        let first = format!("a.{kind}");
        let files = [
            (
                first.as_str(),
                format!("import {{ b }} from \"./b\";\n{second}"),
            ),
            (
                "b.ts",
                format!("import {brought} from \"./a\";\nexport const b = 1;\n"),
            ),
        ];
        let files = files.map(|(path, text)| (path.to_owned(), text));
        let empty = [first.as_str(), "b.ts"].map(|path| (path.to_owned(), String::new()));
        let case = Case {
            files: files.into(),
            base: Some(empty.into()),
            ..Case::default()
        };
        found(outcome("new-dependency-cycle", &case)).len()
    };
    let of = |second: &str, brought: &str| of_kind("ts", second, brought);
    let (shape, alias) = (
        "export interface A { x: number }\n",
        "export type A = number;\n",
    );
    assert_eq!(of(shape, "{ A }"), 0);
    assert_eq!(of(alias, "{ A as B }"), 0);
    assert_eq!(of("export class A {}\n", "{ A }"), 1);
    assert_eq!(
        of("export const c = 1;\nexport type A = number;\n", "{ A, c }"),
        1
    );
    // One name for a type and for a value.
    assert_eq!(
        of("export const A = 1;\nexport type A = number;\n", "{ A }"),
        1
    );
    assert_eq!(of(shape, "* as a"), 1);
    assert_eq!(of_kind("tsx", shape, "{ A }"), 0);
}

/// What a base says about a rule: a link that was allowed before its file moved is new, and a layer
/// that was empty before is old.
#[test]
fn the_effective_layer_order_judges_both_sides() {
    let of = |rules: [&str; 2], before: &[(&str, &str)], now: &[(&str, &str)]| {
        let files = |rule: &str, files: &[(&str, &str)]| -> BTreeMap<String, String> {
            let rule = [("harness/declared.toml", rule)];
            let files = files.iter().chain(&rule);
            let files = files.map(|(path, text)| ((*path).to_owned(), (*text).to_owned()));
            files.collect()
        };
        let case = Case {
            files: files(rules[1], now),
            base: Some(files(rules[0], before)),
            ..Case::default()
        };
        let rows = found(outcome("forbidden-link", &case)).into_iter();
        let rows = rows.map(|(own, newness)| (path_of(&own), newness == Newness::New));
        rows.collect::<Vec<_>>()
    };
    let rule = "[layers]\norder = [['web/**'], ['domain/**']]\n";
    let page = ("web/page.py", "x = 1\n");
    let link = "import web.page\n";
    let old = ("domain/a.py", "y = 1\n");
    let before = [page, old, ("web/view.py", link)];
    let moved = [page, old, ("domain/view.py", link)];
    let found_new = [("domain/view.py".to_owned(), true)];
    assert_eq!(of([rule; 2], &before, &moved), found_new);
    assert_eq!(
        of([rule; 2], &moved, &moved),
        [("domain/view.py".to_owned(), false)]
    );
    let loose = [page, old, ("lib/view.py", link)];
    assert_eq!(
        of([rule; 2], &before, &loose),
        [("lib/view.py".to_owned(), true)]
    );
    let more = "[layers]\norder = [['web/**'], ['gone/**'], ['domain/**']]\n";
    let empty = |is_new| [("harness/declared.toml".to_owned(), is_new)];
    assert_eq!(of([more; 2], &before, &before), empty(false));
    // A project can add its first order. An existing order still governs
    // both sides while a change adds or drops a layer in that order.
    assert_eq!(of(["", more], &before, &before), empty(true));
    assert_eq!(of([rule, more], &before, &before), []);
    assert_eq!(of([more, rule], &before, &before), empty(false));
    let filled = [page, old, ("gone/a.py", "")];
    assert_eq!(of([more; 2], &filled, &[page, old]), empty(true));
}

/// Files at both sides, with those of `now` on top at the head.
fn changed(before: &[(&str, &str)], now: &[(&str, &str)]) -> Case {
    let own = |files: &[(&str, &str)]| -> BTreeMap<String, String> {
        let files = files.iter();
        files
            .map(|(path, text)| ((*path).to_owned(), (*text).to_owned()))
            .collect()
    };
    let base = own(before);
    let mut files = base.clone();
    files.extend(own(now));
    Case {
        files,
        base: Some(base),
        ..Case::default()
    }
}

fn word(case: &Case) -> &'static str {
    match outcome("new-dependency-cycle", case) {
        Outcome::Found { rows, .. } => match rows[0].1 {
            Newness::New => "new",
            Newness::Old => "old",
            Newness::NotKnown(_) => "not known",
            Newness::NotAsked => "not asked",
        },
        Outcome::Clear { .. } => "clear",
        Outcome::NoneNew { .. } => "none new",
        Outcome::Unknown { .. } => "unknown",
        Outcome::Unchanged { .. } => "unchanged",
        Outcome::NotHere => "not here",
    }
}

#[test]
fn an_open_import_matters_only_where_it_can_close_the_circle() {
    // `open.ts` imports a file that is not there. `a.ts` leads to `b.ts`.
    let before = [
        ("a.ts", "import { b } from './b';\nb();\n"),
        ("b.ts", "export function b() {}\n"),
        ("open.ts", "import { x } from './gone';\nx();\n"),
        ("free.ts", "export const free = 1;\n"),
    ];
    let of = |now: &[(&str, &str)]| word(&changed(&before, now));
    assert_eq!(of(&[("free.ts", "export const free = 2;\n")]), "none new");
    // The open import stands behind neither end of the new one.
    let back = (
        "b.ts",
        "import { a } from './a';\nexport function b() { a(); }\n",
    );
    assert_eq!(of(&[back]), "new");
    let to_free = "import { b } from './b';\nimport { free } from './free';\nb(free);\n";
    assert_eq!(of(&[("a.ts", to_free)]), "none new");
    // It can lead to a file with its own name.
    let gone = (
        "deep/gone.ts",
        "import { x } from '../open';\nexport const y = x;\n",
    );
    assert_eq!(of(&[gone]), "unknown");
    let other = (
        "deep/other.ts",
        "import { x } from '../open';\nexport const y = x;\n",
    );
    assert_eq!(of(&[other]), "none new");
}

#[test]
fn a_circle_that_an_open_import_may_have_closed_before_is_not_called_new() {
    // At the base nobody knows whether `b.ts` leads to `a.ts`: the package has no such entry.
    let package = r#"{"name": "own", "main": "./dist/a.js"}"#;
    let before = [
        ("package.json", package),
        ("a.ts", "import { b } from './b';\nb();\n"),
        (
            "b.ts",
            "import { a } from 'own';\nexport function b() { a(); }\n",
        ),
    ];
    let back =
        "import { a } from 'own';\nimport { c } from './a';\nexport function b() { a(c); }\n";
    assert_eq!(word(&changed(&before, &[("b.ts", back)])), "not known");
}

#[test]
fn a_new_open_import_can_close_a_circle_unless_nothing_leads_back() {
    let package = r#"{"name": "own", "main": "./dist/a.js"}"#;
    let before = [
        ("package.json", package),
        ("a.ts", "import { b } from './b';\nb();\n"),
        ("b.ts", "export function b() {}\n"),
    ];
    let of = |now: &[(&str, &str)]| word(&changed(&before, now));
    let own = "import { a } from 'own';\nexport function b() { a(); }\n";
    assert_eq!(of(&[("b.ts", own)]), "unknown");
    assert_eq!(
        of(&[("tests/b.ts", own)]),
        "none new",
        "nothing imports a test"
    );
}

/// `a` leads to `b`, and the change gives `b` another text.
fn way_back(ending: &str, text: &str) -> &'static str {
    let (a, b) = (format!("pk/a.{ending}"), format!("pk/b.{ending}"));
    let import = if ending == "py" {
        "from pk import b\n"
    } else {
        "require('./b');\n"
    };
    let before = [
        (a.as_str(), import),
        (b.as_str(), "x = 1\n"),
        ("pk/__init__.py", ""),
        ("free.py", "x = 1\n"),
    ];
    word(&changed(&before, &[(&b, text)]))
}

#[test]
fn an_import_by_a_call_closes_a_circle_when_it_runs_at_load() {
    for text in [
        "import importlib\na = importlib.import_module('pk.a')\n",
        "from importlib import import_module\nclass B:\n    a = import_module(\"pk.a\")\n",
        "a = __import__('pk.a')\n",
        "import importlib\na = importlib.import_module(package='json', name='pk.a')\n",
    ] {
        assert_eq!(way_back("py", text), "new", "{text}");
    }
    for text in [
        "import importlib\na = importlib.import_module('json')\n",
        "import importlib\ndef f():\n    return importlib.import_module('pk.a')\n",
        "import importlib\ndef f(name):\n    return importlib.import_module(name)\n",
        "a = other.import_module(name)\n",
    ] {
        assert_eq!(way_back("py", text), "clear", "{text}");
    }
}

#[test]
fn an_import_with_a_computed_path_is_a_doubt_when_it_runs_at_load() {
    for text in [
        "import importlib\nn = 'pk.a'\na = importlib.import_module(n)\n",
        "import importlib\na = importlib.import_module('.a', __package__)\n",
        "import importlib\na = importlib.import_module(f'pk.{n}')\n",
        "a = __import__('pk.' + n)\n",
    ] {
        assert_eq!(way_back("py", text), "unknown", "{text}");
    }
    for text in [
        "const n = './a'; module.exports = require(n);\n",
        "module.exports = require('./' + n);\n",
        "export const a = await import(`./${n}`);\n",
    ] {
        assert_eq!(way_back("js", text), "unknown", "{text}");
    }
    let late = "exports.f = function f(n) { return require(n); };\n";
    assert_eq!(way_back("js", late), "clear");
}

#[test]
fn an_old_computed_import_is_no_news() {
    let open = "import importlib\na = importlib.import_module(NAME)\n";
    let before = [
        ("a.py", "import b\n"),
        ("b.py", open),
        ("free.py", "x = 1\n"),
        ("alone.py", "x = 1\n"),
    ];
    let of = |now: &[(&str, &str)]| word(&changed(&before, now));
    assert_eq!(of(&[("free.py", "x = 2\n")]), "none new");
    assert_eq!(of(&[("b.py", &format!("{open}x = 1\n"))]), "unknown");
    // Nothing leads to it, so it closes no circle.
    assert_eq!(of(&[("alone.py", open)]), "none new");
    // It may lead to the start of the new import.
    assert_eq!(of(&[("free.py", "import a\n")]), "unknown");
}

/// A function without a name runs when somebody calls it, as one with a name does.
#[test]
fn an_import_by_a_call_in_a_function_without_a_name_is_none_at_load() {
    let clear = "const load = (n) => require(n);\nf(() => import(`./${n}`), function () { require(n); });\n";
    assert_eq!(way_back("js", clear), "clear");
    let behind = format!("{clear}module.exports = require(n);\n");
    assert_eq!(way_back("js", &behind), "unknown");
    let lambda = "f(lambda n: __import__(n))\n";
    assert_eq!(way_back("py", lambda), "clear");
}

/// Each call is looked up among the functions without a name.
#[test]
fn many_computed_imports_take_linear_work() {
    crate::counted::assert_linear(1_000, |count| {
        let text = "f(() => 1);\nrequire(n);\n".repeat(count);
        assert_eq!(way_back("js", &text), "unknown");
    });
}

/// The names that a loop runs over stand in the text, so there is nothing to doubt.
#[test]
fn an_import_of_each_name_in_a_loop_leads_to_these() {
    let of = |names: &str, body: &str| {
        let text = format!("for n in {names}:\n    if x:\n        f(n)\n    {body}\n");
        way_back("py", &text)
    };
    let load = "globals()[n] = __import__(n)";
    assert_eq!(of("('json', \"re\")", load), "clear");
    assert_eq!(of("['json', 'pk.a',]", load), "new");
    for (names, body) in [
        ("('json', NAME)", load),
        ("('json')", load),
        ("('json', '''re''')", load),
        ("('json', '.a')", load),
        ("('json', 're')", "n = f(n)\n    __import__(n)"),
        ("('json', 're')", "[n] = f(n)\n    __import__(n)"),
        ("('json', 're')", "for n in f(n):\n        __import__(n)"),
        ("('json', 're')", "pass\n__import__(n)"),
    ] {
        assert_eq!(of(names, body), "unknown", "{names} {body}");
    }
}
