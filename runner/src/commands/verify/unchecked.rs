//! The `code` row: the project holds code and no step checks it. It is `UNKNOWN`, as a step
//! that examined nothing is (HAR-09), so a run that checked no code never reads as green. A
//! project with no code, such as one of documents only, gets no row.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use crate::config::gates::{Action, GatesFile, PackageFilter, Scope, Step};
use crate::config::project::Project;
use crate::exit::HarnessError;
use crate::verify::crates::Crate;
use crate::verify::packages::{has_library, step_dir, unit_folders};
use crate::verify::render::{Row, RowKind, Shown};
use crate::verify::uses::{Uses, uses};
use crate::walk;

/// The row ID.
pub(super) const ID: &str = "code";

/// The code extensions, with the pack that checks them, if one does.
const CODE: &[(&str, Option<&str>)] = &[
    ("rs", Some("rust")),
    ("py", Some("python")),
    ("go", Some("go")),
    ("js", Some("typescript")),
    ("jsx", Some("typescript")),
    ("mjs", Some("typescript")),
    ("cjs", Some("typescript")),
    ("ts", Some("typescript")),
    ("tsx", Some("typescript")),
    ("mts", Some("typescript")),
    ("cts", Some("typescript")),
    ("svelte", Some("typescript")),
    ("c", None),
    ("cc", None),
    ("cpp", None),
    ("cs", None),
    ("java", None),
    ("kt", None),
    ("php", None),
    ("rb", None),
    ("swift", None),
];

/// The `code` row of the project at `root`, whose steps are `gates`; `None` when a step checks
/// the code or there is none.
///
/// # Errors
///
/// Returns [`HarnessError::Environment`] when a folder cannot be read.
pub(super) fn row(
    root: &Path,
    project: &Project,
    gates: &GatesFile,
    workspace: &[Crate],
    rows: &[Row],
) -> Result<Option<Row>, HarnessError> {
    let programs = gates
        .fast
        .iter()
        .chain(&gates.full)
        .filter(|step| matches!(step.action, Action::Program { .. }) && !step.report_only);
    let mut configured = BTreeSet::new();
    let mut local = BTreeSet::new();
    for step in programs {
        let dir = step_dir(step);
        if let Some(dir) = dir {
            local.insert(dir);
        }
        if uses(root, step) == Uses::Yes && has_input(root, step, workspace, rows) {
            configured.insert(dir);
        }
    }
    // A project can use a workspace command alone. Where it has installed unit
    // programs, require a configured check in each such unit, even without Git.
    let missing: Vec<_> = unit_folders(root, project)?
        .into_iter()
        .filter(|(_, dir)| {
            !configured.contains(&Some(dir.as_path()))
                && (local.contains(dir.as_path()) || !configured.contains(&None))
        })
        .collect();
    if !configured.is_empty() && missing.is_empty() {
        return Ok(None);
    }
    let mut files = code_files(root)?;
    files.retain(|(path, _)| {
        !is_support(path)
            && (configured.is_empty()
                || missing
                    .iter()
                    .any(|(unit, dir)| path.starts_with(dir) && unit.owns(path)))
    });
    let Some((first, _)) = files.first() else {
        return Ok(None);
    };
    let runner = &project.project.runner;
    let packs: BTreeSet<&str> = files.iter().filter_map(|(_, pack)| *pack).collect();
    let installed = project.all_packs();
    let fix = match packs
        .iter()
        .find(|pack| !installed.iter().any(|name| name == *pack))
    {
        Some(pack) => format!(
            "fix: run {runner} upgrade --packs {pack}, or add a step that runs the project's \
             own checks to harness/gates.toml"
        ),
        None if packs.is_empty() => "fix: no pack checks this language; add a step that runs the \
                                     project's own checks to harness/gates.toml"
            .to_owned(),
        None => "fix: set up a check the installed pack runs, such as a `test` script in \
                 package.json, or add a step that runs the project's own checks to \
                 harness/gates.toml"
            .to_owned(),
    };
    let what = format!(
        "no step checks the code: {} code files, such as {}",
        files.len(),
        first.display()
    );
    let fact = what.replacen("no step", "no result: no check", 1);
    let help = fix.strip_prefix("fix: ").unwrap_or(&fix);
    Ok(Some(Row {
        report_findings: None,
        did_not_finish: false,
        id: ID.to_owned(),
        kind: RowKind::Unknown,
        shown: Shown::new(ID, "no result", &fact, help),
        lines: vec![what, fix],
    }))
}

/// The changed code files outside the folder of every program step that can fail a run, such as those
/// of a new unit that `harness/gates.toml` does not have. A step without a folder reads all.
pub(super) fn outside(root: &Path, gates: &GatesFile, changed: &[PathBuf]) -> Vec<PathBuf> {
    let programs = gates.fast.iter().chain(&gates.full);
    let programs =
        programs.filter(|step| matches!(step.action, Action::Program { .. }) && !step.report_only);
    let folders: BTreeSet<Option<&Path>> = programs.map(step_dir).collect();
    if folders.is_empty() || folders.contains(&None) {
        return Vec::new();
    }
    let is_code = |path: &Path| {
        let ext = path.extension();
        ext.is_some_and(|ext| CODE.iter().any(|(own, _)| ext == *own)) && !is_support(path)
    };
    let is_read = |path: &Path| folders.iter().flatten().any(|dir| path.starts_with(dir));
    changed
        .iter()
        .filter(|path| is_code(path) && !is_read(path) && root.join(path).is_file())
        .cloned()
        .collect()
}

/// A quiet change may select no input. Check what the whole workspace can supply.
/// A legacy command without package arguments can also run once on its own.
fn has_input(root: &Path, step: &Step, workspace: &[Crate], rows: &[Row]) -> bool {
    if step.scope != Scope::ChangedCrates
        || rows
            .iter()
            .any(|row| row.id == step.id && matches!(row.kind, RowKind::Pass | RowKind::Fail))
    {
        return true;
    }
    !workspace.is_empty()
        && (step.packages != PackageFilter::Lib
            || has_library(root, step, || workspace.iter().any(|krate| krate.has_lib)))
}

/// A code file, with the pack that checks it.
type CodeFile = (PathBuf, Option<&'static str>);

/// Each code file under `root`.
fn code_files(root: &Path) -> Result<Vec<CodeFile>, HarnessError> {
    let globs: Vec<String> = CODE.iter().map(|(ext, _)| format!("**/*.{ext}")).collect();
    let globs: Vec<&str> = globs.iter().map(String::as_str).collect();
    let files = walk::files(root, &globs)?;
    Ok(files
        .into_iter()
        .map(|path| {
            let pack = CODE
                .iter()
                .find(|(ext, _)| path.extension().is_some_and(|found| found == *ext))
                .and_then(|(_, pack)| *pack);
            (path, pack)
        })
        .collect())
}

/// True for a file that supports the project and is not its code: under `docs/`, `harness/` or
/// a hidden folder, or a copy of someone else's code.
pub(super) fn is_support(path: &Path) -> bool {
    if path.iter().any(crate::scaffold::detect::copied_name) {
        return true;
    }
    let top = path.iter().next().map(|part| part.to_string_lossy());
    top.is_some_and(|top| top.starts_with('.') || top == "docs" || top == "harness")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::project::DEFAULTS;
    use crate::fixture::Fixture;

    const CORE: &str = "version = 1\n[repo]\ndefault_branch = \"main\"\n[[fast]]\nid = \"links\"\ncheck = \"links\"\n";
    const TEST: &str = "[[fast]]\nid = \"t\"\nprogram = \"npm\"\ntimeout_s = 9\nuses = [\"package.json#scripts.test\"]\n";

    fn lines(fixture: &Fixture, gates: &str) -> Option<String> {
        let gates = GatesFile::from_toml(gates).unwrap();
        row(fixture.root(), &DEFAULTS, &gates, &[], &[])
            .unwrap()
            .map(|row| {
                assert!(row.kind.fails());
                row.lines.join("\n")
            })
    }

    #[test]
    fn code_that_no_step_checks_is_unknown() {
        let fixture = Fixture::new("unchecked_code");
        fixture.write("app/main.py", "x = 1\n");
        let text = lines(&fixture, CORE).unwrap();
        assert!(text.contains("app/main.py"), "{text}");
        assert!(text.contains("upgrade --packs python"), "{text}");
    }

    #[test]
    fn a_workspace_check_can_use_an_explicit_root_dir() {
        let fixture = Fixture::new("root_program");
        fixture.write("app/index.js", "export default 1;\n");
        fixture.write("package.json", r#"{"scripts":{"test":"node --test"}}"#);
        let mut project = Project::default();
        project.units.push(crate::config::project::Unit {
            name: "app".to_owned(),
            path: "app".to_owned(),
            packs: Vec::new(),
        });
        for dir in ["", "dir = \".\"\n"] {
            let gates = GatesFile::from_toml(&format!("{CORE}{TEST}{dir}")).unwrap();
            assert!(
                row(fixture.root(), &project, &gates, &[], &[])
                    .unwrap()
                    .is_none(),
                "{dir}"
            );
        }
    }

    #[test]
    fn typescript_modules_need_a_code_check() {
        for ext in ["mts", "cts", "svelte"] {
            let fixture = Fixture::new(ext);
            let name = format!("app/main.{ext}");
            fixture.write(&name, "export const x = 1;\n");
            let text = lines(&fixture, CORE).unwrap();
            assert!(text.contains(&name), "{text}");
            assert!(text.contains("upgrade --packs typescript"), "{text}");
        }
    }

    #[test]
    fn code_that_no_pack_covers_names_no_pack_file() {
        let fixture = Fixture::new("unchecked_no_pack");
        fixture.write("src/App.java", "class App {}\n");
        let text = lines(&fixture, CORE).unwrap();
        assert!(text.contains("no pack checks this language"), "{text}");
        assert!(text.contains("harness/gates.toml"), "{text}");
        assert!(!text.contains("package.json"), "{text}");
    }

    #[test]
    fn changed_code_outside_every_checked_folder_is_named() {
        let fixture = Fixture::new("outside_every_unit");
        for path in ["web/a.ts", "extra/b.py", "extra/notes.md", "docs/conf.py"] {
            fixture.write(path, "x\n");
        }
        let files = [
            "web/a.ts",
            "extra/b.py",
            "extra/notes.md",
            "docs/conf.py",
            "extra/gone.py",
        ];
        let changed: Vec<PathBuf> = files.iter().map(PathBuf::from).collect();
        let named = |gates: &str| {
            let gates = GatesFile::from_toml(gates).unwrap();
            outside(fixture.root(), &gates, &changed)
        };
        let of_web = format!("{CORE}{TEST}dir = \"web\"\n");
        assert_eq!(named(&of_web), [PathBuf::from("extra/b.py")]);
        // A step of the root can read each folder, and `row` speaks when no step checks code.
        assert_eq!(named(&format!("{CORE}{TEST}")), Vec::<PathBuf>::new());
        assert_eq!(named(CORE), Vec::<PathBuf>::new());
    }

    /// A pack step that the project has not set up checks nothing.
    #[test]
    fn a_step_that_is_not_set_up_checks_no_code() {
        let fixture = Fixture::new("unchecked_not_set_up");
        fixture.write("index.js", "\n");
        let gates = format!("{CORE}{TEST}");
        assert!(lines(&fixture, &gates).is_some());
        fixture.write("package.json", r#"{"scripts":{"test":"node --test"}}"#);
        assert_eq!(lines(&fixture, &gates), None);
    }

    #[test]
    fn a_project_of_documents_has_no_code_row() {
        let fixture = Fixture::new("unchecked_docs_only");
        assert_eq!(lines(&fixture, CORE), None);
        fixture.write("README.md", "# x\n");
        fixture.write("docs/conf.py", "x = 1\n");
        fixture.write(".agents/skills/x/run.py", "x = 1\n");
        fixture.write("site/vendor/x.js", "\n");
        assert_eq!(lines(&fixture, CORE), None);
    }
}
