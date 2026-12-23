//! Reads `harness/tools.toml`, the pinned outside tools (harness.md section 8.2).

use std::collections::BTreeMap;
use std::ffi::{OsStr, OsString};
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Instant;

use serde::Deserialize;

use crate::exit::HarnessError;

mod tool;
pub use tool::Tool;

mod tools_file;
pub use tools_file::ToolsFile;

mod installed;
pub use installed::Installed;

/// How a tool gets onto the machine.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Install {
    /// `cargo install --locked` at the pinned version.
    Cargo,
    /// A release binary, downloaded from `url` and checked against the row's SHA-256.
    Binary {
        /// Where the binary is downloaded from.
        url: String,
    },
    /// `npm install` of `package` at the pinned version into its own prefix under
    /// `.harness/tools/npm/` (ruling R-15).
    Npm {
        /// The npm package, such as `typescript` for the program `tsc`.
        package: String,
    },
    /// A Python package at the pinned version in its own environment under
    /// `.harness/tools/`, installed with `uv tool install`, else `pipx install` (ruling R-15).
    Pypi {
        /// The package on the Python Package Index.
        package: String,
    },
    /// `go install <package>@v<version>` with `GOBIN` set to the tools folder (ruling R-15).
    /// The Go checksum database checks the module.
    Go {
        /// The package path of the program, such as `gotest.tools/gotestsum`.
        package: String,
    },
}

/// The `install` values a row may name.
const INSTALL_KINDS: &str = "cargo, binary, npm, pypi or go";

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawFile {
    tool: BTreeMap<String, RawTool>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawTool {
    version: String,
    source: String,
    sha256: Option<String>,
    #[serde(default)]
    ci_only: bool,
    url: Option<String>,
    version_args: Option<Vec<String>>,
    install: Option<String>,
    package: Option<String>,
}

/// The path of the tools file under `root`.
fn file_path(root: &Path) -> PathBuf {
    root.join("harness").join("tools.toml")
}

/// The line of `field` in the row `key`, or of the row header when the field is absent.
fn field_line(text: &str, key: &str, field: &str) -> Option<u32> {
    let header = format!("[tool.{key}]");
    let mut in_row = false;
    let mut header_line = None;
    for (index, line) in text.lines().enumerate() {
        let number = u32::try_from(index + 1).ok()?;
        let trimmed = line.trim();
        if trimmed.starts_with('[') {
            in_row = trimmed == header;
            if in_row {
                header_line = Some(number);
            }
        } else if in_row
            && trimmed
                .split('=')
                .next()
                .is_some_and(|name| name.trim() == field)
        {
            return Some(number);
        }
    }
    header_line
}

/// True for `major.minor.patch` made of digits only.
fn is_exact_version(version: &str) -> bool {
    let mut parts = version.split('.');
    (0..3).all(|_| {
        parts
            .next()
            .is_some_and(|part| !part.is_empty() && part.bytes().all(|c| c.is_ascii_digit()))
    }) && parts.next().is_none()
}

/// True for a key safe to use as a file name.
fn is_safe_key(key: &str) -> bool {
    !key.is_empty()
        && key
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_')
}

fn check_row(text: &str, key: &str, raw: RawTool) -> Result<Tool, (Option<u32>, String)> {
    if !is_safe_key(key) {
        return Err((
            field_line(text, key, ""),
            format!("tool name `{key}` must use a-z, 0-9, `-` and `_` only"),
        ));
    }
    if !is_exact_version(&raw.version) {
        return Err((
            field_line(text, key, "version"),
            format!(
                "`{}` is not an exact version; use major.minor.patch, no range",
                raw.version
            ),
        ));
    }
    let bad_hash = |hash: &String| hash.len() != 64 || !hash.chars().all(|c| c.is_ascii_hexdigit());
    if raw.sha256.as_ref().is_some_and(bad_hash) {
        return Err((
            field_line(text, key, "sha256"),
            format!("`sha256` of `{key}` must be 64 hex characters"),
        ));
    }
    let install = install_of(text, key, &raw)?;
    Ok(Tool {
        key: key.to_owned(),
        version: raw.version,
        source: raw.source,
        sha256: raw.sha256,
        ci_only: raw.ci_only,
        install,
        version_args: raw
            .version_args
            .unwrap_or_else(|| vec!["--version".to_owned()]),
    })
}

/// How the row `key` installs: `url` means a binary, else the `install` kind, cargo by
/// default. `package` names the package of an npm, pypi or go row and defaults to `key`. The
/// install program takes the url or package as an argument, so neither may read as an option.
fn install_of(text: &str, key: &str, raw: &RawTool) -> Result<Install, (Option<u32>, String)> {
    let kind = raw.install.as_deref();
    let package = || {
        let name = raw.package.as_deref().unwrap_or(key);
        if name.starts_with('-') {
            return Err((
                field_line(text, key, "package"),
                format!(
                    "the package `{name}` of `{key}` must not start with `-`; set `package` to \
                     the name in the registry"
                ),
            ));
        }
        Ok(name.to_owned())
    };
    if raw.package.is_some() && !matches!(kind, Some("npm" | "pypi" | "go")) {
        return Err((
            field_line(text, key, "package"),
            format!("`package` of `{key}` needs `install = \"npm\"`, `\"pypi\"` or `\"go\"`"),
        ));
    }
    match (&raw.url, kind) {
        (Some(url), _) if raw.sha256.is_none() => Err((
            field_line(text, key, "url"),
            format!("binary install of `{key}` needs a `sha256`; its url is {url}"),
        )),
        (Some(url), _) if !url.starts_with("https://") => Err((
            field_line(text, key, "url"),
            format!(
                "the `url` of `{key}` must start with `https://`, not `{url}`; give the https \
                 address of the release file"
            ),
        )),
        (Some(url), None | Some("binary")) => Ok(Install::Binary { url: url.clone() }),
        (Some(_), Some(other)) => Err((
            field_line(text, key, "install"),
            format!("`{key}` has a `url`, so its `install` must be `binary`, not `{other}`"),
        )),
        (None, None | Some("cargo")) => Ok(Install::Cargo),
        (None, Some("npm")) => Ok(Install::Npm {
            package: package()?,
        }),
        (None, Some("pypi")) => Ok(Install::Pypi {
            package: package()?,
        }),
        (None, Some("go")) => Ok(Install::Go {
            package: package()?,
        }),
        (None, Some("binary")) => Err((
            field_line(text, key, "install"),
            format!("binary install of `{key}` needs a `url` and a `sha256`"),
        )),
        (None, Some(other)) => Err((
            field_line(text, key, "install"),
            format!("`install = \"{other}\"` of `{key}` is unknown; use {INSTALL_KINDS}"),
        )),
    }
}

/// The folder that holds installed tool programs under `root`. Callers pass the main
/// checkout, the one root that `tools install` writes.
#[must_use]
pub fn bin_folder(root: &Path) -> PathBuf {
    root.join(".harness").join("tools").join("bin")
}

/// The `PATH` of every program that runs a pinned tool: [`bin_folder`] of `root` first, then
/// the entries of `tail`. A step and a direct call such as `cargo nextest list` then find the
/// same copy.
///
/// # Errors
///
/// Returns [`HarnessError::Environment`] when an entry cannot join a path list.
pub fn pinned_path(root: &Path, tail: &OsStr) -> Result<OsString, HarnessError> {
    let mut entries = vec![bin_folder(root)];
    entries.extend(std::env::split_paths(tail));
    std::env::join_paths(entries).map_err(|error| HarnessError::Environment {
        what: format!("cannot build the tool PATH: {error}"),
        install: "remove the path separator from the PATH entry".to_owned(),
    })
}

/// The installed program of `key` under `root`.
#[must_use]
pub fn binary_path(root: &Path, key: &str) -> PathBuf {
    bin_folder(root).join(format!("{key}{}", std::env::consts::EXE_SUFFIX))
}

/// Finds the version in the first line of `--version` output, such as `cargo-deny 0.21.0`.
///
/// A word may hold the version after a `/` or `@`, as in `vitest/3.2.4 darwin-arm64` or
/// `Scanner: govulncheck@v1.1.4`, and a trailing comma, as in `go1.25, built with`.
fn parse_version_token(text: &str, until: Option<Instant>) -> io::Result<Option<String>> {
    let words = text.split(|c: char| c.is_whitespace() || matches!(c, '/' | '@' | ',' | '(' | ')'));
    for (index, word) in words.enumerate() {
        // Avoid a clock read on every separator in long diagnostic output.
        if index % 4096 == 0 && until.is_some_and(|end| Instant::now() >= end) {
            return Err(io::Error::new(
                io::ErrorKind::TimedOut,
                "timed out reading the version",
            ));
        }
        let number = word.trim_start_matches('v');
        if is_exact_version(number) {
            return Ok(Some(number.to_owned()));
        }
    }
    Ok(None)
}

/// Use stdout first. A failed command cannot establish a tool version.
pub(crate) fn reported_version(
    status: Option<i32>,
    stdout: &[u8],
    stderr: &[u8],
    until: Option<Instant>,
) -> io::Result<Installed> {
    if status != Some(0) {
        return Ok(Installed::Unreadable);
    }
    for bytes in [stdout, stderr] {
        if let Some(version) = parse_version_token(&String::from_utf8_lossy(bytes), until)? {
            return Ok(Installed::Version(version));
        }
    }
    Ok(Installed::Unreadable)
}

/// A fresh script can report "text file busy" while another thread forks.
fn run_version(mut run: impl FnMut() -> io::Result<Installed>) -> io::Result<Installed> {
    let mut tries = 0;
    loop {
        match run() {
            Err(error) if error.kind() == io::ErrorKind::ExecutableFileBusy && tries < 5 => {
                tries += 1;
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
            result => return result,
        }
    }
}

/// Probes the copy of `tool` installed under `root`. A copy on the global `PATH` does not count.
///
/// # Errors
///
/// Returns [`HarnessError::Environment`] when a binary digest differs or the program cannot start.
pub fn probe_installed(root: &Path, tool: &Tool) -> Result<Installed, HarnessError> {
    let path = binary_path(root, &tool.key);
    tool.checked_probe(
        &path,
        crate::hash::sha256_file,
        || probe_at(&path, tool),
        || "cargo xtask tools install".to_owned(),
    )
}

/// Probes the program at `path` with the version arguments of `tool`, such as a copy found on
/// the global `PATH`.
///
/// # Errors
///
/// Returns [`HarnessError::Environment`] when the program exists but cannot be started.
pub fn probe_at(path: &Path, tool: &Tool) -> Result<Installed, HarnessError> {
    probe_with(path, tool, |command| {
        let output = command.output()?;
        reported_version(output.status.code(), &output.stdout, &output.stderr, None)
    })
}

/// Keep the same arguments, token exclusion and spawn retries for each caller.
pub(crate) fn probe_with(
    path: &Path,
    tool: &Tool,
    mut capture: impl FnMut(&mut Command) -> io::Result<Installed>,
) -> Result<Installed, HarnessError> {
    if !path.exists() {
        return Ok(Installed::Absent);
    }
    let mut command = Command::new(path);
    command.env_remove("GH_TOKEN").args(&tool.version_args);
    run_version(|| capture(&mut command)).map_err(|error| {
        let install = if error.kind() == io::ErrorKind::TimedOut {
            "check the version command and the remaining time before retrying"
        } else if error.kind() == io::ErrorKind::InvalidData {
            "reduce version output to at most 128 MiB per stream"
        } else {
            "cargo xtask tools install"
        };
        HarnessError::Environment {
            what: format!("{} version command failed: {error}", path.display()),
            install: install.to_owned(),
        }
    })
}

/// The version of the copy of `tool` installed under `root`, or `None` when it is absent.
///
/// # Errors
///
/// Returns [`HarnessError::Environment`] when the program cannot run or reports no version.
pub fn installed_version(root: &Path, tool: &Tool) -> Result<Option<String>, HarnessError> {
    match probe_installed(root, tool)? {
        Installed::Absent => Ok(None),
        Installed::Version(version) => Ok(Some(version)),
        Installed::Unreadable => Err(HarnessError::Environment {
            what: format!(
                "{} did not report a version",
                binary_path(root, &tool.key).display()
            ),
            install: "cargo xtask tools install".to_owned(),
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(text: &str) -> Result<ToolsFile, HarnessError> {
        ToolsFile::parse(text, Path::new("harness/tools.toml"))
    }

    fn config_error(result: Result<ToolsFile, HarnessError>) -> (Option<u32>, String) {
        match result {
            Err(HarnessError::Config { line, message, .. }) => (line, message),
            other => panic!("expected a config error, got {other:?}"),
        }
    }

    #[test]
    fn pinned_path_puts_bin_folder_first() {
        let root = Path::new("/checkout");
        let tail = std::env::join_paths(["/usr/bin", "/bin"]).unwrap();
        let path = pinned_path(root, &tail).unwrap();
        let entries: Vec<PathBuf> = std::env::split_paths(&path).collect();
        assert_eq!(
            entries,
            [
                bin_folder(root),
                PathBuf::from("/usr/bin"),
                PathBuf::from("/bin")
            ]
        );
    }

    #[test]
    fn loads_three_rows() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/roundtrip");
        let file = ToolsFile::load(&root).unwrap();
        assert_eq!(file.tools().len(), 3);
        for tool in file.tools() {
            assert!(is_exact_version(&tool.version), "{}", tool.key);
            assert!(tool.source.starts_with("https://"), "{}", tool.key);
            assert_eq!(tool.install, Install::Cargo);
        }
        assert!(file.tool("cargo-nextest").is_some());
        assert!(file.tool("missing").is_none());
    }

    #[test]
    fn rejects_version_range() {
        let text = "[tool.a]\nsource = \"https://x\"\nversion = \"^1\"\n";
        let (line, message) = config_error(parse(text));
        assert_eq!(line, Some(3));
        assert!(message.contains("exact version"), "{message}");
    }

    #[test]
    fn rejects_binary_without_hash() {
        let text = "[tool.a]\nversion = \"1.0.0\"\nsource = \"https://x\"\nurl = \"https://x/a\"\n";
        let (line, message) = config_error(parse(text));
        assert_eq!(line, Some(4));
        assert!(message.contains("sha256"), "{message}");
    }

    #[test]
    fn accepts_binary_with_hash() {
        let text = "[tool.a]\nversion = \"1.0.0\"\nsource = \"https://x\"\nurl = \"https://x/a\"\nsha256 = \"0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef\"\n";
        let file = parse(text).unwrap();
        let tool = file.tool("a").unwrap();
        assert_eq!(
            tool.install,
            Install::Binary {
                url: "https://x/a".to_owned()
            }
        );
    }

    #[test]
    fn rejects_a_url_without_https() {
        let hash = "0".repeat(64);
        for url in ["http://x/a", "file:///tmp/a", "-o/tmp/a", "HTTPS://x/a"] {
            let text = format!(
                "[tool.a]\nversion = \"1.0.0\"\nsource = \"https://x\"\nurl = \"{url}\"\nsha256 = \"{hash}\"\n"
            );
            let (line, message) = config_error(parse(&text));
            assert_eq!(line, Some(4), "{url}");
            assert!(message.contains("must start with `https://`"), "{message}");
        }
    }

    /// npm, uv, pipx and go would read such a package as an option. A row with no `package`
    /// takes its key.
    #[test]
    fn rejects_a_package_that_is_an_option() {
        for kind in ["npm", "pypi", "go"] {
            for (key, package, at) in [
                ("a", "package = \"--index-url=http://x\"\n", 5),
                ("-a", "", 1),
            ] {
                let (line, message) = config_error(parse(&format!(
                    "[tool.{key}]\nversion = \"1.0.0\"\nsource = \"https://x\"\ninstall = \"{kind}\"\n{package}"
                )));
                assert_eq!(line, Some(at), "{kind}");
                assert!(message.contains("must not start with `-`"), "{message}");
            }
        }
    }

    #[test]
    fn rejects_unknown_key() {
        let text = "[tool.a]\nverison = \"1.0.0\"\nsource = \"https://x\"\n";
        let (line, message) = config_error(parse(text));
        assert_eq!(line, Some(2));
        assert!(message.contains("verison"), "{message}");
    }

    #[test]
    fn reads_the_install_kinds() {
        let text = "[tool.tsc]\nversion = \"5.9.3\"\nsource = \"https://x\"\ninstall = \"npm\"\npackage = \"typescript\"\n\
                    [tool.ruff]\nversion = \"0.1.0\"\nsource = \"https://x\"\ninstall = \"pypi\"\n\
                    [tool.gotestsum]\nversion = \"1.13.0\"\nsource = \"https://x\"\ninstall = \"go\"\npackage = \"gotest.tools/gotestsum\"\n\
                    [tool.c]\nversion = \"1.0.0\"\nsource = \"https://x\"\ninstall = \"cargo\"\n";
        let file = parse(text).unwrap();
        assert_eq!(
            file.tool("tsc").unwrap().install,
            Install::Npm {
                package: "typescript".to_owned()
            }
        );
        assert_eq!(
            file.tool("ruff").unwrap().install,
            Install::Pypi {
                package: "ruff".to_owned()
            }
        );
        assert_eq!(
            file.tool("gotestsum").unwrap().install,
            Install::Go {
                package: "gotest.tools/gotestsum".to_owned()
            }
        );
        assert_eq!(file.tool("c").unwrap().install, Install::Cargo);
    }

    #[test]
    fn rejects_a_bad_install_kind_or_package() {
        let unknown = "[tool.a]\nversion = \"1.0.0\"\nsource = \"https://x\"\ninstall = \"brew\"\n";
        let (line, message) = config_error(parse(unknown));
        assert_eq!(line, Some(4));
        assert!(message.contains("brew"), "{message}");
        let stray = "[tool.a]\nversion = \"1.0.0\"\nsource = \"https://x\"\npackage = \"b\"\n";
        let (stray_line, stray_message) = config_error(parse(stray));
        assert_eq!(stray_line, Some(4));
        assert!(stray_message.contains("package"), "{stray_message}");
        let mixed = "[tool.a]\nversion = \"1.0.0\"\nsource = \"https://x\"\ninstall = \"npm\"\nurl = \"https://x/a\"\nsha256 = \"0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef\"\n";
        let (_, mixed_message) = config_error(parse(mixed));
        assert!(mixed_message.contains("binary"), "{mixed_message}");
    }

    #[test]
    fn expired_version_output_cannot_confirm_a_pin() {
        let error =
            reported_version(Some(0), b"", b"fake 1.2.3", Some(Instant::now())).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::TimedOut);
    }

    #[test]
    fn reads_the_version_token() {
        let parse_version_token = |text| super::parse_version_token(text, None).unwrap();
        assert_eq!(
            parse_version_token("cargo-deny 0.21.0\n").as_deref(),
            Some("0.21.0")
        );
        assert_eq!(
            parse_version_token("tool v1.2.3 (abc)").as_deref(),
            Some("1.2.3")
        );
        assert_eq!(parse_version_token("no number"), None);
        assert_eq!(
            parse_version_token("vitest/3.2.4 darwin-arm64 node-v22.16.0").as_deref(),
            Some("3.2.4")
        );
        assert_eq!(
            parse_version_token("Go: go1.25.0\nScanner: govulncheck@v1.1.4\n").as_deref(),
            Some("1.1.4")
        );
        assert_eq!(
            parse_version_token("mypy 1.18.2 (compiled: yes)").as_deref(),
            Some("1.18.2")
        );
    }

    #[test]
    fn absent_binary_is_none() {
        let folder = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("target/xtask-fixtures/absent_binary_is_none");
        std::fs::create_dir_all(&folder).unwrap();
        let file = parse("[tool.a]\nversion = \"1.0.0\"\nsource = \"https://x\"\n").unwrap();
        let tool = file.tool("a").unwrap();
        let version = installed_version(&folder, tool);
        std::fs::remove_dir_all(&folder).unwrap();
        assert_eq!(version.unwrap(), None);
    }

    #[test]
    fn rejects_a_short_sha256() {
        let text = "[tool.a]\nversion = \"1.0.0\"\nsource = \"https://x\"\nurl = \"https://x/a\"\nsha256 = \"abcd\"\n";
        let (line, message) = config_error(parse(text));
        assert_eq!(line, Some(5));
        assert!(message.contains("64"), "{message}");
    }

    #[test]
    fn version_args_fall_back_to_the_default() {
        let text = "[tool.a]\nversion = \"1.0.0\"\nsource = \"https://x\"\n\
                    [tool.b]\nversion = \"1.0.0\"\nsource = \"https://x\"\n\
                    version_args = [\"llvm-cov\", \"--version\"]\n";
        let file = parse(text).unwrap();
        assert_eq!(file.tool("a").unwrap().version_args, ["--version"]);
        assert_eq!(
            file.tool("b").unwrap().version_args,
            ["llvm-cov", "--version"]
        );
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/roundtrip");
        let shipped = ToolsFile::load(&root).unwrap();
        assert_eq!(
            shipped.tool("cargo-llvm-cov").unwrap().version_args,
            ["llvm-cov", "--version"]
        );
    }

    #[cfg(unix)]
    fn script_tool(name: &str, body: &str, args: &str) -> (PathBuf, Tool) {
        use std::os::unix::fs::PermissionsExt;
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("target/xtask-fixtures")
            .join(name);
        std::fs::create_dir_all(bin_folder(&root)).unwrap();
        let path = binary_path(&root, "fake");
        std::fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
        let text = format!("[tool.fake]\nversion = \"1.2.3\"\nsource = \"https://x\"\n{args}");
        let tool = parse(&text).unwrap().tool("fake").unwrap().clone();
        (root, tool)
    }

    #[cfg(unix)]
    #[test]
    fn version_on_stderr_is_read() {
        let (root, tool) = script_tool("version_on_stderr_is_read", "echo 'fake 1.2.3' >&2", "");
        let found = probe_installed(&root, &tool);
        std::fs::remove_dir_all(&root).unwrap();
        assert_eq!(found.unwrap(), Installed::Version("1.2.3".to_owned()));
    }

    #[cfg(unix)]
    #[test]
    fn failing_probe_is_unreadable() {
        let body = "echo \"error 9.9.9: expected subcommand 'llvm-cov'\" >&2; exit 2";
        let (root, tool) = script_tool("failing_probe_is_unreadable", body, "");
        let found = probe_installed(&root, &tool);
        std::fs::remove_dir_all(&root).unwrap();
        assert_eq!(found.unwrap(), Installed::Unreadable);
    }

    #[cfg(unix)]
    #[test]
    fn version_args_reach_the_program() {
        let body = "[ \"$1\" = llvm-cov ] && echo 'fake 1.2.3' || exit 2";
        let args = "version_args = [\"llvm-cov\", \"--version\"]\n";
        let (root, tool) = script_tool("version_args_reach_the_program", body, args);
        let found = probe_installed(&root, &tool);
        std::fs::remove_dir_all(&root).unwrap();
        assert_eq!(found.unwrap(), Installed::Version("1.2.3".to_owned()));
    }
}
