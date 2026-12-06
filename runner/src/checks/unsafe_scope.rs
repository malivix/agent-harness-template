//! `unsafe-scope` (QM-33): `unsafe` outside the crates marked `unsafe = true`.
//!
//! The check reads every file of every workspace package except the packages whose row
//! in `harness/architecture.toml` sets `unsafe = true`. That includes `xtask`, which forbids
//! unsafe code, and any package with no row. `examined` is the
//! count of `.rs` files read.
//!
//! The check reads each member through its module tree ([`crate::checks::tree`]), so a file
//! that no target compiles is not read, and a file behind a stray `Cargo.toml` is. A
//! `#[path]` out of the crate or to a file that is not Rust, and an `include!`, are findings.
//!
//! The visitor reports an `unsafe` block, `unsafe fn`, `unsafe impl`, `unsafe trait`, `unsafe
//! extern` block, `unsafe mod`, an `#[unsafe(...)]` attribute, and a bare `#[no_mangle]`,
//! `#[export_name]` or `#[link_section]`, also inside `cfg_attr`. `syn` does not expand macros,
//! so the check also reports the word `unsafe` in the tokens of any macro call or definition.

use std::path::Path;

use proc_macro2::{TokenStream, TokenTree};
use syn::visit::Visit;

use crate::checks::{CheckContext, CheckOutput, members, tree};
use crate::config::architecture::Architecture;
use crate::exit::HarnessError;
use crate::record::Finding;
use crate::syntax::{self, Parsed};

const QM: &str = "QM-33";
const FIX: &str = "remove the unsafe code; only the owner marks a crate unsafe = true";

/// Runs the check.
///
/// # Errors
///
/// Returns the error of loading `harness/architecture.toml`, of `cargo metadata` or of
/// reading a file.
pub fn run(ctx: &CheckContext<'_>) -> Result<CheckOutput, HarnessError> {
    let architecture = Architecture::load(ctx.root)?;
    let all = members::members(ctx.root)?;
    let mut output = CheckOutput::default();
    for member in &all {
        let owner = architecture
            .crates
            .iter()
            .any(|row| row.name == member.name && row.unsafe_code);
        if owner {
            continue;
        }
        let tree = tree::load(ctx.root, member)?;
        output.examined = output
            .examined
            .saturating_add(u64::try_from(tree.files.len()).unwrap_or(u64::MAX));
        output.findings.extend(tree.issues.iter().map(|issue| {
            let suffix = format!(" in crate `{}`, which has no `unsafe = true`", member.name);
            issue.finding(QM, &suffix)
        }));
        for file in &tree.files {
            output
                .findings
                .extend(file_findings(&file.path, &file.parsed, &member.name));
        }
    }
    Ok(output)
}

fn file_findings(file: &Path, parsed: &Parsed, krate: &str) -> Vec<Finding> {
    match parsed {
        Parsed::Broken(broken) => vec![syntax::broken_finding(QM, file, broken)],
        Parsed::File(tree) => uses(tree)
            .into_iter()
            .map(|(line, what)| Finding {
                qm: QM.to_owned(),
                path: Some(file.to_path_buf()),
                line,
                value: None,
                limit: None,
                message: format!(
                    "{what} in crate `{krate}`, which has no `unsafe = true` in \
                     harness/architecture.toml"
                ),
                fix: FIX.to_owned(),
            })
            .collect(),
    }
}

/// Every use of `unsafe` in the file: the line and what it is, in source order.
fn uses(file: &syn::File) -> Vec<(Option<u32>, &'static str)> {
    let mut visitor = Unsafe { found: Vec::new() };
    visitor.visit_file(file);
    visitor.found.sort_by_key(|(line, _)| *line);
    visitor.found
}

struct Unsafe {
    found: Vec<(Option<u32>, &'static str)>,
}

impl Unsafe {
    fn note(&mut self, token: &syn::token::Unsafe, what: &'static str) {
        self.found.push((syntax::line_of(token.span), what));
    }

    fn scan_tokens(&mut self, stream: TokenStream, what: &'static str) {
        for tree in stream {
            match tree {
                TokenTree::Group(group) => self.scan_tokens(group.stream(), what),
                TokenTree::Ident(ident) if ident == "unsafe" => {
                    self.found.push((syntax::line_of(ident.span()), what));
                }
                TokenTree::Ident(_) | TokenTree::Punct(_) | TokenTree::Literal(_) => {}
            }
        }
    }
}

impl<'ast> Visit<'ast> for Unsafe {
    fn visit_expr_unsafe(&mut self, node: &'ast syn::ExprUnsafe) {
        self.note(&node.unsafe_token, "`unsafe` block");
        syn::visit::visit_expr_unsafe(self, node);
    }

    fn visit_signature(&mut self, node: &'ast syn::Signature) {
        if let syn::Safety::Unsafe(token) = &node.safety {
            self.note(token, "`unsafe fn`");
        }
        syn::visit::visit_signature(self, node);
    }

    fn visit_item_impl(&mut self, node: &'ast syn::ItemImpl) {
        if let Some(token) = &node.unsafety {
            self.note(token, "`unsafe impl`");
        }
        syn::visit::visit_item_impl(self, node);
    }

    fn visit_item_trait(&mut self, node: &'ast syn::ItemTrait) {
        if let Some(token) = &node.unsafety {
            self.note(token, "`unsafe trait`");
        }
        syn::visit::visit_item_trait(self, node);
    }

    fn visit_item_foreign_mod(&mut self, node: &'ast syn::ItemForeignMod) {
        if let Some(token) = &node.unsafety {
            self.note(token, "`unsafe extern` block");
        }
        syn::visit::visit_item_foreign_mod(self, node);
    }

    fn visit_item_mod(&mut self, node: &'ast syn::ItemMod) {
        if let Some(token) = &node.unsafety {
            self.note(token, "`unsafe mod`");
        }
        syn::visit::visit_item_mod(self, node);
    }

    fn visit_attribute(&mut self, node: &'ast syn::Attribute) {
        if syntax::path_is(node.path(), "unsafe") {
            self.found.push((
                syntax::line_of(node.pound_token.span),
                "`#[unsafe(...)]` attribute",
            ));
        }
        let bare = crate::checks::attrs::expand_meta_list(&node.meta)
            .iter()
            .any(|meta| {
                UNSAFE_ATTRIBUTES
                    .iter()
                    .any(|name| syntax::path_is(meta.path(), name))
            });
        if bare {
            self.found.push((
                syntax::line_of(node.pound_token.span),
                "an unsafe attribute written without `unsafe(...)`",
            ));
        }
        if let syn::Meta::List(list) = &node.meta {
            self.scan_tokens(list.tokens.clone(), "`unsafe` in an attribute");
        }
        syn::visit::visit_attribute(self, node);
    }

    fn visit_macro(&mut self, node: &'ast syn::Macro) {
        self.scan_tokens(node.tokens.clone(), "`unsafe` in a macro body");
        syn::visit::visit_macro(self, node);
    }
}

/// The attributes that are unsafe, which an edition before 2024 may write bare.
const UNSAFE_ATTRIBUTES: &[&str] = &["no_mangle", "export_name", "link_section"];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::checks::test_support::{Krate, run as run_check, workspace};
    use crate::record::Finding;

    const ARCH: &str = "version = 1\nlayers = [\"core\"]\n\
        [crates.safe]\nlayer = \"core\"\n[crates.owner]\nlayer = \"core\"\nunsafe = true\n";
    const FIX: &str = "remove the unsafe code; only the owner marks a crate unsafe = true";

    fn safe(test: &str, source: &str) -> Vec<Finding> {
        let fixture = workspace(
            test,
            ARCH,
            &[
                Krate {
                    dir: "crates/safe",
                    name: "safe",
                    extra: "",
                    source,
                },
                Krate {
                    dir: "crates/owner",
                    name: "owner",
                    extra: "",
                    source: "pub fn f() { unsafe {} }\n",
                },
            ],
        );
        run_check(run, &fixture).findings
    }

    #[test]
    fn planted_unsafe_scope_form_one() {
        let findings = safe(
            "planted_unsafe_scope_form_one",
            "pub fn f() {\n    unsafe { }\n}\n",
        );
        assert_eq!(findings.len(), 1, "{findings:?}");
        assert_eq!(findings[0].fix, FIX);
        assert_eq!(findings[0].line, Some(2));
        assert_eq!(findings[0].qm, "QM-33");
    }

    #[test]
    fn planted_unsafe_scope_form_two() {
        let findings = safe(
            "planted_unsafe_scope_form_two",
            "pub struct X;\nunsafe impl Send for X {}\n",
        );
        assert_eq!(findings.len(), 1, "{findings:?}");
        assert_eq!(findings[0].fix, FIX);
        assert_eq!(findings[0].line, Some(2));
    }

    #[test]
    fn clean_unsafe_scope_passes() {
        let fixture = workspace(
            "clean_unsafe_scope_passes",
            ARCH,
            &[Krate {
                dir: "crates/safe",
                name: "safe",
                extra: "",
                source: "#![forbid(unsafe_code)]\n// unsafe { } in a comment\n\
                    pub const S: &str = \"unsafe impl Send for X {}\";\n",
            }],
        );
        let output = run_check(run, &fixture);
        assert_eq!(output.findings, []);
        assert_eq!(output.examined, 1);
    }

    #[test]
    fn planted_unsafe_scope_bare_unsafe_attribute() {
        let findings = safe(
            "planted_unsafe_scope_bare_unsafe_attribute",
            "#[no_mangle]\npub extern \"C\" fn h() {}\n\
             #[cfg_attr(all(), export_name = \"x\")]\npub fn g() {}\n",
        );
        assert_eq!(findings.len(), 2, "{findings:?}");
        assert_eq!(findings[0].fix, FIX);
        assert_eq!(findings[1].line, Some(3));
    }

    #[test]
    fn planted_unsafe_scope_unsafe_fn() {
        let findings = safe("planted_unsafe_scope_unsafe_fn", "unsafe fn f() {}\n");
        assert_eq!(findings.len(), 1, "{findings:?}");
        assert_eq!(findings[0].fix, FIX);
    }

    #[test]
    fn every_unsafe_form_is_found() {
        let source = "unsafe trait T {}\n\
            unsafe extern \"C\" { pub safe fn g(); }\n\
            struct S;\nimpl S { unsafe fn m(&self) {} }\n\
            trait U { unsafe fn n(&self); }\n\
            #[unsafe(no_mangle)]\npub fn h() {}\n\
            fn w() { thread_local_like!(unsafe { 1 }); }\n";
        let findings = safe("unsafe_scope_every_unsafe_form_is_found", source);
        let lines: Vec<Option<u32>> = findings.iter().map(|f| f.line).collect();
        assert_eq!(
            lines,
            [Some(1), Some(2), Some(4), Some(5), Some(6), Some(8)],
            "{findings:?}"
        );
    }

    #[test]
    fn an_unsafe_crate_may_use_unsafe() {
        let fixture = workspace(
            "unsafe_scope_an_unsafe_crate_may_use_unsafe",
            ARCH,
            &[Krate {
                dir: "crates/owner",
                name: "owner",
                extra: "",
                source: "unsafe fn f() {}\n",
            }],
        );
        let output = run_check(run, &fixture);
        assert_eq!(output.findings, []);
        assert_eq!(output.examined, 0);
    }

    #[test]
    fn a_crate_outside_the_table_is_still_scanned() {
        let fixture = workspace(
            "unsafe_scope_a_crate_outside_the_table_is_still_scanned",
            ARCH,
            &[Krate {
                dir: "tool",
                name: "tool",
                extra: "",
                source: "unsafe fn f() {}\n",
            }],
        );
        let output = run_check(run, &fixture);
        assert_eq!(output.findings.len(), 1, "{:?}", output.findings);
    }

    #[test]
    fn a_nested_fixture_package_is_not_scanned() {
        let fixture = workspace(
            "unsafe_scope_a_nested_fixture_package_is_not_scanned",
            ARCH,
            &[Krate {
                dir: "crates/safe",
                name: "safe",
                extra: "",
                source: "",
            }],
        );
        fixture.write(
            "crates/safe/tests/data/p/Cargo.toml",
            "[package]\nname = \"p\"\n",
        );
        fixture.write("crates/safe/tests/data/p/src/lib.rs", "unsafe fn f() {}\n");
        fixture.write("crates/safe/tests/it.rs", "fn t() {}\n");
        let output = run_check(run, &fixture);
        assert_eq!(output.findings, []);
        assert_eq!(output.examined, 2);
    }

    fn safe_with(test: &str, lib: &str, extra: &[(&str, &str)]) -> Vec<Finding> {
        let fixture = workspace(
            test,
            ARCH,
            &[Krate {
                dir: "crates/safe",
                name: "safe",
                extra: "",
                source: lib,
            }],
        );
        for (path, text) in extra {
            fixture.write(path, text);
        }
        run_check(run, &fixture).findings
    }

    #[test]
    fn planted_unsafe_scope_stray_cargo_toml() {
        let findings = safe_with(
            "planted_unsafe_scope_stray_cargo_toml",
            "mod sub;\n",
            &[
                ("crates/safe/src/sub/Cargo.toml", ""),
                ("crates/safe/src/sub/mod.rs", "mod evil;\n"),
                ("crates/safe/src/sub/evil.rs", "fn f() { unsafe {} }\n"),
            ],
        );
        assert_eq!(findings.len(), 1, "{findings:?}");
        assert_eq!(
            findings[0].path.as_deref(),
            Some(std::path::Path::new("crates/safe/src/sub/evil.rs"))
        );
    }

    #[test]
    fn planted_unsafe_scope_unreadable_modules() {
        let findings = safe_with(
            "planted_unsafe_scope_path_txt_and_include",
            "#[path = \"x.txt\"]\nmod x;\ninclude!(\"y.txt\");\n#[path = \"../../owner/src/z.rs\"]\nmod z;\n",
            &[("crates/owner/src/z.rs", "")],
        );
        let fixes: Vec<&str> = findings.iter().map(|f| f.fix.as_str()).collect();
        assert_eq!(
            fixes,
            [
                "point #[path] at a .rs file so the check can read it",
                "replace include! with a mod item so the check can read the code",
                "keep the module inside the crate folder; a #[path] may not leave it"
            ]
        );
    }

    #[test]
    fn planted_unsafe_scope_macro_mod() {
        let findings = safe_with(
            "planted_unsafe_scope_macro_mod",
            "macro_rules! m { () => { mod evil; } }\nm!();\n",
            &[("crates/safe/src/evil.rs", "fn f() { unsafe {} }\n")],
        );
        let fixes: Vec<&str> = findings.iter().map(|f| f.fix.as_str()).collect();
        assert_eq!(
            fixes,
            [
                "declare the module outside the macro so the check can read it",
                FIX
            ],
            "{findings:?}"
        );
    }

    #[test]
    fn planted_unsafe_scope_macro_mod_metavar() {
        let findings = safe_with(
            "planted_unsafe_scope_macro_mod_metavar",
            "macro_rules! m { ($n:ident) => { mod $n; } }\nm!(evil);\n",
            &[("crates/safe/src/evil.rs", "fn f() { unsafe {} }\n")],
        );
        let fixes: Vec<&str> = findings.iter().map(|f| f.fix.as_str()).collect();
        assert_eq!(
            fixes,
            ["declare the module outside the macro so the check can read it"],
            "{findings:?}"
        );
    }

    #[test]
    fn attribute_arguments_are_scanned() {
        let findings = safe(
            "unsafe_scope_attribute_arguments",
            "#[cfg_attr(all(), unsafe(no_mangle))]\npub fn h() {}\n",
        );
        assert_eq!(findings.len(), 1, "{findings:?}");
        assert_eq!(findings[0].line, Some(1));
    }

    #[test]
    fn a_file_that_does_not_parse_is_a_finding() {
        let findings = safe("unsafe_scope_a_file_that_does_not_parse", "fn f( {\n");
        assert_eq!(findings.len(), 1, "{findings:?}");
        assert_eq!(findings[0].fix, crate::syntax::BROKEN_FIX);
    }
}
