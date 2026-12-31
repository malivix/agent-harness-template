//! Which callers would have to change?
use super::{Beside, Case, Catalog, Newness, Outcome, judge};

const ROW: &str = "breaking-interface-change";
const LIB: &str = "pub fn fold(a: u32, b: u32) -> u32 { a + b }";
const FEWER: &str = "pub fn fold(a: u32) -> u32 { a }";

fn change(path: &str, old: &str, new: &str) -> Outcome {
    judge(ROW, Some(&[(path, old)]), &[(path, new)])
}

fn broken(answer: Outcome, name: &str) {
    let Outcome::Found { rows, open, .. } = answer else {
        panic!("{answer:?}")
    };
    assert!(open.is_empty(), "{open:?}");
    assert_eq!(rows.len(), 1, "{rows:?}");
    let (found, when) = &rows[0];
    assert_eq!(found.place.name.as_deref(), Some(name));
    assert_eq!(*when, Newness::New);
}

fn compatible(answer: &Outcome) {
    assert!(matches!(answer, Outcome::Clear { .. }), "{answer:?}");
}

#[test]
fn public_functions_lose_parameters_in_all_four_languages() {
    broken(change("src/lib.rs", LIB, FEWER), "fold");
    broken(
        change(
            "sum.py",
            "def fold(a,b): return a+b",
            "def fold(a): return a",
        ),
        "fold",
    );
    broken(
        change(
            "index.ts",
            "export function fold(a: number,b: number) { return a+b; }",
            "export function fold(a: number) { return a; }",
        ),
        "fold",
    );
    broken(
        change(
            "sum.go",
            "package calc\nfunc Fold(a,b int) int { return a+b }",
            "package calc\nfunc Fold(a int) int { return a }",
        ),
        "Fold",
    );
}

#[test]
fn caller_may_leave_out_new_trailing_parameters() {
    compatible(&change(
        "sum.py",
        "def fold(a): return a",
        "def fold(a, b=0): return a+b",
    ));
    compatible(&change(
        "index.ts",
        "export function fold(a: number) {}",
        "export function fold(a: number, b?: number) {}",
    ));
    compatible(&change(
        "index.ts",
        "export function fold(a: number) {}",
        "export function fold(a: number, b = 0) {}",
    ));
}

#[test]
fn a_new_required_argument_or_removing_a_default_breaks_callers() {
    broken(
        change(
            "sum.py",
            "def fold(a, b=0): return a+b",
            "def fold(a, b): return a+b",
        ),
        "fold",
    );
    broken(
        change(
            "index.ts",
            "export function fold(a: number) {}",
            "export function fold(a: number, b: number) {}",
        ),
        "fold",
    );
    broken(
        change(
            "sum.py",
            "def fold(a): return a",
            "def fold(a, *, round): return a",
        ),
        "fold",
    );
}

#[test]
fn the_name_of_a_python_keyword_argument_is_public() {
    broken(
        change(
            "sum.py",
            "def fold(a): return a",
            "def fold(first): return first",
        ),
        "fold",
    );
    compatible(&change(
        "sum.py",
        "def fold(a, /): return a",
        "def fold(first, /): return first",
    ));
    broken(
        change(
            "sum.py",
            "def fold(a,b): return a",
            "def fold(a,*,b): return a",
        ),
        "fold",
    );
}

#[test]
fn positional_parameter_spelling_and_bodies_are_internal() {
    compatible(&change(
        "src/lib.rs",
        LIB,
        "pub fn fold(x: u32, y: u32) -> u32 { x - y }",
    ));
    compatible(&change(
        "sum.go",
        "package calc\nfunc Fold(a,b int) int { return a+b }",
        "package calc\nfunc Fold(first int,last int) int { return first-last }",
    ));
    compatible(&change(
        "index.ts",
        "export function fold(a: number) {}",
        "export function fold(first: number) {}",
    ));
}

#[test]
fn visibility_can_drop_without_losing_the_declaration() {
    broken(
        change("src/lib.rs", LIB, &LIB.replace("pub ", "pub(crate) ")),
        "fold",
    );
    broken(
        change(
            "index.ts",
            "export function fold() {}",
            "function fold() {}",
        ),
        "fold",
    );
}

#[test]
fn private_functions_and_members_of_private_types_can_change() {
    compatible(&change("src/lib.rs", "fn fold() {}", "fn fold(a:u8) {}"));
    compatible(&change(
        "index.ts",
        "class Helper { run(n:number){} }",
        "class Helper { run(){} }",
    ));
    compatible(&change("sum.py", "def _fold(a): pass", "def _fold(): pass"));
    compatible(&change(
        "sum.go",
        "package calc\nfunc fold(a int){}",
        "package calc\nfunc fold(){}",
    ));
}

#[test]
fn changing_an_argument_or_result_type_can_break_an_unchanged_arity() {
    broken(
        change("src/lib.rs", LIB, &LIB.replace("b: u32", "b: u8")),
        "fold",
    );
    broken(
        change("src/lib.rs", LIB, &LIB.replace("-> u32", "-> u64")),
        "fold",
    );
    broken(
        change(
            "sum.go",
            "package calc\nfunc Fold(a int) int { return a }",
            "package calc\nfunc Fold(a int) string { return \"\" }",
        ),
        "Fold",
    );
}

#[test]
fn a_go_file_can_move_inside_its_package() {
    let code = "package calc\nfunc Fold(){}";
    compatible(&judge(
        ROW,
        Some(&[("calc/a.go", code)]),
        &[("calc/b.go", code)],
    ));
    broken(
        judge(ROW, Some(&[("calc/a.go", code)]), &[("other/a.go", code)]),
        "Fold",
    );
}

#[test]
fn a_method_belongs_to_a_type_and_its_receiver_matters() {
    let before = "pub struct Sum; impl Sum { pub fn fold(&self) {} }";
    broken(
        change("src/lib.rs", before, &before.replace("&self", "&mut self")),
        "fold",
    );
    compatible(&change(
        "src/lib.rs",
        before,
        &format!("{before}\npub struct Other; impl Other {{ pub fn fold() {{}} }}"),
    ));
}

#[test]
fn public_fields_can_disappear_while_private_fields_change() {
    let before = "pub struct Sum { pub total: u32, round: bool }";
    broken(
        change("src/lib.rs", before, "pub struct Sum { round: bool }"),
        "Sum",
    );
    compatible(&change(
        "src/lib.rs",
        before,
        "pub struct Sum { pub total: u32, scale: u8 }",
    ));
    let old = "export interface Price { total: number; }";
    compatible(&change(
        "index.ts",
        old,
        "export interface Price { total: number; tax?: number; }",
    ));
    broken(
        change(
            "index.ts",
            old,
            "export interface Price { total: number; tax: number; }",
        ),
        "Price",
    );
}

fn versioned(new_version: &str, msg: &str) -> Outcome {
    let files = |version: &str, code: &str| {
        [
            (
                "Cargo.toml".to_owned(),
                format!("[package]\nname = \"calc\"\nversion = \"{version}\"\n"),
            ),
            ("src/lib.rs".to_owned(), code.to_owned()),
        ]
        .into_iter()
        .collect()
    };
    let case = Case {
        base: Some(files("1.2.3", LIB)),
        files: files(new_version, FEWER),
        commits: vec![msg.to_owned()],
        ..Case::default()
    };
    let catalog = Catalog::load().unwrap();
    case.judge(
        catalog.find(ROW).unwrap(),
        &super::super::UNIT,
        Beside::NOTHING,
    )
    .unwrap()
    .outcome
}

#[test]
fn a_major_version_can_declare_a_break_but_a_patch_cannot() {
    compatible(&versioned("2.0.0", "feat: remove one input"));
    broken(versioned("1.2.4", "fix: correct folding"), "fold");
    broken(versioned("0.1.0", "fix: reset version"), "fold");
}

#[test]
fn an_explicit_breaking_header_or_trailer_must_be_in_the_right_place() {
    compatible(&versioned("1.2.3", "feat(sum)!: drop the second input"));
    compatible(&versioned(
        "1.2.3",
        "feat: simplify folding\n\nBREAKING CHANGE: fold takes one input",
    ));
    broken(
        versioned("1.2.3", "fix: document BREAKING CHANGE: as an example"),
        "fold",
    );
    broken(
        versioned("1.2.3", "fix: update\n\nBREAKING CHANGE: "),
        "fold",
    );
}

#[test]
fn no_base_means_no_answer() {
    let answer = judge(ROW, None, &[("src/lib.rs", FEWER)]);
    assert!(matches!(answer, Outcome::Unknown { .. }), "{answer:?}");
}

#[test]
fn inserting_an_optional_argument_cannot_displace_a_python_keyword() {
    broken(
        change(
            "sum.py",
            "def fold(a, b=2): pass",
            "def fold(a, c=0, b=2): pass",
        ),
        "fold",
    );
    compatible(&change(
        "sum.py",
        "def fold(a, *, b=2): pass",
        "def fold(a, *, c=0, b=2): pass",
    ));
}

#[test]
fn commas_in_a_default_do_not_turn_a_keyword_parameter_into_a_positional_one() {
    broken(
        change(
            "sum.py",
            "def fold(a=(1, 2), /, b=2): pass",
            "def fold(a=(1, 2), /, c=2): pass",
        ),
        "fold",
    );
    compatible(&change(
        "sum.py",
        "def fold(a='x,y', /, b=2): pass",
        "def fold(a='x,y', /, b=2, *, c=0): pass",
    ));
}

#[test]
fn removing_varargs_and_making_a_function_async_are_breaks() {
    broken(
        change("sum.py", "def fold(*items): pass", "def fold(): pass"),
        "fold",
    );
    broken(
        change("sum.py", "def fold(n): pass", "async def fold(n): pass"),
        "fold",
    );
    broken(
        change(
            "index.ts",
            "export function fold(a: number) {}",
            "export async function fold(a: number) {}",
        ),
        "fold",
    );
}

#[test]
fn changing_an_existing_constraint_can_restrict_callers() {
    broken(
        change(
            "lib.rs",
            "pub fn fold<T>(a:T) {}",
            "pub fn fold<T>(a:T) where T: Copy {}",
        ),
        "fold",
    );
    broken(
        change(
            "index.ts",
            "export function fold<T>(a:T) {}",
            "export function fold<T extends string>(a:T) {}",
        ),
        "fold",
    );
}

#[test]
fn one_field_cannot_borrow_the_optional_mark_of_another() {
    let a = "export interface Price { discount?: number; }";
    broken(
        change(
            "index.ts",
            a,
            "export interface Price { discount?: number; count: number; }",
        ),
        "Price",
    );
}

#[test]
fn changing_a_field_from_public_to_private_is_a_break() {
    broken(
        change(
            "lib.rs",
            "pub struct Number { pub a: i32 }",
            "pub struct Number { a: i32 }",
        ),
        "Number",
    );
    broken(
        change(
            "index.ts",
            "export interface Price { total: number; }",
            "export interface Price { readonly total: number; }",
        ),
        "Price",
    );
}

#[test]
fn losing_one_overload_is_a_break_even_when_the_implementation_stays() {
    let a = "export function show(n: number): string;\nexport function show(n: string): string;\nexport function show(n: any) { return String(n); }";
    let b = "export function show(n: string): string;\nexport function show(n: any) { return String(n); }";
    broken(change("index.ts", a, b), "show");
    compatible(&change("index.ts", b, a));
}

#[test]
fn a_new_major_version_does_not_cover_a_sibling_package() {
    let manifest = ("a/Cargo.toml", "[package]\nname='one'\nversion='1.0.0'\n");
    let new = ("a/Cargo.toml", "[package]\nname='one'\nversion='2.0.0'\n");
    let second = ("b/Cargo.toml", "[package]\nname='two'\nversion='1.0.0'\n");
    let before = [
        manifest,
        second,
        ("a/src/lib.rs", LIB),
        ("b/src/lib.rs", LIB),
    ];
    let after = [
        new,
        second,
        ("a/src/lib.rs", FEWER),
        ("b/src/lib.rs", FEWER),
    ];
    let Outcome::Found { rows, .. } = judge(ROW, Some(&before), &after) else {
        panic!()
    };
    assert_eq!(rows.len(), 1);
    assert_eq!(
        rows[0].0.place.path.as_deref(),
        Some(std::path::Path::new("b/src/lib.rs"))
    );
}

#[test]
fn a_malformed_version_or_a_quoted_example_cannot_grant_a_break() {
    broken(versioned("2.0.0-", "fix: edit"), "fold");
    broken(
        versioned(
            "1.2.3",
            "docs: example\n\nBREAKING CHANGE: here\n\nThis is a quote.",
        ),
        "fold",
    );
}

#[test]
fn a_partial_declaration_does_not_show_a_removal() {
    let got = change("lib.rs", LIB, "pub fn fold(x: /*");
    assert!(
        !matches!(got, Outcome::Clear { .. } | Outcome::NotHere),
        "{got:?}"
    );
}

#[test]
fn a_file_with_many_public_fields_can_be_compared() {
    use std::fmt::Write as _;
    crate::counted::assert_linear(200, |n| {
        let mut fields = String::from("export interface Fields { ");
        for i in 0..n {
            write!(fields, "value{i}: number; ").unwrap();
        }
        let old = format!("{fields}}}");
        let new = format!("{fields}more?: number; }}");
        compatible(&change("index.ts", &old, &new));
    });
}

#[test]
fn reordering_overloads_does_not_compare_every_pair() {
    use std::fmt::Write as _;
    crate::counted::assert_linear(100, |n| {
        let mut old = String::new();
        let mut new = String::new();
        for i in 0..n {
            writeln!(old, "export function read(k: Item{i}): string;").unwrap();
            writeln!(new, "export function read(k: Item{}): string;", n - 1 - i).unwrap();
        }
        let body = "export function read(k: any) { return String(k); }";
        old.push_str(body);
        new.push_str(body);
        compatible(&change("index.ts", &old, &new));
    });
}
