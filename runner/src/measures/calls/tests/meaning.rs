//! Pairs of project folders relying on the same convention.
use crate::engine::answer::{Newness, Outcome, Reason};
use crate::measures::shape::tests::judged;
const ROW: &str = "connascence";
type Files<'a> = &'a [(&'a str, &'a str)];

fn report(old: Files<'_>, new: Files<'_>) -> Outcome {
    judged(ROW, new, Some(old)).outcome
}
fn pair(out: Outcome, path: &str, line: u32, partner: &str, kind: &str) {
    let Outcome::Found { rows, open, .. } = out else {
        panic!("{out:?}")
    };
    assert!(open.is_empty(), "{open:?}");
    let new = rows
        .iter()
        .filter(|(_, n)| *n == Newness::New)
        .collect::<Vec<_>>();
    assert_eq!(new.len(), 1, "{rows:?}");
    let found = &new[0].0;
    assert_eq!(
        found.place.path.as_deref(),
        Some(std::path::Path::new(path))
    );
    assert_eq!(found.place.lines.unwrap().first, line);
    assert!(
        found.text.contains(partner) && found.text.contains(kind),
        "{found:?}"
    );
    assert!(!format!("{found:?}").contains("7421"));
    assert!(!format!("{found:?}").contains("private_word"));
}
fn quiet(out: Outcome) {
    match out {
        Outcome::Clear { .. } => {}
        Outcome::Found { rows, open, .. } => {
            assert!(open.is_empty(), "{open:?}");
            assert!(rows.iter().all(|(_, n)| *n == Newness::Old), "{rows:?}");
        }
        Outcome::Unchanged { .. }
        | Outcome::NoneNew { .. }
        | Outcome::Unknown { .. }
        | Outcome::NotHere => panic!("{out:?}"),
    }
}

#[test]
fn the_changed_side_points_to_the_other_comparison() {
    let old = [("right/app.rs", "fn ok(code:i32)->bool { code==7421 }")];
    let new = [
        old[0],
        (
            "left/act.rs",
            "fn fail(status:i32)->bool {\n    status!=7421\n}",
        ),
    ];
    pair(
        report(&old, &new),
        "left/act.rs",
        2,
        "right/app.rs:1",
        "value",
    );
}

#[test]
fn format_strings_are_not_quoted_in_the_finding() {
    let old = [(
        "a/send.py",
        "def send(x): return 'private_word-{}'.format(x)",
    )];
    let new = [
        old[0],
        (
            "b/read.py",
            "def read(y):\n    return \"private_word-{}\".format(y)",
        ),
    ];
    pair(report(&old, &new), "b/read.py", 2, "a/send.py:1", "format");
}

#[test]
fn a_table_is_one_link_not_one_per_entry() {
    let old = [("one/data.ts", "export const pinned=[7100,7421,8182];")];
    let new = [old[0], ("two/retry.ts", "const codes = [7100,7421,8182];")];
    pair(
        report(&old, &new),
        "two/retry.ts",
        1,
        "one/data.ts:1",
        "table",
    );
}

#[test]
fn go_compared_strings_have_shared_meaning() {
    let old = [(
        "one/data.go",
        "package one\nfunc Check(code string)bool{return code==\"private_word_status\"}",
    )];
    let new = [
        old[0],
        (
            "two/retry.go",
            "package two\nfunc Retry(x string)bool{return x==\"private_word_status\"}",
        ),
    ];
    pair(
        report(&old, &new),
        "two/retry.go",
        2,
        "one/data.go:2",
        "value",
    );
}

#[test]
fn common_values_do_not_link_folders() {
    for text in ["0", "1", "100", "''", "-1"] {
        let body = format!("def test_value(n): return n=={text}");
        let old = [("one/act.py", body.as_str())];
        quiet(report(&old, &[old[0], ("two/act.py", body.as_str())]));
    }
}
#[test]
fn the_same_folder_has_no_link() {
    let old = [("a/old.py", "def read(x): return x==7421")];
    quiet(report(
        &old,
        &[old[0], ("a/new.py", "def send(x): return x==7421")],
    ));
}
#[test]
fn changed_indentation_does_not_make_another_pair() {
    let old = [
        ("a/old.py", "def read(x): return x==7421"),
        ("b/new.py", "def send(x): return x==7421"),
    ];
    quiet(report(
        &old,
        &[old[0], ("b/new.py", "def send(x):\n    return x==7421")],
    ));
}
#[test]
fn two_uses_in_one_folder_need_only_one_question() {
    let old = [("z/old.py", "def read(x): return x==7421")];
    let new = [
        old[0],
        (
            "a/app.py",
            "def send(x): return x==7421\ndef copy(x): return x==7421",
        ),
    ];
    pair(report(&old, &new), "a/app.py", 1, "z/old.py:1", "value");
}
#[test]
fn positional_arguments_are_a_convention_across_an_import() {
    let old = [("core/draw.py", "def draw(x,y,z): return x+y+z")];
    let new = [
        old[0],
        (
            "app/view.py",
            "from core.draw import draw\ndef run(a,b,c): return draw(a,b,c)",
        ),
    ];
    pair(
        report(&old, &new),
        "app/view.py",
        2,
        "core/draw.py:1",
        "order",
    );
}

#[test]
fn two_positional_arguments_or_explicit_keywords_are_quiet() {
    let old = [("core/draw.py", "def draw(x,y,z=0): return x+y+z")];
    for args in ["a,b", "x=a,y=b,z=c"] {
        let changed = format!("from core.draw import draw\ndef run(a,b,c): return draw({args})");
        quiet(report(&old, &[old[0], ("app/view.py", &changed)]));
    }
}
#[test]
fn unknown_targets_are_not_assumed_to_be_the_same_function() {
    let text = "def run(a,b,c): return target.dispatch(a,b,c)";
    let out = report(&[], &[("a/x.py", text), ("b/y.py", text)]);
    assert!(
        matches!(out,Outcome::Unknown{ref why,..} if why.contains(&Reason::UnclearLink)),
        "{out:?}"
    );
}
#[test]
fn missing_history_is_not_an_entirely_new_project() {
    let out = judged(ROW, &[("a/x.py", "x=7421"), ("b/y.py", "z=7421")], None).outcome;
    assert!(
        matches!(out,Outcome::Unknown{ref why,..} if why.contains(&Reason::NoMergeBase)),
        "{out:?}"
    );
}
#[test]
fn a_number_and_a_string_do_not_mean_the_same_thing() {
    let old = [("a/line.py", "def first(x): return x==7421")];
    quiet(report(
        &old,
        &[old[0], ("b/second.py", "def second(x): return x=='7421'")],
    ));
}

#[test]
fn an_unresolved_call_at_the_base_can_hide_the_same_convention() {
    let old = [
        ("core/draw.py", "def draw(x,y,z): return x+y+z"),
        ("app/view.py", "def run(a,b,c): return draw(a,b,c)"),
    ];
    let new = [
        old[0],
        (
            "app/view.py",
            "from core.draw import draw\ndef run(a,b,c): return draw(a,b,c)",
        ),
    ];
    let out = report(&old, &new);
    let Outcome::Found { rows, .. } = out else {
        panic!("{out:?}")
    };
    assert!(
        matches!(rows.as_slice(),[(_,Newness::NotKnown(gap))] if gap.reason==Reason::UnclearLink),
        "{rows:?}"
    );
}

#[test]
fn moving_the_same_table_to_a_new_line_does_not_change_its_contents() {
    let old = [
        ("a/data.py", "codes = [7410,7421]"),
        ("b/data.py", "codes = [7410,7421]"),
    ];
    quiet(report(
        &old,
        &[old[0], ("b/data.py", "codes = [\n    7410,\n    7421,\n]")],
    ));
}
#[test]
fn a_new_caller_can_compare_the_order_with_an_existing_caller() {
    let old = [
        ("core/draw.py", "def draw(x,y,z): return x+y+z"),
        (
            "old/log.py",
            "from core.draw import draw\ndef past(x,y,z): return draw(x,y,z)",
        ),
    ];
    let new = [
        old[0],
        old[1],
        (
            "app/view.py",
            "from core.draw import draw\ndef run(a,b,c): return draw(a,b,c)",
        ),
    ];
    pair(
        report(&old, &new),
        "app/view.py",
        2,
        "old/log.py:2",
        "order",
    );
}

#[test]
fn two_rust_imports_into_submodules_share_an_argument_order() {
    let old = [
        ("src/lib.rs", "pub mod left; pub mod right; pub mod calc;"),
        ("src/calc.rs", "pub fn mix(x:i32,y:i32,z:i32)->i32{x+y+z}"),
        ("src/left/mod.rs", "pub mod app;"),
        ("src/right/mod.rs", "pub mod app;"),
        (
            "src/left/app.rs",
            "use crate::calc::mix;\npub fn test(a:i32,b:i32,c:i32)->i32{mix(a,b,c)}",
        ),
    ];
    let new = [
        old[0],
        old[1],
        old[2],
        old[3],
        old[4],
        (
            "src/right/app.rs",
            "use crate::calc::mix;\npub fn run(a:i32,b:i32,c:i32)->i32{mix(a,b,c)}",
        ),
    ];
    pair(
        report(&old, &new),
        "src/right/app.rs",
        2,
        "src/left/app.rs:2",
        "order",
    );
}

#[test]
fn template_holes_allow_different_parameter_names() {
    let old = [(
        "a/send.ts",
        "function send(x:number,s:string){return `private_word-${x}.${s}`;}",
    )];
    let new = [
        old[0],
        (
            "b/map.ts",
            "function map(n:number,t:string){\n    return `private_word-${n}.${t}`;}",
        ),
    ];
    pair(report(&old, &new), "b/map.ts", 2, "a/send.ts:1", "format");
}
#[test]
fn rust_needs_one_declared_module_chain_and_no_shadow() {
    let base = [
        ("src/lib.rs", "pub mod left; pub mod calc;"),
        ("src/calc.rs", "pub fn mix(x:i32,y:i32,z:i32)->i32{x+y+z}"),
    ];
    let caller = (
        "src/left/mod.rs",
        "use crate::calc::mix;\npub fn run(a:i32,b:i32,c:i32)->i32{mix(a,b,c)}",
    );
    let other = ("src/main.rs", "mod left; mod calc; fn main() {}");
    let out = report(&base, &[base[0], base[1], caller, other]);
    assert!(
        matches!(out,Outcome::Unknown{ref why,..} if why.contains(&Reason::UnclearLink)),
        "{out:?}"
    );
    let shadowed = report(
        &base,
        &[
            base[0],
            base[1],
            (
                caller.0,
                "use crate::calc::mix;\npub fn run(mix:fn(i32,i32,i32)->i32)->i32{mix(1,1,1)}",
            ),
        ],
    );
    assert!(
        !matches!(&shadowed,Outcome::Found{rows,..} if rows.iter().any(|r|r.1==Newness::New)),
        "{shadowed:?}"
    );
}
