//! Real tests of small projects, from the change to the report.

use std::time::{Duration, Instant};

use super::*;
use crate::engine::{Limits, sources};
use crate::fixture::Fixture;

mod unasked;

#[test]
fn the_language_with_most_places_comes_last_and_gets_the_time_that_is_left() {
    let fixture = rust(
        "mutants_turns",
        "pub fn a(b: u8) -> bool { b < 7 }\npub fn c(d: u8) -> bool { d < 7 }\n",
        "",
    );
    fixture.write("own.py", "def is_old(age):\n    return age < 7\n");
    let set = sources(fixture.root(), Some("main"), &Limits::gate()).unwrap();
    let clock = Clock::new(Instant::now(), None);
    let found = list(&set, ReportScope::Change, clock);
    let turns = turns(&found.all).into_iter().map(|(language, _)| language);
    let turns: Vec<Language> = turns.collect();
    assert_eq!(turns, [Language::Python, Language::Rust]);
}

/// The report about the open edits of `fixture`, or `None` where this computer has no sandbox.
fn tried(fixture: &Fixture, scope: ReportScope) -> Option<MutantReport> {
    let set = sources(fixture.root(), Some("main"), &Limits::gate()).unwrap();
    let name = fixture.root().file_name().unwrap().to_str().unwrap();
    let rooms = Fixture::outside_home(&format!("{name}_rooms"));
    let ask = Ask {
        sources: &set,
        scope,
        clock: Clock::new(Instant::now(), Some(Duration::from_secs(240))),
        rooms: Some(rooms.root()),
    };
    match run(&ask) {
        Ok(report) => Some(report),
        Err(refusal) => {
            let is_needed = std::env::var_os("HARNESS_NEEDS_SANDBOX").is_some();
            assert!(!is_needed, "{refusal:?}");
            let is_missing = refusal.why.contains("sandbox");
            assert!(is_missing, "{refusal:?}");
            // This Mac has one, unless the tests themselves run in a sandbox.
            assert!(refusal.why.contains("inside of another") || !cfg!(target_os = "macos"));
            None
        }
    }
}

/// `line: state now` of each mutant.
fn said(report: &MutantReport) -> Vec<String> {
    let line = |own: &Mutant| format!("{}: {:?} {}", own.line, own.state, own.now);
    report.mutants.iter().map(line).collect()
}

const MANIFEST: &str = "[package]\nname = \"app\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\n\
                        [lints.rust]\nunsafe_code = \"forbid\"\nunused = \"deny\"\n";

/// A crate whose change is the function `code`, with the tests `tests`.
fn rust(name: &str, code: &str, tests: &str) -> Fixture {
    let fixture = Fixture::outside_home(name);
    fixture.git_init();
    fixture.write("Cargo.toml", MANIFEST);
    fixture.write(".gitignore", "target\n");
    fixture.write("src/lib.rs", "");
    fixture.commit("feat: start");
    let tests = format!("#[cfg(test)]\nmod tests {{\n    use super::*;\n{tests}}}\n");
    fixture.write("src/lib.rs", &format!("{code}{tests}"));
    fixture
}

#[test]
fn an_edge_that_no_test_checks_is_found_and_a_checked_one_is_not() {
    let code = "pub fn is_small(size: u32) -> bool {\n    size < 10\n}\n\
                pub fn is_old(age: u32) -> bool {\n    age < 10\n}\n";
    let tests = "    #[test]\n    fn small() {\n        assert!(is_small(3) && !is_small(30));\n    }\n\
                 \x20   #[test]\n    fn old() {\n        assert!(is_old(9) && !is_old(10));\n    }\n";
    let fixture = rust("mutants_rust_edge", code, tests);
    let before = fixture.files();
    let Some(report) = tried(&fixture, ReportScope::Change) else {
        return;
    };
    assert_eq!(
        said(&report),
        [
            "1: Noticed true",
            "1: Noticed false",
            "2: Survived size <= 10",
            "4: Noticed true",
            "4: Noticed false",
            "5: Noticed age <= 10",
        ]
    );
    let found = &report.mutants[2];
    assert_eq!(found.reached_by, ["tests::small"]);
    assert_eq!(found.advice, "write a test where `size` equals `10`");
    assert!(report.mutants[5].new_tests_only);
    assert_eq!((report.tests_asked, report.tests_all), (2, 2));
    assert_eq!(fixture.files(), before, "the checkout stays as it is");
}

#[test]
fn a_mutant_that_does_not_compile_is_left_out_and_the_others_are_tried() {
    // `Wrap` has no value for `&&`, and nothing tells that before the compiler does.
    let code = "pub struct Wrap(u8);\nimpl std::ops::Not for Wrap { type Output = bool; fn not(self) -> bool { self.0 == 0 } }\n\
                pub fn a(on: bool) -> u8 {\n    let own = Wrap(1);\n    if !own == on {\n        1\n    } else {\n        2\n    }\n}\n\
                pub fn b<'a>(list: &mut Vec<&'a str>) -> Option<&'a str> {\n    let last;\n    last = list.pop();\n    put(list);\n    last\n}\n\
                fn put(list: &mut Vec<&str>) { list.push(\"x\") }\n";
    let tests = "    #[test]\n    fn both() {\n        assert_eq!(a(true), 2);\n        \
                 let mut own = vec![\"y\"];\n        assert_eq!(b(&mut own), Some(\"y\"));\n    }\n";
    let fixture = rust("mutants_rust_refused", code, tests);
    let Some(report) = tried(&fixture, ReportScope::Change) else {
        return;
    };
    let left = said(&report);
    assert!(left.contains(&"14: Survived ".to_owned()), "{left:?}");
}

#[test]
fn a_mutant_that_hangs_deletes_or_writes_does_no_harm() {
    let code = "pub fn count(limit: u32) -> u32 {\n    let mut own = 0;\n    loop {\n        \
                step(&mut own);\n        if own >= limit {\n            return own;\n        }\n    }\n}\n\
                fn step(own: &mut u32) {\n    *own += 1;\n}\n\
                pub fn clear(root: &std::path::Path, name: Option<&str>, force: bool) {\n    \
                let mut path = root.to_path_buf();\n    \
                path.push(name.unwrap_or(\"none\"));\n    \
                if force {\n        path.pop();\n        path.pop();\n        \
                let _ = std::fs::remove_dir_all(&path);\n        \
                let _ = std::fs::write(path.join(\"new\"), \"x\");\n    }\n}\n";
    // The folder of the test is the checkout itself.
    let fixture = rust("mutants_rust_harm", code, "");
    let root = fixture.root().display().to_string();
    let tests = format!(
        "#[cfg(test)]\nmod tests {{\n    use super::*;\n    #[test]\n    fn counts() {{\n        \
         assert_eq!(count(3), 3);\n    }}\n    #[test]\n    fn clears() {{\n        \
         clear(std::path::Path::new(\"{root}/src\"), None, false);\n    }}\n}}\n"
    );
    fixture.write("src/lib.rs", &format!("{code}{tests}"));
    let before = fixture.files();
    let Some(report) = tried(&fixture, ReportScope::Change) else {
        return;
    };
    let left = said(&report);
    assert!(
        left.contains(&"4: Slow ".to_owned()),
        "an endless loop: {left:?}"
    );
    assert!(left.contains(&"16: Survived !force".to_owned()), "{left:?}");
    assert_eq!(fixture.files(), before, "the checkout stays as it is");
}

#[test]
fn programs_below_tests_are_asked_too_and_their_threads_and_programs_have_no_name() {
    let code = "pub fn half(size: u32) -> u32 {\n    if size > 4 {\n        return size / 2;\n    }\n    size\n}\n\
                pub fn far(size: u32) -> bool {\n    size == 1\n}\n\
                pub fn deep(size: u32) -> bool {\n    size == 2\n}\n";
    let fixture = rust("mutants_rust_programs", code, "");
    fixture.write(
        "src/main.rs",
        "fn main() {\n    assert!(app::deep(2));\n    app::half(8);\n}\n",
    );
    fixture.write(
        "tests/whole.rs",
        "#[test]\nfn halves() {\n    assert_eq!(app::half(8), 4);\n}\n#[test]\nfn is_far() {\n    \
         assert!(std::thread::spawn(|| app::far(1)).join().unwrap());\n}\n#[test]\nfn starts() {\n    \
         let own = std::process::Command::new(env!(\"CARGO_BIN_EXE_app\")).status();\n    \
         assert!(own.unwrap().success());\n}\n",
    );
    let Some(report) = tried(&fixture, ReportScope::Change) else {
        return;
    };
    let left = said(&report);
    assert!(
        left.contains(&"2: Survived size >= 4".to_owned()),
        "{left:?}"
    );
    assert!(
        left.contains(&"8: Noticed size != 1".to_owned()),
        "a thread of a test: {left:?}"
    );
    assert!(
        left.contains(&"11: Noticed size != 2".to_owned()),
        "a program that a test starts: {left:?}"
    );
}

#[test]
fn a_package_with_only_a_program_is_tried_beside_a_library() {
    let code = "pub fn is_old(age: u32) -> bool {\n    age < 7\n}\n";
    let tests = "    #[test]\n    fn old() {\n        assert!(is_old(6) && !is_old(7));\n    }\n";
    let fixture = rust("mutants_rust_program_only", code, tests);
    let manifest = MANIFEST.replace("\"app\"", "\"tool\"");
    assert_ne!(manifest, MANIFEST);
    fixture.write("tool/Cargo.toml", &manifest);
    fixture.write(
        "tool/src/main.rs",
        "fn main() {\n    assert!(is_small(1));\n}\nfn is_small(size: u32) -> bool {\n    size < 10\n}\n\
         #[test]\nfn small() {\n    assert!(is_small(3) && !is_small(30));\n}\n",
    );
    let Some(report) = tried(&fixture, ReportScope::Change) else {
        return;
    };
    let left = said(&report);
    assert!(left.contains(&"2: Noticed age <= 7".to_owned()), "{left:?}");
    assert!(
        left.contains(&"5: Survived size <= 10".to_owned()),
        "{left:?}"
    );
}

#[test]
fn a_package_is_tried_beside_an_older_one_with_its_name() {
    let code = "pub fn is_old(age: u32) -> bool {\n    age < old::limit()\n}\n";
    let tests =
        "    #[test]\n    fn old_one() {\n        assert!(is_old(6) && !is_old(7));\n    }\n";
    let fixture = rust("mutants_rust_same_name", "", "");
    let more = "\n[workspace]\nexclude = [\"before\"]\n\n[dependencies]\n\
                old = { package = \"app\", path = \"before\" }\n";
    fixture.write("Cargo.toml", &format!("{MANIFEST}{more}"));
    let before = MANIFEST.replace("0.1.0", "0.0.9");
    fixture.write("before/Cargo.toml", &before);
    fixture.write("before/src/lib.rs", "pub fn limit() -> u32 { 7 }\n");
    fixture.commit("feat: start again");
    let tests = format!("#[cfg(test)]\nmod tests {{\n    use super::*;\n{tests}}}\n");
    fixture.write("src/lib.rs", &format!("{code}{tests}"));
    let Some(report) = tried(&fixture, ReportScope::Change) else {
        return;
    };
    let left = said(&report);
    let own = "2: Noticed age <= old::limit()".to_owned();
    assert!(left.contains(&own), "{left:?}");
}

#[test]
fn a_sample_asks_the_compiler_which_survivors_are_the_same_program() {
    // `<=` in `least` gives the same number, which its text does not show, and `is_small` has no test for its edge. The compiler
    // writes no code for `first`, so it cannot answer there.
    let code = "pub fn least(a: u32, b: u32) -> u32 {\n    let is_less = a < b;\n    if is_less { a } else { b }\n}\n\
                #[inline(never)]\npub fn is_small(size: u32) -> bool {\n    size < 10\n}\n\
                pub fn first<T: PartialOrd>(a: T, b: T) -> bool {\n    a < b\n}\n";
    let tests = "    #[test]\n    fn all() {\n        assert_eq!(least(1, 2) + least(4, 3), 4);\n        \
                 assert!(is_small(3) && !is_small(30));\n        assert!(first(1, 2) && !first(2, 1));\n    }\n";
    let fixture = rust("mutants_rust_equal", code, tests);
    let Some(report) = tried(&fixture, ReportScope::Sample) else {
        return;
    };
    let left = said(&report);
    assert!(left.contains(&"2: Equal a <= b".to_owned()), "{left:?}");
    assert!(
        left.contains(&"7: Survived size <= 10".to_owned()),
        "{left:?}"
    );
    assert!(left.contains(&"10: Survived a <= b".to_owned()), "{left:?}");
    assert_eq!(report.compared, Some(2), "nobody can tell about `first`");
}

#[test]
fn a_helper_that_a_new_caller_uses_is_tried_before_and_after_the_change() {
    let helper = "pub fn rate(size: u32) -> u32 {\n    if size > 5 { 2 } else { 1 }\n}\n\
                  pub fn is_old(age: u32) -> bool {\n    age >= 7\n}\n";
    let tests = |more: &str| {
        format!(
            "#[cfg(test)]\nmod tests {{\n    use super::*;\n    #[test]\n    fn old() {{\n        \
             assert!(is_old(7) && !is_old(6));\n        assert_eq!(rate(9), 2);\n    }}\n{more}}}\n"
        )
    };
    let fixture = Fixture::outside_home("mutants_both_sides");
    fixture.git_init();
    fixture.write("Cargo.toml", MANIFEST);
    fixture.write(".gitignore", "target\n");
    fixture.write("src/lib.rs", &format!("{helper}{}", tests("")));
    fixture.commit("feat: start");
    let caller = "pub fn price(size: u32) -> u32 {\n    size * rate(size)\n}\n";
    let new = "    #[test]\n    fn sells() {\n        assert_eq!(price(5), 5);\n    }\n";
    fixture.write("src/lib.rs", &format!("{helper}{caller}{}", tests(new)));
    let Some(report) = tried(&fixture, ReportScope::Sample) else {
        return;
    };
    let line = |at: u32| {
        let own = report.both_sides.iter().filter(|own| own.line == at);
        own.map(|own| (own.noticed_by.join(" "), own.noticed_before.join(" ")))
            .collect::<Vec<_>>()
    };
    let pair = |now: &str, before: &str| (now.to_owned(), before.to_owned());
    let (rate, old) = (line(2), line(5));
    assert!(
        rate.contains(&pair("tests::sells", "")),
        "only the new caller shows it: {rate:?}"
    );
    assert_eq!(old, [pair("tests::old", "tests::old")]);
}

#[test]
fn tree_lookup_shares_the_start_path_with_source_readers() {
    let project = rust("mutants_launch", "fn sample() {}", "");
    let root = project.root();
    let before = crate::launch::STARTS.get();
    assert!(tree_of(root, "HEAD").is_some());
    assert_eq!(crate::launch::STARTS.get() - before, 1);
}
