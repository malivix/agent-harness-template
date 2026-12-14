//! A test helper program for the verify runner. No gate step names it.
//!
//! Modes:
//!
//! - `sleep <ms>` sleeps, then exits 0.
//! - `lines <n>` prints `line 1` to `line <n>`, then exits 0.
//! - `exit <code>` prints its environment as `NAME=value` lines, then exits with `code`.
//! - `empty` prints nothing and exits 0.
//! - `nextest list --locked [--workspace] --message-format json` prints the checkout’s inventory fixture.
//!   With `probe-block`, start a lock holder. An `open_pipe` marker lets the lister exit first.
//!   With `probe-build`, check the Cargo folders for that revision.
//! - `worker` starts a lock holder and waits for it.
//! - `isolated` starts a lock holder in a separate Unix process group.
//! - `until-forwarded` holds the lock until the runner or the test releases it.
//! - `next` acquires the same lock as the worker.
//! - `lock` holds the build lock until the test releases the worker.

use std::process::ExitCode;
use std::time::Duration;

use harness_runner::output;

/// The usage line for a bad command line.
const USAGE: &str = "usage: step-probe <sleep <ms>|lines <n>|exit <code>|empty|worker|isolated|until-forwarded|lock|next|nextest list --locked [--workspace] --message-format json>";

fn main() -> std::io::Result<ExitCode> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let words: Vec<&str> = args.iter().map(String::as_str).collect();
    match words.as_slice() {
        ["sleep", ms] => match ms.parse::<u64>() {
            Ok(ms) => {
                std::thread::sleep(Duration::from_millis(ms));
                Ok(ExitCode::SUCCESS)
            }
            Err(_) => usage(),
        },
        ["lines", count] => match count.parse::<u64>() {
            Ok(count) => {
                for index in 1..=count {
                    output::line(&format!("line {index}"))?;
                }
                Ok(ExitCode::SUCCESS)
            }
            Err(_) => usage(),
        },
        ["exit", code] => match code.parse::<u8>() {
            Ok(code) => {
                for (name, value) in std::env::vars_os() {
                    let line = format!("{}={}", name.to_string_lossy(), value.to_string_lossy());
                    output::line(&line)?;
                }
                Ok(ExitCode::from(code))
            }
            Err(_) => usage(),
        },
        ["nextest", "list", "--locked", "--message-format", "json"] => inventory("probe-list.json"),
        [
            "nextest",
            "list",
            "--locked",
            "--workspace",
            "--message-format",
            "json",
        ] => {
            let file = if std::path::Path::new("probe-workspace.json").is_file() {
                "probe-workspace.json"
            } else {
                "probe-list.json"
            };
            inventory(file)
        }
        ["worker"] => worker("lock"),
        #[cfg(unix)]
        ["isolated"] => worker("until-forwarded"),
        #[cfg(unix)]
        ["until-forwarded"] => until_forwarded(),
        ["next"] => {
            std::fs::File::open("build.lock")?.lock()?;
            std::fs::write("acquired", b"ready")?;
            Ok(ExitCode::SUCCESS)
        }
        ["lock"] => {
            let build = std::fs::File::open("build.lock")?;
            build.lock()?;
            std::fs::write("held", b"ready")?;
            std::fs::File::open("release.lock")?.lock()?;
            Ok(ExitCode::SUCCESS)
        }
        ["empty"] => Ok(ExitCode::SUCCESS),
        _ => usage(),
    }
}

fn worker(mode: &str) -> std::io::Result<ExitCode> {
    let mut command = std::process::Command::new(std::env::current_exe()?);
    #[cfg(unix)]
    if mode == "until-forwarded" {
        use std::os::unix::process::CommandExt;
        command.process_group(0);
    }
    Ok(if command.env_clear().arg(mode).status()?.success() {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    })
}

#[cfg(unix)]
fn until_forwarded() -> std::io::Result<ExitCode> {
    let build = std::fs::File::open("build.lock")?;
    build.lock()?;
    std::fs::write("held", b"ready")?;
    // If the assertion fails, dropping the test's lock releases this worker too.
    let release = std::fs::File::open("release.lock")?;
    while !std::path::Path::new("forwarded").exists() {
        match release.try_lock() {
            Ok(()) => break,
            Err(std::fs::TryLockError::WouldBlock) => std::thread::sleep(Duration::from_millis(10)),
            Err(std::fs::TryLockError::Error(error)) => return Err(error),
        }
    }
    Ok(ExitCode::SUCCESS)
}

fn usage() -> std::io::Result<ExitCode> {
    output::error_line(USAGE)?;
    Ok(ExitCode::from(2))
}

/// Print a test list after the optional lock probe.
fn inventory(list: &str) -> std::io::Result<ExitCode> {
    if std::path::Path::new("probe-build").exists() {
        let expected = if std::fs::read_to_string("probe-build")? == "base" {
            std::env::current_dir()?.join(".harness-cargo")
        } else {
            std::path::PathBuf::from(std::env::var_os("RUNNER_TEMP").unwrap_or_default())
        };
        for key in [
            "CARGO_TARGET_DIR",
            "CARGO_BUILD_TARGET_DIR",
            "CARGO_BUILD_BUILD_DIR",
        ] {
            let folder = std::env::var_os(key).ok_or_else(|| std::io::Error::other(key))?;
            if std::fs::canonicalize(folder)? != std::fs::canonicalize(&expected)? {
                return Err(std::io::Error::other(format!("unexpected {key}")));
            }
        }
    }
    if std::path::Path::new("probe-block").exists() {
        let dir = std::env::var_os("RUNNER_TEMP")
            .ok_or_else(|| std::io::Error::other("missing fixture directory"))?;
        let mut child = std::process::Command::new(std::env::current_exe()?)
            .current_dir(dir)
            .env_clear()
            .arg("lock")
            .spawn()?;
        if std::fs::read_to_string("probe-block")? == "open_pipe" {
            // Simulate a lister that exits while a worker still owns its output.
            drop(child);
        } else if !child.wait()?.success() {
            return Ok(ExitCode::FAILURE);
        }
    }
    output::line(&std::fs::read_to_string(list)?)?;
    Ok(ExitCode::SUCCESS)
}
