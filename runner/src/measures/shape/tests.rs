//! The rows about a function against a second version, and what tries to fool them.

mod program;

use std::collections::BTreeMap;

use crate::engine::answer::{BaseValue, Outcome, Reason};
use crate::fixture::Random;
use crate::measures::{Catalog, Crossing, Judged, UNITS};
use crate::parsers::facts::{Beside, Case};
use program::{LANGUAGES, Part};

type Files<'a> = &'a [(&'a str, &'a str)];

/// The answer of `row` for these files, and for those of the merge base when there is one.
pub(in crate::measures) fn judged(row: &str, files: Files<'_>, base: Option<Files<'_>>) -> Judged {
    let owned = |list: Files<'_>| -> BTreeMap<String, String> {
        list.iter()
            .map(|(path, text)| ((*path).to_owned(), (*text).to_owned()))
            .collect()
    };
    let case = Case {
        files: owned(files),
        base: base.map(owned),
        ..Case::default()
    };
    let catalog = Catalog::load().unwrap();
    let row = catalog.find(row).unwrap();
    let entry = UNITS.iter().find(|entry| entry.unit.name() == row.unit);
    case.judge(row, entry.unwrap().unit, Beside::NOTHING)
        .unwrap()
}

/// `name before -> now`, with `!` for one that is beyond the limit and `?` for one that nobody can
/// compare. Or the outcome in one word.
pub(in crate::measures) fn told(judged: &Judged) -> Vec<String> {
    let word = match &judged.outcome {
        Outcome::Found { rows, .. } => {
            let rows = rows.iter().zip(&judged.crossings);
            let texts = rows.map(|((own, _), crossing)| {
                let before = match own.sides.bases.as_slice() {
                    [BaseValue::Known { value, .. }] => value.to_string(),
                    [BaseValue::Absent] => "new".to_owned(),
                    _ => "unknown".to_owned(),
                };
                let mark = match crossing {
                    Crossing::Beyond => "!",
                    Crossing::NotComparable => "?",
                    Crossing::Within | Crossing::NoMark | Crossing::TooFew | Crossing::ByUnit => "",
                };
                let name = own.place.name.as_deref().unwrap_or("file");
                format!("{name} {before} -> {}{mark}", own.sides.head)
            });
            return texts.collect();
        }
        Outcome::Clear { .. } => "clear",
        Outcome::Unchanged { .. } => "unchanged",
        Outcome::NoneNew { .. } => "nothing new",
        Outcome::Unknown { .. } => "unknown",
        Outcome::NotHere => "not here",
    };
    vec![word.to_owned()]
}

pub(in crate::measures) fn change(row: &str, path: &str, base: &str, now: &str) -> Vec<String> {
    told(&judged(row, &[(path, now)], Some(&[(path, base)])))
}

/// The value of the function in a new file, as a number.
fn value(row: &str, language: &str, text: &str) -> f64 {
    let path = format!("src/a.{language}");
    let head = if language == "go" { "package a\n" } else { "" };
    let text = format!("{head}{text}");
    let judged = judged(row, &[(&path, &text)], Some(&[]));
    let Outcome::Found { rows, .. } = judged.outcome else {
        panic!("{row} in {language}: {:?}\n{text}", judged.outcome);
    };
    rows[0].0.sides.head.amount.as_number().unwrap()
}

#[test]
#[expect(clippy::cast_precision_loss, reason = "the programs are small")]
fn each_formula_agrees_with_the_published_definition() {
    let mut random = Random::new(31);
    let mut deepest = 0;
    for _ in 0..40 {
        let body = program::block(&mut random, 3);
        deepest = deepest.max(program::depth(&body));
        let (on, left) = program::ways(&body);
        let [assigned, calls, conditions] = program::abc(&body).map(|count| count as f64);
        let abc = (assigned.powi(2) + calls.powi(2) + conditions.powi(2)).sqrt();
        let branches = program::cyclomatic(&body, 0) as f64;
        for language in LANGUAGES {
            let lines = program::written(&body, language);
            let text = lines.join("\n") + "\n";
            let volume = program::volume(&lines);
            let index =
                171.0 - 5.2 * volume.ln() - 0.23 * branches - 16.2 * (lines.len() as f64).ln();
            let rows = [
                ("cyclomatic-complexity", branches),
                ("cyclomatic-variants", program::cyclomatic(&body, 1) as f64),
                ("nesting-depth", program::depth(&body) as f64),
                ("cognitive-complexity", program::cognitive(&body, 0) as f64),
                ("npath-acpath", ((on.len() + left.len()) as f64).log2()),
                ("abc-size", abc),
                ("halstead", volume),
                ("maintainability-index", (index * 100.0 / 171.0).max(0.0)),
                ("function-length", lines.len() as f64),
            ];
            for (row, expected) in rows {
                let got = value(row, language, &text);
                assert!(
                    (got - expected).abs() < 1e-9,
                    "{row}: {got}, not {expected}\n{text}"
                );
            }
        }
    }
    assert!(deepest >= 3, "{deepest}");
}

#[test]
fn a_type_has_the_sum_of_its_methods() {
    let row = "wmc-nom-fields";
    let go = "package a\ntype Door struct{}\nfunc (d *Door) open() {}\n";
    let more = "package a\nfunc (d Door) close() { if ready { work() } }\n";
    let base: Files<'_> = &[("a/door.go", go)];
    let now: Files<'_> = &[("a/door.go", go), ("a/more.go", more)];
    assert_eq!(told(&judged(row, now, Some(base))), ["Door 1 -> 3"]);
    // As in `v(G)`, what only passes on an error is no branch.
    let passes = "if err != nil { return err }\n".repeat(5);
    let careful = go.replace(" {}\n", &format!(" error {{\n{passes}return nil\n}}\n"));
    assert_eq!(change(row, "a/door.go", go, &careful), ["unchanged"]);
    // In Python a class with this name in another file is another one.
    let one = "class Door:\n    def open(self): pass\n";
    let old: Files<'_> = &[("a/door.py", one)];
    let new: Files<'_> = &[("a/door.py", one), ("a/more.py", one)];
    assert_eq!(told(&judged(row, new, Some(old))), ["Door new -> 1"]);
    let nested = "class A:\n    class Door:\n        def open(self): pass\n";
    let both = nested.to_owned() + &nested.replace("class A", "class B");
    assert_eq!(change(row, "a.py", nested, &both), ["Door new -> 1"]);
}

#[test]
fn a_type_that_moves_keeps_its_value() {
    let row = "wmc-nom-fields";
    let class = |ifs: usize| {
        let ifs = "        if ready: work()\n".repeat(ifs);
        format!("class Door:\n    def open(self):\n{ifs}")
    };
    let (small, large) = (class(2), class(5));
    let moved = |text: &str, base: &str| {
        let rest = "x = 1\n";
        let base = format!("{base}{rest}");
        told(&judged(
            row,
            &[("a.py", rest), ("b.py", text)],
            Some(&[("a.py", &base)]),
        ))
    };
    assert_eq!(moved(&small, &small), ["unchanged"]);
    assert_eq!(moved(&large, &small), ["Door 3 -> 6"]);
    // Two that are gone: nobody knows which one it was.
    let base: Files<'_> = &[("a.py", &small), ("c.py", &large)];
    let judged = judged(row, &[("b.py", &(small.clone() + "x = 1\n"))], Some(base));
    assert_eq!(told(&judged), ["Door unknown -> 3"]);
}

const BRANCHES: &str = "cyclomatic-complexity";

/// A Go function with eleven branches of this form.
fn eleven(part: &str) -> Vec<String> {
    let text = |count: usize| format!("package a\nfunc run() error {{\n{}}}\n", part.repeat(count));
    change(BRANCHES, "a.go", &text(1), &text(11))
}

#[test]
fn only_what_does_nothing_but_pass_on_an_error_is_left_out() {
    for part in [
        "if err != nil {\n return err\n}\n",
        "if err := work(); err != nil {\n return wrap(err)\n}\n",
        "if closeErr != nil { return nil, fmt.Errorf(\"no: %w\", closeErr) }\n",
    ] {
        assert_eq!(eleven(part), ["run 1 -> 1"], "{part}");
    }
    for part in [
        "if err != nil {\n return nil\n}\n",
        "if err != nil {\n log(err)\n return err\n}\n",
        "if err != nil {\n return err\n} else {\n work()\n}\n",
        "if cached != nil {\n return cached\n}\n",
        "if err == nil {\n return err\n}\n",
        "if ready && err != nil {\n return err\n}\n",
        "if err != nil {\n return last.err\n}\n",
        "if err != nil {\n return Result{err: nil}\n}\n",
        "if err != other {\n return err\n}\n",
        "if err != nil {\n return func() error { if a { b() }; return err }()\n}\n",
    ] {
        let got = eleven(part);
        assert!(got[0].ends_with('!'), "{part}: {got:?}");
    }
    let handlers = |end: &str, part: &str| {
        let text = |count: usize| match end {
            "py" => format!("def run():\n{}", part.repeat(count)),
            _ => format!("function run() {{\n{}}}\n", part.repeat(count)),
        };
        change(BRANCHES, &format!("a.{end}"), &text(1), &text(11))
    };
    for (end, part) in [
        (
            "py",
            "    try: work()\n    except A as e: raise B(e) from e\n",
        ),
        (
            "py",
            "    try:\n        work()\n    except A:\n        raise\n",
        ),
        ("ts", "try { work() } catch (e) { throw new B(e) }\n"),
        ("js", "try { work() } catch { throw 1 }\n"),
    ] {
        assert_eq!(handlers(end, part), ["run 1 -> 1"], "{part}");
    }
    for (end, part) in [
        ("py", "    try: work()\n    except A: pass\n"),
        (
            "py",
            "    try: work()\n    except A:\n        log()\n        raise\n",
        ),
        (
            "py",
            "    try: work()\n    except A:\n        if b: raise\n",
        ),
        ("ts", "try { work() } catch (e) { log(e); throw e }\n"),
        ("ts", "try { work() } catch (e) { throw a ? b : c }\n"),
    ] {
        assert!(handlers(end, part)[0].ends_with('!'), "{part}");
    }
}

/// A function with ten branches at the base.
fn ten(language: &str, more: &str) -> String {
    let mut body: Vec<Part> = (0..9)
        .map(|_| Part::If(1, vec![Part::Call], None))
        .collect();
    body.push(Part::Call);
    let head = if language == "go" { "package a\n" } else { "" };
    let text = program::written(&body, language).join("\n");
    head.to_owned() + &text.replace("work ( )", &format!("work ( ){more}")) + "\n"
}

#[test]
fn a_doubt_never_becomes_a_pass() {
    // What is written there is no code, so the ways through it are not known.
    let marks = [
        ("rs", " ; let = = ;"),
        ("ts", " ; let = = ;"),
        ("go", " ; := := "),
        ("py", " ; = = 1"),
    ];
    for (language, mark) in marks {
        let path = format!("a.{language}");
        let (good, bad) = (ten(language, ""), ten(language, mark));
        for row in [
            BRANCHES,
            "nesting-depth",
            "function-length",
            "maintainability-index",
        ] {
            let base = judged(row, &[(&path, &bad)], Some(&[(&path, &good)]));
            let texts = told(&base);
            let is_open = texts == ["unknown"]
                || texts
                    .iter()
                    .all(|text| text.contains("at least") && text.ends_with(['?', '!']))
                || (row == "function-length" && base.crossings == [Crossing::TooFew]);
            assert!(is_open, "{row} in {language}: {texts:?}");
            // A base that nobody can read makes no function worse.
            let after = change(row, &path, &bad, &good);
            assert!(
                !after.concat().contains('!'),
                "{row} in {language}: {after:?}"
            );
            assert_ne!(after, ["unchanged"], "{row} in {language}");
            let alone = judged(row, &[(&path, &good)], None).outcome;
            let Outcome::Unknown { why, .. } = alone else {
                panic!("{row} in {language} without a base: {alone:?}");
            };
            assert!(why.contains(&Reason::NoMergeBase), "{why:?}");
        }
    }
}

#[test]
fn a_function_with_the_same_text_is_not_of_the_change() {
    for language in LANGUAGES {
        let path = format!("a.{language}");
        let text = ten(language, "");
        let mark = if language == "py" { "#" } else { "//" };
        let more = format!("{text}{mark} why\n");
        assert_eq!(change(BRANCHES, &path, &text, &more), ["unchanged"]);
    }
}

/// The old function can stand in the part that nobody read.
#[test]
fn a_function_that_can_have_been_there_is_not_new() {
    let now = ten("py", "").replace("run", "walk") + "    if ready: work()\n";
    for (base, before) in [
        ("x = = 1\n", "unknown"),
        ("def walk(:\n    = =\n", "at least 1"),
    ] {
        let got = change(BRANCHES, "a.py", base, &now);
        assert_eq!(got, [format!("walk {before} -> 11?")], "{base}");
    }
}

#[test]
fn a_type_in_a_file_with_an_unread_part_has_an_open_value() {
    let row = "wmc-nom-fields";
    let good = "class Door:\n    def open(self): pass\n";
    let bad = format!("{good}x = = 1\n");
    assert_eq!(change(row, "a.py", good, &bad), ["Door 1 -> at least 1"]);
    // The class can have stood in the part that is lost, also in a file that is gone.
    let gone = judged(row, &[("b.py", good)], Some(&[("a.py", "x = = 1\n")]));
    assert_eq!(told(&gone), ["Door unknown -> 1"]);
}

/// A count stops at the end of its type.
#[test]
fn a_count_that_is_full_is_a_lower_bound() {
    let calls = |count: usize| "def run():\n".to_owned() + &"    work()\n".repeat(count);
    let of = |text: &str| told(&judged(BRANCHES, &[("a.py", text)], Some(&[])));
    assert_eq!(of(&calls(65_534)), ["run new -> 1"]);
    assert_eq!(of(&calls(65_535)), ["run new -> at least 1?"]);
}
