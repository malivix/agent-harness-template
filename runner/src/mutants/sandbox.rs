//! The `Sandbox` type: mutated code runs only inside of a sandbox of the system.
//!
//! A mutant can delete a folder above the right one, or send where it should not. The build runs in
//! the sandbox too, because a build script is code of the project. All is read-only but the folders
//! that are named. A program reaches no other computer and no server of the user, and signals only what
//! runs beside it. On macOS it reaches this computer over the network after a test has shown that it
//! needs that.
//!
//! Nobody can switch it off. Where the system has none, or the [trial](Sandbox::trial) shows that it
//! holds nothing back, no mutant runs.

use std::cell::Cell;
use std::collections::BTreeSet;
use std::ffi::{OsStr, OsString};
use std::os::unix::fs::{FileTypeExt, MetadataExt};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use super::Refusal;
use crate::adapters::overlay::guarded;

const TRIAL: &str = include_str!("sandbox/trial.sh");
const MACOS: &str = include_str!("sandbox/macos.sb");
const LINUX: &str = include_str!("sandbox/linux.sh");

/// What lets a program on macOS reach this computer over the network, with all servers on it. Linux
/// needs no such rule: each program there gets a network of its own, without them.
const LOCALHOST: &str = "(allow network-bind network-inbound (local ip \"localhost:*\"))\n\
                         (allow network-outbound (remote ip \"localhost:*\"))\n";

/// Whether a program reaches this computer over the network.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Localhost {
    Open,
    Closed,
}

/// The time for the trial. A blocked call answers at once.
const TRIAL_TIME: Duration = Duration::from_secs(5);

/// The largest file that a program can write, in blocks of 512 bytes: 1 GiB.
const FILE_BLOCKS: &str = "2097152";

/// The variables that a program in the sandbox gets, beside those that its command sets. A token of
/// the user is none of them.
const NAMES: [&str; 26] = [
    "PATH",
    "LANG",
    "TZ",
    "USER",
    "LOGNAME",
    "SHELL",
    "TERM",
    "RUSTUP_TOOLCHAIN",
    "RUSTFLAGS",
    "RUSTC",
    "CARGO_ENCODED_RUSTFLAGS",
    "SDKROOT",
    "DEVELOPER_DIR",
    "MACOSX_DEPLOYMENT_TARGET",
    "CC",
    "CXX",
    "AR",
    "PKG_CONFIG_PATH",
    "LIBRARY_PATH",
    "LD_LIBRARY_PATH",
    "GOROOT",
    "GOFLAGS",
    "CGO_ENABLED",
    "CGO_CFLAGS",
    "CGO_LDFLAGS",
    "JAVA_HOME",
];

/// Beginnings of more such names.
const BEGINNINGS: [&str; 3] = ["LC_", "CARGO_PROFILE_", "CARGO_TARGET_"];

/// The sandbox of one room.
#[derive(Clone, Debug)]
pub(super) struct Sandbox {
    /// The folder of the room, as the system names it.
    room: PathBuf,
    localhost: Cell<Localhost>,
}

impl Sandbox {
    /// The sandbox for `room`, which has no link in its path.
    pub(super) fn new(room: &Path) -> Self {
        Self {
            room: room.to_path_buf(),
            localhost: Cell::new(Localhost::Closed),
        }
    }

    /// Changes what the next programs can reach. False where that makes no difference.
    pub(super) fn set_localhost(&self, to: Localhost) -> bool {
        self.localhost.set(to);
        cfg!(target_os = "macos")
    }

    /// `command` in the sandbox. Only what is below `open` can be written.
    pub(super) fn hold(&self, command: &Command, open: &[PathBuf]) -> Command {
        let mut held = Command::new("/usr/bin/env");
        held.arg("-i").args(variables(command));
        let place = &plain(command.get_current_dir().unwrap_or(&self.room));
        let open: Vec<PathBuf> = open.iter().map(|own| plain(own)).collect();
        if cfg!(target_os = "macos") {
            held.arg("/usr/bin/sandbox-exec");
            let mut profile = MACOS.to_owned();
            if self.localhost.get() == Localhost::Open {
                profile.push_str(LOCALHOST);
            }
            for (at, folder) in open.iter().enumerate() {
                held.arg("-D").arg(joined(&format!("OPEN{at}="), folder));
                let rule = format!(
                    "(allow file-write* (subpath (param \"OPEN{at}\")))\n\
                     (allow network-outbound (remote unix-socket (subpath (param \"OPEN{at}\"))))\n"
                );
                profile.push_str(&rule);
            }
            held.args(["-p", &profile]);
        } else {
            let list = std::fs::read_to_string("/proc/net/unix").unwrap_or_default();
            let closed = sockets(&list, &open, &is_socket);
            // The runner has made the room, so this is the user.
            let user = self.room.metadata().map(|own| (own.uid(), own.gid()));
            let (user, group) = user.unwrap_or_default();
            held.args(["unshare", "--user", "--map-root-user", "--mount", "--net"])
                .args(["--pid", "--fork", "--kill-child"])
                .args(["/bin/sh", "-ec", LINUX, "sh"])
                .args([user, group].map(|own| own.to_string()))
                .arg(open.len().to_string())
                .args(&open)
                .arg(closed.len().to_string())
                .args(closed)
                .arg(place);
        }
        let limit = format!("ulimit -f {FILE_BLOCKS}; exec \"$@\"");
        held.args(["/bin/sh", "-c", &limit, "sh"])
            .arg(command.get_program())
            .args(command.get_args())
            .current_dir(place);
        held
    }

    /// Shows that the sandbox holds, before the first mutant: a small script in it tries to write
    /// beside the room and into the `checkout`, and to reach another computer. `run` is a folder in
    /// the room that stays open, and `log` one that does not.
    ///
    /// # Errors
    ///
    /// The reason why no mutant may run.
    pub(super) fn trial(&self, checkout: &Path, run: &Path, log: &Path) -> Result<(), Refusal> {
        let name = format!(".harness-trial-{}", std::process::id());
        let beside = self
            .room
            .with_extension(format!("trial-{}", std::process::id()));
        let inside = checkout.join(&name);
        let mut script = Command::new("/bin/sh");
        script
            .args(["-c", TRIAL, "sh"])
            .args([&beside, &inside, &run.join(&name)]);
        let held = self.hold(&script, &[run.to_path_buf()]);
        let ended = guarded::run(&held, log, Instant::now() + TRIAL_TIME);
        // Without a sandbox the script made them.
        for file in [&beside, &inside] {
            let _absent = std::fs::remove_file(file);
        }
        let said = ended.map_or_else(|_| String::new(), |own| own.text);
        verdict(&said)
    }
}

/// What the output of the trial means.
fn verdict(said: &str) -> Result<(), Refusal> {
    if said.trim() == "held" {
        return Ok(());
    }
    let is_nested = said.contains("sandbox_apply: Operation not permitted");
    Err(if is_nested {
        Refusal::new(
            "a sandbox cannot start inside of another one",
            "run it outside of the sandbox: `cargo xtask verify mutants`",
        )
    } else {
        let through: Vec<&str> = said.lines().filter(|line| is_known(line)).collect();
        let why = if through.is_empty() {
            "the system has no sandbox for it".to_owned()
        } else {
            format!("the sandbox did not hold back {}", through.join(" and "))
        };
        let help = if cfg!(target_os = "macos") {
            "report it: macOS has `sandbox-exec`"
        } else {
            "let users make namespaces: `unshare --user --map-user=1 true` must work"
        };
        Refusal::new(why, help)
    })
}

fn is_known(line: &str) -> bool {
    [
        "a file beside the room",
        "a file in the checkout",
        "the network",
    ]
    .contains(&line)
}

/// `NAME=value` for each variable that the program gets.
fn variables(command: &Command) -> Vec<OsString> {
    let is_wanted = |name: &OsStr| {
        let name = name.to_string_lossy();
        NAMES.contains(&&*name) || BEGINNINGS.iter().any(|start| name.starts_with(start))
    };
    let mut all: std::collections::BTreeMap<OsString, OsString> = std::env::vars_os()
        .filter(|(name, _)| is_wanted(name))
        .collect();
    for (name, value) in command.get_envs() {
        match value {
            Some(value) => all.insert(name.to_owned(), value.to_owned()),
            None => all.remove(name),
        };
    }
    let pairs = all.into_iter();
    let pairs = pairs.map(|(mut name, value)| {
        name.push("=");
        name.push(value);
        name
    });
    pairs.collect()
}

/// The sockets with a place in the file system, from the `list` that Linux keeps of them. Those below
/// `open` belong to the tests. A folder that is read-only does not stop a call to a server.
fn sockets(list: &str, open: &[PathBuf], is_socket: &dyn Fn(&Path) -> bool) -> BTreeSet<PathBuf> {
    // Seven words stand before the path, and one without a name has no path.
    let path = |line: &str| {
        let mut rest = line.trim_start();
        for _ in 0..7 {
            rest = rest.split_once(' ')?.1.trim_start();
        }
        Some(PathBuf::from(rest))
    };
    let all = list.lines().filter_map(path);
    let all = all.filter(|own| own.is_absolute() && !open.iter().any(|at| own.starts_with(at)));
    all.filter(|own| is_socket(own)).collect()
}

fn is_socket(path: &Path) -> bool {
    let meta = path.symlink_metadata();
    meta.is_ok_and(|meta| meta.file_type().is_socket())
}

/// `path` without a `/` at its end. The list of mounts has none, and the two are compared.
fn plain(path: &Path) -> PathBuf {
    path.components().collect()
}

fn joined(start: &str, path: &Path) -> OsString {
    let mut all = OsString::from(start);
    all.push(path);
    all
}

#[cfg(test)]
mod tests;
