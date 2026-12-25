//! Links of a branch at the paths where the harness reads and writes (ruling R-379).
//!
//! A branch can track a link, so a write or a read through it reaches the file that the branch
//! names. A link that git does not track is the user's own, such as `target` on another disk,
//! and stays allowed.
//!
//! The checks compare files on disk, not names: some file systems take `.Artifacts` for
//! `.artifacts`.

use std::collections::HashSet;
use std::path::{Component, Path, PathBuf};

use crate::config::project;
use crate::exit::HarnessError;
use crate::scaffold::lock;

/// The folders that the harness fills, apart from the scratch folder, which a project can name.
const FOLDERS: &[&str] = &[".artifacts", ".harness", crate::workspace::WORKTREES];

const LEAVES: &str = "and it leads out of the project";

/// Stops when git tracks a link or a submodule in a folder of the harness or on the way to one,
/// wherever it points: a link can name another one, and these folders hold no work of a branch.
/// Stops too when one leads a file of `harness/` or an agent map out of the project: the harness
/// quotes these files in its records. A folder without git has no branches, so it passes.
///
/// # Errors
///
/// Returns [`HarnessError::Config`] that names the link, and [`HarnessError::Environment`] when
/// git cannot run.
pub fn check(root: &Path) -> Result<(), HarnessError> {
    // Without the checks of `Project::load`, so that no fault there hides the folder.
    let file = root.join(project::FILE);
    let found = std::fs::read_to_string(&file)
        .ok()
        .and_then(|text| project::Project::parse(&text, &file).ok());
    let agents = found.as_ref().map(|found| found.agents.clone());
    let agents = agents.unwrap_or_default();
    let scratch = found.map_or_else(|| project::scratch_of(root), |found| found.scratch(root));
    // From its parts: a final slash would name the target of a link.
    let folders: Vec<PathBuf> = FOLDERS
        .iter()
        .map(|folder| root.join(folder))
        .chain([scratch.components().collect()])
        .collect();
    let on_the_way: HashSet<Id> = folders
        .iter()
        .flat_map(|folder| below(root, folder))
        .filter_map(id)
        .collect();
    let real: HashSet<Id> = folders
        .iter()
        .filter_map(|folder| id(&folder.canonicalize().ok()?))
        .collect();
    let settings = std::fs::read_dir(root.join("harness"))
        .into_iter()
        .flatten();
    let inputs: Vec<PathBuf> = settings
        .filter_map(|entry| Some(entry.ok()?.path()))
        .chain([agents.root_map, agents.claude_file].map(|map| root.join(map)))
        .filter(|input| input.exists() && leads_out(root, input))
        .collect();
    if on_the_way.is_empty() && real.is_empty() && inputs.is_empty() {
        return Ok(());
    }
    let tracked = crate::git::tracked_specials(root)?;
    let output = tracked.iter().find(|path| {
        let full = root.join(path);
        let is_in = |set: &HashSet<Id>, at: &Path| id(at).is_some_and(|id| set.contains(&id));
        is_in(&on_the_way, &full) || below(root, &full).any(|at| is_in(&real, at))
    });
    if let Some(link) = output {
        return Err(refusal(root, link, "where harness writes its own files"));
    }
    let link = inputs
        .iter()
        .find_map(|input| on_the_way_to(root, input, &tracked));
    link.map_or(Ok(()), |link| Err(refusal(root, link, LEAVES)))
}

/// Stops when `path` leads out of the project by a link or submodule that git tracks.
///
/// # Errors
///
/// Returns the errors of [`check`].
pub fn check_link(root: &Path, path: &str) -> Result<(), HarnessError> {
    // From its parts: a final slash would name the target of a link.
    let full: PathBuf = root.join(path).components().collect();
    if !leads_out(root, &full) {
        return Ok(());
    }
    let tracked = crate::git::tracked_specials(root)?;
    on_the_way_to(root, &full, &tracked).map_or(Ok(()), |link| Err(refusal(root, link, LEAVES)))
}

/// True when `name` holds no `..`, root or drive, so a path made from it stays below its folder.
pub(crate) fn stays_below(name: &str) -> bool {
    let plain = |part| matches!(part, Component::Normal(_) | Component::CurDir);
    !name.is_empty() && Path::new(name).components().all(plain)
}

/// True when a link on the way to `full` leads out of the project, or to nothing.
fn leads_out(root: &Path, full: &Path) -> bool {
    below(root, full).any(Path::is_symlink)
        && !full
            .canonicalize()
            .is_ok_and(|_| lock::is_real_inside(root, &crate::real_path::canonical(full)))
}

/// The first link or submodule of `tracked` on the way to `full`.
fn on_the_way_to<'a>(root: &Path, full: &Path, tracked: &'a [PathBuf]) -> Option<&'a PathBuf> {
    let parts: HashSet<Id> = below(root, full).filter_map(id).collect();
    let is_part = |link: &&PathBuf| id(&root.join(link)).is_some_and(|id| parts.contains(&id));
    tracked.iter().find(is_part)
}

/// `path` and each folder above it, up to `root` and without it.
fn below<'a>(root: &'a Path, path: &'a Path) -> impl Iterator<Item = &'a Path> {
    path.ancestors().take_while(move |at| *at != root)
}

fn refusal(root: &Path, link: &Path, why: &str) -> HarnessError {
    HarnessError::Config {
        path: root.join(link),
        line: None,
        message: format!(
            "git tracks a link or submodule at `{}`, {why}. Remove it from the branch",
            link.display()
        ),
    }
}

/// What tells one file on disk from another. A link has its own.
#[cfg(unix)]
type Id = (u64, u64);
#[cfg(not(unix))]
type Id = String;

#[cfg(unix)]
fn id(path: &Path) -> Option<Id> {
    use std::os::unix::fs::MetadataExt as _;
    let meta = path.symlink_metadata().ok()?;
    Some((meta.dev(), meta.ino()))
}

#[cfg(not(unix))]
fn id(path: &Path) -> Option<Id> {
    path.symlink_metadata().ok()?;
    let plain = crate::real_path::canonical(path.parent()?).join(path.file_name()?);
    Some(plain.to_string_lossy().to_lowercase())
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use crate::fixture::Fixture;

    /// A checkout with the tracked links `links`, as path and target.
    fn tracked(name: &str, links: &[(&str, &str)]) -> Fixture {
        let fixture = Fixture::new(name);
        fixture.git_init();
        for (link, target) in links {
            fixture.write(&format!("{link}.d/x"), "");
            let made = std::os::unix::fs::symlink(target, fixture.root().join(link));
            assert!(made.is_ok(), "{link}: {made:?}");
            fixture.git(&["add", "--force", link]);
        }
        fixture
    }

    #[test]
    fn a_tracked_link_in_a_folder_of_the_harness_stops_the_command() {
        for (at, link) in [
            ".artifacts",
            ".artifacts/workon/setup.log",
            ".harness/state",
            ".worktrees",
            ".harness/out/quality/ts-lint.json",
        ]
        .into_iter()
        .enumerate()
        {
            for (kind, target) in [("dir", "/"), ("broken", "/no/such/file"), ("inside", ".")] {
                let name = format!("own_paths_tracked_{at}_{kind}");
                let fixture = tracked(&name, &[(link, target)]);
                let error = check(fixture.root()).unwrap_err().to_string();
                assert!(error.contains(&format!("`{link}`")), "{kind}: {error}");
            }
        }
    }

    /// The file system decides which names are the same folder.
    #[test]
    fn another_spelling_of_the_folder_is_the_same_folder() {
        for (at, link) in [".Artifacts", ".artifact\u{17f}"].into_iter().enumerate() {
            let fixture = tracked(&format!("own_paths_spelling_{at}"), &[(link, "/")]);
            let same = fixture.root().join(".artifacts").is_symlink();
            assert_eq!(check(fixture.root()).is_err(), same, "{link}");
        }
    }

    #[test]
    fn a_link_in_the_project_or_of_the_user_is_allowed() {
        let fixture = tracked("own_paths_allowed", &[("docs", "docs.d"), ("x", "/")]);
        std::os::unix::fs::symlink("/", fixture.root().join(".artifacts")).unwrap();
        check(fixture.root()).unwrap();
        check_link(fixture.root(), ".artifacts/x").unwrap();
        check_link(fixture.root(), "docs/x").unwrap();
        for path in ["x/y", "x", "x/"] {
            check_link(fixture.root(), path).unwrap_err();
        }
        check(Fixture::new("own_paths_no_git").root()).unwrap();
        // With no folder of the harness and no link out, there is nothing to ask Git.
        let plain = tracked("own_paths_nothing_to_ask", &[("x", "/")]);
        crate::git::tests::CALLS.set(0);
        check(plain.root()).unwrap();
        assert_eq!(crate::git::tests::CALLS.get(), 0);
    }

    /// The harness quotes these files in its records and in generated files.
    #[test]
    fn a_tracked_link_must_not_lead_an_input_out_of_the_project() {
        let outside = Fixture::new("own_paths_input_outside");
        for name in ["map.md", "gates.toml"] {
            outside.write(name, "text\n");
        }
        let root = outside.root();
        for (at, (link, target, good)) in [
            ("harness/gates.toml", root.join("gates.toml"), false),
            ("harness/gates.toml", root.join("gone"), true),
            ("harness/gates.toml", PathBuf::from("../real"), true),
            ("docs/map.md", root.join("map.md"), false),
            ("docs", root.to_path_buf(), false),
            // The harness follows no link in other folders.
            ("app/AGENTS.md", root.join("map.md"), true),
        ]
        .into_iter()
        .enumerate()
        {
            let fixture = tracked(&format!("own_paths_input_{at}"), &[]);
            let settings = "version = 1\n[agents]\nroot_map = \"docs/map.md\"\n";
            fixture.write("harness/project.toml", settings);
            fixture.write("real", "");
            let full = fixture.root().join(link);
            std::fs::create_dir_all(full.parent().unwrap()).unwrap();
            std::os::unix::fs::symlink(&target, full).unwrap();
            // A link that git does not track is the person's own.
            check(fixture.root()).unwrap();
            fixture.git(&["add", "--force", link]);
            let result = check(fixture.root()).map_err(|error| error.to_string());
            assert_eq!(result.is_ok(), good, "{link}: {result:?}");
            assert!(good || result.unwrap_err().contains(&format!("`{link}`")));
        }
    }

    /// Neither a folder link before it nor a submodule around it hides a link.
    #[test]
    fn a_link_behind_a_link_or_in_a_submodule_is_found() {
        let outside = Fixture::new("own_paths_behind_outside");
        outside.write("gates.toml", "text\n");
        let target = outside.root().join("gates.toml");
        let chain = tracked("own_paths_behind_link", &[("harness", "cfg")]);
        chain.write("cfg/other", "");
        let link = chain.root().join("cfg/gates.toml");
        std::os::unix::fs::symlink(&target, link).unwrap();
        chain.git(&["add", "--force", "cfg/gates.toml"]);
        check(chain.root()).unwrap_err();

        let outer = Fixture::new("own_paths_behind_submodule");
        outer.git_init();
        outer.write("a", "a");
        outer.commit("base");
        let head = outer.git(&["rev-parse", "HEAD"]);
        outer.write("harness/other", "");
        std::os::unix::fs::symlink(&target, outer.root().join("harness/gates.toml")).unwrap();
        check(outer.root()).unwrap();
        let entry = format!("160000,{},harness", head.trim());
        outer.git(&["update-index", "--add", "--cacheinfo", &entry]);
        check(outer.root()).unwrap_err();
    }

    /// After `jj edit` the index of git shows a link as a plain file.
    #[test]
    fn a_link_that_the_index_shows_as_a_file_counts_in_a_jj_workspace() {
        let fixture = Fixture::new("own_paths_jj_index");
        fixture.git_init();
        fixture.write(".artifacts", "");
        fixture.git(&["add", "--force", ".artifacts"]);
        std::fs::remove_file(fixture.root().join(".artifacts")).unwrap();
        std::os::unix::fs::symlink("/", fixture.root().join(".artifacts")).unwrap();
        check(fixture.root()).unwrap();
        std::fs::create_dir(fixture.root().join(".jj")).unwrap();
        check(fixture.root()).unwrap_err();
        // A project in a subfolder of the workspace.
        fixture.write("app/harness/gates.toml", "");
        fixture.write("app/AGENTS.md", "");
        fixture.git(&["add", "--force", "app"]);
        std::fs::remove_file(fixture.root().join("app/AGENTS.md")).unwrap();
        std::os::unix::fs::symlink("/", fixture.root().join("app/AGENTS.md")).unwrap();
        check(&fixture.root().join("app")).unwrap_err();
    }

    /// A project below the top of the repository counts from its own folder.
    #[test]
    fn a_project_in_a_subfolder_is_checked_too() {
        let fixture = tracked("own_paths_subfolder", &[("app/build", "/")]);
        let app = fixture.root().join("app");
        for folder in ["build", "build/", "build/deep"] {
            let text = format!("version = 1\n[paths]\nscratch = \"{folder}\"\n");
            fixture.write("app/harness/project.toml", &text);
            check(&app).unwrap_err();
        }
    }

    #[test]
    fn a_submodule_in_a_folder_of_the_harness_is_refused() {
        let fixture = Fixture::new("own_paths_submodule");
        fixture.git_init();
        fixture.write("a", "a");
        fixture.commit("base");
        let head = fixture.git(&["rev-parse", "HEAD"]);
        for (path, good) in [("docs", true), (".artifacts", false)] {
            fixture.write(&format!("{path}/x"), "");
            let entry = format!("160000,{},{path}", head.trim());
            fixture.git(&["update-index", "--add", "--cacheinfo", &entry]);
            assert_eq!(check(fixture.root()).is_ok(), good, "{path}");
        }
    }
}
