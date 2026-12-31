//! Exports, visibility changes and their users.

use super::{Newness, Outcome, judge};

const WIDE: &str = "visibility-wider-than-use";
const OPENED: &str = "doors-opened-unused";

#[test]
fn widening_an_existing_function_is_separate_from_a_new_export() {
    let old = [("src/lib.rs", "fn encode_id() {}")];
    let new = [("src/lib.rs", "pub fn encode_id() {}")];
    let outcome = judge(OPENED, Some(&old), &new);
    let Outcome::Found { rows, .. } = outcome else {
        panic!("{outcome:?}")
    };
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].1, Newness::New);
    assert!(matches!(
        judge(WIDE, Some(&old), &new),
        Outcome::Clear { .. }
    ));
    assert!(matches!(
        judge(OPENED, Some(&new), &new),
        Outcome::Clear { .. }
    ));
}

#[test]
fn old_users_inside_the_package_cannot_explain_a_public_rust_function() {
    let other = ("src/lib.rs", "mod bits; fn main() { bits::decode_id(); }");
    let old = [other, ("src/bits.rs", "pub(crate) fn decode_id() {}")];
    let new = [other, ("src/bits.rs", "pub fn decode_id() {}")];
    let outcome = judge(OPENED, Some(&old), &new);
    assert!(matches!(outcome, Outcome::Found { .. }), "{outcome:?}");
}

#[test]
fn an_import_alias_can_be_the_only_outside_use() {
    let old = [("core.ts", "function cookValue() {}")];
    let new = [
        ("core.ts", "export function cookValue() {}"),
        (
            "user.ts",
            "import { cookValue as serve } from './core'; serve();",
        ),
    ];
    for (row, before) in [(OPENED, &old[..]), (WIDE, &[][..])] {
        let outcome = judge(row, Some(before), &new);
        assert!(matches!(outcome, Outcome::Clear { .. }), "{outcome:?}");
    }
}

#[test]
fn go_uses_inside_the_directory_need_no_export() {
    let new = [
        ("internal/bits/bits.go", "package bits\nfunc EncodeID() {}"),
        (
            "internal/bits/user.go",
            "package bits\nfunc read() { EncodeID() }",
        ),
    ];
    let outcome = judge(WIDE, Some(&[]), &new);
    let Outcome::Found { rows, .. } = outcome else {
        panic!("{outcome:?}")
    };
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].0.place.name.as_deref(), Some("EncodeID"));
}

#[test]
fn a_new_user_inside_the_defining_file_is_not_an_outside_user() {
    let old = [("util.py", "def _fresh_stamp(): pass")];
    let new = [("util.py", "def fresh_stamp(): pass\nfresh_stamp()")];
    let outcome = judge(OPENED, Some(&old), &new);
    assert!(matches!(outcome, Outcome::Found { .. }), "{outcome:?}");
    assert!(matches!(
        judge(WIDE, Some(&old), &new),
        Outcome::Clear { .. }
    ));
}

#[test]
fn moving_an_existing_module_does_not_open_an_item() {
    let code = "export function loadSets() {}";
    let old = [("old.ts", code)];
    let new = [("moved.ts", code)];
    for row in [OPENED, WIDE] {
        let outcome = judge(row, Some(&old), &new);
        assert!(matches!(outcome, Outcome::Clear { .. }), "{outcome:?}");
    }
}

#[test]
fn the_manifest_can_publish_a_different_library_root() {
    let new = [
        (
            "Cargo.toml",
            "[package]\nname = 'bits'\nversion = '0.1.0'\n[lib]\npath = 'src/public.rs'\n",
        ),
        ("src/public.rs", "pub fn make_stamp() {}"),
    ];
    let outcome = judge(WIDE, Some(&[]), &new);
    assert!(matches!(outcome, Outcome::Clear { .. }), "{outcome:?}");
}

#[test]
fn a_new_caller_can_be_the_only_reason_for_an_export() {
    let new = [
        ("core.py", "def pack_bits(): pass"),
        ("other.py", "from core import pack_bits as pack\npack()"),
    ];
    let outcome = judge(WIDE, Some(&[]), &new);
    assert!(matches!(outcome, Outcome::Clear { .. }), "{outcome:?}");
}

#[test]
fn a_public_module_does_not_count_as_a_caller_of_every_item() {
    let manifest = (
        "Cargo.toml",
        "[package]\nname = 'demo'\nversion = '0.1.0'\npublish = false\n",
    );
    let lib = ("src/lib.rs", "pub mod bit;");
    let private = ("src/bit.rs", "fn dial() {}");
    let new = [manifest, lib, ("src/bit.rs", "pub fn dial() {}")];
    let before = [manifest, lib, private];
    for (row, old) in [(OPENED, &before[..]), (WIDE, &before[..2])] {
        let outcome = judge(row, Some(old), &new);
        assert!(matches!(outcome, Outcome::Found { .. }), "{outcome:?}");
    }
}

#[test]
fn unchanged_overloads_are_neither_new_nor_widened() {
    let class = (
        "common.ts",
        "export class Log { put(x: string): void; put(x: number): void; put(x: unknown) {} }",
    );
    let after = [class, ("helper.ts", "function prepare() {}")];
    for row in [OPENED, WIDE] {
        let outcome = judge(row, Some(&[class]), &after);
        assert!(matches!(outcome, Outcome::Clear { .. }), "{outcome:?}");
    }
}
