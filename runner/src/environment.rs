//! The command that installs a unit's own dependencies, picked by its lock file. `init` writes
//! it to `[workspace] workon_setup`, so a new worktree starts ready, and `verify` names it on a
//! step that failed with nothing installed.

use std::path::Path;

/// One way to install dependencies.
#[derive(Debug, PartialEq, Eq)]
struct Setup {
    /// The language pack whose units use it.
    pack: &'static str,
    /// The lock file that picks it.
    lock: &'static str,
    /// What it creates; one of them there means installed.
    creates: &'static [&'static str],
    /// The step programs that need it.
    programs: &'static [&'static str],
    /// The command.
    argv: &'static [&'static str],
}

const PYTHON: &[&str] = &["pytest", "mypy"];
const NODE: &[&str] = &[
    "npm",
    "npx",
    "pnpm",
    "yarn",
    "prettier",
    "eslint",
    "tsc",
    "svelte-check",
    "vitest",
];

const fn node(lock: &'static str, argv: &'static [&'static str]) -> Setup {
    Setup {
        pack: "typescript",
        lock,
        creates: &["node_modules", ".pnp.cjs"],
        programs: NODE,
        argv,
    }
}

/// Every [`Setup`]; of two lock files in one folder the first here wins, as in the packs' CI setup.
const SETUPS: &[Setup] = &[
    Setup {
        pack: "python",
        lock: "uv.lock",
        creates: &[".venv"],
        programs: PYTHON,
        argv: &["uv", "sync", "--quiet"],
    },
    node("pnpm-lock.yaml", &["pnpm", "install", "--frozen-lockfile"]),
    node("yarn.lock", &["yarn", "install", "--immutable"]),
    node("package-lock.json", &["npm", "ci"]),
];

/// The setup of `folder`, from the nearest lock file at it or above it up to `root`.
fn find<'a>(
    root: &Path,
    folder: &'a Path,
    wanted: impl Fn(&Setup) -> bool,
) -> Option<(&'a Path, &'static Setup)> {
    folder
        .ancestors()
        .take_while(|above| above.starts_with(root))
        .find_map(|above| {
            SETUPS
                .iter()
                .find(|setup| wanted(setup) && above.join(setup.lock).is_file())
                .map(|setup| (above, setup))
        })
}

/// True too for an npm lock file with no package: `npm ci` creates nothing for it.
fn installed(folder: &Path, setup: &Setup) -> bool {
    setup.creates.iter().any(|name| folder.join(name).exists())
        || setup.lock == "package-lock.json"
            && std::fs::read_to_string(folder.join(setup.lock))
                .is_ok_and(|text| !text.contains("\"node_modules/"))
}

/// The shell line that runs `setup` in `folder`, from `root`.
fn line(root: &Path, folder: &Path, setup: &Setup) -> String {
    let command = setup.argv.join(" ");
    let path = crate::scaffold::relative(root, folder);
    if path.is_empty() {
        command
    } else {
        format!("cd '{}' && {command}", path.replace('\'', r"'\''"))
    }
}

/// The setup of the units of a project: `(folder under the root, pack)`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Found {
    /// `[workspace] workon_setup`: the program and its arguments; empty for no lock file.
    pub argv: Vec<String>,
    /// The same as a shell line, when a unit has nothing installed yet.
    pub due: Option<String>,
}

/// Finds the setup of each of `units`. One at the root is a plain command; any other needs a
/// shell to change the folder.
pub(crate) fn of_units<'a>(root: &Path, units: impl Iterator<Item = (&'a str, &'a str)>) -> Found {
    let mut lines: Vec<String> = Vec::new();
    let mut plain = None;
    let mut due = false;
    for (path, pack) in units {
        let folder = root.join(path);
        let Some((at, setup)) = find(root, &folder, |setup| setup.pack == pack) else {
            continue;
        };
        due |= !installed(at, setup);
        let text = line(root, at, setup);
        if !lines.contains(&text) {
            lines.push(text);
        }
        plain = (at == root).then_some(setup.argv);
    }
    let words = |argv: &[&str]| argv.iter().map(|word| (*word).to_owned()).collect();
    let shell = match lines.as_slice() {
        [] => return Found::default(),
        [one] => one.clone(),
        many => format!("({})", many.join(") && (")),
    };
    let argv = match (lines.len(), plain) {
        (1, Some(argv)) => words(argv),
        _ => words(&["sh", "-c", &shell]),
    };
    Found {
        argv,
        due: due.then_some(shell),
    }
}

/// The shell line that installs what the step program `program` in `folder` needs, when its
/// unit has a lock file and nothing installed.
pub(crate) fn missing(root: &Path, folder: &Path, program: &str) -> Option<String> {
    let (at, setup) = find(root, folder, |setup| setup.programs.contains(&program))?;
    (!installed(at, setup)).then(|| line(root, at, setup))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixture::Fixture;

    /// An npm lock file with one package.
    const NPM: &str = "{\"packages\": {\"node_modules/a\": {}}}";

    #[test]
    fn each_lock_file_picks_its_command() {
        for (lock, pack, command) in [
            ("uv.lock", "python", "uv sync --quiet"),
            ("package-lock.json", "typescript", "npm ci"),
            (
                "pnpm-lock.yaml",
                "typescript",
                "pnpm install --frozen-lockfile",
            ),
            ("yarn.lock", "typescript", "yarn install --immutable"),
        ] {
            let fixture = Fixture::new(&format!("environment_{}", pack.len() + lock.len()));
            let root = fixture.root();
            assert_eq!(of_units(root, [(".", pack)].into_iter()), Found::default());
            fixture.write(lock, NPM);
            let found = of_units(root, [(".", pack), (".", "rust")].into_iter());
            assert_eq!(found.argv.join(" "), command);
            assert_eq!(found.due.as_deref(), Some(command));
        }
    }

    #[test]
    fn units_in_folders_share_one_shell_command() {
        let fixture = Fixture::new("environment_units");
        let root = fixture.root();
        fixture.write("api/uv.lock", "");
        fixture.write("package-lock.json", NPM);
        assert!(missing(root, root, "npm").is_some());
        fixture.write("package-lock.json", "{\"packages\": {\"\": {}}}");
        let api = of_units(root, [("api", "python")].into_iter());
        assert_eq!(api.argv, ["sh", "-c", "cd 'api' && uv sync --quiet"]);
        let units = [
            ("api", "python"),
            ("web", "typescript"),
            ("app", "typescript"),
        ];
        let all = of_units(root, units.into_iter());
        assert_eq!(all.argv[2], "(cd 'api' && uv sync --quiet) && (npm ci)");
        // A step is told about its own unit only, and only until that is installed.
        let missing = |path: &str, program| missing(root, &root.join(path), program);
        assert_eq!(missing("web", "npm"), None);
        assert_eq!(missing("api", "ruff"), None);
        assert_eq!(
            missing("api", "pytest").as_deref(),
            Some("cd 'api' && uv sync --quiet")
        );
        fixture.write("api/.venv/pyvenv.cfg", "");
        assert_eq!(missing("api", "pytest"), None);
    }
}
