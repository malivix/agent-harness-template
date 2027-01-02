//! `unsafe-scope` (QM-33): the word `unsafe` outside the crates marked `unsafe = true`.
//!
//! `unsafe` is a keyword of Rust, so outside comments and strings it is always unsafe code. The
//! check reads each `.rs` file in the folder of a crate, also one that no target compiles. It
//! leaves out a package that is no workspace member, such as a fuzz crate or vendored code. A
//! `Cargo.toml` below `src/` hides nothing, because the crate can still compile the files.

use std::path::Path;

use crate::checks::duplicates::code::{Language, Reader};
use crate::checks::{CheckContext, CheckOutput, members};
use crate::config::architecture::Architecture;
use crate::exit::HarnessError;
use crate::record::Finding;
use crate::walk;

/// The attributes that are unsafe, which an edition before 2024 writes without the keyword.
const ATTRIBUTES: &[&[u8]] = &[b"no_mangle", b"export_name", b"link_section"];

const FIX: &str = "remove the unsafe code; only the owner marks a crate unsafe = true";

/// Runs the check.
///
/// # Errors
///
/// Returns the error of `harness/architecture.toml`, of `cargo metadata` or of a file.
pub fn run(ctx: &CheckContext<'_>) -> Result<CheckOutput, HarnessError> {
    let rows = Architecture::load(ctx.root)?.crates;
    let all = members::members(ctx.root)?;
    let mut output = CheckOutput::default();
    for path in walk::files(ctx.root, &["**/*.rs"])? {
        let holds = all.iter().filter(|member| path.starts_with(&member.dir));
        let Some(member) = holds.max_by_key(|member| member.dir.components().count()) else {
            continue;
        };
        let allowed = rows
            .iter()
            .any(|row| row.name == member.name && row.unsafe_code);
        if allowed || is_other_package(ctx.root, &path, &member.dir) {
            continue;
        }
        let text =
            std::fs::read(ctx.root.join(&path)).map_err(|error| HarnessError::Environment {
                what: format!("cannot read {}: {error}", path.display()),
                install: "check the file permissions".to_owned(),
            })?;
        output.examined += 1;
        let mut reader = Reader::new(Language::Rust, &text);
        let mut reported = None;
        let mut attribute = InAttribute::default();
        while let Some(part) = reader.next() {
            let is_name = attribute.is_name(part.text);
            let is_unsafe = part.text == b"unsafe" || (is_name && ATTRIBUTES.contains(&part.text));
            // One finding per line: `#[unsafe(no_mangle)]` holds two of the words.
            if is_unsafe && reported != Some(part.line) {
                reported = Some(part.line);
                output.findings.push(Finding {
                    promoted_warning: false,
                    test_id: None,
                    columns: None,
                    qm: "QM-33".to_owned(),
                    path: Some(path.clone()),
                    line: Some(part.line),
                    value: None,
                    limit: None,
                    message: format!(
                        "`{}` in crate `{}`, which has no `unsafe = true` in \
                         harness/architecture.toml",
                        String::from_utf8_lossy(part.text),
                        member.name
                    ),
                    fix: FIX.to_owned(),
                });
            }
        }
    }
    Ok(output.whole())
}

/// Follows the attributes `#[...]` and `#![...]` of a file.
#[derive(Default)]
struct InAttribute {
    /// The open square brackets of the attribute.
    depth: usize,
    next: Next,
    /// The attribute is `cfg_attr`, which holds other attributes after a comma.
    is_list: bool,
}

/// What the next part of the file can be.
#[derive(Default, PartialEq)]
enum Next {
    #[default]
    Any,
    /// The last parts were `#` or `#!`, so a bracket opens an attribute.
    Bracket,
    /// The name of an attribute.
    Name,
}

impl InAttribute {
    /// True when `part`, the next one of the file, is the name of an attribute.
    fn is_name(&mut self, part: &[u8]) -> bool {
        let now = std::mem::take(&mut self.next);
        match part {
            b"#" => self.next = Next::Bracket,
            b"!" if now == Next::Bracket => self.next = Next::Bracket,
            b"[" if now == Next::Bracket && self.depth == 0 => {
                (self.next, self.depth, self.is_list) = (Next::Name, 1, false);
            }
            b"[" if self.depth > 0 => self.depth += 1,
            b"]" => self.depth = self.depth.saturating_sub(1),
            b"," if self.depth > 0 && self.is_list => self.next = Next::Name,
            b"cfg_attr" if now == Next::Name => self.is_list = true,
            _ => {}
        }
        now == Next::Name
    }
}

/// True for a file of another package in the folder of the crate at `dir`.
fn is_other_package(root: &Path, path: &Path, dir: &Path) -> bool {
    let sources = dir.join("src");
    path.ancestors()
        .skip(1)
        .take_while(|folder| *folder != dir && !folder.starts_with(&sources))
        .any(|folder| {
            let manifest = std::fs::read_to_string(root.join(folder).join("Cargo.toml"));
            manifest.is_ok_and(|text| {
                text.lines()
                    .any(|line| line.trim().starts_with("[package]"))
            })
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::checks::test_support::{Krate, run as run_check, workspace};
    use crate::record::Finding;

    const ARCH: &str = "version = 1\nlayers = [\"core\"]\n\
        [crates.safe]\nlayer = \"core\"\n[crates.owner]\nlayer = \"core\"\nunsafe = true\n";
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

    /// A field or function can have the name of an attribute.
    #[test]
    fn a_name_that_is_also_an_attribute_is_no_unsafe_code() {
        let source = "pub struct A { pub export_name: [u8; 2] }\n\
                      pub fn link_section(no_mangle: &[u8]) -> bool { no_mangle.is_empty() }\n\
                      #[diesel(column_name = export_name)]\nstruct B;\n\
                      #[instrument(skip(a, export_name))]\nfn c() {}\n";
        assert_eq!(safe("unsafe_scope_attribute_names", source), []);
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
        // A crate that the workspace excludes, such as a fuzz crate.
        fixture.write("crates/safe/fuzz/Cargo.toml", "[workspace]\n[package]\n");
        fixture.write("crates/safe/fuzz/src/a.rs", "unsafe fn f() {}\n");
        let output = run_check(run, &fixture);
        assert_eq!(output.findings, []);
        assert_eq!(output.examined, 2);
        // An empty manifest makes no package.
        fixture.write("crates/safe/gen/Cargo.toml", "");
        fixture.write("crates/safe/gen/a.rs", "unsafe fn f() {}\n");
        assert_eq!(run_check(run, &fixture).findings.len(), 1);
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

    /// No target has to name the file, so a macro that declares its module hides nothing.
    #[test]
    fn planted_unsafe_scope_macro_mod() {
        let findings = safe_with(
            "planted_unsafe_scope_macro_mod",
            "macro_rules! m { ($n:ident) => { mod $n; } }\nm!(evil);\n",
            &[("crates/safe/src/evil.rs", "fn f() { unsafe {} }\n")],
        );
        assert_eq!(findings.len(), 1, "{findings:?}");
        assert_eq!(findings[0].fix, FIX);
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
    fn a_file_that_does_not_parse_is_still_read() {
        let findings = safe(
            "unsafe_scope_a_file_that_does_not_parse",
            "fn f( { unsafe {}\n",
        );
        assert_eq!(findings.len(), 1, "{findings:?}");
    }
}
