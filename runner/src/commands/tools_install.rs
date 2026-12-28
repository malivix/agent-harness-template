//! `tools install`: puts the selected pinned tools into the main checkout's `.harness/tools/`. A
//! linked worktree has no copy of its own, and `verify` there reads the same folder.

use std::path::{Path, PathBuf};
use std::process::Command;

use super::{Report, tool_probe};
use crate::config::gates::{Action, GatesFile, Step};
use crate::config::tools::{Install, Installed, Tool, ToolsFile, bin_folder, binary_path};
use crate::exit::{ExitCode, HarnessError};
use crate::repo;
use crate::verify::plan::Tier;
use crate::verify::run_step::{Deadline, Listing, OutputMode, bounded_output};

pub(super) const USAGE: &str = "usage: cargo xtask tools install [--skip-scheduled | --tier <fast|full|scheduled>] [--timeout-s <seconds>]";
/// Leaves out the tools that only the scheduled tier's steps name.
const SKIP_SCHEDULED: &str = "--skip-scheduled";
/// A generic client name for outside requests.
const USER_AGENT: &str = "rust-version-check/1.0";

fn environment(what: String, install: &str) -> HarnessError {
    HarnessError::Environment {
        what,
        install: install.to_owned(),
    }
}

/// The arguments of `cargo` that install a `Cargo` row.
#[must_use]
pub fn cargo_install_args(root: &Path, tool: &Tool) -> Vec<String> {
    vec![
        "install".to_owned(),
        "--locked".to_owned(),
        "--version".to_owned(),
        tool.version.clone(),
        "--root".to_owned(),
        root.join(".harness").join("tools").display().to_string(),
        tool.key.clone(),
    ]
}

/// The arguments of `curl` that download `url` into `dest`. Only HTTPS is followed.
#[must_use]
pub fn curl_args(url: &str, dest: &Path) -> Vec<String> {
    [
        "--fail",
        "--silent",
        "--show-error",
        "--location",
        "--proto",
        "=https",
        "--proto-redir",
        "=https",
        "--user-agent",
        USER_AGENT,
        "--output",
    ]
    .iter()
    .map(|arg| (*arg).to_owned())
    .chain([dest.display().to_string(), url.to_owned()])
    .collect()
}

/// Compares the hash of `file` with `expected`. A mismatch deletes the file.
///
/// # Errors
///
/// Returns [`HarnessError::Environment`] on a mismatch or when the hash cannot be read.
pub fn verify_download(file: &Path, expected: &str) -> Result<(), HarnessError> {
    verify_before(file, expected, tool_probe::setup_deadline(None))
}

fn verify_before(file: &Path, expected: &str, deadline: Deadline) -> Result<(), HarnessError> {
    let actual = tool_probe::digest_before(file, Some(deadline))?;
    if actual.eq_ignore_ascii_case(expected) {
        return Ok(());
    }
    let removal = std::fs::remove_file(file);
    let note = match removal {
        Ok(()) => "the file was deleted".to_owned(),
        Err(error) => format!("the file could not be deleted: {error}"),
    };
    Err(environment(
        format!(
            "SHA-256 mismatch for {}: expected {expected}, got {actual}; {note}",
            file.display()
        ),
        "check the url and sha256 in harness/tools.toml",
    ))
}

/// Keep package diagnostics live. Only registry responses need to be parsed.
fn run_client(
    command: &mut Command,
    deadline: Deadline,
    mode: OutputMode,
) -> Result<Vec<u8>, HarnessError> {
    command.env_remove("GH_TOKEN");
    let result = bounded_output(command, deadline, mode);
    let failed = |why: String| {
        environment(
            format!(
                "installer `{}` failed: {why}",
                command.get_program().to_string_lossy()
            ),
            "check the package, network and `--timeout-s` before retrying",
        )
    };
    match result {
        Err(error) | Ok(Listing::StartError(error)) => Err(failed(error.to_string())),
        Ok(Listing::Output(output)) if output.status == Some(0) => Ok(output.stdout),
        Ok(Listing::Output(output)) => Err(failed(output.status.map_or_else(
            || "process stopped without a status".to_owned(),
            |status| format!("exit status `{status}`"),
        ))),
    }
}

fn run_program(
    program: &str,
    args: &[String],
    env: &[(&str, PathBuf)],
    deadline: Deadline,
) -> Result<(), HarnessError> {
    let mut command = Command::new(program);
    command
        .args(args)
        .envs(env.iter().map(|(key, value)| (*key, value.as_os_str())));
    run_client(&mut command, deadline, OutputMode::Stream).map(|_| ())
}

#[cfg(unix)]
fn make_executable(path: &Path) -> Result<(), HarnessError> {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755))
        .map_err(|error| environment(format!("chmod failed: {error}"), "check folder rights"))
}

/// Deletes the `.part` file when `result` is an error, and passes `result` on.
fn remove_part_on_error<T>(
    part: &Path,
    result: Result<T, HarnessError>,
) -> Result<T, HarnessError> {
    result.map_err(|mut error| {
        if let Err(cause) = std::fs::remove_file(part)
            && cause.kind() != std::io::ErrorKind::NotFound
            && let HarnessError::Environment { what, .. } = &mut error
        {
            *what = format!("{what}. Cannot remove `{}`: {cause}", part.display());
        }
        error
    })
}

fn install_binary(
    root: &Path,
    tool: &Tool,
    url: &str,
    deadline: Deadline,
) -> Result<(), HarnessError> {
    let folder = bin_folder(root);
    std::fs::create_dir_all(&folder)
        .map_err(|error| environment(format!("no tools folder: {error}"), "check folder rights"))?;
    let part = folder.join(format!("{}.part", tool.key));
    let expected = tool.sha256.as_deref().unwrap_or_default();
    let fetched = run_program("curl", &curl_args(url, &part), &[], deadline)
        .and_then(|()| verify_before(&part, expected, deadline))
        .and_then(|()| {
            #[cfg(unix)]
            make_executable(&part)?;
            std::fs::rename(&part, binary_path(root, &tool.key)).map_err(|error| {
                environment(format!("rename failed: {error}"), "check folder rights")
            })
        });
    remove_part_on_error(&part, fetched)
}

/// The crates.io API address of the crate `key`.
#[must_use]
pub fn crate_api_url(key: &str) -> String {
    format!("https://crates.io/api/v1/crates/{key}")
}

/// The `crate.repository` field of a crates.io API answer.
#[must_use]
pub fn repository_from_json(text: &str) -> Option<String> {
    let value: serde_json::Value = serde_json::from_str(text).ok()?;
    value
        .get("crate")?
        .get("repository")?
        .as_str()
        .map(str::to_owned)
}

fn normalized(url: &str) -> String {
    let trimmed = url.trim().trim_end_matches('/');
    let bare = trimmed.strip_suffix(".git").unwrap_or(trimmed);
    bare.trim_end_matches('/').to_ascii_lowercase()
}

/// True when two repository URLs match, ignoring a trailing slash, `.git` and case.
#[must_use]
pub fn same_repository(left: &str, right: &str) -> bool {
    normalized(left) == normalized(right)
}

/// Compares the repository of the crates.io answer with the recorded `source` (SEC-09).
///
/// # Errors
///
/// Returns [`HarnessError::Environment`] when the answer has no repository or it differs.
pub fn check_crate_source(tool: &Tool, source: &str, answer: &str) -> Result<(), HarnessError> {
    match repository_from_json(answer) {
        Some(found) if same_repository(&found, source) => Ok(()),
        Some(found) => Err(environment(
            format!(
                "crates.io lists {found} as the repository of {}, not {source}",
                tool.key
            ),
            "check the source in harness/tools.toml; nothing was installed",
        )),
        None => Err(environment(
            format!("crates.io lists no repository for {}", tool.key),
            "check the crate name in harness/tools.toml; nothing was installed",
        )),
    }
}

/// The curl arguments that print the crates.io answer for `key` on stdout.
fn curl_get_args(key: &str) -> Vec<String> {
    curl_get_url_args(&crate_api_url(key))
}

/// The curl arguments that print the answer of `url` on stdout. Only HTTPS is followed.
fn curl_get_url_args(url: &str) -> Vec<String> {
    [
        "--fail",
        "--silent",
        "--show-error",
        "--location",
        "--proto",
        "=https",
        "--proto-redir",
        "=https",
        "--user-agent",
        USER_AGENT,
    ]
    .iter()
    .map(|arg| (*arg).to_owned())
    .chain([url.to_owned()])
    .collect()
}

fn fetch_crate_source(tool: &Tool, deadline: Deadline) -> Result<(), HarnessError> {
    let answer = run_client(
        Command::new("curl").args(curl_get_args(&tool.key)),
        deadline,
        OutputMode::Capture,
    )?;
    check_crate_source(tool, &tool.source, &String::from_utf8_lossy(&answer))
}

/// The folder of the npm, uv and pipx installs of `kind` under `root`.
fn kind_folder(root: &Path, kind: &str) -> PathBuf {
    root.join(".harness").join("tools").join(kind)
}

/// The prefix of the npm install of `key`: its own `node_modules` under
/// `.harness/tools/npm/<key>`, so two tools never share a dependency tree.
#[must_use]
pub fn npm_prefix(root: &Path, key: &str) -> PathBuf {
    kind_folder(root, "npm").join(key)
}

/// The arguments of `npm` that install `package` at the pinned version into its prefix.
/// Install scripts do not run (SEC rules: no code runs at install).
#[must_use]
pub fn npm_install_args(root: &Path, tool: &Tool, package: &str) -> Vec<String> {
    vec![
        "install".to_owned(),
        "--prefix".to_owned(),
        npm_prefix(root, &tool.key).display().to_string(),
        "--save-exact".to_owned(),
        "--ignore-scripts".to_owned(),
        "--no-audit".to_owned(),
        "--no-fund".to_owned(),
        format!("{package}@{}", tool.version),
    ]
}

/// The arguments of `uv` (or `pipx`, the same form) that install `package` at the pinned
/// version, replacing an older copy.
#[must_use]
pub fn pypi_install_args(tool: &Tool, package: &str) -> Vec<String> {
    let mut args = Vec::new();
    if tool_on_path("uv") {
        args.push("tool".to_owned());
    }
    args.extend([
        "install".to_owned(),
        "--force".to_owned(),
        format!("{package}=={}", tool.version),
    ]);
    args
}

/// The arguments of `go` that install `package` at the pinned version.
#[must_use]
pub fn go_install_args(tool: &Tool, package: &str) -> Vec<String> {
    vec!["install".to_owned(), format!("{package}@v{}", tool.version)]
}

/// True when `program` is a file in a `PATH` folder.
fn tool_on_path(program: &str) -> bool {
    std::env::var_os("PATH").is_some_and(|path| {
        std::env::split_paths(&path).any(|folder| {
            folder
                .join(format!("{program}{}", std::env::consts::EXE_SUFFIX))
                .is_file()
        })
    })
}

/// Links `.harness/tools/bin/<key>` to `target`, the program an npm install wrote.
fn link_program(root: &Path, key: &str, target: &Path) -> Result<(), HarnessError> {
    let link = binary_path(root, key);
    std::fs::create_dir_all(bin_folder(root))
        .and_then(|()| std::os::unix::fs::symlink(target, &link))
        .map_err(|error| {
            environment(
                format!("cannot link {}: {error}", link.display()),
                "check folder rights",
            )
        })
}

fn install_npm(
    root: &Path,
    tool: &Tool,
    package: &str,
    deadline: Deadline,
) -> Result<(), HarnessError> {
    fetch_registry_source(
        tool,
        &npm_api_url(package, &tool.version),
        npm_repository,
        deadline,
    )?;
    let prefix = npm_prefix(root, &tool.key);
    std::fs::create_dir_all(&prefix)
        .map_err(|error| environment(format!("no npm folder: {error}"), "check folder rights"))?;
    run_program("npm", &npm_install_args(root, tool, package), &[], deadline)?;
    let program = prefix.join("node_modules").join(".bin").join(format!(
        "{}{}",
        tool.key,
        std::env::consts::EXE_SUFFIX
    ));
    if !program.exists() {
        return Err(environment(
            format!(
                "npm package {package} has no program {}; the row key must name the program",
                tool.key
            ),
            "set the key to the program name and `package` to the npm package",
        ));
    }
    link_program(root, &tool.key, &program)
}

fn install_pypi(
    root: &Path,
    tool: &Tool,
    package: &str,
    deadline: Deadline,
) -> Result<(), HarnessError> {
    fetch_registry_source(
        tool,
        &pypi_api_url(package, &tool.version),
        pypi_repositories,
        deadline,
    )?;
    let bin = bin_folder(root);
    std::fs::create_dir_all(&bin)
        .map_err(|error| environment(format!("no tools folder: {error}"), "check folder rights"))?;
    let args = pypi_install_args(tool, package);
    if tool_on_path("uv") {
        let env = [
            ("UV_TOOL_DIR", kind_folder(root, "uv")),
            ("UV_TOOL_BIN_DIR", bin),
        ];
        return run_program("uv", &args, &env, deadline);
    }
    if tool_on_path("pipx") {
        let env = [
            ("PIPX_HOME", kind_folder(root, "pipx")),
            ("PIPX_BIN_DIR", bin),
        ];
        return run_program("pipx", &args, &env, deadline);
    }
    Err(environment(
        format!(
            "{} is a Python tool, and neither uv nor pipx is on the PATH",
            tool.key
        ),
        "uv (https://docs.astral.sh/uv/) or pipx",
    ))
}

fn install_go(
    root: &Path,
    tool: &Tool,
    package: &str,
    deadline: Deadline,
) -> Result<(), HarnessError> {
    // `go install` checks each module against the Go checksum database (sum.golang.org), so
    // no registry lookup runs here.
    let bin = bin_folder(root);
    std::fs::create_dir_all(&bin)
        .map_err(|error| environment(format!("no tools folder: {error}"), "check folder rights"))?;
    run_program(
        "go",
        &go_install_args(tool, package),
        &[("GOBIN", bin)],
        deadline,
    )
}

/// The npm registry address of `package` at `version`.
#[must_use]
pub fn npm_api_url(package: &str, version: &str) -> String {
    format!("https://registry.npmjs.org/{package}/{version}")
}

/// The JSON address of `package` at `version` on the Python Package Index.
#[must_use]
pub fn pypi_api_url(package: &str, version: &str) -> String {
    format!("https://pypi.org/pypi/{package}/{version}/json")
}

/// `url` as a plain https address: `git+https://`, `git://` and `git+ssh://git@` forms and the
/// `github:` shorthand become `https://`.
fn plain_url(url: &str) -> String {
    let url = url.trim();
    if let Some(rest) = url.strip_prefix("github:") {
        return format!("https://github.com/{rest}");
    }
    let url = url.strip_prefix("git+").unwrap_or(url);
    if let Some(rest) = url.strip_prefix("ssh://git@") {
        return format!("https://{rest}");
    }
    if let Some(rest) = url.strip_prefix("git://") {
        return format!("https://{rest}");
    }
    url.to_owned()
}

/// The `repository` of an npm registry answer, a string or a table with `url`.
#[must_use]
pub fn npm_repository(text: &str) -> Vec<String> {
    let Ok(value) = serde_json::from_str::<serde_json::Value>(text) else {
        return Vec::new();
    };
    let repository = value.get("repository");
    let url = repository
        .and_then(serde_json::Value::as_str)
        .or_else(|| repository?.get("url")?.as_str());
    url.map(plain_url).into_iter().collect()
}

/// The project URLs and home page of a Python Package Index JSON answer.
#[must_use]
pub fn pypi_repositories(text: &str) -> Vec<String> {
    let Ok(value) = serde_json::from_str::<serde_json::Value>(text) else {
        return Vec::new();
    };
    let Some(info) = value.get("info") else {
        return Vec::new();
    };
    let mut found: Vec<String> = info
        .get("project_urls")
        .and_then(serde_json::Value::as_object)
        .map_or_else(Vec::new, |urls| {
            urls.values()
                .filter_map(serde_json::Value::as_str)
                .map(plain_url)
                .collect()
        });
    found.extend(
        info.get("home_page")
            .and_then(serde_json::Value::as_str)
            .map(plain_url),
    );
    found
}

/// Checks that the registry answer lists the recorded `source` (SEC-09), as
/// [`check_crate_source`] does for crates.io.
///
/// # Errors
///
/// Returns [`HarnessError::Environment`] when no listed address matches.
pub fn check_registry_source(tool: &Tool, listed: &[String]) -> Result<(), HarnessError> {
    if listed.iter().any(|url| same_repository(url, &tool.source)) {
        return Ok(());
    }
    Err(environment(
        format!(
            "the registry lists {} for {}, not {}",
            if listed.is_empty() {
                "no repository".to_owned()
            } else {
                listed.join(", ")
            },
            tool.key,
            tool.source
        ),
        "check the source and package in harness/tools.toml; nothing was installed",
    ))
}

fn fetch_registry_source(
    tool: &Tool,
    url: &str,
    read: fn(&str) -> Vec<String>,
    deadline: Deadline,
) -> Result<(), HarnessError> {
    let answer = run_client(
        Command::new("curl").args(curl_get_url_args(url)),
        deadline,
        OutputMode::Capture,
    )?;
    check_registry_source(tool, &read(&String::from_utf8_lossy(&answer)))
}

fn install_one(root: &Path, tool: &Tool, deadline: Deadline) -> Result<(), HarnessError> {
    match &tool.install {
        Install::Cargo => {
            fetch_crate_source(tool, deadline)?;
            run_program("cargo", &cargo_install_args(root, tool), &[], deadline)
        }
        Install::Binary { url } => install_binary(root, tool, url, deadline),
        Install::Npm { package } => install_npm(root, tool, package, deadline),
        Install::Pypi { package } => install_pypi(root, tool, package, deadline),
        Install::Go { package } => install_go(root, tool, package, deadline),
    }
}

/// Fails unless the installed copy reports exactly the pinned version.
///
/// # Errors
///
/// Returns [`HarnessError::Environment`] for a different version, none, or no program.
pub fn verify_installed(tool: &Tool, found: &Installed) -> Result<(), HarnessError> {
    let what = match found {
        Installed::Version(version) if *version == tool.version => return Ok(()),
        Installed::Version(version) => format!(
            "{} is {version} after install, pinned {}",
            tool.key, tool.version
        ),
        Installed::Unreadable => format!("{} reports no version after install", tool.key),
        Installed::Absent => format!("{} is missing after install", tool.key),
    };
    Err(environment(
        what,
        "check harness/tools.toml and run the install again",
    ))
}

/// The record of the copy of `key` that install wrote: its SHA-256, in
/// `.harness/tools/sha256/<key>`.
#[must_use]
pub fn record_path(root: &Path, key: &str) -> PathBuf {
    root.join(".harness").join("tools").join("sha256").join(key)
}

/// True when the copy of `tool` is the one install wrote: its SHA-256 equals the record, and
/// it reports the pinned version. A copy with no record, or another hash, may be a planted
/// file, so it is never trusted on its version alone.
///
/// # Errors
///
/// Returns the error of hashing the copy or of running it.
pub fn trusted_install(root: &Path, tool: &Tool) -> Result<bool, HarnessError> {
    let gates = GatesFile::load(root).ok();
    trusted_for(root, tool, gates.as_ref(), None)
}

pub(super) fn trusted_for(
    root: &Path,
    tool: &Tool,
    gates: Option<&GatesFile>,
    tier: Option<Tier>,
) -> Result<bool, HarnessError> {
    let program = binary_path(root, &tool.key);
    let Ok(recorded) = std::fs::read_to_string(record_path(root, &tool.key)) else {
        return Ok(false);
    };
    if !program.is_file() || !tool.accepts_digest(recorded.trim()) {
        return Ok(false);
    }
    let deadline = Some(tool_probe::tool_deadline(tool, gates, tier));
    if tool_probe::digest_before(&program, deadline)? != recorded.trim() {
        return Ok(false);
    }
    let version = tool_probe::probe_before(&program, tool, deadline)?;
    tool.check_binary(
        &program,
        |path| tool_probe::digest_before(path, deadline),
        || "cargo xtask tools install".to_owned(),
    )?;
    Ok(version == Installed::Version(tool.version.clone()))
}

/// Writes the record of the copy of `tool` that install just wrote.
fn write_record(root: &Path, tool: &Tool) -> Result<(), HarnessError> {
    let record = record_path(root, &tool.key);
    // The pinned probe just checked this digest after the command.
    let hash = match tool.binary_digest() {
        Some(pin) => pin.to_ascii_lowercase(),
        None => tool_probe::digest_before(
            &binary_path(root, &tool.key),
            Some(tool_probe::setup_deadline(None)),
        )?,
    };
    let written = record
        .parent()
        .map_or(Ok(()), std::fs::create_dir_all)
        .and_then(|()| std::fs::write(&record, format!("{hash}\n")));
    written.map_err(|error| {
        environment(
            format!("cannot write {}: {error}", record.display()),
            "check folder rights",
        )
    })
}

/// Deletes an untrusted copy of `tool` and its record, so the install writes a fresh one.
fn remove_untrusted(root: &Path, tool: &Tool) -> Result<(), HarnessError> {
    for path in [binary_path(root, &tool.key), record_path(root, &tool.key)] {
        match std::fs::remove_file(&path) {
            Err(error) if error.kind() != std::io::ErrorKind::NotFound => {
                return Err(environment(
                    format!("cannot remove {}: {error}", path.display()),
                    "delete the file by hand, then run the install again",
                ));
            }
            Ok(()) | Err(_) => {}
        }
    }
    Ok(())
}

/// True when steps of the scheduled tier name the tool `key` and no other step does. A tool no
/// step names is not such a tool: a check may call it.
pub(super) fn only_scheduled(gates: &GatesFile, key: &str) -> bool {
    let names = |steps: &[Step]| steps.iter().any(|step| step.tool.as_deref() == Some(key));
    names(&gates.scheduled) && !names(&gates.fast) && !names(&gates.full)
}

/// True when steps name the tool `key` and each of them only reports.
fn only_for_reports(gates: &GatesFile, key: &str) -> bool {
    let mut steps = [&gates.fast, &gates.full, &gates.scheduled]
        .into_iter()
        .flatten()
        .filter(|step| step.tool.as_deref() == Some(key) || calls(gates, step, key))
        .peekable();
    steps.peek().is_some() && steps.all(|step| step.report_only)
}

/// Keep unassigned pins. A program or an in-process check can use them indirectly.
pub(super) fn outside_tier(gates: &GatesFile, tier: Tier, key: &str) -> bool {
    let names = |step: &Step| step.tool.as_deref() == Some(key);
    !tier
        .steps(gates)
        .iter()
        .any(|step| names(step) || calls(gates, step, key))
        && gates
            .fast
            .iter()
            .chain(&gates.full)
            .chain(&gates.scheduled)
            .any(names)
}

/// Keep possible indirect calls. The npm scripts in the TypeScript pack run
/// with the same set of tools as a pull request, which excludes scheduled-only pins.
fn calls(gates: &GatesFile, step: &Step, key: &str) -> bool {
    match &step.action {
        Action::Check(check) => check == "test-lists",
        Action::Program { program, args } => {
            let file = program.rsplit(['/', '\\']).next().unwrap_or(program);
            let name = file.strip_suffix(".exe").unwrap_or(file);
            name == key
                || matches!(
                    name,
                    "sh" | "bash" | "zsh" | "cmd" | "pwsh" | "powershell" | "env"
                )
                || (name == "npm"
                    && !only_scheduled(gates, key)
                    && args
                        .iter()
                        .any(|arg| matches!(arg.as_str(), "run" | "run-script" | "test" | "t")))
                || args.iter().any(|arg| arg == key)
                || (name == "cargo"
                    && key
                        .strip_prefix("cargo-")
                        .is_some_and(|command| args.iter().any(|arg| arg == command)))
        }
    }
}

/// A slow package build can need more time than a lint. Share this clock
/// across the registry request, download and build for one missing tool.
fn fetch_tool(root: &Path, tool: &Tool, timeout: Option<u32>) -> Result<(), HarnessError> {
    let deadline = tool_probe::setup_deadline(timeout);
    let result = install_one(root, tool, deadline).and_then(|()| deadline.check());
    if let Err(mut error) = result {
        let cleanup = remove_untrusted(root, tool);
        if let HarnessError::Environment { what, .. } = &mut error {
            *what = format!("cannot install `{}`: {what}", tool.key);
            if let Err(cause) = cleanup {
                *what = format!("{what}. Cleanup failed: {cause}");
            }
        }
        return Err(error);
    }
    Ok(())
}

/// Installs the pin of one tool when it is not there yet, and says which it was.
fn install_pin(
    root: &Path,
    tool: &Tool,
    gates: Option<&GatesFile>,
    tier: Option<Tier>,
    timeout: Option<u32>,
) -> Result<&'static str, HarnessError> {
    if trusted_for(root, tool, gates, tier)? {
        return Ok("already installed");
    }
    remove_untrusted(root, tool)?;
    fetch_tool(root, tool, timeout)?;
    verify_installed(tool, &tool_probe::installed(root, tool, gates, tier)?)?;
    write_record(root, tool)?;
    Ok("installed")
}

/// Runs the command for the main checkout. It downloads; an agent may run it, under the
/// owner's decision of 2026-11-29.
pub(super) fn run(args: &[String]) -> Result<Report, HarnessError> {
    let (args, timeout) = match args {
        [rest @ .., flag, value] if flag == "--timeout-s" => {
            let seconds = value
                .parse::<u32>()
                .ok()
                .filter(|s| (1..=crate::config::gates::MAX_TIMEOUT_S).contains(s))
                .ok_or_else(|| HarnessError::Usage(USAGE.to_owned()))?;
            (rest, Some(seconds))
        }
        _ => (args, None),
    };
    let (skip_scheduled, tier) = match args {
        [install] if install == "install" => (false, None),
        [install, flag] if install == "install" && flag == SKIP_SCHEDULED => (true, None),
        [install, flag, name] if install == "install" && flag == "--tier" => {
            let tier = Tier::parse(name).ok_or_else(|| HarnessError::Usage(USAGE.to_owned()))?;
            (false, Some(tier))
        }
        _ => return Err(HarnessError::Usage(USAGE.to_owned())),
    };
    let root = repo::main_checkout()?;
    let file = ToolsFile::load(&root)?;
    let gates = if tier.is_some() {
        // Use the same steps as local verification. Only the main checkout supplies pins.
        Some(GatesFile::load(&repo::toplevel()?)?)
    } else if skip_scheduled {
        Some(GatesFile::load(&root)?)
    } else {
        // A complete install also works before the project has valid gates.
        GatesFile::load(&root).ok()
    };
    let mut lines = Vec::new();
    let mut deferred = Vec::new();
    for tool in file.tools() {
        if let (Some(tier), Some(gates)) = (tier, &gates)
            && outside_tier(gates, tier, &tool.key)
        {
            deferred.push(format!("{} {}: deferred", tool.key, tool.version));
            continue;
        }
        if skip_scheduled
            && gates
                .as_ref()
                .is_some_and(|gates| only_scheduled(gates, &tool.key))
        {
            lines.push(format!(
                "{} {}: skipped, only the scheduled tier uses it",
                tool.key, tool.version
            ));
            continue;
        }
        let done = install_pin(&root, tool, gates.as_ref(), tier, timeout);
        let only_reports = gates
            .as_ref()
            .is_some_and(|gates| only_for_reports(gates, &tool.key));
        match done {
            Ok(state) => lines.push(format!("{} {}: {state}", tool.key, tool.version)),
            // A report must not stop the checks that need the other tools.
            Err(error) if only_reports => {
                crate::verify::cancellation::check()?;
                let error = error.to_string();
                lines.push(format!(
                    "{} {}: not installed, so its report has no result: {}",
                    tool.key,
                    tool.version,
                    error.lines().next().unwrap_or_default()
                ));
            }
            Err(error) => return Err(error),
        }
    }
    if !deferred.is_empty() {
        lines.extend(deferred);
        lines.push("For all tiers and doctor, run cargo xtask tools install.".to_owned());
    }
    Ok(Report {
        lines,
        code: ExitCode::Success,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A pull request's CI leaves out only a tool that no step of its tiers could need.
    #[test]
    fn only_a_tool_of_scheduled_steps_alone_is_scheduled() {
        let step = |tier: &str, id: &str, tool: &str| {
            format!(
                "[[{tier}]]\nid = \"{id}\"\nprogram = \"cargo\"\ntool = \"{tool}\"\n\
                 timeout_s = 9\n"
            )
        };
        let text = [
            "version = 1\n[repo]\ndefault_branch = \"main\"\n".to_owned(),
            step("fast", "a", "quick"),
            step("full", "b", "slow"),
            step("scheduled", "c", "weekly"),
            step("scheduled", "d", "slow"),
        ]
        .concat();
        let gates = GatesFile::from_toml(&text).unwrap();
        assert!(only_scheduled(&gates, "weekly"));
        for key in ["quick", "slow", "named-by-no-step"] {
            assert!(!only_scheduled(&gates, key), "{key}");
        }
    }

    #[test]
    fn an_unknown_argument_is_a_usage_error() {
        for args in [
            &["install", "--fast"][..],
            &["install", "--timeout-s"],
            &["install", "--timeout-s", "0"],
            &["install", "--timeout-s", "3601"],
            &["install", "--timeout-s", "1", "--timeout-s", "2"],
            &["install", "--tier"],
            &["install", "--tier", "debug"],
            &["install", "--tier", "fast", "--skip-scheduled"],
            &["--skip-scheduled"],
            &[],
        ] {
            let args: Vec<String> = args.iter().map(|arg| (*arg).to_owned()).collect();
            assert!(
                matches!(run(&args), Err(HarnessError::Usage(_))),
                "{args:?}"
            );
        }
    }

    fn tool() -> Tool {
        Tool {
            key: "cargo-deny".to_owned(),
            version: "0.21.0".to_owned(),
            source: "https://example.test".to_owned(),
            sha256: None,
            ci_only: false,
            install: Install::Cargo,
            version_args: vec!["--version".to_owned()],
        }
    }

    fn fixture(name: &str) -> std::path::PathBuf {
        let folder = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("target/xtask-fixtures")
            .join(name);
        std::fs::create_dir_all(&folder).unwrap();
        folder
    }

    #[test]
    fn builds_the_cargo_install_arguments() {
        let args = cargo_install_args(Path::new("/repo"), &tool());
        let tools = Path::new("/repo").join(".harness").join("tools");
        assert_eq!(
            args,
            [
                "install",
                "--locked",
                "--version",
                "0.21.0",
                "--root",
                tools.to_str().unwrap(),
                "cargo-deny"
            ]
        );
    }

    #[test]
    fn builds_the_curl_arguments() {
        let args = curl_args("https://x.test/a", Path::new("out/a.part"));
        assert_eq!(args.last().map(String::as_str), Some("https://x.test/a"));
        assert!(args.windows(2).any(|pair| pair == ["--proto", "=https"]));
        assert!(
            args.windows(2)
                .any(|pair| pair == ["--output", "out/a.part"])
        );
        assert!(args.iter().all(|arg| !arg.contains("sh -c")));
    }

    #[cfg(unix)]
    #[test]
    fn a_matching_hash_keeps_the_file() {
        let folder = fixture("a_matching_hash_keeps_the_file");
        let file = folder.join("abc.bin");
        std::fs::write(&file, b"abc").unwrap();
        let abc = "BA7816BF8F01CFEA414140DE5DAE2223B00361A396177A9CB410FF61F20015AD";
        let result = verify_download(&file, abc);
        let kept = file.exists();
        std::fs::remove_dir_all(&folder).unwrap();
        result.unwrap();
        assert!(kept);
    }

    #[cfg(unix)]
    #[test]
    fn a_mismatch_fails_the_install() {
        let folder = fixture("a_mismatch_deletes_the_file_and_exits_four");
        let file = folder.join("abc.bin");
        std::fs::write(&file, b"abc").unwrap();
        let result = verify_download(&file, &"0".repeat(64));
        let kept = file.exists();
        std::fs::remove_dir_all(&folder).unwrap();
        let error = result.unwrap_err();
        assert_eq!(error.exit_code(), ExitCode::Environment);
        assert!(!kept);
    }

    #[test]
    fn rejects_other_arguments() {
        assert!(matches!(run(&[]), Err(HarnessError::Usage(_))));
    }

    #[test]
    fn curl_refuses_non_https_redirects() {
        let args = curl_args("https://x.test/a", Path::new("a.part"));
        assert!(
            args.windows(2)
                .any(|pair| pair == ["--proto-redir", "=https"])
        );
    }

    #[test]
    fn reads_the_crate_repository_from_the_api() {
        assert_eq!(
            crate_api_url("cargo-deny"),
            "https://crates.io/api/v1/crates/cargo-deny"
        );
        let json = r#"{"crate":{"repository":"https://github.com/a/b"}}"#;
        assert_eq!(
            repository_from_json(json).as_deref(),
            Some("https://github.com/a/b")
        );
        assert_eq!(repository_from_json("{}"), None);
        assert_eq!(repository_from_json("not json"), None);
    }

    fn pinned(install: Install) -> Tool {
        Tool {
            key: "tsc".to_owned(),
            version: "5.9.3".to_owned(),
            source: "https://github.com/microsoft/TypeScript".to_owned(),
            install,
            ..tool()
        }
    }

    #[test]
    fn builds_the_npm_pypi_and_go_arguments() {
        let npm = pinned(Install::Npm {
            package: "typescript".to_owned(),
        });
        let args = npm_install_args(Path::new("/repo"), &npm, "typescript");
        let prefix = Path::new("/repo/.harness/tools/npm/tsc");
        assert!(
            args.windows(2)
                .any(|pair| pair[0] == "--prefix" && pair[1] == prefix.to_str().unwrap())
        );
        assert!(args.contains(&"--ignore-scripts".to_owned()));
        assert_eq!(args.last().map(String::as_str), Some("typescript@5.9.3"));
        let pypi = pypi_install_args(&pinned(Install::Cargo), "ruff");
        assert_eq!(pypi.last().map(String::as_str), Some("ruff==5.9.3"));
        assert!(pypi.contains(&"--force".to_owned()));
        let go = go_install_args(&pinned(Install::Cargo), "gotest.tools/gotestsum");
        assert_eq!(go, ["install", "gotest.tools/gotestsum@v5.9.3"]);
    }

    #[test]
    fn reads_the_npm_and_pypi_repositories() {
        let npm = r#"{"repository":{"type":"git","url":"git+https://github.com/microsoft/TypeScript.git"}}"#;
        assert_eq!(
            npm_repository(npm),
            ["https://github.com/microsoft/TypeScript.git"]
        );
        assert_eq!(
            npm_repository(r#"{"repository":"github:prettier/prettier"}"#),
            ["https://github.com/prettier/prettier"]
        );
        assert_eq!(npm_repository("{}"), Vec::<String>::new());
        let pypi = r#"{"info":{"home_page":null,"project_urls":{"Source":"https://github.com/astral-sh/ruff","Docs":"https://docs.astral.sh/ruff"}}}"#;
        let found = pypi_repositories(pypi);
        assert!(
            found.contains(&"https://github.com/astral-sh/ruff".to_owned()),
            "{found:?}"
        );
        let tsc = pinned(Install::Npm {
            package: "typescript".to_owned(),
        });
        check_registry_source(&tsc, &npm_repository(npm)).unwrap();
        let error = check_registry_source(&tsc, &["https://github.com/evil/ts".to_owned()]);
        assert_eq!(error.unwrap_err().exit_code(), ExitCode::Environment);
        assert!(check_registry_source(&tsc, &[]).is_err());
    }

    #[test]
    fn same_repository_ignores_url_spelling() {
        assert!(same_repository(
            "https://github.com/A/b.git/",
            "https://github.com/a/b"
        ));
        assert!(same_repository(
            "https://github.com/a/b/",
            "https://github.com/a/b.git"
        ));
        assert!(!same_repository(
            "https://github.com/a/b",
            "https://github.com/a/c"
        ));
    }

    #[test]
    fn a_source_mismatch_exits_four() {
        let json = r#"{"crate":{"repository":"https://github.com/evil/cargo-deny"}}"#;
        let error = check_crate_source(&tool(), "https://example.test", json).unwrap_err();
        assert_eq!(error.exit_code(), ExitCode::Environment);
        let ok = r#"{"crate":{"repository":"https://example.test/"}}"#;
        check_crate_source(&tool(), "https://example.test", ok).unwrap();
        let missing = check_crate_source(&tool(), "https://example.test", "{}");
        assert!(missing.is_err());
    }

    #[test]
    fn an_installed_version_must_match_the_pin() {
        let pin = tool();
        verify_installed(&pin, &Installed::Version("0.21.0".to_owned())).unwrap();
        for found in [
            Installed::Version("0.20.0".to_owned()),
            Installed::Unreadable,
            Installed::Absent,
        ] {
            let error = verify_installed(&pin, &found).unwrap_err();
            assert_eq!(error.exit_code(), ExitCode::Environment);
        }
    }

    /// A copy that only reports the pinned version is not trusted: it may be a planted file.
    #[test]
    fn a_binary_without_its_record_is_not_installed() {
        let root = fixture("a_binary_without_its_record_is_not_installed");
        let pin = tool();
        std::fs::create_dir_all(bin_folder(&root)).unwrap();
        std::fs::write(binary_path(&root, &pin.key), b"planted").unwrap();
        let without = trusted_install(&root, &pin).unwrap();
        std::fs::create_dir_all(record_path(&root, &pin.key).parent().unwrap()).unwrap();
        std::fs::write(record_path(&root, &pin.key), "0".repeat(64)).unwrap();
        let other = trusted_install(&root, &pin).unwrap();
        std::fs::remove_dir_all(&root).unwrap();
        assert!(!without);
        assert!(!other);
    }

    /// The record holds the SHA-256 of the copy that install wrote, so a later run trusts it.
    #[cfg(unix)]
    #[test]
    fn a_recorded_binary_at_the_pin_is_installed() {
        let root = fixture("a_recorded_binary_at_the_pin_is_installed");
        let pin = tool();
        std::fs::create_dir_all(bin_folder(&root)).unwrap();
        let program = binary_path(&root, &pin.key);
        std::fs::write(&program, "#!/bin/sh\necho 'cargo-deny 0.21.0'\n").unwrap();
        make_executable(&program).unwrap();
        write_record(&root, &pin).unwrap();
        let trusted = trusted_install(&root, &pin).unwrap();
        std::fs::write(&program, "#!/bin/sh\necho 'cargo-deny 0.21.0 '\n").unwrap();
        let changed = trusted_install(&root, &pin).unwrap();
        std::fs::remove_dir_all(&root).unwrap();
        assert!(trusted);
        assert!(!changed);
    }

    #[test]
    fn a_failed_download_removes_the_part_file() {
        let folder = fixture("a_failed_download_removes_the_part_file");
        let part = folder.join("x.part");
        std::fs::write(&part, b"half").unwrap();
        let failed: Result<(), HarnessError> = Err(environment("curl failed".to_owned(), "retry"));
        let result = remove_part_on_error(&part, failed);
        let kept = part.exists();
        std::fs::remove_dir_all(&folder).unwrap();
        assert!(result.is_err());
        assert!(!kept);
    }
}
