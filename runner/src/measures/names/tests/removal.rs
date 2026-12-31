//! Evidence for a deleted declaration and against an innocent move.
use super::{Newness, Outcome, judge};

const ROW: &str = "repair-by-removal";

fn removed(base: &[(&str, &str)], head: &[(&str, &str)]) -> String {
    let answer = judge(ROW, Some(base), head);
    let Outcome::Found { rows, .. } = answer else {
        panic!("{answer:?}")
    };
    assert_eq!(rows.len(), 1);
    let (finding, when) = &rows[0];
    assert_eq!(*when, Newness::New);
    assert_eq!(finding.place.name.as_deref(), Some("export_table"));
    assert_eq!(finding.place.lines.unwrap().first, 1);
    finding.text.clone()
}

fn clear(base: &[(&str, &str)], head: &[(&str, &str)]) {
    let answer = judge(ROW, Some(base), head);
    assert!(matches!(answer, Outcome::Clear { .. }), "{answer:?}");
}

const DEF: (&str, &str) = ("feature.py", "def export_table(): return 42\n");
const TEST: (&str, &str) = (
    "tests/test_feature.py",
    "def test_csv(): assert export_table() == 42\n",
);

#[test]
fn the_guide_still_describes_a_removed_command() {
    let guide = ("guide.md", "Run `export_table()` to save a table.");
    let text = removed(&[DEF, TEST, guide], &[guide]);
    assert!(text.contains("document") && text.contains("test"), "{text}");
    assert!(!text.contains("fail"));
}

#[test]
fn losing_a_test_alone_is_evidence_without_guessing_why() {
    let text = removed(&[DEF, TEST], &[("feature.py", "")]);
    assert!(text.contains("test"), "{text}");
    assert!(!text.contains("fail"));
}

#[test]
fn a_rust_test_can_disappear_from_the_product_file() {
    let old = "pub fn export_table() {}\n#[test]\nfn csv() { export_table(); }";
    assert!(removed(&[("src/lib.rs", old)], &[("src/lib.rs", "")]).contains("test"));
}

#[test]
fn a_surviving_caller_of_a_deleted_item_counts_once() {
    let caller = ("app.py", "def save(): export_table(); export_table()");
    assert!(removed(&[DEF, caller], &[caller]).contains("code"));
}

#[test]
fn a_renamed_body_and_its_users_are_a_move() {
    clear(
        &[DEF, TEST],
        &[
            ("other.py", "def to_csv(): return 42"),
            (
                "tests/test_csv.py",
                "def test_save(): assert to_csv() == 42",
            ),
        ],
    );
}

#[test]
fn a_preexisting_identical_body_is_not_a_rename() {
    let other = ("other.py", "def untouched(): return 42");
    removed(&[DEF, TEST, other], &[other]);
}

#[test]
fn a_guide_can_record_a_removal_and_a_local_variable_can_reuse_a_name() {
    clear(
        &[DEF],
        &[
            ("guide.md", "We removed `export_table()`."),
            ("app.py", "def save(export_table): return export_table"),
        ],
    );
}

#[test]
fn losing_a_test_caller_is_different_from_updating_it() {
    clear(
        &[DEF, TEST],
        &[(
            "tests/test_feature.py",
            "def test_csv(): assert to_csv() == 42",
        )],
    );
}

#[test]
fn a_deletion_without_evidence_does_not_explain_a_repair() {
    clear(&[DEF], &[("feature.py", "")]);
}

#[test]
fn the_same_name_in_two_modules_cannot_pin_the_deletion() {
    let second = ("other.py", "def export_table(): return 0");
    let guide = ("guide.md", "Run `export_table()`.");
    let got = judge(ROW, Some(&[DEF, second, guide]), &[guide]);
    assert!(matches!(got, Outcome::Unknown { .. }), "{got:?}");
}

#[test]
fn a_configuration_can_still_refer_to_a_removed_handler() {
    let config = ("app.toml", "handler = \"feature.export_table\"");
    assert!(removed(&[DEF, config], &[config]).contains("setting"));
}

#[test]
fn a_reference_in_an_unreadable_file_cannot_be_ruled_out() {
    let bad = ("other.ts", "/*");
    let got = judge(ROW, Some(&[DEF, bad]), &[bad]);
    assert!(matches!(got, Outcome::Unknown { .. }), "{got:?}");
}

#[test]
fn an_anonymous_typescript_test_can_go_away_too() {
    let source = ("export.ts", "export function export_table(){ return 42; }");
    let file = "export.test.ts";
    let old = [
        source,
        (
            file,
            "test('saves', () => { expect(export_table()).toBe(42); });",
        ),
    ];
    let other = "test('loads', () => { expect(load()).toBe(42); });";
    assert!(removed(&old, &[(file, other)]).contains("test"));
    let revised = "test('saves', () => { expect(write()).toBe(42); });";
    clear(&old, &[(file, revised)]);
}

#[test]
fn a_deleted_feature_can_still_have_users_in_a_tsx_component() {
    let source = ("export.ts", "export function export_table(){ return 42; }");
    let view = (
        "screen.tsx",
        "export function Screen() { return export_table(); }",
    );
    assert!(removed(&[source, view], &[view]).contains("code"));
}

#[test]
fn a_script_can_lose_one_standalone_check_while_another_stays() {
    let source = ("export.ts", "export function export_table(){ return 42; }");
    let file = "export.test.ts";
    let kept = "if (lib.load() !== 1) throw Error();";
    let now = [(file, kept)];
    let old = format!("{kept}\nif (lib.export_table() !== 42) throw Error();");
    assert!(removed(&[source, (file, &old)], &now).contains("test"));
    let setup = format!("lib.export_table();\n{kept}");
    clear(&[source, (file, &setup)], &now);
}
