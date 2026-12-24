//! The test functions and test helpers of one file, as `test-integrity` compares them.
//!
//! A test is a function with `#[test]`, any `#[<path>::test]` such as `#[tokio::test]`, or
//! `#[test_case(..)]`, also inside `cfg_attr` ([`crate::checks::attrs`]). A helper is any other
//! function, or method of an `impl` block, in test code: inside a `#[cfg(test)]` module, in a
//! file such a module leads to, or in a file under a `tests` folder. A method is named
//! `Type::method`. A name is the path of inline modules in the file, then the
//! function name, as in `tests::adds`.
//!
//! - `body_hash` hashes the tokens of the body, so spaces, line breaks and comments do not
//!   change it.
//! - `assertions` holds the macro calls whose name starts with `assert` or `debug_assert`, also
//!   inside the tokens of another macro call.
//! - `ignored` is true for a skip attribute ([`crate::checks::attrs::is_skip`]) on the
//!   function, a gate on a module around it, also on a `mod x;` that leads to the file, and a
//!   test inside a function body or a `const` or `static` item, which never runs.
//! - `early_exit` is true when a `return` or a `?` comes before the first assertion. One
//!   inside a closure, an async block or a nested item does not count.

use std::path::{Component, Path};

use proc_macro2::{Delimiter, TokenStream, TokenTree};
use syn::parse::{ParseStream, Parser as _};
use syn::visit::Visit;

use crate::checks::attrs;
use crate::checks::tree::FileContext;
use crate::exit::HarnessError;
use crate::syntax;

mod test_item;
pub use test_item::TestItem;

/// Whether an item is a test or a helper.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum ItemKind {
    /// A test function.
    Test,
    /// A function in test code that is not a test.
    Helper,
}

impl ItemKind {
    /// The word a message uses.
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Test => "test",
            Self::Helper => "helper",
        }
    }
}

/// Every test function in `file`, in source order. `path` is the file's path, relative to the
/// root.
///
/// # Errors
///
/// As [`items_in`].
pub fn tests_in(file: &syn::File, path: &Path) -> Result<Vec<TestItem>, HarnessError> {
    let mut items = items_in(file, path, FileContext::default())?;
    items.retain(|item| item.kind == ItemKind::Test);
    Ok(items)
}

/// Every test and helper in `file`, in source order, for a file the module tree reached with
/// `context`.
///
/// # Errors
///
/// Returns [`HarnessError::Environment`] when the source text of a body cannot be read back
/// for its hash.
pub fn items_in(
    file: &syn::File,
    path: &Path,
    context: FileContext,
) -> Result<Vec<TestItem>, HarnessError> {
    package_items("", file, path, context)
}

/// Keep the package from the module walk. A path alone can belong to several packages.
pub(super) fn package_items(
    package: &str,
    file: &syn::File,
    path: &Path,
    context: FileContext,
) -> Result<Vec<TestItem>, HarnessError> {
    let under_tests = path
        .components()
        .any(|part| part == Component::Normal("tests".as_ref()));
    let mut finder = Finder {
        package,
        path,
        modules: Vec::new(),
        contexts: vec![FileContext {
            test_only: context.test_only || under_tests,
            ..context
        }],
        nested: 0,
        impl_type: None,
        found: Vec::new(),
        error: None,
    };
    finder.visit_file(file);
    match finder.error {
        Some(error) => Err(error),
        None => Ok(finder.found),
    }
}

/// The parts of a free function or a method that the inventory reads.
#[derive(Clone, Copy)]
struct Function<'a> {
    attrs: &'a [syn::Attribute],
    ident: &'a syn::Ident,
    block: &'a syn::Block,
}

struct Finder<'a> {
    package: &'a str,
    path: &'a Path,
    modules: Vec<String>,
    /// The context of the file, then of each inline module around the item.
    contexts: Vec<FileContext>,
    /// How many function bodies, `const` or `static` items enclose the item.
    nested: u32,
    /// The type of the `impl` block around the item, as in `Probe`.
    impl_type: Option<String>,
    found: Vec<TestItem>,
    error: Option<HarnessError>,
}

impl Finder<'_> {
    fn context(&self) -> FileContext {
        self.contexts.last().copied().unwrap_or_default()
    }

    fn record(&mut self, function: Function<'_>, kind: ItemKind) {
        let mut scan = BodyScan::default();
        scan.visit_block(function.block);
        let mut parts = self.modules.clone();
        parts.extend(self.impl_type.clone());
        parts.push(crate::syntax::ident_name(function.ident));
        let name = parts.join("::");
        let Some(body_hash) = body_hash(function.block) else {
            self.error.get_or_insert_with(|| HarnessError::Environment {
                what: format!(
                    "proc-macro2 gave no source text for the body of {name} in {}",
                    self.path.display()
                ),
                install: "build xtask with the span-locations feature of proc-macro2".to_owned(),
            });
            return;
        };
        let context = self.context();
        self.found.push(TestItem {
            package: self.package.to_owned(),
            path: self.path.to_path_buf(),
            name,
            line: syntax::line_of(function.ident.span()),
            body_hash,
            assertions: scan.assertions,
            ignored: context.gated || self.nested > 0 || attrs::is_skip(function.attrs),
            early_exit: scan.early_exit,
            kind,
        });
    }

    fn nested(&mut self, visit: impl FnOnce(&mut Self)) {
        self.nested = self.nested.saturating_add(1);
        visit(self);
        self.nested = self.nested.saturating_sub(1);
    }
}

impl<'ast> Visit<'ast> for Finder<'_> {
    fn visit_item_mod(&mut self, node: &'ast syn::ItemMod) {
        let inner = self.context().enter(&node.attrs);
        self.modules.push(crate::syntax::ident_name(&node.ident));
        self.contexts.push(inner);
        syn::visit::visit_item_mod(self, node);
        self.contexts.pop();
        self.modules.pop();
    }

    fn visit_item_fn(&mut self, node: &'ast syn::ItemFn) {
        let function = Function {
            attrs: &node.attrs,
            ident: &node.sig.ident,
            block: &node.block,
        };
        if attrs::is_test(&node.attrs) {
            self.record(function, ItemKind::Test);
            return;
        }
        if self.nested == 0 && self.context().test_only {
            self.record(function, ItemKind::Helper);
        }
        self.nested(|finder| syn::visit::visit_item_fn(finder, node));
    }

    fn visit_item_impl(&mut self, node: &'ast syn::ItemImpl) {
        let type_name = if let syn::Type::Path(path) = node.self_ty.as_ref()
            && let Some(last) = path.path.segments.last()
        {
            last.ident.to_string()
        } else {
            "impl".to_owned()
        };
        let outer = self.impl_type.replace(type_name);
        syn::visit::visit_item_impl(self, node);
        self.impl_type = outer;
    }

    fn visit_impl_item_fn(&mut self, node: &'ast syn::ImplItemFn) {
        if self.nested == 0 && self.context().test_only && self.impl_type.is_some() {
            let function = Function {
                attrs: &node.attrs,
                ident: &node.sig.ident,
                block: &node.block,
            };
            self.record(function, ItemKind::Helper);
        }
        let outer = self.impl_type.take();
        self.nested(|finder| syn::visit::visit_impl_item_fn(finder, node));
        self.impl_type = outer;
    }

    fn visit_item_const(&mut self, node: &'ast syn::ItemConst) {
        self.nested(|finder| syn::visit::visit_item_const(finder, node));
    }

    fn visit_item_static(&mut self, node: &'ast syn::ItemStatic) {
        self.nested(|finder| syn::visit::visit_item_static(finder, node));
    }
}

/// True for a macro name that counts as an assertion.
fn is_assertion(name: &str) -> bool {
    name.starts_with("assert") || name.starts_with("debug_assert")
}

/// A 64-bit FNV-1a hash of the body's tokens. Spacing between tokens is not hashed.
///
/// `syn` keeps no token stream for a block, so the hash reads the block's source text
/// through its span and lexes it again. `None` when the span has no source text.
fn body_hash(block: &syn::Block) -> Option<u64> {
    let text = block.brace_token.span.join().source_text()?;
    let stream = text.parse::<TokenStream>().ok()?;
    let mut hasher = Fnv::new();
    hasher.tokens(stream);
    Some(hasher.finish())
}

/// The 64-bit FNV-1a hash, which gives the same value on every run and platform.
struct Fnv(u64);

impl Fnv {
    const OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
    const PRIME: u64 = 0x0000_0100_0000_01b3;

    fn new() -> Self {
        Self(Self::OFFSET)
    }

    fn write(&mut self, bytes: &[u8]) {
        for byte in bytes {
            self.0 ^= u64::from(*byte);
            self.0 = self.0.wrapping_mul(Self::PRIME);
        }
    }

    fn tokens(&mut self, stream: TokenStream) {
        for tree in stream {
            match tree {
                TokenTree::Group(group) => {
                    let (open, close): (&[u8], &[u8]) = match group.delimiter() {
                        Delimiter::Parenthesis => (b"(", b")"),
                        Delimiter::Brace => (b"{", b"}"),
                        Delimiter::Bracket => (b"[", b"]"),
                        Delimiter::None => (b"\x01", b"\x02"),
                    };
                    self.write(open);
                    self.tokens(group.stream());
                    self.write(close);
                }
                TokenTree::Ident(ident) => self.write(ident.to_string().as_bytes()),
                TokenTree::Punct(punct) => {
                    let mut buffer = [0_u8; 4];
                    self.write(punct.as_char().encode_utf8(&mut buffer).as_bytes());
                }
                TokenTree::Literal(literal) => self.write(literal.to_string().as_bytes()),
            }
            self.write(b"\0");
        }
    }

    fn finish(&self) -> u64 {
        self.0
    }
}

/// The call of the assertion `name` with what it compares. The failure message and a trailing
/// comma are left out, because they change nothing that the test proves.
fn compared(name: &str, tokens: TokenStream) -> String {
    let arguments = match name.trim_start_matches("debug_") {
        "assert" => 1,
        "assert_eq" | "assert_ne" | "assert_matches" => 2,
        _ => 0,
    };
    // A comma inside `HashMap<_, _>` separates no arguments, so `syn` reads each one.
    let after = |input: ParseStream<'_>| -> syn::Result<TokenStream> {
        for index in 0..arguments {
            if index > 0 {
                input.parse::<syn::Token![,]>()?;
            }
            input.parse::<syn::Expr>()?;
        }
        input.parse()
    };
    let message = if arguments == 0 {
        TokenStream::new()
    } else {
        after.parse2(tokens.clone()).unwrap_or_default()
    };
    let mut kept: Vec<TokenTree> = tokens.into_iter().collect();
    kept.truncate(kept.len().saturating_sub(message.into_iter().count()));
    if matches!(kept.last(), Some(TokenTree::Punct(punct)) if punct.as_char() == ',') {
        kept.pop();
    }
    let mut text = format!("{name}!(");
    push_tokens(&mut text, kept.into_iter().collect());
    text.push(')');
    text
}

/// Adds `stream` to `text` with a space between two words only, so that no format changes it.
fn push_tokens(text: &mut String, stream: TokenStream) {
    for tree in stream {
        let word = match &tree {
            TokenTree::Group(group) => {
                let (open, close) = match group.delimiter() {
                    Delimiter::Parenthesis => ("(", ")"),
                    Delimiter::Brace => ("{", "}"),
                    Delimiter::Bracket => ("[", "]"),
                    Delimiter::None => ("", ""),
                };
                text.push_str(open);
                push_tokens(text, group.stream());
                text.push_str(close);
                continue;
            }
            TokenTree::Punct(punct) => {
                text.push(punct.as_char());
                continue;
            }
            TokenTree::Ident(ident) => ident.to_string(),
            TokenTree::Literal(literal) => literal.to_string(),
        };
        if text.ends_with(|last: char| last.is_alphanumeric() || "_\"'".contains(last)) {
            text.push(' ');
        }
        text.push_str(&word);
    }
}

/// Collects assertions and finds an early exit in a test body.
#[derive(Default)]
struct BodyScan {
    assertions: Vec<String>,
    early_exit: bool,
    /// How many closures or async blocks enclose the node being visited.
    nested: u32,
}

impl BodyScan {
    fn exit_point(&mut self) {
        if self.assertions.is_empty() && self.nested == 0 {
            self.early_exit = true;
        }
    }

    fn scan_tokens(&mut self, stream: TokenStream) {
        let trees: Vec<TokenTree> = stream.into_iter().collect();
        for (index, tree) in trees.iter().enumerate() {
            match tree {
                TokenTree::Group(group) => self.scan_tokens(group.stream()),
                TokenTree::Ident(ident) => {
                    let bang = matches!(
                        trees.get(index.saturating_add(1)),
                        Some(TokenTree::Punct(punct)) if punct.as_char() == '!'
                    );
                    let name = crate::syntax::ident_name(ident);
                    if bang && is_assertion(&name) {
                        let tokens = match trees.get(index.saturating_add(2)) {
                            Some(TokenTree::Group(group)) => group.stream(),
                            _ => TokenStream::new(),
                        };
                        self.assertions.push(compared(&name, tokens));
                    }
                }
                TokenTree::Punct(_) | TokenTree::Literal(_) => {}
            }
        }
    }
}

impl<'ast> Visit<'ast> for BodyScan {
    fn visit_macro(&mut self, node: &'ast syn::Macro) {
        let last = node.path.segments.last();
        let name = last.map(|last| crate::syntax::ident_name(&last.ident));
        if let Some(name) = name.filter(|name| is_assertion(name)) {
            self.assertions.push(compared(&name, node.tokens.clone()));
        }
        self.scan_tokens(node.tokens.clone());
    }

    fn visit_expr_return(&mut self, node: &'ast syn::ExprReturn) {
        self.exit_point();
        syn::visit::visit_expr_return(self, node);
    }

    fn visit_expr_try(&mut self, node: &'ast syn::ExprTry) {
        syn::visit::visit_expr_try(self, node);
        self.exit_point();
    }

    fn visit_expr_closure(&mut self, node: &'ast syn::ExprClosure) {
        self.nested = self.nested.saturating_add(1);
        syn::visit::visit_expr_closure(self, node);
        self.nested = self.nested.saturating_sub(1);
    }

    fn visit_expr_async(&mut self, node: &'ast syn::ExprAsync) {
        self.nested = self.nested.saturating_add(1);
        syn::visit::visit_expr_async(self, node);
        self.nested = self.nested.saturating_sub(1);
    }

    fn visit_item(&mut self, _node: &'ast syn::Item) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tests_of(source: &str) -> Vec<TestItem> {
        let file = syn::parse_file(source).unwrap();
        tests_in(&file, Path::new("src/lib.rs")).unwrap()
    }

    #[test]
    fn finds_test_items_in_every_form() {
        let file = syn::parse_file(
            "#[cfg_attr(all(), test)]\nfn a() {}\n\
             #[test]\n#[cfg_attr(unix, cfg(any()))]\nfn b() {}\n\
             #[test]\n#[should_panic]\nfn c() {}\n\
             #[test]\n#[should_panic(expected = \"x\")]\nfn d() {}\n\
             fn outer() {\n    #[test]\n    fn e() {}\n}\n\
             const _: () = {\n    #[test]\n    fn f() {}\n};\n\
             fn not_a_helper() { assert!(true); }\n\
             #[cfg(test)]\nmod tests {\n    fn check() { assert!(true); }\n    #[test]\n    fn g() {}\n}\n",
        )
        .unwrap();
        let items = items_in(&file, Path::new("src/lib.rs"), FileContext::default()).unwrap();
        let summary: Vec<(&str, bool, ItemKind)> = items
            .iter()
            .map(|item| (item.name.as_str(), item.ignored, item.kind))
            .collect();
        assert_eq!(
            summary,
            [
                ("a", true, ItemKind::Test),
                ("b", true, ItemKind::Test),
                ("c", true, ItemKind::Test),
                ("d", false, ItemKind::Test),
                ("e", true, ItemKind::Test),
                ("f", true, ItemKind::Test),
                ("tests::check", false, ItemKind::Helper),
                ("tests::g", false, ItemKind::Test),
            ]
        );
        let helper = syn::parse_file("fn check() { assert!(true); }\n").unwrap();
        let under_tests =
            items_in(&helper, Path::new("a/tests/it.rs"), FileContext::default()).unwrap();
        assert_eq!(under_tests.len(), 1);
        assert_eq!(under_tests[0].kind, ItemKind::Helper);
        assert_eq!(under_tests[0].assertions.len(), 1);
        let gated = FileContext {
            gated: true,
            test_only: false,
        };
        let gated_items = items_in(
            &syn::parse_file("#[test]\nfn t() {}\n").unwrap(),
            Path::new("x.rs"),
            gated,
        )
        .unwrap();
        assert!(
            gated_items[0].ignored,
            "a gate on the mod line reaches the file"
        );
    }

    #[test]
    fn finds_each_test_form() {
        let found = tests_of(
            "#[test]\nfn a() {}\n#[tokio::test]\nasync fn b() {}\n\
             #[test_case(1)]\n#[test_case(2)]\nfn c(x: u8) {}\nfn helper() {}\n\
             #[cfg(test)]\nmod tests {\n    #[test]\n    fn d() {}\n}\n",
        );
        let names: Vec<&str> = found.iter().map(|item| item.name.as_str()).collect();
        assert_eq!(names, ["a", "b", "c", "tests::d"]);
        assert_eq!(found[3].function(), "d");
        assert_eq!(found[3].line, Some(12));
        assert!(!found[3].ignored, "cfg(test) on the module is no skip");
    }

    #[test]
    fn summarises_a_test_body() {
        let first = tests_of(
            "#[test]\nfn a() {\n    assert_eq!(1, 1);\n    debug_assert!(true);\n    \
             let v = vec![assert_ne!(1, 2)];\n    let _ = || assert!(v.is_empty());\n}\n",
        );
        assert_eq!(first[0].assertions.len(), 4);
        let spaced = tests_of(
            "#[test]\nfn a()\n{\n  // a comment\n  assert_eq!( 1 , 1 );\n  debug_assert!(true);\n  \
             let v = vec![ assert_ne!(1, 2) ];\n  let _ = || assert!(v.is_empty());\n}\n",
        );
        assert_eq!(first[0].body_hash, spaced[0].body_hash);
        let changed = tests_of("#[test]\nfn a() {\n    assert_eq!(1, 2);\n}\n");
        assert_ne!(first[0].body_hash, changed[0].body_hash);
    }

    #[test]
    fn finds_tests_that_may_skip_assertions() {
        let found = tests_of(
            "#[test]\n#[ignore]\nfn a() {}\n#[test]\n#[cfg_attr(unix, ignore)]\nfn b() {}\n\
             #[test]\n#[cfg(any())]\nfn c() {}\n\
             #[test]\nfn d() { if true { return; } assert!(f()); }\n\
             #[test]\nfn e() -> R { let x = g()?; assert!(x); Ok(()) }\n\
             #[test]\nfn f() { assert!(x); return; }\n\
             #[test]\nfn g() { let h = || { return 1; }; assert!(h() == 1); }\n\
             #[cfg(any())]\nmod off {\n    #[test]\n    fn h() {}\n}\n",
        );
        let ignored: Vec<bool> = found.iter().map(|item| item.ignored).collect();
        assert_eq!(
            ignored,
            [true, true, true, false, false, false, false, true]
        );
        let early: Vec<bool> = found.iter().map(|item| item.early_exit).collect();
        assert_eq!(
            early,
            [false, false, false, true, true, false, false, false]
        );
    }
}
