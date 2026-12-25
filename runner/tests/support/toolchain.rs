//! The Rust toolchain of a test that gives the runner another home folder.

use std::path::PathBuf;
use std::process::Command;

/// Names the installed toolchains to `command`. With a new `HOME` and without this, the `rustc`
/// and `cargo` of rustup download and unpack a whole toolchain into the fixture. Nothing is set
/// where rustup is not in use.
pub(crate) fn share(command: &mut Command) {
    let named = std::env::var_os("RUSTUP_HOME").map(PathBuf::from);
    let usual = || Some(PathBuf::from(std::env::var_os("HOME")?).join(".rustup"));
    if let Some(folder) = named.or_else(usual).filter(|folder| folder.is_dir()) {
        command.env("RUSTUP_HOME", folder);
    }
}
