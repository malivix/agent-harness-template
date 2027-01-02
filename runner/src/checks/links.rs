//! `links` (QM-82): local links, heading anchors, backticked repository paths and path case.
//!
//! The check reads the files of the doc scope (`doc_text::scope`) and the Markdown files at
//! the root. Lines inside code blocks are skipped.
//!
//! - An inline link, an image or a reference definition whose target is a path: the path
//!   exists. A target that starts with `/` is read from the repository root, any other from
//!   the file's folder. A `?query` is dropped, `%XX` escapes are decoded, and a `<...>`
//!   target may hold spaces. A URL, or any target with `:` before its first `/`, is not read.
//!   A footnote definition `[^name]: text` is not a link. A target may point into any folder,
//!   `docs/plans` and the spike notes included.
//! - A `#anchor` on a Markdown target, or on its own file: a heading of that file has the
//!   anchor in the GitHub form ([`markdown::anchors`]).
//! - In the agent-facing files of `doc_text::AGENT_FILES` only, a code span that reads as a
//!   repository path exists. Such a span has no space, only letters, digits, `.`, `_`, `-` and
//!   `/`, and either a `/` or one of the extensions of `PATH_EXTENSIONS`. Its first part is
//!   not a folder the walker skips, such as `target`. The path is read from the root.
//! - Across every file the walker finds and every file the git index tracks: two paths that
//!   differ only by case, and a file named `agents.md` in any case but `AGENTS.md`.
//!
//! Paths compare in their exact case, from folder entries and from the index, so a link with
//! the wrong case fails on a file system that ignores case too. `examined` is the count of
//! Markdown files read.
//!
//! Limits: a reference link `[x][ref]` whose `ref` has no definition is not reported, and an
//! HTML link such as `<a href="...">` is not read.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Component, Path};

use crate::checks::doc_text::{self, Says};
use crate::checks::{CheckContext, CheckOutput};
use crate::config::project::Vcs;
use crate::exit::HarnessError;
use crate::markdown::{self, MdKind, MdLine};
use crate::record::Finding;
use crate::{git, walk};

const QM: &str = "QM-82";
const LINK_FIX: &str = "fix the path or remove the link";
const ANCHOR_FIX: &str = "fix the anchor; it is the heading in lower case with dashes";
const PATH_FIX: &str = "fix the path; a backticked repository path must exist";
const CASE_FIX: &str = "rename one of the paths; two paths may not differ only by case";
const AGENTS_FIX: &str =
    "rename the file; only the repository map and folder maps are named AGENTS.md";

/// The paths of the checkout in their exact case.
struct Tree {
    files: BTreeSet<String>,
    folders: BTreeSet<String>,
}

impl Tree {
    /// The walked files, and with `git` the tracked files too. A folder with no git has only
    /// the walked files.
    fn load(root: &Path, vcs: Vcs) -> Result<Self, HarnessError> {
        let mut files: BTreeSet<String> = walk::files(root, &["**"])?
            .iter()
            .map(|path| slash(path))
            .collect();
        if vcs == Vcs::Git {
            files.extend(git::tracked_files(root)?.iter().map(|path| slash(path)));
        }
        let mut folders = BTreeSet::new();
        for file in &files {
            let mut rest = file.as_str();
            while let Some((parent, _)) = rest.rsplit_once('/') {
                folders.insert(parent.to_owned());
                rest = parent;
            }
        }
        Ok(Self { files, folders })
    }

    fn exists(&self, path: &str) -> bool {
        let path = path.trim_end_matches('/');
        path.is_empty() || self.files.contains(path) || self.folders.contains(path)
    }
}

fn slash(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}

/// Runs the check.
///
/// # Errors
///
/// Returns [`HarnessError::Environment`] when a folder or a file cannot be read, or git cannot
/// run.
pub fn run(ctx: &CheckContext<'_>) -> Result<CheckOutput, HarnessError> {
    let tree = Tree::load(ctx.root, crate::vcs::of(ctx.root, ctx.project))?;
    let mut output = CheckOutput::default();
    output.findings.extend(case_findings(&tree));
    let docs = &ctx.project.docs;
    let mut scope: Vec<&str> = docs
        .agent_files
        .iter()
        .chain(&docs.link_scope)
        .map(String::as_str)
        .collect();
    scope.push("*.md");
    let files = walk::files(ctx.root, &scope)?;
    output.examined = doc_text::count(files.len());
    let mut anchors: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for path in &files {
        let text = doc_text::read(ctx.root, path)?;
        anchors.insert(slash(path), markdown::anchors(&text));
        output
            .findings
            .extend(doc_text::fence_finding(path, &text, QM));
        let mut reader = Reader {
            root: ctx.root,
            tree: &tree,
            anchors: &mut anchors,
            file: path,
            agent_file: docs
                .agent_files
                .iter()
                .any(|glob| walk::glob_matches(glob, &slash(path))),
            extensions: &docs.path_extensions,
        };
        for line in markdown::lines(&text) {
            output.findings.extend(reader.line_findings(&line)?);
        }
    }
    Ok(output.whole())
}

fn say(path: &Path, line: Option<u32>, message: String, fix: &str) -> Finding {
    doc_text::finding(
        path,
        line,
        Says {
            qm: QM,
            message,
            fix: fix.to_owned(),
        },
    )
}

/// Paths that differ only by case, and files named `agents.md` in the wrong case. A folder
/// pair stands for the paths below it.
fn case_findings(tree: &Tree) -> Vec<Finding> {
    let mut groups: BTreeMap<String, BTreeSet<&str>> = BTreeMap::new();
    for path in tree.files.iter().chain(&tree.folders) {
        groups.entry(path.to_lowercase()).or_default().insert(path);
    }
    let mut findings = Vec::new();
    let mut reported: Vec<String> = Vec::new();
    for (key, paths) in &groups {
        let below = reported
            .iter()
            .any(|done| key.starts_with(&format!("{done}/")));
        if paths.len() < 2 || below {
            continue;
        }
        reported.push(key.clone());
        let names: Vec<&str> = paths.iter().copied().collect();
        findings.push(say(
            Path::new(names.first().copied().unwrap_or_default()),
            None,
            format!("the paths `{}` differ only by case", names.join("` and `")),
            CASE_FIX,
        ));
    }
    for file in &tree.files {
        let name = file.rsplit('/').next().unwrap_or(file);
        if name.eq_ignore_ascii_case("agents.md") && name != "AGENTS.md" {
            findings.push(say(
                Path::new(file),
                None,
                format!("the file `{file}` reads as AGENTS.md on a file system that ignores case"),
                AGENTS_FIX,
            ));
        }
    }
    findings
}

struct Reader<'a> {
    root: &'a Path,
    tree: &'a Tree,
    anchors: &'a mut BTreeMap<String, Vec<String>>,
    file: &'a Path,
    /// True for a file of `[docs] agent_files`.
    agent_file: bool,
    /// `[docs] path_extensions`.
    extensions: &'a [String],
}

impl Reader<'_> {
    fn line_findings(&mut self, line: &MdLine) -> Result<Vec<Finding>, HarnessError> {
        let mut findings = Vec::new();
        if matches!(line.kind, MdKind::Code | MdKind::Blank) {
            return Ok(findings);
        }
        let mut targets = markdown::link_targets(&line.text);
        targets.extend(reference_target(&line.text));
        for target in targets {
            if let Some(mut finding) = self.target_finding(line.number, &target)? {
                if line.text.match_indices(&target).take(2).count() == 1 {
                    finding.columns = crate::message::columns(&line.text, &target);
                }
                findings.push(finding);
            }
        }
        let spans = if self.agent_file {
            markdown::code_spans(&line.text)
        } else {
            Vec::new()
        };
        for span in spans {
            if is_repo_path(&span, self.extensions) && !self.tree.exists(&span) {
                findings.push(say(
                    self.file,
                    Some(line.number),
                    format!("the path `{span}` does not exist"),
                    PATH_FIX,
                ));
            }
        }
        Ok(findings)
    }

    fn target_finding(
        &mut self,
        number: u32,
        target: &str,
    ) -> Result<Option<Finding>, HarnessError> {
        let before_slash = target.split('/').next().unwrap_or_default();
        if target.is_empty() || before_slash.contains(':') {
            return Ok(None);
        }
        let (path_part, anchor) = target.split_once('#').unwrap_or((target, ""));
        let path_part = path_part.split('?').next().unwrap_or_default();
        let resolved = resolve(self.file, path_part);
        let Some(resolved) = resolved.filter(|path| self.tree.exists(path)) else {
            return Ok(Some(say(
                self.file,
                Some(number),
                format!("the link target `{path_part}` does not exist"),
                LINK_FIX,
            )));
        };
        if anchor.is_empty()
            || !resolved.to_lowercase().ends_with(".md")
            || self
                .anchors_of(&resolved)?
                .iter()
                .any(|known| known == anchor)
        {
            return Ok(None);
        }
        Ok(Some(say(
            self.file,
            Some(number),
            format!("`{resolved}` has no heading with the anchor `#{anchor}`"),
            ANCHOR_FIX,
        )))
    }

    fn anchors_of(&mut self, path: &str) -> Result<&Vec<String>, HarnessError> {
        if !self.anchors.contains_key(path) {
            let text = doc_text::read(self.root, Path::new(path))?;
            self.anchors
                .insert(path.to_owned(), markdown::anchors(&text));
        }
        self.anchors
            .get(path)
            .ok_or_else(|| HarnessError::Environment {
                what: format!("lost the anchors of {path}"),
                install: "run the check again".to_owned(),
            })
    }
}

/// True when a code span reads as a repository path: no space, only letters, digits, `.`, `_`,
/// `-` and `/`, no `//` or `..`, no leading `/`, not inside a folder the walker skips, and a
/// `/` or a file extension of `extensions` (`[docs] path_extensions`).
fn is_repo_path<S: AsRef<str>>(span: &str, extensions: &[S]) -> bool {
    let allowed = |c: char| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-' | '/');
    let first = span.split('/').next().unwrap_or_default();
    let shaped = span.contains('/')
        || extensions
            .iter()
            .any(|extension| span.ends_with(extension.as_ref()));
    shaped
        && span.chars().all(allowed)
        && !span.contains("//")
        && !span.contains("..")
        && !first.is_empty()
        && !walk::SKIPPED
            .iter()
            .any(|skip| span == *skip || span.starts_with(&format!("{skip}/")))
}

/// Resolve a local Markdown link relative to its file, without query or fragment.
pub(crate) fn resolve(file: &Path, path_part: &str) -> Option<String> {
    if path_part.is_empty() {
        Some(slash(file))
    } else {
        let decoded = percent_decode(path_part);
        match decoded.strip_prefix('/') {
            Some(from_root) => normalize(Path::new(from_root)),
            None => normalize(&file.parent().unwrap_or(Path::new("")).join(decoded)),
        }
    }
}

/// `text` with each `%XX` escape decoded. A bad escape stays as written.
fn percent_decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while let Some(&byte) = bytes.get(index) {
        let escape = (byte == b'%')
            .then(|| bytes.get(index.saturating_add(1)..index.saturating_add(3)))
            .flatten()
            .and_then(|hex| std::str::from_utf8(hex).ok())
            .and_then(|hex| u8::from_str_radix(hex, 16).ok());
        if let Some(decoded) = escape {
            out.push(decoded);
            index = index.saturating_add(3);
        } else {
            out.push(byte);
            index = index.saturating_add(1);
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// The target of a reference definition such as `[name]: path` or `[name]: <path>`. A footnote
/// definition, `[^name]: text`, has none.
pub(crate) fn reference_target(text: &str) -> Option<String> {
    let rest = text.trim_start().strip_prefix('[')?;
    if rest.starts_with('^') {
        return None;
    }
    let (_, after) = rest.split_once("]:")?;
    let after = after.trim_start();
    match after.strip_prefix('<') {
        Some(angled) => angled.split_once('>').map(|(target, _)| target.to_owned()),
        None => after.split_whitespace().next().map(str::to_owned),
    }
}

/// `path` with `.` and `..` parts folded, with `/` between parts. `None` when it leaves the
/// root.
fn normalize(path: &Path) -> Option<String> {
    let mut parts: Vec<String> = Vec::new();
    for component in path.components() {
        match component {
            Component::Normal(part) => parts.push(part.to_string_lossy().into_owned()),
            Component::ParentDir => {
                parts.pop()?;
            }
            Component::CurDir => {}
            Component::RootDir | Component::Prefix(_) => return None,
        }
    }
    Some(parts.join("/"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::checks::test_support;
    use crate::fixture::Fixture;

    fn check(test: &str, files: &[(&str, &str)]) -> (Fixture, CheckOutput) {
        let fixture = Fixture::new(test);
        for (path, text) in files {
            fixture.write(path, text);
        }
        let output = test_support::run(run, &fixture);
        (fixture, output)
    }

    fn fixes(output: &CheckOutput) -> Vec<&str> {
        output
            .findings
            .iter()
            .map(|finding| finding.fix.as_str())
            .collect()
    }

    #[test]
    fn planted_links_form_one() {
        let (_, output) = check(
            "planted_links_form_one",
            &[("docs/standards/a.md", "# A\n\nSee [x](missing.md).\n")],
        );
        assert_eq!(fixes(&output), [LINK_FIX], "{:?}", output.findings);
        assert_eq!(output.findings[0].line, Some(3));
    }

    #[test]
    fn planted_links_unclosed_fence() {
        let (_, output) = check(
            "planted_links_unclosed_fence",
            &[(
                "docs/standards/a.md",
                "# A\n\n~~~\nx\n\nSee [x](missing.md).\n",
            )],
        );
        assert_eq!(
            fixes(&output),
            ["close the code fence"],
            "{:?}",
            output.findings
        );
        assert_eq!(output.findings[0].line, Some(3));
    }

    /// R-352: the default scope holds the flat files of `docs/` beside the named folders, so a
    /// project that keeps its documents flat gets them checked.
    #[test]
    fn planted_links_in_flat_docs_and_a_named_folder() {
        let (_, output) = check(
            "planted_links_in_flat_docs_and_a_named_folder",
            &[
                ("docs/x.md", "# X\n\nSee [x](missing.md).\n"),
                ("docs/product/y.md", "# Y\n\nSee [y](missing.md).\n"),
                (
                    "docs/good.md",
                    "# Good\n\nSee [x](x.md) and [y](product/y.md).\n",
                ),
            ],
        );
        let mut files: Vec<String> = output
            .findings
            .iter()
            .map(|finding| slash(finding.path.as_deref().unwrap()))
            .collect();
        files.sort();
        assert_eq!(
            files,
            ["docs/product/y.md", "docs/x.md"],
            "{:?}",
            output.findings
        );
        assert_eq!(fixes(&output), [LINK_FIX, LINK_FIX]);
        assert_eq!(output.examined, 3);
    }

    #[test]
    fn planted_links_form_two() {
        let (_, output) = check(
            "planted_links_form_two",
            &[
                (
                    "docs/standards/a.md",
                    "# A\n\nSee [x](real.md#no-such-heading).\n",
                ),
                ("docs/standards/real.md", "# Real\n\n## A heading\n"),
            ],
        );
        assert_eq!(
            fixes(&output),
            ["fix the anchor; it is the heading in lower case with dashes"],
            "{:?}",
            output.findings
        );
    }

    #[test]
    fn clean_links_passes() {
        let (_, output) = check(
            "clean_links_passes",
            &[
                (
                    "docs/standards/a.md",
                    "# A\n\n## 8.5 Harness checks\n\nSee [x](real.md#a-heading), [y](#85-harness-checks), \
                     [z](../plans/p.md), [f](../plans/) and `docs/standards/real.md`.\n\n[r]: real.md\n\
                     [q](real.md?plain=1#a-heading), [g](<Real Name.md>), [h](/docs/plans/p.md), \
                     [p](real%2Emd).\n\n[^1]: A footnote, not a link.\n",
                ),
                ("docs/standards/real.md", "# Real\n\n## A heading\n"),
                ("docs/standards/Real Name.md", "# Real name\n"),
                ("docs/plans/p.md", "# P\n"),
                (
                    "AGENTS.md",
                    "# Map\n\nRead `docs/standards/` and `Cargo.toml` first.\n",
                ),
                ("Cargo.toml", ""),
            ],
        );
        assert_eq!(output.findings, []);
        assert_eq!(output.examined, 5);
    }

    #[test]
    fn planted_links_backticked_path_missing_first_segment() {
        let (_, output) = check(
            "planted_links_backticked_path_missing_first_segment",
            &[("AGENTS.md", "# Map\n\nRead `nowhere/x.md`.\n")],
        );
        assert_eq!(fixes(&output), [PATH_FIX], "{:?}", output.findings);
    }

    #[test]
    fn planted_links_backticked_path_without_a_slash() {
        let (_, output) = check(
            "planted_links_backticked_path_without_a_slash",
            &[(
                "CLAUDE.md",
                "@AGENTS.md\n\nEdit `gone.toml`, not `harness-guard`.\n",
            )],
        );
        assert_eq!(fixes(&output), [PATH_FIX], "{:?}", output.findings);
    }

    #[test]
    fn git_failure_other_than_no_repository_is_an_environment_error() {
        let fixture = Fixture::new("links_broken_git_dir");
        fixture.write(".git", "gitdir: nowhere/at/all\n");
        fixture.write("AGENTS.md", "# Map\n");
        let context = CheckContext {
            reading: None,
            project: &crate::config::project::DEFAULTS,
            policy: &crate::config::project::DEFAULTS,
            root: fixture.root(),
            merge_base: None,
            staged: false,
            ci: false,
            changed_files: &[],
            packages: &[],
            approval: None,
            place: crate::verify::plan::Place::Local,
        };
        let error = run(&context).unwrap_err();
        assert_eq!(error.exit_code(), crate::exit::ExitCode::Environment);
    }

    #[test]
    fn planted_links_backticked_path_missing() {
        let (_, output) = check(
            "planted_links_backticked_path_missing",
            &[
                (
                    "AGENTS.md",
                    "# Map\n\nRead `docs/standards/gone.md` and run `cargo test`.\n",
                ),
                ("docs/standards/real.md", "# Real\n"),
            ],
        );
        assert_eq!(fixes(&output), [PATH_FIX], "{:?}", output.findings);
    }

    #[test]
    fn backticked_paths_outside_agent_files_are_not_read() {
        let (_, output) = check(
            "links_backticked_paths_outside_agent_files",
            &[
                (
                    "docs/standards/a.md",
                    "# A\n\nA later task adds `harness/perf.toml`.\n",
                ),
                ("harness/gates.toml", "version = 1\n"),
            ],
        );
        assert_eq!(output.findings, []);
    }

    #[test]
    fn planted_links_case_collision() {
        let fixture = Fixture::new("planted_links_case_collision");
        fixture.write("docs/a.md", "# A\n");
        fixture.git_init();
        let blob = fixture.git(&["hash-object", "-w", "docs/a.md"]);
        fixture.git(&[
            "update-index",
            "--add",
            "--cacheinfo",
            &format!("100644,{blob},docs/a.md"),
        ]);
        fixture.git(&[
            "update-index",
            "--add",
            "--cacheinfo",
            &format!("100644,{blob},Docs/a.md"),
        ]);
        let output = test_support::run(run, &fixture);
        assert_eq!(fixes(&output), [CASE_FIX], "{:?}", output.findings);
    }

    #[test]
    fn planted_links_lowercase_agents_md() {
        let (_, output) = check(
            "planted_links_lowercase_agents_md",
            &[("docs/standards/agents.md", "# Agent rules\n")],
        );
        assert_eq!(fixes(&output), [AGENTS_FIX], "{:?}", output.findings);
        assert_eq!(
            AGENTS_FIX,
            "rename the file; only the repository map and folder maps are named AGENTS.md"
        );
    }

    #[test]
    fn link_with_the_wrong_case_is_missing() {
        let (_, output) = check(
            "links_wrong_case",
            &[
                ("AGENTS.md", "# Map\n"),
                ("CLAUDE.md", "@AGENTS.md\n\nSee [map](agents.md).\n"),
            ],
        );
        assert_eq!(fixes(&output), [LINK_FIX], "{:?}", output.findings);
    }

    #[test]
    fn clean_links_ignores_urls_code_blocks() {
        let (_, output) = check(
            "clean_links_ignores_urls_code_blocks",
            &[(
                "docs/standards/a.md",
                "# A\n\nSee [w](https://example.com/missing.md), [m](mailto:a@example.invalid) \
                 and `[x](missing.md)`.\n\n```text\n[x](missing.md) `docs/gone.md`\n```\n",
            )],
        );
        assert_eq!(output.findings, []);
        assert_eq!(output.examined, 1);
    }
}
