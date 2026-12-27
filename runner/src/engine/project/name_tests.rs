//! How the names of a file are used, from its text to its record, in each language.

use std::path::Path;
use std::sync::Arc;

use super::super::facts::{
    ByteOrigin, FileId, FileLook, FileText, NameFlags, NameUse, PathClass, RowId, SideSet,
    SourceFile, SourceLanguage, Tokens, Tree,
};
use super::super::{Fuel, NameTable, record, tokens, tree};

/// How `name` is used in the function with this row, or at the top of the file.
fn usage(path: &str, text: &str, function: Option<u32>, name: &str) -> Option<NameFlags> {
    let language = SourceLanguage::of(Path::new(path)).unwrap();
    let (mut read, mut found) = (Tokens::default(), Tree::default());
    let bytes = text.as_bytes();
    tokens(language, bytes, &mut Fuel::for_text(bytes.len()), &mut read).unwrap();
    let mut fuel = Fuel::for_tree(read.len());
    tree(language, bytes, &read, &mut fuel, &mut found).unwrap();
    assert_eq!(found.gaps, [], "{text}");
    let file = SourceFile {
        path: Arc::from(Path::new(path)),
        language: Some(language),
        class: PathClass::Product,
        new_class: None,
        hidden: false,
        side: SideSet::HEAD,
        origin: ByteOrigin::Disk,
        size: 1,
        look: FileLook::Unknown,
    };
    let file = FileText {
        id: FileId(0),
        file: &file,
        language,
        text: bytes,
        tokens: &read,
        tree: &found,
    };
    let mut names = NameTable::default();
    let made = record(&file, &mut names, &[]).unwrap();
    let name = names.find(name)?;
    NameUse::find(&made.name_uses, function.map(RowId::new), name).map(NameUse::flags)
}

const BOTH: NameFlags = NameFlags::PLAIN.with(NameFlags::MADE_HERE);

/// `T` in a generic function or type is its own name and no link to a type `T` elsewhere.
#[test]
fn a_type_parameter_is_no_link() {
    for (path, text) in [
        ("a.rs", "fn f<T: A, const N: usize>(a: T) -> [T; N] { a }"),
        (
            "a.rs",
            "impl<'a, T> A<T> for B<T> { fn f(a: T) -> T { a } }",
        ),
        ("a.rs", "trait A<T = u8>: B<T> { fn f(a: T) -> T; }"),
        ("a.go", "package a\nfunc f[T any](a T) T { return a }"),
        (
            "a.go",
            "package a\nfunc (l *List[K, T]) f(a T) T { return a }",
        ),
        (
            "a.ts",
            "function f<const T extends A = B>(a: T): T { return a }",
        ),
        ("a.ts", "const f = <A, T>(a: T): T => a"),
        (
            "a.ts",
            "class A<T> extends B<T> { f(a: T): T { return a } }",
        ),
        ("a.ts", "const a = class<T> { f(a: T): T { return a } }"),
        ("a.ts", "interface A<B extends Map<C, D>, T> { f(a: T): T }"),
        ("a.py", "def f[T: A](a: T) -> T:\n  return a"),
        (
            "a.py",
            "class A[T](B[T]):\n  def f(self, a: T) -> T:\n    return a",
        ),
    ] {
        assert_eq!(usage(path, text, Some(0), "T"), Some(BOTH), "{text}");
    }
    for (path, text) in [
        ("a.rs", "struct A<B, T: C<D>> { a: T }"),
        ("a.rs", "enum A<const T: usize> { B([u8; T]) }"),
        ("a.rs", "union A<T> { a: T }"),
        ("a.rs", "type A<T> = B<T>;"),
        ("a.go", "package a\ntype A[B, T any] struct { a T }"),
        ("a.ts", "type A<in out T> = B<T>"),
        ("a.ts", "type A<B> = B extends C<infer T> ? T : D"),
        ("a.ts", "type A<B> = { [T in keyof B]: C<T> }"),
        ("a.ts", "type A = <T>(a: T) => T"),
        ("a.py", "type A[T] = B[T]"),
    ] {
        assert_eq!(usage(path, text, None, "T"), Some(BOTH), "{text}");
    }
    // Behind the type the name means something else again.
    let text = "impl<T> A<T> { fn f(a: T) {} } fn g(a: T) {}";
    assert_eq!(usage("a.rs", text, Some(1), "T"), Some(NameFlags::PLAIN));
    let other = "type A = B<T>; type C<D extends T> = D";
    assert_eq!(usage("a.ts", other, None, "T"), Some(NameFlags::PLAIN));
}

/// The short form names the field of the type as well as a value.
#[test]
fn a_short_field_is_also_the_name_of_the_field() {
    let field = NameFlags::KEY;
    for (path, text, usage_of_it) in [
        ("a.rs", "fn f(n: u8) { A { n } }", BOTH),
        ("a.rs", "fn f() { A { n } }", NameFlags::PLAIN),
        ("a.rs", "fn f() { let A { n } = a; }", NameFlags::MADE_HERE),
        (
            "a.rs",
            "fn f() { let A { ref mut n, .. } = a; }",
            NameFlags::MADE_HERE,
        ),
        ("a.ts", "function f(n) { return { n } }", BOTH),
        ("a.ts", "function f() { return { n } }", NameFlags::PLAIN),
        (
            "a.ts",
            "function f() { const { n } = a }",
            NameFlags::MADE_HERE,
        ),
        (
            "a.ts",
            "function f() { const { n = 1 } = a }",
            NameFlags::MADE_HERE,
        ),
        ("a.ts", "function f({ n }) { }", NameFlags::MADE_HERE),
    ] {
        let found = usage(path, text, Some(0), "n").unwrap();
        assert!(found.has(field), "{text}: {found:?}");
        assert!(found.has(usage_of_it), "{text}: {found:?}");
    }
    // Nothing is a field in these.
    for (path, text) in [
        ("a.rs", "fn f(n: u8) { g(n) }"),
        ("a.rs", "fn f() { let A { m: n } = a; }"),
        ("a.ts", "function f(n) { return [n] }"),
        ("a.ts", "function f() { const { m: n } = a }"),
    ] {
        let found = usage(path, text, Some(0), "n").unwrap();
        assert!(!found.has(field), "{text}: {found:?}");
    }
}

/// The names of parameters in the type of a function only explain it.
#[test]
fn a_name_inside_of_a_function_type_is_no_use() {
    for (path, text) in [
        ("a.rs", "fn f(a: fn(count: u8, u8)) {}"),
        ("a.rs", "fn f(a: fn(b: u8, count: u8)) {}"),
        ("a.go", "package a\nfunc f(a func(count int) error) {}"),
        ("a.go", "package a\nfunc f(a func() (count, b int)) {}"),
        (
            "a.go",
            "package a\nfunc f(a interface{ M(b, count int) (c int) }) {}",
        ),
        ("a.ts", "function f(a: (count: number) => void) {}"),
        ("a.ts", "function f(a: (count?: number, b?: C) => void) {}"),
        ("a.ts", "function f(a: (...count: B[]) => void) {}"),
        ("a.ts", "function f(a: [count: number]) {}"),
        ("a.ts", "function f(a: { [count: string]: B }) {}"),
    ] {
        assert_eq!(
            usage(path, text, Some(0), "count"),
            Some(NameFlags::KEY),
            "{text}"
        );
    }
}

/// By custom a large letter starts a constant, but in these places it can be a new name as well.
#[test]
fn a_large_name_that_is_made_is_no_certain_link() {
    for text in [
        "fn f() { let MAX = g(); h(MAX); }",
        "fn f() { let (MAX, b) = g(); }",
        "fn f() { for MAX in g() {} }",
        "fn f() { g(|MAX| 1); }",
        "fn f((MAX, b): (u8, u8)) {}",
    ] {
        assert_eq!(usage("a.rs", text, Some(0), "MAX"), Some(BOTH), "{text}");
    }
    for text in [
        "fn f() { match a { MAX => 1, _ => 2 } }",
        "fn f() { if let MAX = a {} }",
        "fn f() { let MAX = a else { return }; }",
        "fn f() { let (MAX, b) = a else { return }; }",
    ] {
        let wanted = Some(NameFlags::PLAIN);
        assert_eq!(usage("a.rs", text, Some(0), "MAX"), wanted, "{text}");
    }
}

/// `println!("{count}")` reads `count`, a local name or a constant.
#[test]
fn a_name_inside_of_a_format_is_a_use() {
    for text in [
        r#""{count}""#,
        r#""a {{ {count:?} }}""#,
        r##"r#"{count:>5}"#"##,
        r#""{:>count$}""#,
        r#""{0:.count$}""#,
        r#""{a:>b$.count$}""#,
        r#""{a}{r#count }""#,
        r#""\u{7f}{count}""#,
    ] {
        let text = format!("fn f() {{ let a = 1; println!({text}); }} fn count() {{}}");
        assert_eq!(usage("a.rs", &text, Some(0), "count"), Some(BOTH), "{text}");
        assert_eq!(usage("a.rs", &text, None, "count"), None, "{text}");
    }
    // The name in an attribute of a field belongs to the top of the file.
    let field = "#[error(\"{count}\")] struct A { b: u8 }";
    assert_eq!(usage("a.rs", field, None, "count"), Some(BOTH));
    for text in [
        r#""{{count}}""#,
        r#""{count a}""#,
        r#""{:count}""#,
        r#""count$""#,
        r#""\u{c}""#,
        r#"b"{count}""#,
    ] {
        let text = format!("fn f() {{ g({text}); }}");
        assert_eq!(usage("a.rs", &text, Some(0), "count"), None, "{text}");
        assert_eq!(usage("a.rs", &text, Some(0), "c"), None, "{text}");
    }
}
