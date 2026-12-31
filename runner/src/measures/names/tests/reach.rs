//! Which parts of the program can still be reached after an edit?

use super::{Newness, Outcome, judge};

const LOST: &str = "orphans-of-change";
const UNUSED: &str = "unused-code";

fn new_names(row: &str, before: &[(&str, &str)], after: &[(&str, &str)]) -> Vec<String> {
    let result = judge(row, Some(before), after);
    match result {
        Outcome::Clear { .. } => Vec::new(),
        Outcome::Found { rows, open, .. } => {
            assert!(open.is_empty(), "{open:?}");
            let mut names = Vec::new();
            for (hit, age) in rows {
                assert_eq!(age, Newness::New, "{hit:?}");
                names.push(hit.place.name.as_deref().unwrap().to_string());
            }
            names.sort();
            names
        }
        Outcome::Unchanged { .. }
        | Outcome::NoneNew { .. }
        | Outcome::Unknown { .. }
        | Outcome::NotHere => panic!("{result:?}"),
    }
}

#[test]
fn old_dead_code_and_new_dead_code_are_different() {
    let old = [("main.rs", "fn main() {} fn old() {}")];
    let new = [("main.rs", "fn main() {} fn old() {} fn fresh() {}")];
    assert_eq!(new_names(UNUSED, &old, &new), ["fresh"]);
    assert_eq!(new_names(LOST, &old, &new), Vec::<String>::new());
}

#[test]
fn dropping_a_root_orphans_the_chain_including_a_cycle() {
    let calls = "fn first() { second(); } fn second() { first(); tail(); } fn tail() {}";
    let old = format!("fn main() {{ first(); }} {calls}");
    let new = format!("fn main() {{}} {calls}");
    let old = [("main.rs", old.as_str())];
    let new = [("main.rs", new.as_str())];
    assert_eq!(new_names(LOST, &old, &new), ["first", "second", "tail"]);
    assert_eq!(new_names(UNUSED, &old, &new), Vec::<String>::new());
}

#[test]
fn a_new_cycle_is_unreachable_even_with_two_internal_users() {
    let new = [(
        "bits.ts",
        "function stepA() {stepB();} function stepB() {stepA();}",
    )];
    assert_eq!(new_names(UNUSED, &[], &new), ["stepA", "stepB"]);
}

#[test]
fn changing_only_a_caller_can_orphan_an_unchanged_function() {
    let shared = ("work.go", "package main\nfunc turn() {}");
    let old = [shared, ("main.go", "package main\nfunc main(){ turn() }")];
    let new = [shared, ("main.go", "package main\nfunc main(){}")];
    assert_eq!(new_names(LOST, &old, &new), ["turn"]);
    let moved = [
        shared,
        ("main.go", "package main\nfunc main(){ run() }"),
        ("run.go", "package main\nfunc run(){ turn() }"),
    ];
    assert_eq!(new_names(LOST, &old, &moved), Vec::<String>::new());
}

#[test]
fn test_runners_and_handlers_are_entry_points() {
    let files = [
        (
            "lib.rs",
            "#[test]\nfn round_trip(){ helper(); } fn helper() {}\n#[start_up]\nfn hook() {}",
        ),
        ("routes.py", "@app.route('/')\ndef _start(): pass\n"),
        (
            "session.ts",
            "function registered() {}\nregistry.add(registered);",
        ),
    ];
    assert_eq!(new_names(UNUSED, &[], &files), Vec::<String>::new());
}

#[test]
fn a_move_with_the_same_body_is_not_new_code() {
    let code = "fn keep(){ let value = 123; }";
    assert_eq!(
        new_names(UNUSED, &[("a.rs", code)], &[("b.rs", code)]),
        Vec::<String>::new()
    );
}

#[test]
fn a_missing_base_cannot_clear_a_comparison() {
    for row in [UNUSED, LOST] {
        assert!(matches!(
            judge(row, None, &[("main.rs", "fn main() {}")]),
            Outcome::Unknown { .. }
        ));
    }
}

#[test]
fn an_attribute_can_register_one_handler_without_registering_the_next() {
    let code = "#[start_up] fn init_log() {} fn forgot() {}\nfn other() {}";
    assert_eq!(
        new_names(UNUSED, &[], &[("lib.rs", code)]),
        ["forgot", "other"]
    );
}

#[test]
fn configured_names_are_roots() {
    let code = "def _hook(): pass\ndef _other(): pass";
    let config = "[project.scripts]\nlaunch = \"worker:_hook\"";
    assert_eq!(
        new_names(
            UNUSED,
            &[],
            &[("worker.py", code), ("pyproject.toml", config)]
        ),
        ["_other"]
    );
}

#[test]
fn a_dynamic_receiver_does_not_name_one_implementation() {
    let before = [(
        "m.py",
        "class Runner:\n    def _save(self): pass\ndef run(x): x._save()",
    )];
    let after = [(
        "m.py",
        "class Runner:\n    def _save(self): pass\ndef run(x): pass",
    )];
    assert_eq!(new_names(LOST, &before, &after), Vec::<String>::new());
}

#[test]
fn a_missing_import_could_be_the_last_user() {
    let code = "from .missing import _helper\ndef _helper(): pass";
    let got = judge(UNUSED, Some(&[]), &[("m.py", code)]);
    assert!(matches!(got, Outcome::Unknown { .. }), "{got:?}");
}

#[test]
fn the_only_caller_is_a_test() {
    let code = "fn read_seed() {}\n#[test]\nfn smoke() { read_seed(); }";
    assert_eq!(
        new_names(UNUSED, &[], &[("lib.rs", code)]),
        Vec::<String>::new()
    );
}

#[test]
fn visible_exports_do_not_keep_an_unrelated_private_function_alive() {
    let code = "function build() {} export {build}; function unused() {}";
    assert_eq!(new_names(UNUSED, &[], &[("core.ts", code)]), ["unused"]);
}

#[test]
fn a_deleted_reference_can_orphan_a_chain_that_was_never_called_from_main() {
    let calls = "fn first() { tail(); } fn tail() {}";
    let old = format!("fn detached() {{ first(); }} {calls}");
    let new = format!("fn detached() {{}} {calls}");
    assert_eq!(
        new_names(LOST, &[("bits.rs", &old)], &[("bits.rs", &new)]),
        ["first", "tail"]
    );
}

#[test]
fn a_moved_user_preserves_the_last_reference_even_in_a_detached_chain() {
    let calls = "fn first() { tail(); } fn tail() {}";
    let old = format!("fn detached() {{ first(); }} {calls}");
    let new = format!("fn moved() {{ first(); }} {calls}");
    assert_eq!(
        new_names(LOST, &[("bits.rs", &old)], &[("bits.rs", &new)]),
        Vec::<String>::new()
    );
}

#[test]
fn a_shared_leaf_has_another_user_even_after_a_chain_is_removed() {
    let calls = "fn first() { tail(); } fn other(){tail();} fn tail() {}";
    let old = format!("fn run() {{ first(); }} {calls}");
    let new = format!("fn run() {{}} {calls}");
    assert_eq!(
        new_names(LOST, &[("bits.rs", &old)], &[("bits.rs", &new)]),
        ["first"]
    );
}

#[test]
fn a_large_cycle_is_walked_once() {
    use std::fmt::Write;
    crate::counted::assert_linear(200, |n| {
        let mut ring = String::new();
        for i in 0..n {
            writeln!(ring, "fn part{i}() {{ part{}(); }}", (i + 1) % n).unwrap();
        }
        let old = format!("fn main() {{ part0(); }}\n{ring}");
        let new = format!("fn main() {{ }}\n{ring}");
        assert_eq!(
            new_names(LOST, &[("main.rs", &old)], &[("main.rs", &new)]).len(),
            n
        );
    });
}

#[test]
fn a_handler_registered_by_a_multiline_decorator_is_live() {
    let code = "@registry.add(\n    route,\n    option,\n)\ndef _start(): pass\n";
    assert_eq!(
        new_names(UNUSED, &[], &[("hooks.py", code)]),
        Vec::<String>::new()
    );
}

#[test]
fn an_unread_file_may_have_the_only_use() {
    let got = judge(
        UNUSED,
        Some(&[]),
        &[("core.ts", "function ready(){}"), ("user.ts", "/*")],
    );
    assert!(matches!(got, Outcome::Unknown { .. }), "{got:?}");
}

#[test]
fn a_new_member_of_an_orphaned_cycle_never_had_a_caller_at_the_base() {
    let old = [("main.rs", "fn main(){ first(); } fn first() {}")];
    let new = [(
        "main.rs",
        "fn main() {} fn first(){ second(); } fn second(){ first(); }",
    )];
    assert_eq!(new_names(LOST, &old, &new), ["first"]);
    assert_eq!(new_names(UNUSED, &old, &new), ["second"]);
}

#[test]
fn unrelated_edits_do_not_orphan_a_previously_detached_cycle() {
    let old = [("bits.rs", "fn first(){ second(); } fn second(){ first(); }")];
    let new = [(
        "bits.rs",
        "fn first(){ second(); } fn second(){ first(); } pub fn noop() {}",
    )];
    assert_eq!(new_names(LOST, &old, &new), Vec::<String>::new());
}

#[test]
fn a_rust_import_can_move_to_the_sibling_that_now_calls_the_helper() {
    let root = (
        "src/lib.rs",
        "pub mod left; pub mod right; pub fn turn() {}",
    );
    let before = [
        root,
        ("src/left.rs", "use crate::turn; pub fn draw() { turn(); }"),
        ("src/right.rs", "pub fn show() {}"),
    ];
    let after = [
        root,
        ("src/left.rs", "pub fn draw() {}"),
        ("src/right.rs", "use crate::turn; pub fn show() { turn(); }"),
    ];
    assert_eq!(new_names(LOST, &before, &after), Vec::<String>::new());
}

#[test]
fn a_missing_or_ambiguous_rust_module_still_leaves_a_gap() {
    let root = ("src/lib.rs", "pub mod left; fn helper() {}");
    let file = ("src/left.rs", "pub fn show() {}");
    let other = ("src/left/mod.rs", "pub fn draw() {}");
    for head in [vec![root], vec![root, file, other]] {
        let got = judge(UNUSED, Some(&[]), &head);
        assert!(matches!(got, Outcome::Unknown { .. }), "{got:?}");
    }
}
