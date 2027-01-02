//! The CI workflows, from `[ci]`, `[forge]` and `[workspace]` of `harness/project.toml`.
//! They hold no gate logic: they install the toolchain, the runner and the packs' tools, then
//! call `verify` (harness.md). Every action is pinned by full SHA (SEC-09), the
//! job token reaches only gh setup, verification and issue reporting. Caches are left to the
//! project. Whole files: YAML has no managed block here.

use super::{Inputs, Output};
use crate::config::gates::GatesFile;
use crate::config::project::{Ci, CiJob, Project, pins};

const CHECKOUT: &str = "actions/checkout@3d3c42e5aac5ba805825da76410c181273ba90b1 # v7.0.1";
const TOOLCHAIN: &str = "dtolnay/rust-toolchain@df2a88e9fe4098bad09cb42c3dec7187f15861fc # master";
pub(super) const GH: &str =
    "sersoft-gmbh/setup-gh-cli-action@3cb41a4434ca35de4d1c16e00dc7e16d38409494 # v3.0.0";
const UPLOAD: &str = "actions/upload-artifact@cf430e030ddbb5b0abf93d22962f4752f3646cd9 # v7.0.2";
const RESTORE: &str = "actions/cache/restore@55cc8345863c7cc4c66a329aec7e433d2d1c52a9 # v6.1.0";
const SAVE: &str = "actions/cache/save@55cc8345863c7cc4c66a329aec7e433d2d1c52a9 # v6.1.0";

/// The path of the workflow for pushes and pull requests.
pub(crate) const CI: &str = ".github/workflows/ci.yml";
/// The path of the workflow for scheduled runs.
pub(crate) const SCHEDULED: &str = ".github/workflows/scheduled.yml";

/// `ci.yml` and `scheduled.yml` when `[ci] schedule`
/// has a line.
#[must_use]
pub fn render(inputs: &Inputs<'_>) -> Vec<Output> {
    let mut out = vec![Output {
        path: CI.to_owned(),
        text: ci(inputs),
        whole: true,
    }];
    if !inputs.project.ci.schedule.is_empty() {
        out.push(Output {
            path: SCHEDULED.to_owned(),
            text: scheduled(inputs),
            whole: true,
        });
    }
    out
}

/// `[project] runner_version` without a leading `v`, or empty.
fn pinned_version(project: &Project) -> &str {
    project
        .project
        .runner_version
        .as_deref()
        .map_or("", |version| version.trim().trim_start_matches('v'))
}

/// `[harness] runner_rev`: `None` when empty, else `Ok` with a full SHA-1 or SHA-256 commit ID
/// (40 or 64 lowercase hex digits), else `Err` with the value.
pub(crate) fn runner_rev(project: &Project) -> Option<Result<&str, &str>> {
    let rev = project.harness.runner_rev.trim();
    if rev.is_empty() {
        return None;
    }
    Some(if pins::is_commit(rev) {
        Ok(rev)
    } else {
        Err(rev)
    })
}

fn is_installed_runner(project: &Project) -> bool {
    project.harness.dir().is_empty() && project.project.runner == "harness"
}

#[derive(Clone, Copy)]
enum TemplateUse {
    Full,
    Tools,
}

/// Use the setup limit for the full pinned install, including the clone.
/// Keep the command itself usable in a recovery message.
fn install_step(project: &Project, usage: TemplateUse) -> String {
    let line = install_for(project, usage);
    if project.ci.install_harness.trim().is_empty()
        && is_installed_runner(project)
        && matches!(runner_rev(project), Some(Ok(_)))
        && !project.harness.template_repo.trim().is_empty()
    {
        let minutes = crate::config::gates::SETUP_LIMIT_S.div_ceil(60);
        return format!("{line}\n        timeout-minutes: {minutes}");
    }
    line
}

/// Keep each clone argument in one shell word. Actions evaluates expressions
/// before the shell starts. A plain YAML value cannot contain a comment or map.
fn quote_clone_argument(value: &str) -> Option<String> {
    if value.starts_with('-')
        || value.ends_with(':')
        || value.contains("${{")
        || value.contains(": ")
        || value.contains(" #")
        || value.chars().any(pins::breaks_line)
    {
        return None;
    }
    if value
        .bytes()
        .all(|byte| byte.is_ascii_alphanumeric() || b"/:_.@+-".contains(&byte))
    {
        return Some(value.to_owned());
    }
    Some(format!("'{}'", value.replace('\'', "'\\''")))
}

const INVALID_CLONE: &str = "echo 'check the literal `template_repo` and `runner_version` in `harness/project.toml`' >&2 && exit 1";

/// The shell line that installs the runner (S13): `[ci] install_harness` when set, else the
/// runner of `[harness] template_repo` at the commit `[harness] runner_rev`, else at the tag
/// `v<[project] runner_version>`, which the template repo could move. Without a repo and a
/// pin, or with a `runner_rev` that is no full commit ID, a line that fails with the fix, so
/// CI never installs an unpinned runner.
#[must_use]
pub fn install_line(project: &Project) -> String {
    install_for(project, TemplateUse::Tools)
}

fn install_for(project: &Project, usage: TemplateUse) -> String {
    if !project.ci.install_harness.trim().is_empty() {
        if project.ci.require_runner_binary {
            return "printf '%s%s\\n' 'runner-install:' ' required binary conflicts with a custom install' \
                'help:' ' clear `install_harness` when `require_runner_binary` is true' >&2 && exit 1"
                .to_owned();
        }
        return project.ci.install_harness.clone();
    }
    let Some(repository) = quote_clone_argument(project.harness.template_repo.trim()) else {
        return INVALID_CLONE.to_owned();
    };
    let repo = repository.as_str();
    if project.ci.require_runner_binary
        || !project.ci.runner_fingerprint.is_empty()
        || !project.ci.runner_archive.is_empty()
    {
        return install_image(project, repo, usage);
    }
    let version = pinned_version(project);
    match runner_rev(project) {
        Some(Err(_)) => "echo \"[harness] runner_rev in harness/project.toml must be \
                         a full commit ID of 40 or 64 hex digits\" >&2 && exit 1"
            .to_owned(),
        Some(Ok(rev)) if !repo.is_empty() && is_installed_runner(project) => {
            // A pre-profile revision still supports the original install.
            let private = install_privately(BUILD);
            install_pinned(
                repo,
                rev,
                &format!(
                    "if test -f ci-install.sh; then {private}; else cargo install --locked --path .; fi"
                ),
            )
        }
        Some(Ok(rev)) if !repo.is_empty() => install_from(&clone_revision(repo, rev)),
        _ if repo.is_empty() || version.is_empty() => {
            "echo \"set [harness] template_repo and [project] runner_version in \
             harness/project.toml, or [ci] install_harness\" >&2 && exit 1"
                .to_owned()
        }
        _ => match quote_clone_argument(version) {
            Some(tag) => install_from(&format!(
                "git clone --quiet --depth 1 --branch v{tag} {repo} {RUNNER_DIR}"
            )),
            None => INVALID_CLONE.to_owned(),
        },
    }
}

/// The folder of the clone that [`install_line`] builds the runner from.
const RUNNER_DIR: &str = "\"$RUNNER_TEMP/harness-runner\"";

/// `clone`, then the install from its folder. Cargo's own `--git` cannot read a repo with
/// SHA-256 object IDs, which the template repo has. The build runs inside the clone, so the
/// toolchain file and cargo settings of the project do not apply to it.
fn install_from(clone: &str) -> String {
    format!("{clone} && (cd {RUNNER_DIR}/runner && cargo install --locked --path .)")
}

/// Run the install from the checked commit. The installer and the profile it
/// selects must come from the same revision, including on an image miss.
fn install_pinned(repository: &str, revision: &str, install: &str) -> String {
    let clone = clone_revision(repository, revision);
    let run = in_checkout(revision, install);
    format!("{clone} && {run}")
}

fn in_checkout(revision: &str, install: &str) -> String {
    format!("(cd {RUNNER_DIR}/runner && test \"$(git rev-parse HEAD)\" = {revision} && {install})")
}

const BUILD: &str = "sh ./ci-install.sh \"$root\"";

/// A stable build path lets isolated workers reuse compiler cache entries.
/// Claim a fresh folder. Never use a previous job's files, even on a retry.
const CLAIM: &str = "root=\"${RUNNER_TEMP:?}/harness-install\" && \
    { mkdir -m 700 \"$root\" 2>/dev/null || root=$(mktemp -d \"$RUNNER_TEMP/runner.XXXXXXXX\"); }";
const PUBLISH: &str =
    "test -x \"$root/bin/harness\" && printf '%s\\n' \"$root/bin\" >> \"$GITHUB_PATH\"";

fn install_privately(command: &str) -> String {
    format!("{CLAIM} && {command} && {PUBLISH}")
}

/// Only installed runners can use a verified copy.
fn image_arguments<'a>(
    project: &'a Project,
    repository: &str,
) -> Result<(&'a str, String), &'static str> {
    // Split each line after the colon so YAML cannot read it as a mapping.
    const ERROR: &str = "printf '%s%s\\n' 'runner-pin:' ' invalid installed runner settings' \
        'help:' ' set `runner_fingerprint` to a lowercase SHA-256 digest and supply `template_repo` \
        and a full `runner_rev` for an installed `harness`' >&2 && exit 1";
    const ARCHIVE_ERROR: &str = "printf '%s%s\\n' 'runner-archive:' ' invalid `runner_archive`' \
        'help:' ' use `file:SHA256`, `release:SHA256` or `github:SHA256` with a lowercase digest' >&2 && exit 1";
    let Some(Ok(revision)) = runner_rev(project) else {
        return Err(ERROR);
    };
    let pin = &project.ci.runner_fingerprint;
    if repository.is_empty() || !is_installed_runner(project) || !pins::is_digest(pin) {
        return Err(ERROR);
    }
    let archive = match project.ci.runner_archive.as_str() {
        "" => String::new(),
        value if pins::archive(value).is_some() => format!(" {value}"),
        _ => return Err(ARCHIVE_ERROR),
    };
    Ok((revision, format!("{revision} {pin} \"$root\"{archive}")))
}

fn fallback(prefix: &str) -> String {
    format!(
        "if test -f ci-install.sh; then {prefix}{BUILD}; else \
         CARGO_TARGET_DIR=\"$root/target\" CARGO_BUILD_BUILD_DIR=\"$root/build\" \
         {prefix}cargo install --locked --path . --bin harness --root \"$root\"; fi"
    )
}

fn install_image(project: &Project, repository: &str, usage: TemplateUse) -> String {
    let (revision, arguments) = match image_arguments(project, repository) {
        Ok(valid) => valid,
        Err(error) => return error.to_owned(),
    };
    if project.ci.require_runner_binary {
        return install_binary(repository, revision, &arguments, usage);
    }
    let verify = format!("python3 -I -B ../tools/ci_runner.py {arguments}");
    let restore = format!("({verify} || {})", fallback(""));
    install_pinned(repository, revision, &install_privately(&restore))
}

/// Only routine jobs can use the tools snapshot. Upgrades need a Git checkout.
/// Use the reviewed commit even when the mirror has advanced.
fn install_binary(template: &str, revision: &str, arguments: &str, usage: TemplateUse) -> String {
    let clone = clone_revision("--no-local --no-checkout \"$repository\"", revision);
    let checkout =
        format!("{clone} && test \"$(git -C {RUNNER_DIR} rev-parse HEAD)\" = {revision}");
    let prepare = match usage {
        TemplateUse::Full => checkout,
        TemplateUse::Tools => format!(
            "case \"${{HARNESS_TEMPLATE_TOOLS_ONLY:-}}\" in \
             ''|0) {checkout} ;; \
             1) test -n \"${{HARNESS_TEMPLATE_MIRROR:-}}\" && \
             directory=\"${{RUNNER_TEMP:?}}/harness-runner\" && mkdir -m 700 \"$directory\" && \
             test \"$(git --no-replace-objects --git-dir=\"$repository\" rev-parse --verify '{revision}^{{commit}}')\" = {revision} && \
             GIT_INDEX_FILE=\"$directory/index\" git --no-replace-objects --git-dir=\"$repository\" \
             --work-tree=\"$directory\" restore --source={revision} --worktree -- tools && \
             printf '%s\\n' 'restored pinned tools without a clone' || \
             {{ printf '%s%s\\n' 'runner-tools:' ' cannot restore pinned tools' \
             'help:' ' check the bare mirror, revision and fresh job folder' >&2 && exit 1; }} ;; \
             *) printf '%s%s\\n' 'runner-tools-mode:' ' invalid tools mode' \
             'help:' ' set HARNESS_TEMPLATE_TOOLS_ONLY to 0 or 1' >&2 && exit 1 ;; esac"
        ),
    };
    let install = install_privately(&format!("python3 -I -B tools/ci_runner.py {arguments}"));
    format!(
        "repository={template} && case \"${{HARNESS_TEMPLATE_MIRROR:-}}\" in \
         '') ;; /*) repository=\"$HARNESS_TEMPLATE_MIRROR\" ;; \
         *) printf '%s%s\\n' 'runner-mirror:' ' invalid mirror path' \
         'help:' ' use an absolute path for HARNESS_TEMPLATE_MIRROR' >&2 && exit 1 ;; \
         esac && {prepare} && (cd {RUNNER_DIR} && {install})"
    )
}

fn clone_revision(repo: &str, rev: &str) -> String {
    format!(
        "git clone --quiet {repo} {RUNNER_DIR} && \
         git -C {RUNNER_DIR} checkout --quiet --detach {rev}"
    )
}

/// The lines that put the pinned template in `$RUNNER_TEMP/harness-template`: a clone of the
/// commit `runner_rev`, else of the tag `v<version>`.
fn clone_template(project: &Project, repo: &str, version: &str) -> String {
    let dir = "\"$RUNNER_TEMP/harness-template\"";
    let Some(repository) = quote_clone_argument(repo) else {
        return format!("      - run: {INVALID_CLONE}\n");
    };
    match runner_rev(project) {
        Some(Ok(rev)) => format!(
            "      - run: git clone --quiet {repository} {dir}\n\
             \x20     - run: git -C {dir} checkout --quiet --detach {rev}\n"
        ),
        Some(Err(_)) | None => match quote_clone_argument(version) {
            Some(tag) => format!(
                "      - run: git clone --quiet --depth 1 --branch v{tag} {repository} {dir}\n"
            ),
            None => format!("      - run: {INVALID_CLONE}\n"),
        },
    }
}

pub(super) fn runs_on(inputs: &Inputs<'_>) -> String {
    format!("[{}]", inputs.project.forge.ci_runner.join(", "))
}

/// Keep the existing workflow text unless the project selects a result worker.
fn required_runs_on(inputs: &Inputs<'_>) -> String {
    let Some(labels) = &inputs.project.forge.required_runner else {
        return runs_on(inputs);
    };
    let quoted = labels
        .iter()
        .map(|label| format!("'{}'", label.replace('\'', "''")))
        .collect::<Vec<_>>();
    format!("[{}]", quoted.join(", "))
}

#[derive(Clone, Copy)]
enum Tools {
    /// Those of `[[fast]]` and `[[full]]`.
    Checks,
    Scheduled,
}

impl Tools {
    fn command(self) -> &'static str {
        match self {
            Self::Checks => "tools install --skip-scheduled",
            Self::Scheduled => "tools install",
        }
    }
}

/// Scheduled checks need Cargo for the link checker. Upgrade checks only need the runner.
fn needs_rust(project: &Project, install: Option<Tools>) -> bool {
    match install {
        None => false,
        Some(Tools::Scheduled) => true,
        Some(Tools::Checks) => {
            !project.ci.rust_components.is_empty()
                || project.all_packs().iter().any(|pack| pack == "rust")
        }
    }
}

fn toolchain(project: &Project, install: Option<Tools>) -> String {
    let ci = &project.ci;
    let components = &ci.rust_components;
    if ci.require_runner_binary && !needs_rust(project, install) {
        return String::new();
    }
    let mut step = format!(
        "      - uses: {TOOLCHAIN}\n        with:\n          toolchain: \"{}\"\n",
        ci.rust_toolchain,
    );
    if install.is_some() && !components.is_empty() {
        step += "          components: ";
        step += &components.join(", ");
        step += "\n";
    }
    step
}

/// Charge the fallback for the time already spent on the checkout, restore
/// and Rust setup. A zero timeout disables the limit, so reject it first.
fn timed_build(revision: &str) -> String {
    let seconds = crate::config::gates::SETUP_LIMIT_S;
    let build = fallback("timeout -k 1 \"$left\" ");
    let command = format!(
        "left=$(python3 -I -B -c 'import sys,time; print(int(float(sys.argv[1]) + {seconds} - time.monotonic()))' \"$HARNESS_STARTED\") && \
         {{ test \"$left\" -gt 0 && test \"$left\" -le {seconds} || \
         {{ printf '%s%s\\n' 'runner-timeout:' ' no install time left' 'help:' ' check setup times' >&2 && exit 1; }}; }} && \
         {build}"
    );
    in_checkout(revision, &install_privately(&command))
}

/// Keep the default setup on a custom install or an invalid pin. The normal
/// installer reports configuration errors.
fn restore_first(project: &Project, install: Option<Tools>) -> Option<String> {
    let ci = &project.ci;
    if !ci.rust_on_runner_miss
        || ci.require_runner_binary
        || !ci.install_harness.trim().is_empty()
        || needs_rust(project, install)
    {
        return None;
    }
    let repository = quote_clone_argument(project.harness.template_repo.trim())?;
    let (revision, arguments) = image_arguments(project, &repository).ok()?;
    // Reserve the stable build path for Cargo, even if a failed restore leaves files.
    let probe = format!(
        "root=$(mktemp -d \"$RUNNER_TEMP/image.XXXXXXXX\") && \
         if python3 -I -B ../tools/ci_runner.py {arguments}; then \
         {PUBLISH} && printf '%s\\n' restored=true >> \"$GITHUB_OUTPUT\"; else \
         printf '%s\\n' restored=false \"started=$started\" >> \"$GITHUB_OUTPUT\"; fi"
    );
    let start = "started=$(python3 -I -B -c 'import time; print(time.monotonic())')";
    let restore = install_pinned(&repository, revision, &probe);
    let build = timed_build(revision);
    let minutes = crate::config::gates::SETUP_LIMIT_S.div_ceil(60);
    let rust = toolchain(project, install);
    let condition = "if: steps.runner.outputs.restored != 'true'";
    Some(format!(
        "      - id: runner\n        run: {start} && {restore}\n        timeout-minutes: {minutes}\n\
         {rust}        {condition}\n        timeout-minutes: {minutes}\n\
         \x20     - {condition}\n        run: {build}\n        timeout-minutes: {minutes}\n\
         \x20       env:\n          HARNESS_STARTED: ${{{{ steps.runner.outputs.started }}}}\n"
    ))
}

/// The setup steps of a job, up to and including its tool install, with the build cache of the
/// job `cache`, or none.
fn setup(inputs: &Inputs<'_>, token: &str, install: Tools, cache: Option<&str>) -> String {
    let project = inputs.project;
    let ci = &project.ci;
    let runner = &project.project.runner;
    let gh = format!(
        "      - uses: {GH}\n        with:\n          version: \"{}\"\n          github-token: {token}\n",
        ci.gh_version,
    );
    let mut text = format!(
        "      - uses: {CHECKOUT}\n        with:\n          fetch-depth: 0\n          persist-credentials: false\n"
    );
    text += &build_cache(ci, cache);
    if let Some(steps) = restore_first(project, Some(install)) {
        text += &gh;
        text += &steps;
    } else {
        text += &toolchain(project, Some(install));
        text += &gh;
        text += "      - run: ";
        text += &install_step(project, TemplateUse::Tools);
        text += "\n";
    }
    // Older projects can set up each tier on its own. The one job needs all of it, once.
    let own: [&[String]; 2] = match install {
        Tools::Checks => [&ci.setup_fast, &ci.setup_full],
        Tools::Scheduled => [&[], &[]],
    };
    let mut commands: Vec<&String> = Vec::new();
    for command in ci.setup.iter().chain(own.into_iter().flatten()) {
        if !commands.contains(&command) {
            commands.push(command);
        }
    }
    for command in commands {
        // A quoted scalar keeps colons, comments and line breaks inside one shell step.
        text += "      - run: ";
        text += &serde_json::Value::String(command.clone()).to_string();
        text += "\n";
    }
    let tools = install.command();
    format!("{text}      - run: {runner} {tools}\n")
}

/// The restore step of a verification job (R-328) and its key: `[ci] cache_paths` under a
/// key of the job, the OS, the contents of `[ci] cache_key_files` and the commit. A run
/// restores the newest entry with the same files. Only a push to the default branch saves
/// ([`build_cache_save`]), so a pull request cannot change what later runs restore (section
/// 12.3). A value that could change the workflow text gives a failing step instead.
fn build_cache(ci: &Ci, cache: Option<&str>) -> String {
    match cache_parts(ci, cache) {
        None => String::new(),
        Some(Err(())) => "      - run: printf '%s%s\\n' 'build-cache:' ' invalid `cache_paths` or `cache_key_files`' >&2 && exit 1\n".to_owned(),
        Some(Ok((paths, prefix))) => match cache_inputs(ci) {
            Err(()) => "      - run: printf '%s%s\\n' 'build-cache:' ' invalid `cache_when_changed`' >&2 && exit 1\n".to_owned(),
            Ok(inputs) => format!(
                "{}      - {}uses: {RESTORE}\n        with:\n          path: |\n{paths}          key: \"{prefix}${{{{ github.sha }}}}\"\n          restore-keys: |\n            {prefix}\n",
                inputs.as_ref().map_or("", |(step, _)| step.as_str()),
                inputs.as_ref().map_or("", |(_, condition)| condition.as_str()),
            ),
        },
    }
}

/// The step that tells whether a pull request changes a `[ci] cache_when_changed` path, and
/// the condition of the restore step on it (R-332). `None` when the key is empty, and `Err`
/// for a value that could change the workflow text. A pull request checkout is a merge commit
/// whose first parent is the base tip, so `git diff HEAD^1 HEAD` is the change. Any other
/// event, or a checkout that is no merge commit, restores.
fn cache_inputs(ci: &Ci) -> Result<Option<(String, String)>, ()> {
    if ci.cache_when_changed.is_empty() {
        return Ok(None);
    }
    if !ci.cache_when_changed.iter().all(|glob| plain_path(glob)) {
        return Err(());
    }
    let specs: Vec<String> = ci
        .cache_when_changed
        .iter()
        .map(|glob| format!("':(glob){glob}'"))
        .collect();
    let step = format!(
        "      - id: build-inputs\n        run: if case \"$GITHUB_EVENT_NAME\" in pull_request*) true;; *) false;; esac \
         && git rev-parse --verify --quiet HEAD^2 >/dev/null \
         && git diff --quiet HEAD^1 HEAD -- {}; \
         then echo changed=false >> \"$GITHUB_OUTPUT\"; else echo changed=true >> \"$GITHUB_OUTPUT\"; fi\n",
        specs.join(" ")
    );
    Ok(Some((
        step,
        "if: steps.build-inputs.outputs.changed == 'true'\n        ".to_owned(),
    )))
}

/// Letters, digits and `._-/*` only: no quote, colon, brace, space or line break can reach
/// the workflow text. A path stays inside the checkout: no leading `/`, no `..`.
fn plain_path(value: &str) -> bool {
    !value.is_empty()
        && !value.starts_with(['-', '/'])
        && !value.split('/').any(|part| part == "..")
        && value
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-' | '/' | '*'))
}

/// The save step of a verification job: after a passing run of a push to the default
/// branch, the only push event the workflow has.
fn build_cache_save(ci: &Ci, cache: Option<&str>) -> String {
    match cache_parts(ci, cache) {
        Some(Ok((paths, prefix))) => format!(
            "      - if: github.event_name == 'push'\n        uses: {SAVE}\n        with:\n          path: |\n{paths}          key: \"{prefix}${{{{ github.sha }}}}\"\n"
        ),
        None | Some(Err(())) => String::new(),
    }
}

/// The path lines and key prefix of the cache, `None` when the job has none, and `Err` for a
/// value that is empty or could change the workflow text.
fn cache_parts(ci: &Ci, cache: Option<&str>) -> Option<Result<(String, String), ()>> {
    let tier = cache?;
    if ci.cache_paths.is_empty() {
        return None;
    }
    let plain = |value: &String| plain_path(value);
    if ci.cache_key_files.is_empty()
        || !ci.cache_paths.iter().all(plain)
        || !ci.cache_key_files.iter().all(plain)
    {
        return Some(Err(()));
    }
    let files: Vec<String> = ci
        .cache_key_files
        .iter()
        .map(|f| format!("'{f}'"))
        .collect();
    let prefix = format!(
        "build-{tier}-${{{{ runner.os }}}}-${{{{ hashFiles({}) }}}}-",
        files.join(", ")
    );
    let mut paths = String::new();
    for path in &ci.cache_paths {
        paths.push_str("            ");
        paths.push_str(path);
        paths.push('\n');
    }
    Some(Ok((paths, prefix)))
}

// A submitted comment cannot change the owner's decision. Unknown states run CI.
const COMMENT: &str = "github.event_name == 'pull_request_review' && github.event.action == 'submitted' && github.event.review.state == 'commented'";

/// A skipped job can satisfy a required status. Keep comment names and
/// concurrency groups separate, including the job that combines both tiers.
fn comment_suffix() -> String {
    format!("${{{{ {COMMENT} && ' (comment)' || '' }}}}")
}

/// `condition` is when the job runs, such as `always()` for one that must also run after a failed
/// job.
fn job_header(inputs: &Inputs<'_>, id: &str, condition: Option<&str>) -> String {
    let no_comment = format!("!({COMMENT})");
    let (suffix, own) = if runs_on_reviews(inputs) {
        (comment_suffix(), Some(no_comment.as_str()))
    } else {
        (String::new(), None)
    };
    let all: Vec<&str> = condition.into_iter().chain(own).collect();
    let when = if all.is_empty() {
        String::new()
    } else {
        format!("    if: ${{{{ {} }}}}\n", all.join(" && "))
    };
    format!("  {id}:\n    name: {id}{suffix}\n{when}")
}

/// True when a review starts CI. Each start repeats all checks and stops a run that is on its way,
/// so without `[ci] rerun_on_review` it happens only where an approval can pass a failed check:
/// a `[[deny_content]]` rule, or a row for unapproved changes that the project made a gate.
fn runs_on_reviews(inputs: &Inputs<'_>) -> bool {
    use crate::checks::protected_diff::{QM_CORE, QM_UNAPPROVED};
    use crate::config::quality::{QualityFile, Stage};
    inputs.project.ci.rerun_on_review.unwrap_or_else(|| {
        let gates = |file: QualityFile| {
            file.rows.iter().any(|row| {
                [QM_UNAPPROVED, QM_CORE].contains(&row.qm.as_str()) && row.stage == Stage::Gate
            })
        };
        !inputs.policy.deny_content.is_empty() || QualityFile::load(inputs.root).is_ok_and(gates)
    })
}

/// The rows of `[[ci.jobs]]` without the steps that the gates file does not have, such as one that
/// an upgrade took out. A job that asks for such a step fails each pull request. A gates file that
/// cannot be read keeps all rows; `verify` says what is wrong with it.
fn jobs_of(root: &std::path::Path, project: &Project) -> Vec<CiJob> {
    let mut jobs = project.ci.jobs.clone();
    if !jobs.is_empty()
        && let Ok(gates) = GatesFile::load(root)
    {
        let find = |id: &String| {
            gates
                .fast
                .iter()
                .chain(&gates.full)
                .find(|step| step.id == *id)
        };
        for job in &mut jobs {
            job.steps.retain(|id| find(id).is_some());
            // `verify --shard` refuses a run in which no step can be split.
            let splits = |id| find(id).is_some_and(|step| !step.shard_args.is_empty());
            if !job.steps.iter().any(splits) {
                job.shards = 1;
            }
        }
        jobs.retain(|job| !job.steps.is_empty());
    }
    jobs
}

/// Says which steps of `[[ci.jobs]]` no job runs, because the gates file does not have them.
pub(super) fn lost_steps(root: &std::path::Path, project: &Project) -> Option<String> {
    let kept = jobs_of(root, project);
    let kept: Vec<&String> = kept.iter().flat_map(|job| &job.steps).collect();
    let named = project.ci.jobs.iter().flat_map(|job| &job.steps);
    let lost: Vec<&str> = named
        .filter(|step| !kept.contains(step))
        .map(String::as_str)
        .collect();
    (!lost.is_empty()).then(|| {
        format!(
            "[[ci.jobs]] in harness/project.toml names {}, and harness/gates.toml has no such \
             check for a pull request, so no job runs it; remove the name",
            lost.join(", ")
        )
    })
}

/// One verification job: `id` names it, `cache` its build cache key and `verify` the arguments
/// after `verify`. Only a job that `saves` writes the build cache, so the shards of one
/// `[[ci.jobs]]` row do not race for one key.
struct VerifyJob<'a> {
    id: String,
    cache: &'a str,
    verify: String,
    saves: bool,
}

/// The minutes of a verification job: the time of the run, and an hour for the setup.
fn job_minutes(project: &Project) -> u32 {
    project.run_limit_s().div_ceil(60) + 60
}

fn job(inputs: &Inputs<'_>, spec: &VerifyJob<'_>) -> String {
    let runner = &inputs.project.project.runner;
    let cache = Some(spec.cache);
    let save = if spec.saves {
        build_cache_save(&inputs.project.ci, cache)
    } else {
        String::new()
    };
    format!(
        "{}    runs-on: {}\n    timeout-minutes: {}\n    permissions:\n      contents: read\n      pull-requests: read\n    steps:\n{}\
         \x20     - run: {runner} verify {}\n        env:\n          GH_TOKEN: ${{{{ github.token }}}}\n\
         {save}{}\n",
        job_header(inputs, &spec.id, None),
        runs_on(inputs),
        job_minutes(inputs.project),
        setup(inputs, "${{ github.token }}", Tools::Checks, cache),
        spec.verify,
        upload_logs("failure()", &spec.id),
    )
}

/// The step that uploads the run folders of the job `id` when `condition` holds.
fn upload_logs(condition: &str, id: &str) -> String {
    format!(
        "      - if: {condition}\n        uses: {UPLOAD}\n        with:\n          name: verify-logs-{id}\n          path: .artifacts/verify/\n          if-no-files-found: ignore\n          retention-days: 7\n"
    )
}

/// The verification jobs. Without `[[ci.jobs]]` it is one job, and it has the name `required` that
/// branch rules ask for. Else a first job does all but the steps of the rows, and each row and
/// shard has a job (R-331), so every step runs in exactly one of them.
fn verify_jobs<'a>(rows: &'a [CiJob], required: &'a str) -> Vec<VerifyJob<'a>> {
    let mut all = "--ci".to_owned();
    for step in rows.iter().flat_map(|job| &job.steps) {
        all += " --skip ";
        all += step;
    }
    let free = |name: &&str| *name != required && rows.iter().all(|row| row.id != *name);
    let first = if rows.is_empty() {
        required
    } else {
        let names = ["check", "all-checks", "harness-check"];
        names.into_iter().find(free).unwrap_or("harness-verify")
    };
    let mut jobs = vec![VerifyJob {
        id: first.to_owned(),
        cache: if rows.is_empty() { "check" } else { first },
        verify: all,
        saves: true,
    }];
    for row in rows {
        let mut verify = "--ci".to_owned();
        for step in &row.steps {
            verify += " --step ";
            verify += step;
        }
        for shard in 1..=row.shards {
            let (id, verify) = if row.shards > 1 {
                (
                    format!("{}-{shard}", row.id),
                    format!("{verify} --shard {shard}/{}", row.shards),
                )
            } else {
                (row.id.clone(), verify.clone())
            };
            jobs.push(VerifyJob {
                id,
                cache: &row.id,
                verify,
                saves: shard == 1,
            });
        }
    }
    jobs
}

/// The job that needs all `specs`. A single job needs none.
fn aggregator(inputs: &Inputs<'_>, specs: &[VerifyJob<'_>]) -> String {
    if specs.len() < 2 {
        return String::new();
    }
    let needs: Vec<&str> = specs.iter().map(|spec| spec.id.as_str()).collect();
    let results = vec!["success"; needs.len()].join(" ");
    format!(
        "{}    needs: [{}]\n    runs-on: {}\n    timeout-minutes: 5\n    steps:\n\
         \x20     - run: test \"$RESULTS\" = \"{results}\"\n        env:\n          RESULTS: ${{{{ join(needs.*.result, ' ') }}}}\n",
        job_header(inputs, &inputs.project.forge.required_job, Some("always()")),
        needs.join(", "),
        required_runs_on(inputs),
    )
}

fn ci(inputs: &Inputs<'_>) -> String {
    let branch = inputs.default_branch();
    let required = &inputs.project.forge.required_job;
    let rows = jobs_of(inputs.root, inputs.project);
    let specs = verify_jobs(&rows, required);
    let jobs: Vec<String> = specs.iter().map(|spec| job(inputs, spec)).collect();
    let jobs = jobs.concat() + &aggregator(inputs, &specs);
    let (review, suffix) = if runs_on_reviews(inputs) {
        let trigger = "  pull_request_review:\n    types: [submitted, dismissed]\n";
        (trigger, comment_suffix())
    } else {
        ("", String::new())
    };
    format!(
        "# Written by `harness sync` from harness/project.toml [ci] and [forge]; do not edit.\n\
         # CI installs the toolchain, the runner and the pinned tools and calls the runner; it holds\n\
         # no gate logic. Branch rules require only the `{required}` job.\n\
         name: ci\n\non:\n  pull_request:\n  push:\n    branches: [{branch}]\n{review}\n\
         permissions:\n  contents: read\n\n\
         concurrency:\n  group: ci-${{{{ github.event.pull_request.number || github.run_id }}}}{suffix}\n  cancel-in-progress: true\n\n\
         jobs:\n{}\n",
        jobs.trim_end(),
    )
}

/// The `upgrade-check` job (design D-3, S14): `harness upgrade --check` against a clone of the
/// pinned template. It judges no pull request, so it runs on the schedule and does not build
/// the runner a third time for each push. A due upgrade fails the nightly run, else nobody
/// sees it. Only a project with a template repo and a runner pin gets the job. It does not
/// depend on the lock file, which `init` writes after the first sync.
fn upgrade_job(inputs: &Inputs<'_>) -> String {
    let project = inputs.project;
    let repo = project.harness.template_repo.trim();
    let version = pinned_version(project);
    if repo.is_empty() || version.is_empty() {
        return String::new();
    }
    let runner = &project.project.runner;
    let (steps, source) = if let Some(steps) = restore_first(project, None) {
        (steps, RUNNER_DIR)
    } else {
        let (clone, source) = if project.ci.require_runner_binary {
            (String::new(), RUNNER_DIR)
        } else {
            (
                clone_template(project, repo, version),
                "\"$RUNNER_TEMP/harness-template\"",
            )
        };
        let rust = toolchain(project, None);
        let line = install_step(project, TemplateUse::Full);
        (format!("{rust}      - run: {line}\n{clone}"), source)
    };
    format!(
        "\n  upgrade-check:\n    runs-on: {}\n    timeout-minutes: 60\n    permissions:\n      contents: read\n    steps:\n\
         \x20     - uses: {CHECKOUT}\n        with:\n          persist-credentials: false\n\
         {steps}\
         \x20     - run: {runner} upgrade --check --from {source}\n",
        runs_on(inputs),
    )
}

// A checkout can fail before verification. Use the event repository even then.
// Only a successful lookup can rule out an issue notification.
const SCHEDULED_REPORT: &str = r#"      - if: failure()
        run: |
          printf 'Scheduled job failed. [Open the run](%s)\n' "$RUN_URL" >> "$GITHUB_STEP_SUMMARY" ||
            echo '::warning::Could not write the job summary.'
          if enabled=$(gh api "repos/$GITHUB_REPOSITORY" --jq .has_issues) && [ "$enabled" = false ]; then
            echo '::notice::Issues are disabled. See the failed step in this run.'
          else
            gh issue create --repo "$GITHUB_REPOSITORY" --title "scheduled verify failed" --body "$RUN_URL"
          fi
        env:
          GH_TOKEN: ${{ github.token }}
          RUN_URL: ${{ github.server_url }}/${{ github.repository }}/actions/runs/${{ github.run_id }}
"#;

fn scheduled(inputs: &Inputs<'_>) -> String {
    let runner = &inputs.project.project.runner;
    let crons: Vec<String> = inputs
        .project
        .ci
        .schedule
        .iter()
        .map(|cron| format!("    - cron: \"{cron}\"\n"))
        .collect();
    let crons = crons.concat();
    format!(
        "# Written by `harness sync` from harness/project.toml [ci]; do not edit. The scheduled tier\n\
         # reports failures in the job summary and opens an issue when enabled.\n\
         name: scheduled\n\non:\n  workflow_dispatch:\n  schedule:\n{crons}\n\
         permissions:\n  contents: read\n\n\
         concurrency:\n  group: scheduled\n  cancel-in-progress: false\n\n\
         jobs:\n  scheduled:\n    runs-on: {}\n    timeout-minutes: 180\n    permissions:\n      contents: read\n      issues: write\n    steps:\n{}\
         \x20     - run: {runner} verify scheduled --ci\n\
         {SCHEDULED_REPORT}{}{}",
        runs_on(inputs),
        setup(inputs, "${{ github.token }}", Tools::Scheduled, None),
        upload_logs("${{ !cancelled() }}", "scheduled"),
        upgrade_job(inputs),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::project::Project;

    fn pinned(repo: &str, version: Option<&str>) -> Project {
        let mut project = Project::default();
        project.harness.crate_dir = String::new();
        project.harness.template_repo = repo.to_owned();
        project.project.runner_version = version.map(str::to_owned);
        project
    }

    /// The CI installs the runner at the pinned tag of `[harness] template_repo` (S13), never
    /// an unpinned branch head.
    #[test]
    fn the_runner_is_installed_at_its_pinned_tag() {
        let project = pinned(
            "https://example.test/org/agent-harness-template",
            Some("0.3.1"),
        );
        assert_eq!(
            install_line(&project),
            "git clone --quiet --depth 1 --branch v0.3.1 \
             https://example.test/org/agent-harness-template \"$RUNNER_TEMP/harness-runner\" && \
             (cd \"$RUNNER_TEMP/harness-runner\"/runner && cargo install --locked --path .)"
        );
    }

    /// The install line runs against a template repo with SHA-256 object IDs, at the pinned
    /// commit and not the branch head.
    #[test]
    fn the_install_line_installs_from_a_sha256_repo() {
        let fixture = crate::fixture::Fixture::new("ci_install_line_runs");
        let template = fixture.root().join("template-repo");
        let write = |path: &str, text: &str| {
            fixture.write(&format!("template-repo/{path}"), text);
        };
        write(
            "runner/Cargo.toml",
            "[package]\nname = \"demo-runner\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\n[workspace]\n",
        );
        write(
            "runner/Cargo.lock",
            "version = 4\n\n[[package]]\nname = \"demo-runner\"\nversion = \"0.1.0\"\n",
        );
        write(
            "runner/src/main.rs",
            "fn main() { println!(\"pinned\"); }\n",
        );
        let run = |program: &str, args: &[&str]| {
            let output =
                crate::scaffold::source::own_repo(&mut std::process::Command::new(program))
                    .args(args)
                    .current_dir(&template)
                    .env("RUNNER_TEMP", fixture.root().join("tmp"))
                    .env("CARGO_INSTALL_ROOT", fixture.root().join("installed"))
                    .env_remove("CARGO_BUILD_BUILD_DIR")
                    .env_remove("CARGO_BUILD_TARGET_DIR")
                    .env("CARGO_TARGET_DIR", fixture.root().join("build"))
                    .env("CARGO_NET_OFFLINE", "true")
                    .output()
                    .unwrap();
            let stderr = String::from_utf8_lossy(&output.stderr);
            assert!(output.status.success(), "{program} {args:?}: {stderr}");
            String::from_utf8_lossy(&output.stdout).trim().to_owned()
        };
        let commit = || {
            run("git", &["add", "-A"]);
            run(
                "git",
                &[
                    "-c",
                    "user.name=t",
                    "-c",
                    "user.email=t@example.test",
                    "-c",
                    "commit.gpgsign=false",
                    "commit",
                    "--quiet",
                    "-m",
                    "c",
                ],
            );
            run("git", &["rev-parse", "HEAD"])
        };
        run("git", &["init", "--quiet", "--object-format=sha256"]);
        let rev = commit();
        assert_eq!(rev.len(), 64, "{rev}");
        write("runner/src/main.rs", "fn main() { println!(\"head\"); }\n");
        commit();
        std::fs::create_dir_all(fixture.root().join("tmp")).unwrap();

        let mut project = pinned(template.to_str().unwrap(), Some("0.1.0"));
        project.harness.runner_rev = rev;
        run("sh", &["-ec", &install_line(&project)]);
        let binary = fixture.root().join("installed/bin/demo-runner");
        assert_eq!(run(binary.to_str().unwrap(), &[]), "pinned");
    }

    #[cfg(unix)]
    #[test]
    fn pinned_jobs_install_a_private_runner_with_the_ci_profile() {
        check_pinned_install("ci_build", "");
    }

    #[cfg(unix)]
    #[test]
    fn a_worker_miss_keeps_the_private_ci_profile() {
        check_pinned_install("ci_miss", &"b".repeat(64));
    }

    #[cfg(unix)]
    fn check_pinned_install(name: &str, fingerprint: &str) {
        let template = crate::fixture::Fixture::new(&format!("{name} team's template"));
        template.git_init();
        template.write(
            "runner/Cargo.toml",
            "[package]\nname='harness'\nversion='0.1.0'\nedition='2024'\n[workspace]\n\
             [profile.harness-ci]\ninherits='release'\nopt-level=0\n",
        );
        template.write(
            "runner/Cargo.lock",
            "version = 4\n\n[[package]]\nname='harness'\nversion='0.1.0'\n",
        );
        template.write("runner/ci-install.sh", include_str!("../../ci-install.sh"));
        template.write(
            "runner/src/main.rs",
            "fn main() { println!(\"pinned\"); }\n",
        );
        let mut project = pinned(template.root().to_str().unwrap(), Some("0.1.0"));
        project.ci.runner_fingerprint = fingerprint.to_owned();
        project.harness.runner_rev = template.commit("pin the source");
        template.write(
            "runner/src/main.rs",
            "compile_error!(\"wrong revision\");\n",
        );
        template.commit("change the source");

        let job = crate::fixture::Fixture::new(&format!("{name}_job"));
        let temporary = job.root().join("job folder");
        std::fs::create_dir(&temporary).unwrap();
        let shared = job.root().join("shared");
        let path = job.root().join("next-step");
        let output = crate::scaffold::source::own_repo(&mut std::process::Command::new("sh"))
            .args(["-ec", &install_line(&project)])
            .current_dir(job.root())
            .env("RUNNER_TEMP", &temporary)
            .env("GITHUB_PATH", &path)
            .env_remove("HARNESS_RUNNER_FILE")
            .env("CARGO_INSTALL_ROOT", &shared)
            .env("CARGO_TARGET_DIR", &shared)
            .env("CARGO_BUILD_BUILD_DIR", &shared)
            .env("CARGO_NET_OFFLINE", "true")
            .output()
            .unwrap();
        assert!(output.status.success(), "{output:?}");
        assert!(!shared.exists(), "used the shared Cargo folder");
        let entry = std::fs::read_to_string(path).unwrap();
        let folder = std::path::Path::new(entry.trim());
        assert!(folder.starts_with(&temporary));
        assert_eq!(folder, temporary.join("harness-install/bin"));
        assert!(
            folder
                .parent()
                .unwrap()
                .join("target/harness-ci/harness")
                .is_file()
        );
        let installed = std::process::Command::new(folder.join("harness"))
            .output()
            .unwrap();
        assert_eq!(installed.stdout, b"pinned\n");
    }

    #[cfg(unix)]
    #[test]
    fn a_private_install_never_enters_an_occupied_path() {
        use std::os::unix::fs::{PermissionsExt, symlink};
        let job = crate::fixture::Fixture::new("occupied install");
        let reserved = job.root().join("harness-install");
        let existing = job.root().join("existing");
        std::fs::create_dir(&existing).unwrap();
        let path = job.root().join("entries");
        let line = install_privately(
            r#"mkdir "$root/bin" && touch "$root/bin/harness" && chmod +x "$root/bin/harness""#,
        );
        let run = |entries: &std::path::Path| {
            let result = std::process::Command::new("sh")
                .args(["-ec", &line])
                .env("RUNNER_TEMP", job.root())
                .env("GITHUB_PATH", entries)
                .output()
                .unwrap();
            assert!(result.status.success(), "{result:?}");
        };
        let initial = job.root().join("initial");
        run(&initial);
        let entry = std::fs::read_to_string(initial).unwrap();
        assert_eq!(std::path::Path::new(entry.trim()), reserved.join("bin"));
        assert_eq!(reserved.metadata().unwrap().permissions().mode() & 0o077, 0);
        std::fs::rename(&reserved, job.root().join("prior")).unwrap();
        symlink(&existing, &reserved).unwrap();
        run(&path);
        run(&path);
        assert!(reserved.is_symlink());
        assert!(!existing.join("bin").exists());
        let names = std::fs::read_to_string(path).unwrap();
        let paths: Vec<_> = names.lines().map(std::path::Path::new).collect();
        assert_eq!(paths.len(), 2);
        assert_ne!(paths.first(), paths.last());
        for folder in paths {
            let root = folder.parent().unwrap();
            assert_eq!(root.parent(), Some(job.root()));
            assert_eq!(root.metadata().unwrap().permissions().mode() & 0o077, 0);
            assert!(folder.join("harness").is_file());
        }
    }

    /// S13: a tag can move, a commit cannot. `[harness] runner_rev` (SHA-1 or SHA-256 hex)
    /// installs that commit; a value that is no full commit ID fails the step.
    #[test]
    fn a_runner_rev_installs_that_commit() {
        let sha1 = "0123456789abcdef0123456789abcdef01234567";
        let sha256 = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
        for rev in [sha1, sha256] {
            let mut project = pinned("https://example.test/t", Some("0.3.1"));
            project.harness.runner_rev = rev.to_owned();
            assert_eq!(
                install_line(&project),
                format!(
                    "git clone --quiet https://example.test/t \"$RUNNER_TEMP/harness-runner\" && \
                     git -C \"$RUNNER_TEMP/harness-runner\" checkout --quiet --detach {rev} && \
                     (cd \"$RUNNER_TEMP/harness-runner\"/runner && \
                     test \"$(git rev-parse HEAD)\" = {rev} && \
                     if test -f ci-install.sh; then root=\"${{RUNNER_TEMP:?}}/harness-install\" && \
                     {{ mkdir -m 700 \"$root\" 2>/dev/null || root=$(mktemp -d \"$RUNNER_TEMP/runner.XXXXXXXX\"); }} && \
                     sh ./ci-install.sh \"$root\" && test -x \"$root/bin/harness\" && \
                     printf '%s\\n' \"$root/bin\" >> \"$GITHUB_PATH\"; \
                     else cargo install --locked --path .; fi)"
                )
            );
        }
        for bad in [
            "main",
            "v0.3.1",
            "0123456",
            &format!("{sha1}0"),
            "--upload-pack=x",
        ] {
            let mut project = pinned("https://example.test/t", Some("0.3.1"));
            project.harness.runner_rev = bad.to_owned();
            let line = install_line(&project);
            assert!(line.ends_with("exit 1"), "{bad}: {line}");
            assert!(line.contains("runner_rev"), "{bad}: {line}");
            assert!(
                !line.contains(": "),
                "invalid in a plain YAML value: {line}"
            );
            assert!(!line.contains("cargo install"), "{bad}: {line}");
        }
    }

    /// The upgrade check clones the pinned commit too, not the tag.
    #[test]
    fn the_upgrade_check_clones_the_runner_rev() {
        let fixture = crate::fixture::Fixture::new("ci_upgrade_check_rev");
        let mut project = pinned("https://example.test/t", Some("0.3.1"));
        project.harness.runner_rev = "0123456789abcdef0123456789abcdef01234567".to_owned();
        let outputs = workflows(fixture.root(), &project);
        let ci = text_of(&outputs, ".github/workflows/scheduled.yml");
        assert!(
            ci.contains(
                "git -C \"$RUNNER_TEMP/harness-template\" checkout --quiet --detach \
                 0123456789abcdef0123456789abcdef01234567"
            ),
            "{ci}"
        );
        assert!(!ci.contains("--branch v0.3.1"), "{ci}");
    }

    /// With no repo or no version there is nothing pinned to install, so the step fails with
    /// the fix instead of installing whatever a branch holds.
    #[test]
    fn an_unpinned_runner_fails_the_ci_step() {
        for project in [
            pinned("", Some("0.3.1")),
            pinned("https://example.test/t", None),
        ] {
            let line = install_line(&project);
            assert!(line.ends_with("exit 1"), "{line}");
            assert!(line.contains("template_repo"), "{line}");
            assert!(
                !line.contains(": "),
                "invalid in a plain YAML value: {line}"
            );
            assert!(!line.contains("cargo install"), "{line}");
        }
    }

    /// An explicit `[ci] install_harness` line wins, as this repo builds the runner from its
    /// own checkout.
    #[test]
    fn an_explicit_install_line_wins() {
        let mut project = pinned("https://example.test/t", Some("0.3.1"));
        project.ci.install_harness = "cargo install --locked --path runner".to_owned();
        assert_eq!(
            install_line(&project),
            "cargo install --locked --path runner"
        );
    }

    /// The workflows of `project` for a project at `root`, with a scheduled run.
    fn workflows(root: &std::path::Path, project: &Project) -> Vec<Output> {
        let mut nightly = project.clone();
        nightly.ci.schedule = vec!["17 3 * * *".to_owned()];
        own_workflows(root, &nightly)
    }

    fn own_workflows(root: &std::path::Path, project: &Project) -> Vec<Output> {
        let raw = toml::Table::new();
        let policy = crate::policy::Policy::parse(
            include_str!("../../../template/harness/policy.toml"),
            std::path::Path::new("p"),
        )
        .unwrap();
        render(&Inputs {
            root,
            project,
            raw: &raw,
            policy: &policy,
            git: true,
        })
    }

    fn text_of<'a>(outputs: &'a [Output], path: &str) -> &'a str {
        &outputs.iter().find(|out| out.path == path).unwrap().text
    }

    #[test]
    fn reject_unsafe_clone_arguments_before_writing_workflow_commands() {
        let fixture = crate::fixture::Fixture::new("ci_clone_input");
        for bad in [
            "--local",
            "folder # hidden",
            "repo: next",
            "repo:",
            "repo\nnext",
            "${{ github.ref }}",
        ] {
            let mut project = pinned(bad, Some("0.1.0"));
            project.harness.runner_rev = "a".repeat(64);
            let tag = pinned("https://example.test/t", Some(bad));
            for configuration in [project, tag] {
                for output in workflows(fixture.root(), &configuration) {
                    assert!(!output.text.contains("git clone"), "{bad:?}");
                    assert!(output.text.contains("exit 1"), "{bad:?}");
                }
            }
        }
    }

    #[test]
    fn no_build_cache_is_written_by_default() {
        let fixture = crate::fixture::Fixture::new("ci_no_build_cache");
        let outputs = workflows(fixture.root(), &Project::default());
        assert!(!text_of(&outputs, ".github/workflows/ci.yml").contains("actions/cache"));
    }

    fn job_text<'a>(ci: &'a str, id: &str) -> &'a str {
        let start = ci
            .find(&format!("\n  {id}:\n"))
            .unwrap_or_else(|| panic!("no job {id}: {ci}"));
        let rest = &ci[start + 1..];
        let end = rest.find("\n\n").unwrap_or(rest.len());
        &rest[..end]
    }

    /// By default CI is one job, with the name that branch rules ask for, and no nightly run.
    #[test]
    fn ci_is_one_job_and_no_nightly_run() {
        let fixture = crate::fixture::Fixture::new("ci_one_job");
        let mut project = pinned("https://example.test/t", Some("0.3.1"));
        project.ci.setup = vec!["echo a".to_owned()];
        project.ci.setup_fast = vec!["echo b".to_owned()];
        project.ci.setup_full = vec!["echo b".to_owned(), "echo c".to_owned()];
        let outputs = own_workflows(fixture.root(), &project);
        assert!(
            outputs
                .iter()
                .all(|out| out.path != ".github/workflows/scheduled.yml")
        );
        let ci = text_of(&outputs, ".github/workflows/ci.yml");
        assert_eq!(ci.matches("    runs-on: ").count(), 1, "{ci}");
        let job = job_text(ci, "required");
        assert!(job.contains("run: harness verify --ci\n"), "{job}");
        assert!(job.contains("    timeout-minutes: 120\n"), "{job}");
        // Each line of the older setup lists runs once.
        for line in ["echo a", "echo b", "echo c"] {
            assert_eq!(job.matches(line).count(), 1, "{line}: {job}");
        }
    }

    /// R-331: each `[[ci.jobs]]` row is a job per shard beside `check`, which skips its steps,
    /// so every step runs in exactly one job; `required` needs every verification job.
    #[test]
    fn ci_jobs_run_their_steps_beside_the_check() {
        let fixture = crate::fixture::Fixture::new("ci_jobs");
        let mut project = Project::default();
        project.ci.cache_paths = vec!["target".to_owned()];
        project.ci.cache_key_files = vec!["Cargo.lock".to_owned()];
        project.ci.jobs = vec![
            crate::config::project::CiJob {
                id: "integrity".to_owned(),
                steps: vec!["test-integrity".to_owned()],
                shards: 1,
            },
            crate::config::project::CiJob {
                id: "tests".to_owned(),
                steps: vec!["test-all".to_owned(), "diff-coverage".to_owned()],
                shards: 2,
            },
        ];
        let outputs = workflows(fixture.root(), &project);
        let ci = text_of(&outputs, ".github/workflows/ci.yml");
        let full = job_text(ci, "check");
        assert!(
            full.contains(
                " verify --ci --skip test-integrity --skip test-all --skip diff-coverage\n"
            ),
            "{full}"
        );
        let integrity = job_text(ci, "integrity");
        assert!(
            integrity.contains(" verify --ci --step test-integrity\n"),
            "{integrity}"
        );
        assert!(
            integrity.contains("name: verify-logs-integrity\n"),
            "{integrity}"
        );
        assert!(integrity.contains("build-integrity-"), "{integrity}");
        for shard in [1, 2] {
            let text = job_text(ci, &format!("tests-{shard}"));
            assert!(
                text.contains(&format!(
                    " verify --ci --step test-all --step diff-coverage --shard {shard}/2\n"
                )),
                "{text}"
            );
            let name = format!("name: tests-{shard}{}\n", comment_suffix());
            assert!(text.contains(&name), "{text}");
            assert!(text.contains("key: \"build-tests-"), "{text}");
            assert_eq!(text.contains(SAVE), shard == 1, "{text}");
        }
        assert!(
            ci.contains("    needs: [check, integrity, tests-1, tests-2]\n"),
            "{ci}"
        );
        assert!(
            ci.contains("run: test \"$RESULTS\" = \"success success success success\"\n"),
            "{ci}"
        );
    }

    #[test]
    fn ci_jobs_refuse_a_clash_or_a_bad_row() {
        let row = |id: &str, steps: &[&str], shards: u32| crate::config::project::CiJob {
            id: id.to_owned(),
            steps: steps.iter().map(|step| (*step).to_owned()).collect(),
            shards,
        };
        let mut ci = Ci::default();
        for jobs in [
            vec![row("full", &["a"], 1)],
            vec![row("check", &["a"], 1)],
            vec![row("Bad_Id", &["a"], 1)],
            vec![row("a", &[], 1)],
            vec![row("a", &["x y"], 1)],
            vec![row("a", &["x"], 0)],
            vec![row("a", &["x"], 17)],
            vec![row("a", &["x"], 1), row("b", &["x"], 1)],
            vec![row("a", &["x"], 2), row("a-1", &["y"], 1)],
        ] {
            ci.jobs = jobs;
            assert!(ci.check_jobs("check").is_err(), "{:?}", ci.jobs);
        }
        ci.jobs = vec![row("tests", &["test-all"], 2)];
        ci.check_jobs("check").unwrap();
    }

    /// R-332: with `cache_when_changed`, the restore runs only when the pull request's merge
    /// commit changes a matching path, or on any other event.
    #[test]
    fn a_pull_request_restores_the_build_only_when_a_build_input_changed() {
        let fixture = crate::fixture::Fixture::new("ci_cache_inputs");
        let mut project = Project::default();
        project.ci.cache_paths = vec!["target".to_owned()];
        project.ci.cache_key_files = vec!["Cargo.lock".to_owned()];
        project.ci.cache_when_changed = vec!["**/*.rs".to_owned(), "Cargo.lock".to_owned()];
        let outputs = workflows(fixture.root(), &project);
        let ci = text_of(&outputs, ".github/workflows/ci.yml");
        assert_eq!(ci.matches("      - id: build-inputs\n").count(), 1, "{ci}");
        assert_eq!(
            ci.matches("      - if: steps.build-inputs.outputs.changed == 'true'\n        uses: actions/cache/restore@")
                .count(),
            1,
            "{ci}"
        );
        let line = step_command(ci, "git rev-parse --verify --quiet HEAD^2");
        let repo = crate::fixture::Fixture::new("ci_cache_inputs_repo");
        repo.write("Cargo.lock", "a\n");
        repo.write("README.md", "a\n");
        repo.git_init();
        repo.commit("base");
        let changed = |event: &str| {
            let out = repo.root().join("out");
            let status = std::process::Command::new("sh")
                .args(["-c", line])
                .current_dir(repo.root())
                .env("GITHUB_EVENT_NAME", event)
                .env("GITHUB_OUTPUT", &out)
                .status()
                .unwrap();
            assert!(status.success());
            let text = std::fs::read_to_string(&out).unwrap();
            std::fs::remove_file(&out).unwrap();
            text.trim().to_owned()
        };
        let merge = |path: &str| {
            repo.git(&[
                "switch",
                "--quiet",
                "-c",
                &format!("topic-{}", path.replace('/', "-")),
            ]);
            repo.write(path, "b\n");
            repo.commit("change");
            repo.git(&["switch", "--quiet", "main"]);
            repo.git(&["merge", "--quiet", "--no-ff", "--no-edit", "-"]);
        };
        merge("README.md");
        assert_eq!(changed("pull_request"), "changed=false");
        assert_eq!(changed("push"), "changed=true");
        merge("src/lib.rs");
        assert_eq!(changed("pull_request"), "changed=true");
        project.ci.cache_when_changed = vec!["a b".to_owned()];
        let refused = workflows(fixture.root(), &project);
        assert!(
            text_of(&refused, ".github/workflows/ci.yml").contains("invalid `cache_when_changed`")
        );
    }

    #[test]
    fn the_check_restores_and_saves_the_build_cache() {
        let fixture = crate::fixture::Fixture::new("ci_build_cache");
        let mut project = Project::default();
        project.ci.cache_paths = vec!["target".to_owned()];
        project.ci.cache_key_files =
            vec!["Cargo.lock".to_owned(), "rust-toolchain.toml".to_owned()];
        let outputs = workflows(fixture.root(), &project);
        let ci = text_of(&outputs, ".github/workflows/ci.yml");
        assert_eq!(ci.matches(RESTORE).count(), 1, "{ci}");
        assert_eq!(ci.matches(SAVE).count(), 1, "{ci}");
        assert_eq!(
            ci.matches(
                "      - if: github.event_name == 'push'\n        uses: actions/cache/save@"
            )
            .count(),
            1,
            "{ci}"
        );
        let prefix =
            "build-check-${{ runner.os }}-${{ hashFiles('Cargo.lock', 'rust-toolchain.toml') }}-";
        assert!(
                ci.contains(&format!(
                    "        with:\n          path: |\n            target\n          key: \"{prefix}${{{{ github.sha }}}}\"\n          restore-keys: |\n            {prefix}\n"
                )),
                "{ci}"
            );
        let checkout = ci.find("actions/checkout@").unwrap();
        let cache = ci.find(RESTORE).unwrap();
        let verify = ci.find(" verify --ci").unwrap();
        let save = ci.find(SAVE).unwrap();
        assert!(checkout < cache && cache < verify && verify < save);
    }

    #[test]
    fn a_build_cache_value_cannot_reach_the_workflow_text() {
        let fixture = crate::fixture::Fixture::new("ci_build_cache_input");
        for (paths, files) in [
            (vec!["target\nnext"], vec!["Cargo.lock"]),
            (vec!["${{ github.ref }}"], vec!["Cargo.lock"]),
            (vec!["target"], vec!["it's.lock"]),
            (vec!["target"], vec!["${{ github.ref }}"]),
            (vec![""], vec!["Cargo.lock"]),
            (vec!["target"], vec![]),
            (vec!["target"], vec!["a: b.lock"]),
            (vec!["target"], vec!["a}}.lock"]),
            (vec!["target\u{2028}next"], vec!["Cargo.lock"]),
            (vec!["-target"], vec!["Cargo.lock"]),
            (vec!["/usr/local/bin"], vec!["Cargo.lock"]),
            (vec!["~/.cargo/bin"], vec!["Cargo.lock"]),
            (vec!["../outside"], vec!["Cargo.lock"]),
        ] {
            let mut project = Project::default();
            project.ci.cache_paths = paths.iter().map(|p| (*p).to_owned()).collect();
            project.ci.cache_key_files = files.iter().map(|f| (*f).to_owned()).collect();
            let outputs = workflows(fixture.root(), &project);
            let ci = text_of(&outputs, ".github/workflows/ci.yml");
            assert!(!ci.contains("actions/cache/"), "{paths:?} {files:?}");
            assert!(
                ci.contains("'build-cache:' ' invalid"),
                "{paths:?} {files:?}"
            );
        }
    }

    #[test]
    fn dismissing_a_review_rechecks_approval() {
        let fixture = crate::fixture::Fixture::new("ci_review_dismissal");
        let mut project = Project::default();
        project.ci.rerun_on_review = Some(true);
        let outputs = workflows(fixture.root(), &project);
        let ci = text_of(&outputs, ".github/workflows/ci.yml");
        assert!(ci.contains("  pull_request_review:\n    types: [submitted, dismissed]\n"));
        assert!(ci.contains("  pull_request:\n  push:\n"));
        assert_eq!(ci.matches(" verify --ci\n").count(), 1);
    }

    /// A review started all checks again and stopped a run that was on its way, although nothing
    /// in a new project waits for an approval.
    #[test]
    fn a_review_starts_ci_only_where_it_can_change_the_result() {
        let fixture = crate::fixture::Fixture::new("ci_review_no_rerun");
        let starts = |own: Option<bool>, rule: bool| {
            let mut project = Project::default();
            project.ci.rerun_on_review = own;
            let text = include_str!("../../../template/harness/policy.toml");
            let mut policy = crate::policy::Policy::parse(text, std::path::Path::new("p")).unwrap();
            assert_eq!(policy.deny_content.len(), 1);
            if !rule {
                policy.deny_content.clear();
            }
            let raw = toml::Table::new();
            let written = ci(&Inputs {
                root: fixture.root(),
                project: &project,
                raw: &raw,
                policy: &policy,
                git: true,
            });
            let starts = written.contains("  pull_request_review:\n");
            // Without the trigger nothing needs a second name or a condition.
            assert_eq!(written.contains("(comment)"), starts, "{written}");
            assert_eq!(written.contains("    if: "), starts, "{written}");
            assert_eq!(
                written.contains("  required:\n    name: required\n"),
                !starts
            );
            starts
        };
        assert!(!starts(None, false));
        assert!(starts(None, true));
        assert!(!starts(Some(false), true));
        assert!(starts(Some(true), false));
        let row = "version = 1\n[[row]]\nqm = \"QM-108.unapproved\"\nstep = \"protected-diff\"\n\
                   tier = \"full\"\nmode = \"gate\"\nstage = \"gate\"\nthreshold = \"0\"\n\
                   direction = \"down\"\ntool = \"x\"\n";
        fixture.write("harness/quality.toml", row);
        assert!(starts(None, false), "an approval passes this row");
    }

    /// An upgrade took `test-all` out, and then CI failed each pull request with "no such check".
    #[test]
    fn a_job_asks_for_no_step_that_is_gone() {
        let fixture = crate::fixture::Fixture::new("ci_jobs_gone");
        let step = |tier: &str, id: &str, more: &str| {
            format!("[[{tier}]]\nid = \"{id}\"\nprogram = \"x\"\nargs = []\n{more}")
        };
        let gates = [
            "version = 1\n[repo]\ndefault_branch = \"main\"\n".to_owned(),
            step("fast", "test", ""),
            step("scheduled", "nightly", ""),
        ];
        fixture.write("harness/gates.toml", &gates.concat());
        let row = |id: &str, steps: &[&str], shards| CiJob {
            id: id.to_owned(),
            steps: steps.iter().map(|name| (*name).to_owned()).collect(),
            shards,
        };
        let mut project = Project::default();
        project.ci.jobs = vec![
            row("slow", &["test-all", "nightly"], 2),
            row("tests", &["test", "gone"], 2),
        ];
        let outputs = own_workflows(fixture.root(), &project);
        let ci = text_of(&outputs, CI);
        assert!(ci.contains(" verify --ci --skip test\n"), "{ci}");
        assert!(ci.contains(" verify --ci --step test\n"), "{ci}");
        assert!(ci.contains("    needs: [check, tests]\n"), "{ci}");
        let lost = lost_steps(fixture.root(), &project);
        assert!(lost.unwrap().contains("names test-all, nightly, gone, and"));
    }

    #[test]
    fn default_branch_pushes_do_not_cancel_each_other() {
        let fixture = crate::fixture::Fixture::new("ci_push_group");
        let outputs = workflows(fixture.root(), &Project::default());
        let ci = text_of(&outputs, ".github/workflows/ci.yml");
        assert!(ci.contains("group: ci-${{ github.event.pull_request.number || github.run_id }}"));
        assert!(!ci.contains("|| github.ref }}"));
    }

    #[test]
    fn comment_reviews_cannot_replace_the_pr_checks() {
        let fixture = crate::fixture::Fixture::new("ci_review_comments");
        let mut project = pinned("https://example.test/t", Some("0.3.1"));
        project.forge.required_job = "merge-ok".to_owned();
        project.ci.rerun_on_review = Some(true);
        let outputs = workflows(fixture.root(), &project);
        let ci = text_of(&outputs, ".github/workflows/ci.yml");
        let comment = "github.event_name == 'pull_request_review' && github.event.action == 'submitted' && github.event.review.state == 'commented'";
        let suffix = format!("${{{{ {comment} && ' (comment)' || '' }}}}");
        let group = "group: ci-${{ github.event.pull_request.number || github.run_id }}";
        assert!(ci.contains(&format!("{group}{suffix}\n")));
        project.ci.jobs = vec![crate::config::project::CiJob {
            id: "slow".to_owned(),
            steps: vec!["test-all".to_owned()],
            shards: 1,
        }];
        let more = workflows(fixture.root(), &project);
        let more = text_of(&more, ".github/workflows/ci.yml");
        for (text, id, prefix) in [
            (ci, "merge-ok", ""),
            (more, "check", ""),
            (more, "slow", ""),
            (more, "merge-ok", "always() && "),
        ] {
            let header = format!(
                "  {id}:\n    name: {id}{suffix}\n    if: ${{{{ {prefix}!({comment}) }}}}\n"
            );
            assert!(text.contains(&header), "{header}");
        }
        assert!(more.contains("needs: [check, slow]"));
        assert!(more.contains("test \"$RESULTS\" = \"success success\""));
        assert!(!text_of(&outputs, ".github/workflows/scheduled.yml").contains("review.state"));
    }

    #[test]
    fn pinned_runner_steps_share_the_setup_limit_across_workflows() {
        let fixture = crate::fixture::Fixture::new("ci_step_limits");
        let mut project = pinned("https://example.test/t", Some("0.1.0"));
        project.harness.runner_rev = "a".repeat(64);
        for fingerprint in [String::new(), "b".repeat(64)] {
            project.ci.runner_fingerprint = fingerprint;
            let outputs = workflows(fixture.root(), &project);
            let step = format!(
                "run: {}\n        timeout-minutes: 30\n",
                install_line(&project)
            );
            let ci = text_of(&outputs, ".github/workflows/ci.yml");
            let scheduled = text_of(&outputs, ".github/workflows/scheduled.yml");
            assert_eq!(ci.matches(&step).count(), 1);
            assert_eq!(scheduled.matches(&step).count(), 2);
        }
        project.ci.install_harness = "echo custom".to_owned();
        for output in workflows(fixture.root(), &project) {
            assert!(output.text.contains("- run: echo custom\n"));
            assert!(!output.text.contains("timeout-minutes: 30\n"));
        }
    }

    /// A `[ci] setup` line is one quoted YAML scalar, so a ` #` stays in the command and a
    /// line that starts with `"` or holds `: ` still parses as one step.
    #[test]
    fn setup_lines_are_quoted_scalars() {
        let fixture = crate::fixture::Fixture::new("ci_setup_quoted");
        let mut project = pinned("https://example.test/t", Some("0.1.0"));
        project.ci.setup = vec![
            "cargo clippy --quiet # lint".to_owned(),
            "\"$HOME/bin/tool\" --mode: fast".to_owned(),
        ];
        for output in workflows(fixture.root(), &project) {
            for line in &project.ci.setup {
                let quoted = serde_json::Value::String(line.clone()).to_string();
                assert!(
                    output.text.contains(&format!("      - run: {quoted}\n")),
                    "{}: {line}",
                    output.path
                );
                assert!(!output.text.contains(&format!("      - run: {line}\n")));
            }
        }
    }

    fn check_install_error(command: &str, code: &str, field: &str) {
        assert!(command.contains(code) && command.contains(field) && command.ends_with("exit 1"));
        #[cfg(unix)]
        {
            let output = std::process::Command::new("sh")
                .args(["-ec", command])
                .output()
                .unwrap();
            assert_eq!(output.status.code(), Some(1));
            let error = String::from_utf8(output.stderr).unwrap();
            assert!(error.starts_with(code) && error.contains("\nhelp: "));
        }
    }

    #[cfg(unix)]
    fn pin_worker_tools(source: &crate::fixture::Fixture) -> Project {
        source.git_init();
        source.write("runner/unused", "source");
        source.write(".gitattributes", "tools/support export-ignore\n");
        source.write("tools/support", "pinned");
        source.write(
            "tools/ci_runner.py",
            "from pathlib import Path\nimport sys\n\
             target = Path(sys.argv[3]) / 'bin' / 'harness'\n\
             target.parent.mkdir()\n\
             target.write_bytes(Path(__file__).with_name('support').read_bytes())\n\
             target.chmod(0o700)\n",
        );
        let mut project = pinned(source.root().to_str().unwrap(), Some("0.1.0"));
        project.harness.runner_rev = source.commit("pin");
        project.ci.runner_fingerprint = "b".repeat(64);
        project.ci.require_runner_binary = true;
        source.write("tools/support", "wrong revision");
        source.commit("advance the mirror");
        project
    }

    #[cfg(unix)]
    fn run_worker_install(
        job: &crate::fixture::Fixture,
        line: &str,
        name: &str,
        mode: &str,
        mirror: &std::path::Path,
    ) -> (std::path::PathBuf, std::process::Output) {
        let directory = job.root().join(name);
        std::fs::create_dir(&directory).unwrap();
        let mut command = std::process::Command::new("sh");
        crate::fixture::isolate(&mut command, job.root());
        let result = command
            .args(["-ec", line])
            .current_dir(job.root())
            .env("RUNNER_TEMP", &directory)
            .env("GITHUB_PATH", directory.join("path"))
            .env("HARNESS_TEMPLATE_MIRROR", mirror)
            .env("HARNESS_TEMPLATE_TOOLS_ONLY", mode)
            .output()
            .unwrap();
        assert_eq!(
            result.status.success(),
            directory.join("path").exists(),
            "{result:?}"
        );
        (directory, result)
    }

    #[cfg(unix)]
    #[test]
    fn tools_only_restores_the_pinned_scripts_without_a_checkout() {
        use crate::fixture::Fixture;
        let source = Fixture::new("tools only source");
        let project = pin_worker_tools(&source);
        let outputs = workflows(source.root(), &project);
        let ci = text_of(&outputs, ".github/workflows/ci.yml");
        let scheduled = text_of(&outputs, ".github/workflows/scheduled.yml");
        let commands = [ci, scheduled]
            .into_iter()
            .flat_map(str::lines)
            .filter(|line| line.contains("ci_runner.py"))
            .map(|line| line.trim().strip_prefix("- run: ").unwrap())
            .collect::<Vec<_>>();
        assert_eq!(commands.len(), 3);
        let job = Fixture::new("tools only worker");
        let mirror = source.root().join(".git");
        for (index, name) in ["required", "scheduled", "upgrade"].iter().enumerate() {
            let (directory, result) = run_worker_install(&job, commands[index], name, "1", &mirror);
            assert!(result.status.success(), "{result:?}");
            assert_eq!(
                std::fs::read(directory.join("harness-install/bin/harness")).unwrap(),
                b"pinned"
            );
            let output = String::from_utf8(result.stdout).unwrap();
            assert_eq!(
                output.contains("restored pinned tools without a clone"),
                *name != "upgrade"
            );
            let checkout = directory.join("harness-runner");
            assert_eq!(checkout.join(".git").exists(), *name == "upgrade", "{name}");
            assert_eq!(
                checkout.join("runner/unused").exists(),
                *name == "upgrade",
                "{name}"
            );
        }
        let (directory, default_run) =
            run_worker_install(&job, commands[0], "default", "", &mirror);
        assert!(default_run.status.success() && directory.join("harness-runner/.git").exists());
        assert_eq!(default_run.stdout, b"");
        for (name, mode, path, diagnostic) in [
            ("bad-mode", "2", mirror, "runner-tools-mode:"),
            ("no-mirror", "1", std::path::PathBuf::new(), "runner-tools:"),
            (
                "absent",
                "1",
                job.root().join("absent.git"),
                "runner-tools:",
            ),
        ] {
            let (_, result) = run_worker_install(&job, commands[0], name, mode, &path);
            assert!(!result.status.success(), "{result:?}");
            let error = String::from_utf8(result.stderr).unwrap();
            assert!(
                error.contains(diagnostic) && error.contains("help:"),
                "{error}"
            );
        }
    }

    #[test]
    fn required_binary_reuses_the_worker_checkout_for_upgrade() {
        let fixture = crate::fixture::Fixture::new("ci_worker_checkout");
        let mut project = pinned("https://example.test/t", Some("0.1.0"));
        project.harness.runner_rev = "a".repeat(64);
        project.ci.runner_fingerprint = "b".repeat(64);
        project.ci.require_runner_binary = true;
        let outputs = workflows(fixture.root(), &project);
        let scheduled = text_of(&outputs, ".github/workflows/scheduled.yml");
        let job = scheduled.split_once("  upgrade-check:\n").unwrap().1;
        assert_eq!(job.matches("git clone ").count(), 1);
        assert!(job.contains("HARNESS_TEMPLATE_MIRROR"));
        assert!(job.contains("upgrade --check --from \"$RUNNER_TEMP/harness-runner\""));
    }

    #[test]
    fn required_binary_rejects_a_custom_install_with_a_corrective_action() {
        let mut project = pinned("https://example.test/t", Some("0.1.0"));
        project.harness.runner_rev = "a".repeat(64);
        project.ci.runner_fingerprint = "b".repeat(64);
        project.ci.require_runner_binary = true;
        project.ci.install_harness = "cargo install bad".into();
        let line = install_line(&project);
        assert!(line.contains("runner-install:") && line.contains("help:"));
        assert!(line.contains("clear `install_harness`") && line.contains("exit 1"));
        assert!(!line.contains("cargo install"));
    }

    fn optional_image(repository: &str, revision: &str) -> Project {
        toml::from_str(&format!(
            "[project]\npacks = ['go', 'core']\nrunner_version = '0.1.0'\n\
             [ci]\nrust_on_runner_miss = true\nrust_components = []\nrunner_fingerprint = '{}'\n\
             [harness]\ncrate_dir = ''\ntemplate_repo = '{repository}'\nrunner_rev = '{revision}'",
            "b".repeat(64)
        ))
        .unwrap()
    }

    #[test]
    fn rust_on_runner_miss_keeps_project_tools_and_limits() {
        let fixture = crate::fixture::Fixture::new("conditional_rust");
        let mut project = optional_image("https://example.test/t", &"a".repeat(64));
        for archive in [
            String::new(),
            format!("file:{}", "c".repeat(64)),
            format!("github:{}", "d".repeat(64)),
            format!("release:{}", "e".repeat(64)),
        ] {
            project.ci.runner_archive = archive;
            let outputs = workflows(fixture.root(), &project);
            for (file, jobs, conditional) in [("ci", 1, 1), ("scheduled", 2, 1)] {
                let workflow = text_of(&outputs, &format!(".github/workflows/{file}.yml"));
                assert_eq!(workflow.matches("id: runner\n").count(), conditional);
                assert_eq!(
                    workflow
                        .matches("if: steps.runner.outputs.restored != 'true'\n")
                        .count(),
                    2 * conditional
                );
                assert_eq!(
                    workflow
                        .matches("HARNESS_STARTED: ${{ steps.runner.outputs.started }}")
                        .count(),
                    conditional
                );
                assert_eq!(workflow.matches(TOOLCHAIN).count(), jobs);
                assert_eq!(workflow.matches("sh ./ci-install.sh").count(), jobs);
                assert_eq!(
                    workflow.matches("timeout-minutes: 30\n").count(),
                    jobs + 2 * conditional
                );
                assert_eq!(
                    workflow.matches("if: steps.runner.outputs.restored != 'true'\n        timeout-minutes: 30\n").count(),
                    conditional
                );
                assert_eq!(workflow.matches("git clone ").count(), jobs);
                assert_eq!(workflow.matches("ci_runner.py ").count(), jobs);
            }
            let scheduled = text_of(&outputs, ".github/workflows/scheduled.yml");
            assert!(!job_text(scheduled, "scheduled").contains("id: runner"));
            assert!(
                job_text(scheduled, "upgrade-check")
                    .contains("upgrade --check --from \"$RUNNER_TEMP/harness-runner\"")
            );
        }
        project.ci.require_runner_binary = true;
        for workflow in workflows(fixture.root(), &project) {
            assert!(!workflow.text.contains("steps.runner.outputs"));
            assert!(!workflow.text.contains("cargo install"));
            assert!(!workflow.text.contains("sh ./ci-install.sh"));
        }
        project.ci.require_runner_binary = false;
        project.ci.rust_components = vec!["clippy".into()];
        let outputs = workflows(fixture.root(), &project);
        let ci = text_of(&outputs, ".github/workflows/ci.yml");
        assert_eq!(ci.matches("id: runner\n").count(), 0);
        assert_eq!(ci.matches("components: clippy").count(), 1);
        project.ci.rust_components.clear();
        project.project.packs.push("rust".into());
        let rust_jobs = workflows(fixture.root(), &project);
        // Only the upgrade check needs no Rust there.
        for (file, count) in [("ci", 0), ("scheduled", 1)] {
            let workflow = text_of(&rust_jobs, &format!(".github/workflows/{file}.yml"));
            assert_eq!(workflow.matches("id: runner\n").count(), count);
        }
    }

    #[cfg(unix)]
    fn step_command<'a>(ci: &'a str, needle: &str) -> &'a str {
        ci.lines()
            .find(|line| line.contains(needle))
            .unwrap()
            .trim()
            .strip_prefix("run: ")
            .unwrap()
    }

    #[cfg(unix)]
    fn worker_source(source: &crate::fixture::Fixture) -> Project {
        source.git_init();
        source.write(
            "tools/ci_runner.py",
            "import sys, os, pathlib\n\
            if os.environ['TRIAL'] == 'miss': sys.exit(1)\n\
            if os.environ['TRIAL'] == 'empty': sys.exit(0)\n\
            binary = pathlib.Path(sys.argv[3]) / 'bin/harness'\n\
            binary.parent.mkdir()\nbinary.write_text('image')\nbinary.chmod(0o700)\n",
        );
        source.write(
            "runner/ci-install.sh",
            "mkdir \"$1/bin\" && printf source > \"$1/bin/harness\" && chmod +x \"$1/bin/harness\"",
        );
        let project = optional_image(source.root().to_str().unwrap(), &source.commit("original"));
        source.write("runner/other", "next");
        source.commit("advance the source");
        project
    }

    #[cfg(unix)]
    #[test]
    fn rust_on_runner_miss_refuses_an_expired_build() {
        use crate::fixture::Fixture;
        let source = Fixture::new("runner deadline source");
        let project = worker_source(&source);
        let job = Fixture::new("runner deadline job");
        let outputs = workflows(job.root(), &project);
        let ci = text_of(&outputs, ".github/workflows/ci.yml");
        let restore = step_command(ci, "ci_runner.py ");
        let build = step_command(ci, "sh ./ci-install.sh");
        let path = job.root().join("path");
        // The clock counts from the start of the machine, and a CI machine is minutes old.
        let started = format!("-{}", crate::config::gates::SETUP_LIMIT_S);
        let run = |line: &str| {
            let mut command = std::process::Command::new("sh");
            crate::fixture::isolate(&mut command, job.root());
            command
                .args(["-ec", line])
                .current_dir(job.root())
                .env("RUNNER_TEMP", job.root())
                .env("GITHUB_PATH", &path)
                .env("GITHUB_OUTPUT", job.root().join("out"))
                .env("TRIAL", "miss")
                .env("HARNESS_STARTED", &started)
                .output()
                .unwrap()
        };
        let result = run(restore);
        assert!(result.status.success(), "{result:?}");
        let expired = run(build);
        assert!(!expired.status.success() && !path.exists(), "{expired:?}");
        assert!(String::from_utf8_lossy(&expired.stderr).contains("runner-timeout:"));
    }

    #[cfg(unix)]
    #[test]
    fn rust_on_runner_miss_restores_or_builds_from_the_same_pin() {
        use crate::fixture::Fixture;
        let source = Fixture::new("optional image source");
        let project = worker_source(&source);
        let job = Fixture::new("optional image job");
        let outputs = workflows(job.root(), &project);
        let ci = text_of(&outputs, ".github/workflows/ci.yml");
        let restore = step_command(ci, "ci_runner.py ");
        let build = step_command(ci, "sh ./ci-install.sh");
        for trial in ["hit", "miss", "empty", "changed", "occupied"] {
            let temporary = job.root().join(trial);
            std::fs::create_dir(&temporary).unwrap();
            let path = temporary.join("path");
            let output = temporary.join("output");
            let stable = temporary.join("harness-install");
            if trial == "occupied" {
                std::fs::create_dir(&stable).unwrap();
            }
            let run = |line: &str, started: &str| {
                let mut command = std::process::Command::new("sh");
                crate::fixture::isolate(&mut command, job.root());
                command
                    .args(["-ec", line])
                    .env("HARNESS_STARTED", started)
                    .current_dir(job.root())
                    .env("RUNNER_TEMP", &temporary)
                    .env("GITHUB_PATH", &path)
                    .env("GITHUB_OUTPUT", &output)
                    .env(
                        "TRIAL",
                        if matches!(trial, "changed" | "occupied") {
                            "miss"
                        } else {
                            trial
                        },
                    )
                    .output()
                    .unwrap()
            };
            let result = run(restore, "");
            if trial == "empty" {
                assert!(!result.status.success() && !path.exists() && !output.exists());
                continue;
            }
            assert!(result.status.success(), "{result:?}");
            let signal = std::fs::read_to_string(&output).unwrap();
            let expected = if trial == "hit" {
                assert_eq!(signal, "restored=true\n");
                "image"
            } else {
                let started = signal
                    .strip_prefix("restored=false\nstarted=")
                    .unwrap()
                    .trim_end();
                assert!(!path.exists());
                if trial == "changed" {
                    assert!(
                        run(
                            r#"git -C "$RUNNER_TEMP/harness-runner" checkout --detach origin/HEAD"#,
                            ""
                        )
                        .status
                        .success()
                    );
                    assert!(!run(build, started).status.success() && !path.exists());
                    continue;
                }
                let fallback = run(build, started);
                assert!(fallback.status.success(), "{fallback:?}");
                "source"
            };
            let entry = std::fs::read_to_string(path).unwrap();
            assert_eq!(entry.lines().count(), 1);
            let bin = std::path::Path::new(entry.trim_end()).join("harness");
            if trial == "miss" {
                assert_eq!(bin, stable.join("bin/harness"));
            } else if trial == "occupied" {
                assert!(!bin.starts_with(&stable) && !stable.join("bin").exists());
            }
            assert_eq!(std::fs::read_to_string(bin).unwrap(), expected);
        }
    }

    #[test]
    fn binary_only_jobs_never_build_the_runner() {
        let fixture = crate::fixture::Fixture::new("ci_binary_only");
        let rev = "a".repeat(64);
        let pin = "b".repeat(64);
        let mut project: Project = toml::from_str(&format!(
            "[project]\npacks = ['go', 'core']\nrunner_version = '0.1.0'\n\
             [ci]\nrequire_runner_binary = true\nrust_components = []\nrunner_fingerprint = '{pin}'\n\
             [harness]\ncrate_dir = ''\ntemplate_repo = 'https://example.test/t'\nrunner_rev = '{rev}'"
        )).unwrap();
        for archive in [String::new(), format!("file:{}", "c".repeat(64))] {
            project.ci.runner_archive = archive;
            let outputs = workflows(fixture.root(), &project);
            for (file, jobs, toolchains) in [("ci", 1, 0), ("scheduled", 2, 1)] {
                let workflow = text_of(&outputs, &format!(".github/workflows/{file}.yml"));
                assert_eq!(
                    workflow
                        .matches(&format!("ci_runner.py {rev} {pin} "))
                        .count(),
                    jobs
                );
                assert!(!workflow.contains("ci-install.sh") && !workflow.contains("cargo install"));
                assert_eq!(workflow.matches(TOOLCHAIN).count(), toolchains);
                assert_eq!(workflow.matches("run: harness tools install").count(), 1);
            }
        }
        project.ci.rust_components = vec!["clippy".into(), "rustfmt".into()];
        let outputs = workflows(fixture.root(), &project);
        let ci = text_of(&outputs, ".github/workflows/ci.yml");
        assert_eq!(ci.matches("components: clippy, rustfmt").count(), 1);
        project.ci.runner_archive.clear();
        project.ci.runner_fingerprint.clear();
        assert!(install_line(&project).contains("runner-pin:"));
        project.ci.install_harness = "cargo install bad".into();
        assert!(!install_line(&project).contains("cargo install"));
    }

    #[test]
    fn a_runner_archive_needs_both_pins_and_a_known_source() {
        let fixture = crate::fixture::Fixture::new("runner_archive");
        let rev = "a".repeat(64);
        let pin = "b".repeat(64);
        let digest = "c".repeat(64);
        let render = |archive: &str, fingerprint: &str| {
            let project: Project = toml::from_str(&format!(
                "[project]\nrunner_version = '0.1.0'\n\
                 [ci]\nrunner_archive = '{archive}'\nrunner_fingerprint = '{fingerprint}'\n\
                 [harness]\ncrate_dir = ''\ntemplate_repo = 'https://example.test/t'\nrunner_rev = '{rev}'"
            ))
            .unwrap();
            workflows(fixture.root(), &project)
        };
        for source in ["file", "github"] {
            let archive = format!("{source}:{digest}");
            let outputs = render(&archive, &pin);
            let command = format!("ci_runner.py {rev} {pin} \"$root\" {archive} ||");
            let ci = text_of(&outputs, ".github/workflows/ci.yml");
            let scheduled = text_of(&outputs, ".github/workflows/scheduled.yml");
            assert_eq!(ci.matches(&command).count(), 1);
            assert_eq!(scheduled.matches(&command).count(), 2);
            assert_eq!(ci.matches("sh ./ci-install.sh").count(), 1);
            assert_eq!(
                ci.matches("harness tools install --skip-scheduled").count(),
                1
            );
        }
        for (archive, fingerprint) in [
            (format!("github:{digest}"), ""),
            (format!("github:{digest};echo wrong"), pin.as_str()),
            (format!("file:{}", digest.to_uppercase()), &pin),
            (format!("https://example.test/{digest}"), &pin),
        ] {
            let outputs = render(&archive, fingerprint);
            let (code, field) = if fingerprint.is_empty() {
                ("runner-pin:", "`runner_fingerprint`")
            } else {
                ("runner-archive:", "`runner_archive`")
            };
            for (file, count) in [("ci", 1), ("scheduled", 2)] {
                let workflow = text_of(&outputs, &format!(".github/workflows/{file}.yml"));
                assert!(!workflow.contains("ci_runner.py") && !workflow.contains(&archive));
                let errors = workflow
                    .lines()
                    .filter_map(|line| line.trim().strip_prefix("- run: "))
                    .filter(|command| command.contains(code))
                    .collect::<Vec<_>>();
                assert_eq!(errors.len(), count);
                for command in errors {
                    check_install_error(command, code, field);
                }
            }
        }
    }

    #[test]
    fn only_a_commit_pin_can_restore_a_runner() {
        let pin = "b".repeat(64);
        let mut project: Project = toml::from_str(&format!(
            "[ci]\nrunner_fingerprint = '{pin}'\n[harness]\ntemplate_repo = 'https://example.test/t'"
        ))
        .unwrap();
        project.harness.crate_dir.clear();
        project.project.runner_version = Some("0.1.0".to_owned());
        assert!(install_line(&project).contains("exit 1"));
        let fixture = crate::fixture::Fixture::new("ci_runner_image");
        for rev in ["a".repeat(40), "c".repeat(64)] {
            project.harness.runner_rev.clone_from(&rev);
            let line = install_line(&project);
            assert!(
                line.contains(&format!("ci_runner.py {rev} {pin} ")),
                "{line}"
            );
            assert!(line.contains("||") && line.contains("cargo install --locked"));
            let outputs = workflows(fixture.root(), &project);
            let ci = text_of(&outputs, ".github/workflows/ci.yml");
            let scheduled = text_of(&outputs, ".github/workflows/scheduled.yml");
            assert_eq!(ci.matches(&line).count(), 1);
            assert_eq!(scheduled.matches(&line).count(), 2);
            assert_eq!(
                ci.matches("harness tools install --skip-scheduled").count(),
                1
            );
        }
        for bad in ["echo bad", "--fingerprint", &pin[..40]] {
            project.ci.runner_fingerprint = bad.to_owned();
            let line = install_line(&project);
            assert!(line.contains("exit 1") && !line.contains(bad), "{line}");
        }
    }

    /// S14: a project with a pinned template gets an `upgrade --check` job that reports drift
    /// against it and never blocks `required`.
    #[test]
    fn ci_reports_template_drift_without_blocking() {
        let fixture = crate::fixture::Fixture::new("ci_upgrade_check_job");
        let unpinned = pinned("", Some("0.3.1"));
        let without = workflows(fixture.root(), &unpinned);
        for output in &without {
            assert!(!output.text.contains("upgrade --check"), "{}", output.path);
        }
        let project = pinned("https://example.test/t", Some("0.3.1"));
        let outputs = workflows(fixture.root(), &project);
        let ci = text_of(&outputs, ".github/workflows/ci.yml");
        assert!(!ci.contains("upgrade"), "{ci}");
        let scheduled = text_of(&outputs, ".github/workflows/scheduled.yml");
        let job = scheduled.split_once("  upgrade-check:\n").unwrap().1;
        // A due upgrade fails the nightly run, else nobody sees it.
        assert!(!job.contains("continue-on-error"), "{job}");
        assert!(
            job.contains("git clone --quiet --depth 1 --branch v0.3.1 https://example.test/t"),
            "{job}"
        );
        assert!(job.contains("harness upgrade --check --from"), "{job}");
    }

    /// A pull request does not wait for a tool that only the scheduled tier runs.
    #[test]
    fn only_the_scheduled_tier_installs_its_own_tools() {
        let fixture = crate::fixture::Fixture::new("ci_skip_scheduled_tools");
        let outputs = workflows(
            fixture.root(),
            &pinned("https://example.test/t", Some("0.3.1")),
        );
        let ci = text_of(&outputs, ".github/workflows/ci.yml");
        assert_eq!(
            ci.matches("harness tools install --skip-scheduled\n")
                .count(),
            1,
            "{ci}"
        );
        assert_eq!(ci.matches("harness tools install").count(), 1, "{ci}");
        let scheduled = text_of(&outputs, ".github/workflows/scheduled.yml");
        assert!(scheduled.contains("harness tools install\n"), "{scheduled}");
    }

    #[test]
    fn scheduled_failure_reports_even_without_issues() {
        let fixture = crate::fixture::Fixture::new("ci_scheduled_failure");
        let project = pinned("https://example.test/t", Some("0.3.1"));
        let outputs = workflows(fixture.root(), &project);
        let workflow = text_of(&outputs, ".github/workflows/scheduled.yml");
        let (_, report) = workflow
            .split_once("run: harness verify scheduled --ci\n      - if: failure()\n        run: ")
            .unwrap();
        let (script, env) = report.split_once("\n        env:\n").unwrap();
        assert!(env.contains("GH_TOKEN: ${{ github.token }}"));
        assert!(env.contains("RUN_URL: ${{ github.server_url }}/${{ github.repository }}/actions/runs/${{ github.run_id }}"));
        let url = "https://example.test/org/project/actions/runs/42";
        // The API can return an error after partial output. Only trust a successful read.
        let mock = r#"
gh() {
  case "$*" in
    'api repos/org/project --jq .has_issues') printf '%s\n' "$SETTING"; return "$READ" ;;
    'issue create '*)
      printf '%s\n' "$@" >> calls
      return "$CREATE" ;;
    *) exit 99 ;;
  esac
}
"#;
        let issue = format!(
            "issue\ncreate\n--repo\norg/project\n--title\nscheduled verify failed\n--body\n{url}\n"
        );
        for (setting, read, create, calls) in [
            ("false", "0", "0", ""),
            ("true", "0", "0", issue.as_str()),
            ("false", "1", "0", issue.as_str()),
            ("", "0", "1", issue.as_str()),
        ] {
            fixture.write("calls", "");
            fixture.write("summary", "");
            let result = std::process::Command::new("sh")
                .current_dir(fixture.root())
                .env_clear()
                .env("SETTING", setting)
                .env("READ", read)
                .env("CREATE", create)
                .env("RUN_URL", url)
                .env("GITHUB_REPOSITORY", "org/project")
                .env("GITHUB_STEP_SUMMARY", "summary")
                .args([
                    "-ec",
                    &format!("{mock}{}", script.trim_start_matches("|\n")),
                ])
                .output()
                .unwrap();
            assert_eq!(
                std::fs::read_to_string(fixture.root().join("calls")).unwrap(),
                calls,
                "{setting} {read}"
            );
            assert_eq!(result.status.success(), create == "0", "{result:?}");
            let summary = std::fs::read_to_string(fixture.root().join("summary")).unwrap();
            assert!(
                summary.contains(url) && summary.contains("failed"),
                "{summary}"
            );
        }
    }

    /// The verification job reads the checkout and the reviews, and writes nothing.
    #[test]
    fn the_job_has_no_permission_that_it_does_not_use() {
        let fixture = crate::fixture::Fixture::new("ci_permissions");
        let project = pinned("https://example.test/t", Some("0.3.1"));
        let outputs = own_workflows(fixture.root(), &project);
        let ci = text_of(&outputs, CI);
        let job = "    permissions:\n      contents: read\n      pull-requests: read\n    steps:\n";
        assert_eq!(ci.matches(job).count(), 1, "{ci}");
        assert_eq!(ci.matches("permissions:").count(), 2, "{ci}");
        assert!(!ci.contains("write"), "{ci}");
    }

    /// The console holds the first dead links only. A run whose links only timed out passes, so
    /// the upload does not wait for a failure (R-394).
    #[test]
    fn the_scheduled_job_uploads_its_logs_after_every_run() {
        let fixture = crate::fixture::Fixture::new("ci_scheduled_logs");
        let project = pinned("https://example.test/t", Some("0.3.1"));
        let outputs = workflows(fixture.root(), &project);
        let scheduled = text_of(&outputs, ".github/workflows/scheduled.yml");
        let job = job_text(scheduled, "scheduled");
        let upload = format!(
            "      - if: ${{{{ !cancelled() }}}}\n        uses: {UPLOAD}\n        with:\n          \
             name: verify-logs-scheduled\n          path: .artifacts/verify/\n"
        );
        assert!(job.contains(&upload), "{job}");
        assert!(job.find("verify scheduled --ci") < job.find(&upload));
    }

    /// The owner can start the scheduled tier by hand, for example to confirm a fix to it
    /// without waiting for the next cron run.
    #[test]
    fn the_scheduled_workflow_can_be_started_by_hand() {
        let fixture = crate::fixture::Fixture::new("ci_scheduled_dispatch");
        let project = pinned("https://example.test/t", Some("0.3.1"));
        let outputs = workflows(fixture.root(), &project);
        let scheduled = text_of(&outputs, ".github/workflows/scheduled.yml");
        assert!(
            scheduled.contains("on:\n  workflow_dispatch:\n  schedule:\n"),
            "{scheduled}"
        );
    }
}
