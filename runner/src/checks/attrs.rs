//! Attributes that make a function a test, or turn tests off, as `test-integrity` and the
//! module tree read them.
//!
//! Each attribute is expanded first: `#[cfg_attr(<pred>, a, b)]` stands for `a` and `b`, at any
//! depth, marked as conditional. So `#[cfg_attr(unix, test)]` makes a test, and
//! `#[cfg_attr(unix, cfg(any()))]` is a gate. A test attribute inside `cfg_attr` is also a
//! skip, unless every predicate around it is exactly `test`, because the test is off wherever
//! the predicate is false.
//!
//! The arguments of a `cfg_attr` split at their top-level commas, so a predicate that is not
//! a meta, such as `true`, still lets the rest expand. A part after the predicate that does
//! not read as a meta, such as `$($t)*` in a macro, fails closed: it counts as a conditional
//! gate and a skip.

use proc_macro2::{TokenStream, TokenTree};
use syn::punctuated::Punctuated;
use syn::{Meta, Token};

use crate::syntax;

/// True when `stream` is the one predicate `test`, a raw `r#` prefix aside.
fn is_bare_test(stream: TokenStream) -> bool {
    let trees: Vec<TokenTree> = stream.into_iter().collect();
    matches!(trees.as_slice(), [TokenTree::Ident(ident)] if syntax::ident_name(ident) == "test")
}

/// The `cfg_attr` around a meta.
#[derive(Clone, Copy, Default)]
struct Around {
    /// True when a `cfg_attr` holds it.
    conditional: bool,
    /// False when a predicate around it is anything but exactly `test`.
    only_test: bool,
}

/// One meta an attribute applies, after `cfg_attr` expansion.
struct Applied {
    /// The meta, such as `test` or `cfg(unix)`, or `None` for a `cfg_attr` part that does
    /// not read as a meta.
    meta: Option<Meta>,
    /// The `cfg_attr` around it.
    around: Around,
}

/// The metas `attr` applies, with each `cfg_attr` expanded.
fn expand(attr: &syn::Attribute) -> Vec<Applied> {
    let mut found = Vec::new();
    let plain = Around {
        conditional: false,
        only_test: true,
    };
    expand_meta(&attr.meta, plain, &mut found);
    found
}

/// Expands `meta`, which sits inside `around`.
fn expand_meta(meta: &Meta, around: Around, found: &mut Vec<Applied>) {
    if let Meta::List(list) = meta
        && syntax::path_is(&list.path, "cfg_attr")
    {
        let parts = top_level_parts(list.tokens.clone());
        let exactly_test = parts
            .first()
            .is_some_and(|predicate| is_bare_test(predicate.clone()));
        let inner = Around {
            conditional: true,
            only_test: around.only_test && exactly_test,
        };
        for part in parts.into_iter().skip(1) {
            match syn::parse2::<Meta>(part) {
                Ok(item) => expand_meta(&item, inner, found),
                Err(_) => found.push(Applied {
                    meta: None,
                    around: inner,
                }),
            }
        }
        return;
    }
    found.push(Applied {
        meta: Some(meta.clone()),
        around,
    });
}

/// The parts of `stream` between its top-level commas. An empty part, such as after a
/// trailing comma, is dropped.
fn top_level_parts(stream: TokenStream) -> Vec<TokenStream> {
    let mut parts = Vec::new();
    let mut part: Vec<TokenTree> = Vec::new();
    for tree in stream {
        if matches!(&tree, TokenTree::Punct(punct) if punct.as_char() == ',') {
            parts.push(part.drain(..).collect::<TokenStream>());
        } else {
            part.push(tree);
        }
    }
    parts.push(part.into_iter().collect());
    parts.retain(|kept| !kept.is_empty());
    parts
}

fn is_test_meta(meta: &Meta) -> bool {
    let segments = &meta.path().segments;
    segments.last().is_some_and(|last| {
        let name = syntax::ident_name(&last.ident);
        name == "test" || (segments.len() == 1 && name == "test_case")
    })
}

/// True when `meta`, a `should_panic`, carries `expected` as a non-empty string literal, in
/// either form.
fn has_expected_text(meta: &Meta) -> bool {
    let non_empty = |value: &syn::Expr| {
        matches!(value, syn::Expr::Lit(syn::ExprLit { lit: syn::Lit::Str(text), .. })
            if !text.value().is_empty())
    };
    match meta {
        Meta::Path(_) => false,
        Meta::NameValue(pair) => non_empty(&pair.value),
        Meta::List(list) => list
            .parse_args_with(Punctuated::<Meta, Token![,]>::parse_terminated)
            .is_ok_and(|items| {
                items.iter().any(|item| match item {
                    Meta::NameValue(pair) if syntax::path_is(&pair.path, "expected") => {
                        non_empty(&pair.value)
                    }
                    Meta::Path(_) | Meta::List(_) | Meta::NameValue(_) => false,
                })
            }),
    }
}

/// Every meta `meta` applies, with each `cfg_attr` expanded.
#[must_use]
pub fn expand_meta_list(meta: &Meta) -> Vec<Meta> {
    let mut found = Vec::new();
    let plain = Around {
        conditional: false,
        only_test: true,
    };
    expand_meta(meta, plain, &mut found);
    found.into_iter().filter_map(|item| item.meta).collect()
}

fn applied(attrs: &[syn::Attribute]) -> impl Iterator<Item = Applied> + '_ {
    attrs.iter().flat_map(expand)
}

/// True for `#[test]`, any `#[<path>::test]` and `#[test_case(..)]`, also inside `cfg_attr`.
#[must_use]
pub fn is_test(attrs: &[syn::Attribute]) -> bool {
    applied(attrs).any(|item| item.meta.as_ref().is_some_and(is_test_meta))
}

/// True when the metas turn code off: a `cfg(..)` other than a plain `#[cfg(test)]`, and any
/// `cfg(..)` inside `cfg_attr`.
#[must_use]
pub fn is_gate(attrs: &[syn::Attribute]) -> bool {
    applied(attrs).any(|item| gates(&item))
}

/// True for a meta that turns code off. A part that does not read as a meta fails closed.
fn gates(item: &Applied) -> bool {
    match &item.meta {
        None => true,
        Some(Meta::List(list)) if syntax::path_is(&list.path, "cfg") => {
            item.around.conditional || !is_bare_test(list.tokens.clone())
        }
        Some(Meta::Path(_) | Meta::List(_) | Meta::NameValue(_)) => false,
    }
}

/// True when a test does not run or cannot fail on its assertions: a gate, `#[ignore]`, a
/// `#[should_panic]` whose `expected` is not a non-empty string literal, or a test attribute
/// inside a `cfg_attr` whose predicate is not exactly `test`.
#[must_use]
pub fn is_skip(attrs: &[syn::Attribute]) -> bool {
    applied(attrs).any(|item| {
        let Some(meta) = &item.meta else {
            return true;
        };
        let path = meta.path();
        if syntax::path_is(path, "ignore") {
            return true;
        }
        if syntax::path_is(path, "should_panic") {
            return !has_expected_text(meta);
        }
        if is_test_meta(meta) {
            return !item.around.only_test;
        }
        gates(&item)
    })
}

/// True for a plain `#[cfg(test)]` or `#[cfg(all(.., test, ..))]`. A `not(test)` or an
/// `any(test, ..)` can be true outside tests, so it is not test-only.
#[must_use]
pub fn is_test_only(attrs: &[syn::Attribute]) -> bool {
    applied(attrs).any(|item| match &item.meta {
        Some(Meta::List(list))
            if syntax::path_is(&list.path, "cfg") && !item.around.conditional =>
        {
            requires_test(list.tokens.clone())
        }
        None | Some(Meta::Path(_) | Meta::List(_) | Meta::NameValue(_)) => false,
    })
}

/// True when the cfg predicate `stream` holds only under `test`: `test` itself, or `all(..)`
/// with such a predicate among its arguments.
fn requires_test(stream: TokenStream) -> bool {
    let trees: Vec<TokenTree> = stream.into_iter().collect();
    match trees.as_slice() {
        [TokenTree::Ident(ident)] => syntax::ident_name(ident) == "test",
        [TokenTree::Ident(ident), TokenTree::Group(group)]
            if syntax::ident_name(ident) == "all" =>
        {
            let mut part = Vec::new();
            let mut found = false;
            for tree in group.stream() {
                if matches!(&tree, TokenTree::Punct(punct) if punct.as_char() == ',') {
                    found |= requires_test(part.drain(..).collect());
                } else {
                    part.push(tree);
                }
            }
            found || requires_test(part.into_iter().collect())
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn attrs(source: &str) -> Vec<syn::Attribute> {
        syn::parse_str::<syn::ItemFn>(&format!("{source}\nfn f() {{}}"))
            .unwrap()
            .attrs
    }

    #[test]
    fn reads_tests_through_cfg_attr() {
        assert!(is_test(&attrs("#[test]")));
        assert!(is_test(&attrs(
            "#[tokio::test(flavor = \"current_thread\")]"
        )));
        assert!(is_test(&attrs("#[cfg_attr(all(), test)]")));
        assert!(is_test(&attrs("#[cfg_attr(unix, cfg_attr(all(), test))]")));
        assert!(!is_test(&attrs("#[cfg(test)]")));
        assert!(!is_test(&attrs("#[cfg_attr(test, ignore)]")));
    }

    #[test]
    fn reads_skip_attributes() {
        let skip: Vec<bool> = [
            "#[ignore]",
            "#[cfg_attr(unix, ignore)]",
            "#[cfg_attr(unix, cfg(any()))]",
            "#[cfg_attr(unix, cfg(test))]",
            "#[cfg(any())]",
            "#[should_panic]",
            "#[should_panic(expected = \"x\")]",
            "#[should_panic = \"x\"]",
            "#[cfg(test)]",
            "#[test]",
            "#[should_panic(expected = \"\")]",
            "#[should_panic = \"\"]",
            "#[should_panic(expected = 1)]",
            "#[cfg_attr(windows, test)]",
            "#[cfg_attr(test, test)]",
        ]
        .iter()
        .map(|source| is_skip(&attrs(source)))
        .collect();
        assert_eq!(
            skip,
            [
                true, true, true, true, true, true, false, false, false, false, true, true, true,
                true, false
            ]
        );
    }

    #[test]
    fn literal_predicate_still_expands() {
        assert!(is_skip(&attrs("#[cfg_attr(true, ignore)]")));
        assert!(is_gate(&attrs("#[cfg_attr(true, cfg(false))]")));
        assert!(is_skip(&attrs("#[cfg_attr(true, cfg(false))]")));
        assert!(is_test(&attrs("#[cfg_attr(true, test)]")));
    }

    #[test]
    fn unreadable_part_fails_closed() {
        let list: Meta = syn::parse_str("cfg_attr(all(), $($t)*)").unwrap();
        assert!(expand_meta_list(&list).is_empty());
    }

    #[test]
    fn reads_gate_attributes() {
        assert!(is_gate(&attrs("#[cfg(any())]")));
        assert!(!is_gate(&attrs("#[ignore]")));
    }

    #[test]
    fn reads_test_only_attributes() {
        assert!(is_test_only(&attrs("#[cfg(test)]")));
        assert!(!is_test_only(&attrs("#[cfg_attr(test, cfg(test))]")));
        assert!(is_test_only(&attrs("#[cfg(all(test, unix))]")));
        assert!(!is_test_only(&attrs("#[cfg(not(test))]")));
        assert!(!is_test_only(&attrs("#[cfg(any(test, unix))]")));
    }
}
