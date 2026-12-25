//! Gives a checkout Cargo folders of its own when it would share them with another checkout.
//!
//! Cargo names a crate by its path in the workspace and compares file times only. In a shared
//! folder, a crate that was edited before another checkout built counts as built, so a test
//! passes on the code of that checkout.

use std::collections::BTreeMap;
use std::ffi::{OsStr, OsString};
use std::path::{Component, Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};

use cargo_metadata::MetadataCommand;

use super::plan::Place;
use super::run_step::{Deadline, Env, Listing, OutputMode, bounded_output, resolve_program};
use crate::real_path::canonical;

const TARGET: &str = "CARGO_TARGET_DIR";
const TARGET_KEY: &str = "CARGO_BUILD_TARGET_DIR";
const BUILD: &str = "CARGO_BUILD_BUILD_DIR";

/// What Cargo's choice of a folder depends on, beside its settings files.
const DEPENDS_ON: [&str; 10] = [
    TARGET,
    TARGET_KEY,
    BUILD,
    "CARGO",
    "CARGO_HOME",
    "HOME",
    "PATH",
    "RUSTUP_HOME",
    "RUSTUP_TOOLCHAIN",
    "USERPROFILE",
];

/// `cargo metadata` of an empty crate takes about 20 ms.
const LIMIT: Duration = Duration::from_secs(10);

/// For the final and for the intermediate files: the folder that needs a folder for each checkout.
type Shared = [Option<PathBuf>; 2];

/// The folder of a step and the values of [`DEPENDS_ON`].
type Known = BTreeMap<(PathBuf, [Option<OsString>; 10]), Shared>;

/// Where a step runs.
#[derive(Clone, Copy)]
pub(crate) struct Checkout<'a> {
    pub(crate) root: &'a Path,
    /// The folder of the step.
    pub(crate) folder: &'a Path,
    /// The runner's own folder in the checkout.
    pub(crate) scratch: &'a Path,
}

/// `env` for a step with the variables `own` in its settings. In each folder that Cargo would
/// share with another checkout, this checkout gets a folder of its own. A target folder that the
/// step itself names stays: another step can look for the program there.
pub(crate) fn separate(mut env: Env, own: &[&BTreeMap<String, String>], at: Checkout<'_>) -> Env {
    static KNOWN: Mutex<Known> = Mutex::new(BTreeMap::new());
    let values = DEPENDS_ON.map(|name| env.get(OsStr::new(name)).cloned());
    let key = (at.folder.to_path_buf(), values);
    let known = KNOWN.lock().ok().and_then(|all| all.get(&key).cloned());
    let [target, build] = known.unwrap_or_else(|| {
        let found = shared(&env, at);
        if let Ok(mut all) = KNOWN.lock() {
            all.insert(key, found.clone());
        }
        found
    });
    let root = canonical(at.root);
    let name = crate::sha256::hex(root.as_os_str().as_encoded_bytes());
    let name = format!("harness-{}", &name[..16]);
    let named = |vars: &&BTreeMap<String, String>| {
        vars.contains_key(TARGET) || vars.contains_key(TARGET_KEY)
    };
    let target = target.filter(|_| !own.iter().any(named));
    for (variable, folder) in [(TARGET, target), (BUILD, build)] {
        if let Some(folder) = folder {
            env.insert(
                OsString::from(variable),
                folder.join(&name).into_os_string(),
            );
        }
    }
    env
}

fn shared(env: &Env, at: Checkout<'_>) -> Shared {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let root = canonical(at.root);
    let outside = |place: PathBuf| (!place.starts_with(&root)).then_some(place);
    // The default place. It can be a link to another disk, also above a member of a workspace.
    let default = canonical(at.folder)
        .ancestors()
        .take_while(|folder| folder.starts_with(&root))
        .find_map(|folder| outside(real(&folder.join("target"))));
    if !configured(env, at.folder) {
        return [default.clone(), default];
    }
    // Two crates in different places get the same folder only when it is a shared one.
    let probe = canonical(&std::env::temp_dir()).join(format!(
        "harness-cargo-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    let ask = |name: &str| folders(env, at.folder, &probe.join(name));
    let both = ask("a").and_then(|one| Some((one, ask("b")?)));
    drop(std::fs::remove_dir_all(&probe));
    // Without an answer, the scratch folder is a safe place.
    let Some((first, second)) = both else {
        return [0, 1].map(|_| Some(at.scratch.to_path_buf()));
    };
    [0, 1].map(|n| match (&first[n], &second[n]) {
        (Some(one), _) if *one == probe.join("a").join("target") => default.clone(),
        // A place beside the crate, such as `{workspace-root}/../build`.
        (Some(one), Some(two)) if one == two && one.starts_with(&probe) => {
            Some(at.scratch.to_path_buf())
        }
        (Some(one), Some(two)) if one == two => outside(one.clone()),
        _ => None,
    })
}

/// True when a variable or a settings file of Cargo can name another folder than `target`.
fn configured(env: &Env, folder: &Path) -> bool {
    let value = |name: &str| env.get(OsStr::new(name));
    let home = value("CARGO_HOME").map(PathBuf::from).or_else(|| {
        let home = value("HOME").or_else(|| value("USERPROFILE"))?;
        Some(Path::new(home).join(".cargo"))
    });
    let names_a_folder = |settings: PathBuf| {
        ["config.toml", "config"].iter().any(|file| {
            std::fs::read_to_string(settings.join(file)).is_ok_and(|text| {
                ["target-dir", "build-dir", "include"]
                    .iter()
                    .any(|key| text.contains(key))
            })
        })
    };
    [TARGET, TARGET_KEY, BUILD]
        .iter()
        .any(|name| value(name).is_some())
        || canonical(folder)
            .ancestors()
            .map(|at| at.join(".cargo"))
            .chain(home)
            .any(names_a_folder)
}

/// The real folders that Cargo, run in `folder`, would use for an empty crate at `place`. An old
/// Cargo names no build folder.
fn folders(env: &Env, folder: &Path, place: &Path) -> Option<[Option<PathBuf>; 2]> {
    std::fs::create_dir_all(place.join("src")).ok()?;
    std::fs::write(place.join("src/lib.rs"), "").ok()?;
    let manifest = place.join("Cargo.toml");
    let text =
        "[package]\nname = \"probe\"\nversion = \"0.0.0\"\nedition = \"2021\"\n[workspace]\n";
    std::fs::write(&manifest, text).ok()?;
    let mut command: Command = MetadataCommand::new()
        .cargo_path(resolve_program("cargo", env))
        .manifest_path(&manifest)
        .no_deps()
        .other_options(vec!["--offline".to_owned()])
        .cargo_command();
    command
        .current_dir(folder)
        .env_clear()
        .envs(env)
        .stdin(Stdio::null());
    let deadline = Deadline {
        start: Instant::now(),
        limit: LIMIT,
        place: Place::Local,
    };
    let Ok(Listing::Output(output)) = bounded_output(&mut command, deadline, OutputMode::Capture)
    else {
        return None;
    };
    let found = MetadataCommand::parse(String::from_utf8(output.stdout).ok()?).ok()?;
    let build = found.build_directory.map(|build| real(build.as_std_path()));
    Some([Some(real(found.target_directory.as_std_path())), build])
}

/// `path` without links and `..`, also when its last folders do not exist yet.
fn real(path: &Path) -> PathBuf {
    let mut real = PathBuf::new();
    for part in path.components() {
        match part {
            Component::CurDir => {}
            Component::ParentDir => {
                real.pop();
            }
            Component::Normal(name) => real = canonical(&real.join(name)),
            Component::Prefix(_) | Component::RootDir => real.push(part),
        }
    }
    real
}

#[cfg(test)]
#[cfg(unix)]
mod tests {
    use super::*;
    use crate::fixture::Fixture;

    /// The two folders that a step in `<base>/<checkout>` uses, after [`separate`].
    fn used(base: &Path, checkout: &str, vars: &[(&str, &str)], own: &[(&str, &str)]) -> Shared {
        let (root, folder) = checkout.split_once('/').unwrap_or((checkout, ""));
        let root = base.join(root);
        let folder = root.join(folder);
        std::fs::create_dir_all(&folder).unwrap();
        let mut env: Env = std::env::vars_os()
            .filter(|(name, _)| {
                ["PATH", "HOME", "CARGO", "RUSTUP_HOME"]
                    .map(OsStr::new)
                    .contains(&name.as_os_str())
            })
            .collect();
        env.insert("CARGO_HOME".into(), base.join("home").into());
        env.extend(
            vars.iter()
                .chain(own)
                .map(|(name, value)| (name.into(), value.into())),
        );
        let own = own
            .iter()
            .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
            .collect();
        let at = Checkout {
            root: &root,
            folder: &folder,
            scratch: &root.join(".harness/out"),
        };
        let env = separate(env, &[&own], at);
        [TARGET, BUILD].map(|name| env.get(OsStr::new(name)).map(PathBuf::from))
    }

    #[test]
    fn a_folder_that_two_checkouts_share_is_divided() {
        let fixture = Fixture::outside_home("build_folder_shared");
        let base = canonical(fixture.root());
        let shared = base.join("shared").display().to_string();
        let beside = "{workspace-root}/../beside";
        for vars in [
            vec![(TARGET, shared.as_str())],
            vec![(TARGET_KEY, shared.as_str())],
            vec![(TARGET, "../shared")],
            vec![(BUILD, shared.as_str())],
            vec![(BUILD, beside)],
            vec![(TARGET, shared.as_str()), ("CARGO", "/no/such/cargo")],
        ] {
            let (a, b) = (used(&base, "a", &vars, &[]), used(&base, "b", &vars, &[]));
            assert!(a[1].is_some() && a[1] != b[1], "{vars:?}: {a:?} {b:?}");
        }
        // A settings file above the checkouts, then a link in each of them.
        fixture.write(".cargo/config.toml", "[build]\ntarget-dir = \"shared\"\n");
        let (a, b) = (used(&base, "c", &[], &[]), used(&base, "d", &[], &[]));
        assert!(
            a[0].is_some() && a[0] != b[0] && a[1] != b[1],
            "{a:?} {b:?}"
        );
        fixture.write(".cargo/config.toml", "");
        std::fs::create_dir_all(&shared).unwrap();
        for name in ["e", "f"] {
            std::fs::create_dir_all(base.join(name)).unwrap();
            std::os::unix::fs::symlink(&shared, base.join(name).join("target")).unwrap();
        }
        let (e, f) = (used(&base, "e", &[], &[]), used(&base, "f", &[], &[]));
        assert!(
            e[0].is_some() && e[0] != f[0] && e[1] != f[1],
            "{e:?} {f:?}"
        );
        assert_eq!(used(&base, "e/crates/x", &[], &[]), e, "a workspace member");
    }

    #[test]
    fn a_folder_of_one_checkout_stays() {
        let fixture = Fixture::outside_home("build_folder_own");
        let base = canonical(fixture.root());
        assert_eq!(used(&base, "a", &[], &[]), [None, None]);
        let inside = [(TARGET, "build")];
        assert_eq!(used(&base, "a", &inside, &[]), [Some("build".into()), None]);
        let hashed = base.join("all/{workspace-path-hash}").display().to_string();
        let vars = [(BUILD, hashed.as_str())];
        assert_eq!(
            used(&base, "a", &vars, &[]),
            [None, Some(hashed.clone().into())]
        );
        // Another step can start the program from the folder that this step names.
        let shared = base.join("shared").display().to_string();
        let [target, build] = used(&base, "a", &[], &[(TARGET, shared.as_str())]);
        assert_eq!(target, Some(PathBuf::from(&shared)));
        assert!(build.is_some_and(|build| build.starts_with(&shared)));
    }
}
