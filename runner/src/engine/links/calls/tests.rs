//! Where a call leads, from the text of files to the join.

use std::path::PathBuf;

use super::super::items::tests::code::Code;
use crate::engine::facts::SourceLanguage;
use crate::engine::{EntryKind, PackageEntry, SourcePackage};

fn calls(files: &[(&str, &str)]) -> Vec<String> {
    let code = files
        .iter()
        .fold(Code::new(), |code, (path, text)| code.file(path, text));
    code.calls(files[0].0)
}

fn package(language: SourceLanguage, name: &str, entries: Vec<PackageEntry>) -> SourcePackage {
    SourcePackage {
        language,
        name: name.to_owned(),
        folder: PathBuf::new(),
        entries,
        dependencies: Vec::new(),
    }
}

#[test]
fn a_call_in_the_same_file_is_certain() {
    for (path, text) in [
        ("a.rs", "fn g() {}\nfn f() { g(); }"),
        ("a.go", "package a; func g() {}\nfunc f() { g() }"),
        ("a.py", "def g(): pass\ndef f(): g()"),
        ("a.ts", "function g() {}\nfunction f() { g() }"),
        ("a.ts", "const g = () => 1\nfunction f() { g() }"),
        ("a.ts", "class g {}\nfunction f() { new g() }"),
        ("a.ts", "function g() {}\ng()"),
    ] {
        assert_eq!(calls(&[(path, text)]), [format!("= {path}:1")], "{text}");
    }
}

#[test]
fn a_name_that_the_function_makes_hides_the_item() {
    for (path, item, user, made) in [
        ("a.rs", "fn g() {}", "fn f(g: fn()) { g() }", "~ a.rs:1 1"),
        ("a.py", "def g(): pass", "def f(g): g()", "~ a.py:1 1"),
        (
            "a.go",
            "package a; func g() {}",
            "func f(g func()) { g() }",
            "~ a.go:1 1",
        ),
        (
            "a.ts",
            "function g() {}",
            "function f(g) { g() }",
            "~ a.ts:1 1",
        ),
        ("a.ts", "function h() {}", "function f(g) { g() }", "local"),
    ] {
        assert_eq!(
            calls(&[(path, &format!("{item}\n{user}"))]),
            [made],
            "{user}"
        );
    }
}

#[test]
fn an_import_leads_to_the_item_of_the_other_file() {
    let root = PackageEntry {
        path: PathBuf::from("src/lib.rs"),
        kind: EntryKind::Library,
    };
    let rust = Code::new()
        .package(package(SourceLanguage::Rust, "shop", vec![root]))
        .file(
            "src/lib.rs",
            "mod b;\nuse b::g;\nuse b::T;\nfn f() { g(); b::g(); T::new(); T::none(); }",
        )
        .file(
            "src/b.rs",
            "pub fn g() {}\npub struct T;\nimpl T {\npub fn new() {} }",
        );
    let wanted = ["= src/b.rs:1", "= src/b.rs:1", "= src/b.rs:4", "none"];
    assert_eq!(rust.calls("src/lib.rs"), wanted);
    let python = calls(&[
        (
            "a.py",
            "from b import g as h, T\nimport b\nimport p.c\nh(); b.g(); T(); T.make(); p.c.k()",
        ),
        ("b.py", "def g(): pass\nclass T:\n  def make(): pass"),
        ("p/__init__.py", ""),
        ("p/c.py", "def k(): pass"),
    ]);
    assert_eq!(
        python,
        ["= b.py:1", "= b.py:1", "= b.py:2", "= b.py:3", "= p/c.py:1"]
    );
    let script = calls(&[
        (
            "a.ts",
            "import { g as h, T } from './b'\nimport * as b from './b'\nh(); b.g(); new T(); T.make()",
        ),
        (
            "b.ts",
            "export function g() {}\nexport class T {\nstatic make() {} }",
        ),
    ]);
    assert_eq!(script, ["= b.ts:1", "= b.ts:1", "= b.ts:2", "= b.ts:3"]);
}

#[test]
fn go_shares_the_names_of_a_package() {
    let module = package(SourceLanguage::Go, "example.com/shop", Vec::new());
    let code = Code::new()
        .package(module)
        .file(
            "a.go",
            "package a\nimport (\n\"example.com/shop/cart\"\n\"fmt\"\n)\nfunc f() { g(); h(); cart.Add(); fmt.Println(); len(1) }",
        )
        .file("b.go", "package a\nfunc g() {}")
        .file("b_test.go", "package a\nfunc h() {}")
        .file("cart/c.go", "package cart\nfunc Add() {}");
    let wanted = [
        "= b.go:2",
        "~ b_test.go:2 1",
        "= cart/c.go:2",
        "out fmt",
        "out len",
    ];
    assert_eq!(code.calls("a.go"), wanted);
}

#[test]
fn a_method_is_certain_only_on_the_own_type() {
    for (path, text) in [
        (
            "a.rs",
            "struct T;\nimpl T {\nfn g(&self) {}\nfn f(&self, b: B) { self.g(); b.g(); self.b.g(); } }",
        ),
        (
            "a.py",
            "\nclass T:\n  def g(self): pass\n  def f(self, b): self.g(); b.g(); self.b.g()",
        ),
        (
            "a.ts",
            "\nclass T {\ng() {}\nf(b) { this.g(); b.g(); this.b.g() } }",
        ),
        (
            "a.go",
            "package a\ntype T int\nfunc (t T) g() {}\nfunc (t T) f(b B) { t.g(); b.g(); t.b.g() }",
        ),
    ] {
        let doubt = format!("~ {path}:3 1");
        let wanted = [format!("= {path}:3"), doubt.clone(), doubt];
        assert_eq!(calls(&[(path, text)]), wanted, "{text}");
    }
}

#[test]
fn a_variant_leads_to_its_type() {
    let found = calls(&[(
        "a.rs",
        "enum T { A(u8) }\nfn f() { T::A(1); T::B(1); Some(1); }",
    )]);
    assert_eq!(found, ["= a.rs:1", "none", "out Some"]);
}

#[test]
fn a_module_in_a_file_has_its_own_names() {
    let text = "fn g() {}\nmod m {\npub fn h() {}\nfn f() { g(); h(); super::g(); } }\nfn k() { m::h(); h(); }";
    let found = calls(&[("a.rs", text)]);
    let doubt = "~ a.rs:1 1";
    assert_eq!(found, [doubt, "= a.rs:3", doubt, "= a.rs:3", "~ a.rs:3 1"]);
}

/// Several targets, a target that was handed on and one that was not read whole.
#[test]
fn a_doubt_is_never_certain() {
    let twice = "if a:\n  def g(): pass\nelse:\n  def g(): pass\ng()";
    assert_eq!(calls(&[("a.py", twice)]), ["~ a.py:2 2"]);
    let macros = "fn g() { m!(if a {}) }\nfn f() { g(); }";
    assert_eq!(calls(&[("a.rs", macros)]), ["out m", "~ a.rs:1 1"]);
    let found = calls(&[
        (
            "a.ts",
            "import { g } from './b'\nimport k from './b'\ng(); k()",
        ),
        (
            "b.ts",
            "export { g } from './c'\nexport { g as default } from './c'",
        ),
        ("c.ts", "export function g() {}"),
    ]);
    assert_eq!(found, ["~ c.ts:1 1", "~ c.ts:1 1"]);
    let circle = calls(&[
        ("a.ts", "import { g } from './b'\ng()"),
        ("b.ts", "export { g } from './c'"),
        ("c.ts", "export { g } from './b'"),
    ]);
    assert_eq!(circle, ["none"]);
}

/// The written forms of a function in TypeScript are one function.
#[test]
fn the_form_with_a_body_is_the_one_that_is_called() {
    let text = "function g(a: A)\nfunction g(b: B)\nfunction g(c) {}\ng(1)\ninterface T {}\nconst T = () => 1\nT()";
    assert_eq!(calls(&[("a.ts", text)]), ["= a.ts:3", "= a.ts:6"]);
}

/// The project gives a method to a type of a package, and a module hands an item on.
#[test]
fn a_path_through_a_package_or_a_module_is_followed() {
    let root = PackageEntry {
        path: PathBuf::from("src/lib.rs"),
        kind: EntryKind::Library,
    };
    let code = Code::new()
        .package(package(SourceLanguage::Rust, "shop", vec![root]))
        .file(
            "src/lib.rs",
            "mod b;\nuse std::io;\nfn f() { io::Error::make(1); io::Error::new(1); b::plus(); }",
        )
        .file(
            "src/b.rs",
            "mod c;\npub use c::sum as plus;\nimpl Make for io::Error {\nfn make(a: u8) {} }",
        )
        .file("src/b/c.rs", "pub fn sum() {}");
    let wanted = ["~ src/b.rs:4 1", "out std", "~ src/b/c.rs:1 1"];
    assert_eq!(code.calls("src/lib.rs"), wanted);
}

/// The item of a block can hide the one of the file, and nobody knows where.
#[test]
fn an_item_of_a_block_is_a_doubt() {
    let text = "function g() {}\nit(() => {\nconst g = () => 1\ng() })\nfunction f() { g() }";
    let found = calls(&[("a.ts", text)]);
    assert_eq!(found, ["out it", "~ a.ts:1 2", "~ a.ts:1 2"]);
}

/// Two types with one name: the block of a third file can be for either.
#[test]
fn a_method_of_one_of_two_types_with_a_name_is_a_doubt() {
    let root = PackageEntry {
        path: PathBuf::from("src/lib.rs"),
        kind: EntryKind::Library,
    };
    let code = Code::new()
        .package(package(SourceLanguage::Rust, "shop", vec![root]))
        .file(
            "src/lib.rs",
            "mod b;\nmod c;\nstruct T;\nfn f() { T::make(); }",
        )
        .file("src/b.rs", "pub struct T;")
        .file("src/c.rs", "use crate::b::T;\nimpl T {\npub fn make() {} }");
    assert_eq!(code.calls("src/lib.rs"), ["~ src/c.rs:3 1"]);
}

/// A method of an object has no name of its own inside of its body.
#[test]
fn a_method_that_calls_an_import_with_its_name_is_a_doubt() {
    let found = calls(&[
        (
            "a.ts",
            "import { g } from './b'\nfunction f() { return { g() { return g() } } }",
        ),
        ("b.ts", "export function g() {}"),
    ]);
    assert_eq!(found, ["~ a.ts:2 2"]);
    let alone = calls(&[("a.ts", "function f() { function g() { g() } }")]);
    assert_eq!(alone, ["= a.ts:1"]);
}

/// Another block of the function makes the name, so the import can still be meant.
#[test]
fn a_made_name_that_an_import_brings_too_is_a_doubt() {
    let found = calls(&[
        (
            "a.ts",
            "import { g } from './b'\nfunction f() { { const g = h; } g() }",
        ),
        ("b.ts", "export * from './c'"),
        ("c.ts", "export function g() {}"),
    ]);
    assert_eq!(found, ["~ c.ts:1 1"]);
}
