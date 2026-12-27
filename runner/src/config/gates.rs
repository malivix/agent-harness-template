//! Reads `harness/gates.toml`, the gate steps of each tier (harness.md).

use std::collections::{BTreeMap, BTreeSet};

use serde::Deserialize;
use toml::Spanned;

use crate::adapters::{ADAPTERS, Adapter};
use crate::checks::{self, CheckEntry};

mod scope;
pub use scope::Scope;

mod package_filter;
pub use package_filter::PackageFilter;

mod step;
pub use step::{Overlap, PassReuse, Step};

mod pre_commit;
pub use pre_commit::PreCommit;

mod nextest_report;
pub use nextest_report::NextestReport;

mod parse_spec;
pub use parse_spec::ParseSpec;

mod gates_file;
pub use gates_file::{GatesFile, budget};

/// The placeholders an argument may be. Each one is a whole argument.
pub const PLACEHOLDERS: &[&str] = &[
    "{packages}",
    "{core_packages}",
    "{diff_file}",
    JUNIT_PATH,
    NEXTEST_JUNIT,
];

/// Reserve one output path per `JUnit` invocation.
pub(crate) const JUNIT_PATH: &str = "{junit}";

/// Bind a nextest tool configuration to this invocation's report store.
pub(crate) const NEXTEST_JUNIT: &str = "{nextest-junit}";

/// The largest `timeout_s` of one step.
pub(crate) const MAX_TIMEOUT_S: u32 = 3600;

/// The deadline of the whole fast tier (harness.md).
pub const FAST_DEADLINE_S: u32 = 480;

/// What a step runs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    /// A program with an argument list, never through a shell.
    Program {
        /// A bare program name. `cargo` resolves to the `CARGO` variable.
        program: String,
        /// The arguments, passed as is apart from whole-argument placeholders.
        args: Vec<String>,
    },
    /// An in-process check, named by its registry ID.
    Check(String),
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawFile {
    version: Spanned<u32>,
    repo: RawRepo,
    #[serde(default)]
    fast: Vec<RawStep>,
    #[serde(default)]
    full: Vec<RawStep>,
    #[serde(default)]
    scheduled: Vec<RawStep>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawRepo {
    default_branch: Spanned<String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawStep {
    id: Spanned<String>,
    program: Option<String>,
    args: Option<Vec<String>>,
    check: Option<String>,
    tool: Option<String>,
    env: Option<BTreeMap<String, String>>,
    ci_env: Option<BTreeMap<String, String>>,
    shard_args: Option<Vec<String>>,
    env_passthrough: Option<Vec<String>>,
    #[serde(default)]
    scope: Scope,
    #[serde(default)]
    packages: PackageFilter,
    #[serde(default)]
    when_changed: Vec<String>,
    timeout_s: Option<u32>,
    #[serde(default)]
    defer_to_ci: bool,
    #[serde(default)]
    report_only: bool,
    pre_commit: Option<bool>,
    reuse: Option<bool>,
    parallel: Option<bool>,
    parser: Option<String>,
    measure: Option<String>,
    report: Option<String>,
    #[serde(default)]
    reports: Vec<String>,
    pattern: Option<String>,
    dir: Option<String>,
    #[serde(default)]
    uses: Vec<String>,
}

/// A fault and the line it sits on.
type Fault = (Option<u32>, String);

/// True for kebab case: lower-case words of letters and digits joined by `-`.
pub(crate) fn is_kebab(id: &str) -> bool {
    !id.is_empty()
        && id.split('-').all(|word| {
            !word.is_empty()
                && word
                    .chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
        })
}

/// True for a branch name that git takes as is and that cannot read as an option.
fn is_branch_name(name: &str) -> bool {
    !name.is_empty()
        && !name.starts_with('-')
        && !name.contains("..")
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | '/'))
}

/// Checks the program name and each argument of a program step.
fn check_program(id: &str, program: &str, args: &[String]) -> Result<(), String> {
    let bare = !program.is_empty()
        && !program.contains(['/', '\\'])
        && !program.chars().any(char::is_whitespace);
    if !bare {
        return Err(format!(
            "step `{id}`: `{program}` is not a bare program name; give the name only, with no path or shell text"
        ));
    }
    if program.contains('{') {
        return Err(format!(
            "step `{id}`: `program = \"{program}\"` holds `{{`; placeholders go in `args` only"
        ));
    }
    for arg in args {
        if PLACEHOLDERS.contains(&arg.as_str()) || !arg.contains('{') {
            continue;
        }
        let known = PLACEHOLDERS.iter().find(|name| arg.contains(*name));
        return Err(match known {
            Some(name) => format!(
                "step `{id}`: placeholder {name} must be a whole argument, not part of `{arg}`"
            ),
            None => format!(
                "step `{id}`: unknown placeholder in `{arg}`; use one of {}",
                PLACEHOLDERS.join(", ")
            ),
        });
    }
    Ok(())
}

/// Checks that no env value holds `{`. Placeholders expand in `args` only.
fn check_env(id: &str, env: Option<&BTreeMap<String, String>>) -> Result<(), String> {
    for (name, value) in env.into_iter().flatten() {
        if value.contains('{') {
            return Err(format!(
                "step `{id}`: env value of `{name}` holds `{{`; placeholders go in `args` only"
            ));
        }
    }
    Ok(())
}

fn program_input_name(name: &str) -> bool {
    !name.is_empty()
        && !name.eq_ignore_ascii_case("GH_TOKEN")
        && name.bytes().enumerate().all(|(i, byte)| {
            byte == b'_' || byte.is_ascii_alphabetic() || (i > 0 && byte.is_ascii_digit())
        })
}

/// Keep the same meaning on workers where variable names ignore case.
/// `shard_args` must name `{shard}` and `{shards}`, and holds no other brace or null
/// character. A fixed count would leave tests in no shard when it differs from `shards`.
fn check_shard_args(id: &str, args: &[String]) -> Result<(), String> {
    if args.is_empty() {
        return Ok(());
    }
    let plain = |arg: &String| {
        let rest = arg.replace("{shards}", "").replace("{shard}", "");
        !arg.is_empty() && !rest.contains(['{', '}', '\0'])
    };
    let names = |name: &str| args.iter().any(|arg| arg.contains(name));
    if !args.iter().all(plain) || !names("{shard}") || !names("{shards}") {
        return Err(format!(
            "step `{id}`: invalid `shard_args`\n\
             help: name the shard as `{{shard}}` and the count as `{{shards}}`, such as \
             [\"--partition\", \"count:{{shard}}/{{shards}}\"]"
        ));
    }
    Ok(())
}

fn check_ci_env(id: &str, values: &BTreeMap<String, String>) -> Result<(), String> {
    let mut names = BTreeSet::new();
    for (name, value) in values {
        if !program_input_name(name) {
            return Err(format!(
                "step `{id}`: invalid or reserved name in `ci_env`\n\
                 help: start with an ASCII letter or underscore, then use ASCII letters, digits or underscores. Omit `GH_TOKEN`"
            ));
        }
        if !names.insert(name.to_ascii_uppercase()) {
            return Err(format!(
                "step `{id}`: duplicate name in `ci_env`\nhelp: keep names unique even when you ignore case"
            ));
        }
        if value.contains(['{', '\0']) {
            return Err(format!(
                "step `{id}`: invalid value in `ci_env`\nhelp: use a literal without opening braces or null characters"
            ));
        }
    }
    Ok(())
}

/// A program may request exact variable names. Prefix rules belong to the project.
fn check_passthrough(id: &str, names: &[String]) -> Result<(), String> {
    for name in names {
        if !program_input_name(name) {
            return Err(format!(
                "step `{id}`: use exact variable names in `env_passthrough`; omit GH_TOKEN"
            ));
        }
    }
    Ok(())
}

/// Checks each `when_changed` glob: not empty, relative, not ending in `/`, and free of the
/// `[` and `{` forms the walker does not support.
fn check_globs(id: &str, globs: &[String]) -> Result<(), String> {
    if !globs.is_empty() && globs.iter().all(|glob| glob.starts_with('!')) {
        return Err(format!(
            "step `{id}`: `when_changed` only excludes paths; start with a glob to include, such as `**`"
        ));
    }
    for glob in globs {
        let glob = glob.strip_prefix('!').unwrap_or(glob);
        let bad = glob.is_empty()
            || glob.starts_with('/')
            || glob.ends_with('/')
            || glob.contains(['[', '{']);
        if bad {
            return Err(format!(
                "step `{id}`: `when_changed` glob `{glob}` is invalid; give a relative path glob \
                 with `*`, `**` and `?` only, no leading or trailing `/`"
            ));
        }
    }
    Ok(())
}

/// Checks `dir`: a program step only, a relative folder with no `..` part.
fn check_dir(id: &str, dir: Option<&str>, action: &Action) -> Result<(), String> {
    let Some(dir) = dir else {
        return Ok(());
    };
    if matches!(action, Action::Check(_)) {
        return Err(format!("step `{id}`: a check step takes no `dir`"));
    }
    let bad = dir.is_empty()
        || dir.starts_with('/')
        || dir.contains('\\')
        || dir.split('/').any(|part| part == "..");
    if bad {
        return Err(format!(
            "step `{id}`: `dir = \"{dir}\"` must be a relative folder with no `..` part"
        ));
    }
    Ok(())
}

/// Checks the timeout of a step. A program step needs one.
fn check_timeout(id: &str, timeout_s: Option<u32>, action: &Action) -> Result<(), String> {
    match timeout_s {
        None if matches!(action, Action::Program { .. }) => Err(format!(
            "step `{id}`: a program step needs `timeout_s`, at most {MAX_TIMEOUT_S}"
        )),
        Some(0) => Err(format!("step `{id}`: `timeout_s` must be above 0")),
        Some(value) if value > MAX_TIMEOUT_S => Err(format!(
            "step `{id}`: `timeout_s = {value}` is over the limit of {MAX_TIMEOUT_S}"
        )),
        _ => Ok(()),
    }
}

/// Builds the action of a step: exactly one of `program` and `check`. With a `registry`, a
/// check must name one of its entries; with none, any check name is taken.
fn action(raw: &mut RawStep, registry: Option<&[CheckEntry]>) -> Result<Action, String> {
    let id = raw.id.get_ref().clone();
    match (raw.program.take(), raw.check.take()) {
        (Some(_), Some(_)) => Err(format!(
            "step `{id}` sets both `program` and `check`; keep one"
        )),
        (None, None) => Err(format!("step `{id}` needs `program` or `check`")),
        (Some(program), None) => {
            let args = raw.args.take().unwrap_or_default();
            check_program(&id, &program, &args)?;
            Ok(Action::Program { program, args })
        }
        (None, Some(check)) => {
            if raw.args.is_some()
                || raw.env.is_some()
                || raw.ci_env.is_some()
                || raw.shard_args.is_some()
                || raw.tool.is_some()
                || raw.env_passthrough.is_some()
            {
                return Err(format!(
                    "step `{id}`: a check step takes no `args`, `env`, `ci_env`, `shard_args`, `env_passthrough` or `tool`"
                ));
            }
            if registry.is_some_and(|known| checks::find(known, &check).is_none()) {
                return Err(format!(
                    "step `{id}`: `{check}` is not an xtask check; name an entry of CHECKS"
                ));
            }
            Ok(Action::Check(check))
        }
    }
}

/// The adapter that a step with the parser `facts` asks: its last argument.
pub(crate) fn adapter_of(action: &Action) -> Option<&'static dyn Adapter> {
    let Action::Program { args, .. } = action else {
        return None;
    };
    let mut all = ADAPTERS.iter().copied();
    all.find(|adapter| args.last().is_some_and(|last| last == adapter.name()))
}

/// An adapter goes with the parser `facts`, and `reports` with an adapter that reads some.
fn check_facts(id: &str, name: &str, parse: &ParseSpec, action: &Action) -> Result<(), String> {
    let has_reports = !parse.reports.is_empty();
    if name != "facts" {
        return if has_reports {
            Err(format!(
                "step `{id}`: `reports` goes with the parser `facts`"
            ))
        } else {
            Ok(())
        };
    }
    let Some(adapter) = adapter_of(action) else {
        return Err(format!(
            "step `{id}`: the last argument of a step with the parser `facts` is the name of its \
             adapter, such as `args = [\"adapter\", \"tool_reports\"]`"
        ));
    };
    let asked = adapter.name();
    match (adapter.reads_reports(), has_reports) {
        (true, false) => Err(format!(
            "step `{id}`: the adapter `{asked}` needs `reports`, the paths of the reports"
        )),
        (false, true) => Err(format!(
            "step `{id}`: the adapter `{asked}` reads no report; delete `reports`"
        )),
        _ => Ok(()),
    }
}

/// Checks the parse keys: only a program step takes them; a generic parser needs `measure`;
/// `report` goes with `junit` and `sarif`, and `pattern` with `lines`, which needs it, and
/// `exit-code`; its regex compiles and names the group `msg`; a measure ID has the form `QM-<n>` or `QM-<n>.<part>`.
fn check_parse(id: &str, parse: &ParseSpec, action: &Action) -> Result<(), String> {
    let junit_paths = match action {
        Action::Program { args, .. } => args.iter().filter(|arg| *arg == JUNIT_PATH).count(),
        Action::Check(_) => 0,
    };
    if junit_paths != 0
        && (junit_paths != 1 || parse.parser.as_deref() != Some("junit") || parse.report.is_some())
    {
        return Err(format!(
            "junit-path: step `{id}` has conflicting output settings\n\
             help: use one `{JUNIT_PATH}` argument with `parser = \"junit\"` and omit `report`"
        ));
    }
    let any = parse.parser.is_some()
        || parse.measure.is_some()
        || parse.report.is_some()
        || !parse.reports.is_empty()
        || parse.pattern.is_some();
    if !any {
        return Ok(());
    }
    if matches!(action, Action::Check(_)) {
        return Err(format!(
            "step `{id}`: a check step takes no `parser`, `measure`, `report` or `pattern`"
        ));
    }
    let name = parse.parser_of(id);
    let generic = crate::parsers::GENERIC.contains(&name);
    match (&parse.measure, generic) {
        (None, true) => {
            return Err(format!(
                "step `{id}`: parser `{name}` needs `measure`, the QM ID of its findings"
            ));
        }
        (Some(_), false) => {
            return Err(format!(
                "step `{id}`: `measure` goes with a generic parser ({}) only",
                crate::parsers::GENERIC.join(", ")
            ));
        }
        (Some(measure), true) if !crate::config::quality::is_measure_id(measure) => {
            return Err(format!(
                "step `{id}`: `measure = \"{measure}\"` is not a QM ID such as QM-38"
            ));
        }
        (Some(_) | None, _) => {}
    }
    if parse.report.is_some() && !matches!(name, "junit" | "sarif") {
        return Err(format!(
            "step `{id}`: `report` goes with the `junit` and `sarif` parsers only"
        ));
    }
    check_facts(id, name, parse, action)?;
    if name == "junit" && parse.report.is_none() && junit_paths == 0 {
        return Err(format!(
            "step `{id}`: parser `junit` needs `report`, the path of the JUnit XML file"
        ));
    }
    match (&parse.pattern, name) {
        (Some(pattern), "lines" | "exit-code" | "test-output") => {
            let regex = regex::Regex::new(pattern)
                .map_err(|error| format!("step `{id}`: `pattern` does not compile: {error}"))?;
            if !regex.capture_names().flatten().any(|group| group == "msg") {
                return Err(format!(
                    "step `{id}`: `pattern` needs the named group `msg` (and may name `path` \
                     and `line`)"
                ));
            }
            Ok(())
        }
        (None, "lines") => Err(format!("step `{id}`: parser `lines` needs `pattern`")),
        (Some(_), _) => Err(format!(
            "step `{id}`: `pattern` goes with the `lines`, `exit-code` and `test-output` parsers only"
        )),
        (None, _) => Ok(()),
    }
}

/// Refuses `packages = "lib"` outside `scope = "changed-crates"`, the only scope whose
/// `{packages}` the filter narrows, and outside a `dir`, whose own workspace it asks about.
fn check_packages(
    id: &str,
    packages: PackageFilter,
    scope: Scope,
    dir: Option<&str>,
) -> Result<(), String> {
    if packages == PackageFilter::Lib && scope != Scope::ChangedCrates && dir.is_none() {
        return Err(format!(
            "step `{id}`: `packages = \"lib\"` needs `scope = \"changed-crates\"` or `dir`"
        ));
    }
    Ok(())
}

fn check_step(
    text: &str,
    mut raw: RawStep,
    registry: Option<&[CheckEntry]>,
) -> Result<Step, Fault> {
    let line = super::line_at(text, raw.id.span().start);
    let id = raw.id.get_ref().clone();
    if !is_kebab(&id) {
        return Err((line, format!("step id `{id}` must be kebab case")));
    }
    let action = action(&mut raw, registry).map_err(|message| (line, message))?;
    let parse = ParseSpec {
        nextest: NextestReport::from_action(&id, raw.parser.as_deref().unwrap_or(&id), &action)
            .map_err(|message| (line, message))?,
        parser: raw.parser.take(),
        measure: raw.measure.take(),
        report: raw.report.take(),
        reports: std::mem::take(&mut raw.reports),
        pattern: raw.pattern.take(),
    };
    check_parse(&id, &parse, &action).map_err(|message| (line, message))?;
    if matches!(action, Action::Check(_)) && raw.pre_commit.is_some() {
        return Err((
            line,
            format!(
                "step `{id}`: a check step takes no `pre_commit`; every check runs in `verify --pre-commit`"
            ),
        ));
    }
    if matches!(action, Action::Check(_)) && raw.parallel.is_some() {
        return Err((
            line,
            format!("step `{id}`: a check step takes no `parallel`; the checks overlap already"),
        ));
    }
    let ci_env = raw.ci_env.unwrap_or_default();
    let shard_args = raw.shard_args.unwrap_or_default();
    let env_passthrough = raw.env_passthrough.unwrap_or_default();
    check_timeout(&id, raw.timeout_s, &action)
        .and_then(|()| check_dir(&id, raw.dir.as_deref(), &action))
        .and_then(|()| check_packages(&id, raw.packages, raw.scope, raw.dir.as_deref()))
        .and_then(|()| check_env(&id, raw.env.as_ref()))
        .and_then(|()| check_ci_env(&id, &ci_env))
        .and_then(|()| check_shard_args(&id, &shard_args))
        .and_then(|()| check_passthrough(&id, &env_passthrough))
        .and_then(|()| check_globs(&id, &raw.when_changed))
        .map_err(|message| (line, message))?;
    // What an adapter reads is no input that a key could hold.
    let reuse = if raw.reuse == Some(false) || parse.asks_adapter(&id) {
        PassReuse::Never
    } else {
        PassReuse::Allowed
    };
    Ok(Step {
        id,
        action,
        tool: raw.tool,
        env: raw.env.unwrap_or_default(),
        ci_env,
        shard_args,
        env_passthrough,
        scope: raw.scope,
        packages: raw.packages,
        when_changed: raw.when_changed,
        timeout_s: raw.timeout_s,
        defer_to_ci: raw.defer_to_ci,
        report_only: raw.report_only,
        pre_commit: if raw.pre_commit == Some(true) {
            PreCommit::Run
        } else {
            PreCommit::Skip
        },
        reuse,
        overlap: if raw.parallel == Some(true) {
            Overlap::Allowed
        } else {
            Overlap::Never
        },
        parse,
        dir: raw.dir,
        uses: raw.uses,
    })
}

/// Checks every step of one tier, and that no ID repeats in it.
fn check_tier(
    text: &str,
    (tier, raw): (&str, Vec<RawStep>),
    registry: Option<&[CheckEntry]>,
) -> Result<Vec<Step>, Fault> {
    let mut seen = BTreeSet::new();
    let mut steps = Vec::new();
    for row in raw {
        let line = super::line_at(text, row.id.span().start);
        let step = check_step(text, row, registry)?;
        if tier != "fast" && step.pre_commit == PreCommit::Run {
            return Err((
                line,
                format!(
                    "step `{}`: only a fast step takes `pre_commit`; the pre-commit hook runs the fast tier",
                    step.id
                ),
            ));
        }
        if !seen.insert(step.id.clone()) {
            return Err((
                line,
                format!(
                    "step id `{}` appears twice in its tier; rename one",
                    step.id
                ),
            ));
        }
        let asks = |own: &Step| {
            let adapter = adapter_of(&own.action).filter(|_| own.parse.asks_adapter(&own.id));
            adapter.map(Adapter::name)
        };
        if let Some(adapter) = asks(&step)
            && let Some(other) = steps.iter().find(|other| asks(other) == Some(adapter))
        {
            return Err((
                line,
                format!(
                    "the steps `{}` and `{}` ask the same adapter; give one of them all reports",
                    other.id, step.id
                ),
            ));
        }
        steps.push(step);
    }
    Ok(steps)
}

/// Checks the file-level keys.
fn check_file(
    text: &str,
    raw: RawFile,
    registry: Option<&[CheckEntry]>,
) -> Result<GatesFile, Fault> {
    if *raw.version.get_ref() != 1 {
        let line = super::line_at(text, raw.version.span().start);
        return Err((line, "`version` must be 1".to_owned()));
    }
    let default_branch = raw.repo.default_branch.get_ref().clone();
    if !is_branch_name(&default_branch) {
        let line = super::line_at(text, raw.repo.default_branch.span().start);
        return Err((
            line,
            format!("`{default_branch}` is not a valid branch name"),
        ));
    }
    // Ruling R-19: a fast tier whose `timeout_s` values sum past the deadline still loads, so a
    // monorepo with several packs works. `init` warns about it, and `verify` enforces the
    // deadline on the steps it plans, which in a monorepo are the changed units only.
    let fast = check_tier(text, ("fast", raw.fast), registry)?;
    Ok(GatesFile {
        default_branch,
        fast,
        full: check_tier(text, ("full", raw.full), registry)?,
        scheduled: check_tier(text, ("scheduled", raw.scheduled), registry)?,
    })
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;
    use crate::checks::{CheckContext, CheckEntry, CheckOutput};
    use crate::exit::HarnessError;

    const FMT: &str = "version = 1\n[repo]\ndefault_branch = \"main\"\n";

    fn config_message(result: Result<GatesFile, HarnessError>) -> String {
        match result {
            Err(HarnessError::Config { message, .. }) => message,
            other => panic!("expected a config error, got {other:?}"),
        }
    }

    fn parse(steps: &str) -> Result<GatesFile, HarnessError> {
        GatesFile::from_toml(&format!("{FMT}{steps}"))
    }

    const PROGRAM: &str = "[[fast]]\nid = \"t\"\nprogram = \"python3\"\ntimeout_s = 9\n";

    /// R-336: `pre_commit = true` marks a fast program step. A check step always runs in
    /// the hook, and only the fast tier has a hook run, so the key elsewhere is a fault.
    #[test]
    fn pre_commit_marks_only_a_fast_program_step() {
        let file = parse(&format!("{PROGRAM}pre_commit = true\n")).unwrap();
        assert_eq!(file.fast[0].pre_commit, PreCommit::Run);
        assert_eq!(parse(PROGRAM).unwrap().fast[0].pre_commit, PreCommit::Skip);
        let check = "[[fast]]\nid = \"links\"\ncheck = \"links\"\npre_commit = true\n";
        assert!(
            config_message(parse(check)).contains("a check step takes no `pre_commit`"),
            "check"
        );
        let full = PROGRAM.replace("[[fast]]", "[[full]]");
        let message = config_message(parse(&format!("{full}pre_commit = true\n")));
        assert!(
            message.contains("only a fast step takes `pre_commit`"),
            "{message}"
        );
    }

    #[test]
    fn a_step_that_asks_an_adapter_names_reports_only_when_it_reads_them() {
        let ask = |adapter: &str, more: &str| {
            parse(&format!(
                "[[fast]]\nid = \"{adapter}\"\nprogram = \"harness\"\nargs = [\"adapter\", \
                 \"{adapter}\"]\nparser = \"facts\"\nmeasure = \"QM-01\"\ntimeout_s = 9\n{more}"
            ))
        };
        let reports = "reports = [\"out/lcov.info\"]\n";
        for (adapter, more) in [("overlay", ""), ("coverage", reports)] {
            let file = ask(adapter, more).unwrap();
            // An old pass would say nothing about this change.
            assert_eq!(file.fast[0].reuse, PassReuse::Never, "{adapter}");
        }
        assert!(config_message(ask("coverage", "")).contains("needs `reports`"));
        assert!(config_message(ask("overlay", reports)).contains("reads no report"));
        assert!(config_message(ask("no-such-adapter", "")).contains("the name of its adapter"));
        let other = format!("{PROGRAM}parser = \"exit-code\"\nmeasure = \"QM-01\"\n{reports}");
        assert!(config_message(parse(&other)).contains("goes with the parser `facts`"));
        let step = "[[fast]]\nid = \"b\"\nprogram = \"harness\"\nargs = [\"adapter\", \"overlay\"]\n\
                    parser = \"facts\"\nmeasure = \"QM-01\"\ntimeout_s = 9\n";
        let twice = format!("{step}{}", step.replace("\"b\"", "\"c\""));
        assert!(config_message(parse(&twice)).contains("ask the same adapter"));
    }

    /// Without the key a step runs alone, so an older project keeps its order.
    #[test]
    fn parallel_marks_only_a_program_step() {
        let file = parse(&format!("{PROGRAM}parallel = true\n")).unwrap();
        assert_eq!(file.fast[0].overlap, Overlap::Allowed);
        for text in [PROGRAM.to_owned(), format!("{PROGRAM}parallel = false\n")] {
            assert_eq!(parse(&text).unwrap().fast[0].overlap, Overlap::Never);
        }
        let check = "[[fast]]\nid = \"links\"\ncheck = \"links\"\nparallel = true\n";
        assert!(config_message(parse(check)).contains("a check step takes no `parallel`"));
    }

    #[test]
    fn generic_parser_keys_load() {
        let file = parse(&format!(
            "{PROGRAM}parser = \"lines\"\nmeasure = \"QM-05\"\npattern = '(?P<msg>.+)'\n"
        ))
        .unwrap();
        let step = &file.fast[0];
        assert_eq!(step.parse.parser_of(&step.id), "lines");
        assert_eq!(step.parse.measure.as_deref(), Some("QM-05"));
        let plain = parse(PROGRAM).unwrap();
        assert_eq!(plain.fast[0].parse, ParseSpec::NONE);
        assert_eq!(plain.fast[0].parse.parser_of("t"), "t");
    }

    #[test]
    fn nextest_store_requires_one_profile_and_one_binding() {
        let tool = "'--tool-config-file','{nextest-junit}'";
        let valid = format!("'--profile','ci_2-x',{tool}");
        for name in ["test", "test-all"] {
            parse(&format!("{PROGRAM}args=[{valid}]\nparser='{name}'\n")).unwrap();
        }
        for args in [
            tool.to_owned(),
            format!("'--profile','../old',{tool}"),
            format!("'--profile','',{tool}"),
            format!("'--profile','a','--profile','b',{tool}"),
            format!("{valid},'--profile=second'"),
            format!("'-P','second',{valid}"),
            format!("{valid},'-Psecond'"),
            "'--profile','a','{nextest-junit}'".to_owned(),
            format!("{valid},{tool}"),
            format!("{valid},'{{junit}}'"),
            format!("'--profile','a','--',{tool}"),
        ] {
            let error = config_message(parse(&format!("{PROGRAM}args=[{args}]\nparser='test'\n")));
            assert!(error.starts_with("nextest-junit:"), "{error}");
        }
        let error = config_message(parse(&format!(
            "{PROGRAM}args=[{valid}]\nparser='junit'\nmeasure='QM-38'\n"
        )));
        assert!(error.starts_with("nextest-junit:"), "{error}");
    }

    #[test]
    fn junit_path_has_one_source() {
        for (args, keys) in [
            ("'{junit}'", ""),
            ("'{junit}'", "parser='exit-code'\nmeasure='QM-38'"),
            (
                "'{junit}'",
                "parser='junit'\nmeasure='QM-38'\nreport='old.xml'",
            ),
            ("'{junit}', '{junit}'", "parser='junit'\nmeasure='QM-38'"),
        ] {
            let error = config_message(parse(&format!("{PROGRAM}args=[{args}]\n{keys}\n")));
            assert!(error.starts_with("junit-path: step `t`"), "{error}");
            assert!(error.contains("\nhelp: use one `{junit}`"), "{error}");
        }
    }

    #[test]
    fn generic_parser_keys_are_checked() {
        let cases = [
            ("parser = \"exit-code\"\n", "needs `measure`"),
            (
                "parser = \"exit-code\"\nmeasure = \"X-1\"\n",
                "is not a QM ID",
            ),
            ("measure = \"QM-01\"\n", "goes with a generic parser"),
            (
                "parser = \"junit\"\nmeasure = \"QM-38\"\n",
                "needs `report`",
            ),
            (
                "parser = \"exit-code\"\nmeasure = \"QM-1\"\nreport = \"r\"\n",
                "`report` goes with",
            ),
            (
                "parser = \"lines\"\nmeasure = \"QM-1\"\n",
                "needs `pattern`",
            ),
            (
                "parser = \"lines\"\nmeasure = \"QM-1\"\npattern = '('\n",
                "does not compile",
            ),
            (
                "parser = \"lines\"\nmeasure = \"QM-1\"\npattern = '(?P<m>.)'\n",
                "named group `msg`",
            ),
            (
                "parser = \"sarif\"\nmeasure = \"QM-1\"\npattern = 'x'\n",
                "`pattern` goes with",
            ),
        ];
        for (keys, expected) in cases {
            let message = config_message(parse(&format!("{PROGRAM}{keys}")));
            assert!(message.contains(expected), "{keys}: {message}");
        }
        let check = "[[fast]]\nid = \"links\"\ncheck = \"links\"\nparser = \"exit-code\"\n";
        assert!(config_message(parse(check)).contains("a check step takes no"));
    }

    #[expect(clippy::unnecessary_wraps, reason = "a CheckFn returns a Result")]
    fn pass(
        _: &CheckContext<'_>,
        _: &mut crate::checks::CheckRun,
    ) -> Result<CheckOutput, HarnessError> {
        Ok(CheckOutput::default())
    }

    #[test]
    fn loads_the_fast_steps() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/roundtrip");
        let file = GatesFile::load(&root).unwrap();
        assert_eq!(file.default_branch, "main");
        let ids: Vec<&str> = file.fast.iter().map(|step| step.id.as_str()).collect();
        assert_eq!(
            ids,
            [
                "fmt",
                "clippy",
                "test",
                "doctest",
                "unsafe-scope",
                "commits",
                "secrets",
                "fails-first",
                "agents-md",
                "links",
            ]
        );
        let total: u32 = file.fast.iter().filter_map(|step| step.timeout_s).sum();
        assert_eq!(total, 390);
        let step = &file.fast[0];
        assert_eq!(step.id, "fmt");
        assert_eq!(step.timeout_s, Some(30));
        assert_eq!(
            step.action,
            Action::Program {
                program: "cargo".to_owned(),
                args: ["fmt", "--all", "--check", "--", "-v"]
                    .map(str::to_owned)
                    .to_vec(),
            }
        );
        assert_eq!(step.scope, Scope::Workspace);
        let full: Vec<&str> = file.full.iter().map(|entry| entry.id.as_str()).collect();
        assert_eq!(
            full,
            [
                "test-integrity",
                "test-all",
                "deps-policy",
                "rust-audit",
                "protected-diff",
                "diff-coverage"
            ]
        );
        assert_eq!(file.scheduled, []);
    }

    #[test]
    fn packages_filter_loads_strictly() {
        let step = "[[fast]]\nid = \"doctest\"\nprogram = \"cargo\"\ntimeout_s = 60\n\
                    scope = \"changed-crates\"\n";
        let plain = parse(step).unwrap();
        assert_eq!(plain.fast[0].packages, PackageFilter::All);
        let lib = parse(&format!("{step}packages = \"lib\"\n")).unwrap();
        assert_eq!(lib.fast[0].packages, PackageFilter::Lib);
        let message = config_message(parse(&format!("{step}packages = \"bins\"\n")));
        assert!(message.contains("unknown variant `bins`"), "{message}");
    }

    #[test]
    fn lib_packages_needs_changed_crates_scope() {
        let step = "[[fast]]\nid = \"doctest\"\nprogram = \"cargo\"\ntimeout_s = 60\n\
                    packages = \"lib\"\n";
        let message = config_message(parse(step));
        assert!(message.contains("scope = \"changed-crates\""), "{message}");
    }

    #[test]
    fn rejects_program_beside_check() {
        let text = "[[fast]]\nid = \"a\"\nprogram = \"cargo\"\ncheck = \"a\"\ntimeout_s = 5\n";
        assert!(config_message(parse(text)).contains("both"));
    }

    #[test]
    fn rejects_neither_program_nor_check() {
        let text = "[[fast]]\nid = \"a\"\ntimeout_s = 5\n";
        assert!(config_message(parse(text)).contains("`program` or `check`"));
    }

    #[test]
    fn rejects_program_with_path() {
        let text = "[[fast]]\nid = \"a\"\nprogram = \"/bin/sh\"\ntimeout_s = 5\n";
        assert!(config_message(parse(text)).contains("bare program name"));
    }

    #[test]
    fn rejects_missing_timeout() {
        let text = "[[fast]]\nid = \"a\"\nprogram = \"cargo\"\n";
        assert!(config_message(parse(text)).contains("timeout_s"));
    }

    #[test]
    fn rejects_timeout_over_3600() {
        let text = "[[full]]\nid = \"a\"\nprogram = \"cargo\"\ntimeout_s = 3601\n";
        assert!(config_message(parse(text)).contains("3600"));
    }

    #[test]
    fn rejects_duplicate_id_in_tier() {
        let step = "[[fast]]\nid = \"fmt\"\nprogram = \"cargo\"\ntimeout_s = 5\n";
        let message = config_message(parse(&format!("{step}{step}")));
        assert!(
            message.contains("`fmt`") && message.contains("twice"),
            "{message}"
        );
    }

    #[test]
    fn rejects_unknown_placeholder() {
        let text =
            "[[fast]]\nid = \"a\"\nprogram = \"cargo\"\nargs = [\"{crates}\"]\ntimeout_s = 5\n";
        assert!(config_message(parse(text)).contains("{crates}"));
    }

    #[test]
    fn rejects_placeholder_inside_argument() {
        let text = "[[fast]]\nid = \"a\"\nprogram = \"cargo\"\nargs = [\"-p={packages}\"]\ntimeout_s = 5\n";
        assert!(config_message(parse(text)).contains("whole argument"));
    }

    #[test]
    fn rejects_bad_when_changed_globs() {
        for glob in [
            "",
            "/src/*.rs",
            "docs/",
            "src/[ab].rs",
            "src/{a,b}.rs",
            "!docs/**",
        ] {
            let text = format!(
                "[[fast]]\nid = \"a\"\nprogram = \"cargo\"\nwhen_changed = [\"{glob}\"]\ntimeout_s = 5\n"
            );
            let message = config_message(parse(&text));
            assert!(message.contains("when_changed"), "{glob}: {message}");
        }
    }

    #[test]
    fn rejects_brace_in_program() {
        let text = "[[fast]]\nid = \"a\"\nprogram = \"{packages}\"\ntimeout_s = 5\n";
        assert!(config_message(parse(text)).contains("program"));
    }

    #[test]
    fn shard_args_name_the_shard_and_only_program_steps_take_them() {
        let parsed = parse(&format!(
            "{PROGRAM}shard_args = ['--partition', 'count:{{shard}}/{{shards}}']\n"
        ));
        let step = &parsed.unwrap().fast[0];
        assert_eq!(step.shard_args, ["--partition", "count:{shard}/{shards}"]);
        // A fixed count, such as `count:{shard}/4` in a row of 2 shards, would leave parts of
        // the suite in no shard, so the count must be `{shards}`.
        for bad in [
            "['--all']",
            "['{shard}', '{other}']",
            "['']",
            "['--partition', 'count:{shard}/4']",
        ] {
            let message = config_message(parse(&format!("{PROGRAM}shard_args = {bad}\n")));
            assert!(message.contains("shard_args"), "{bad}: {message}");
        }
        let check = "[[fast]]\nid='links'\ncheck='links'\nshard_args=['{shard}']\n";
        assert!(config_message(parse(check)).contains("shard_args"));
    }

    #[test]
    fn ci_env_accepts_only_fixed_program_values() {
        let parsed = parse(&format!("{PROGRAM}ci_env = {{ MODE = 'worker' }}\n"));
        assert!(parsed.is_ok(), "{parsed:?}");
        for entry in [
            "'NAME_*' = 'x'",
            "GH_TOKEN = 'x'",
            "Mode = 'a', MODE = 'b'",
            "MODE = '{packages}'",
            r#"MODE = "\u0000""#,
        ] {
            let text = format!("{PROGRAM}ci_env = {{ {entry} }}\n");
            let message = config_message(parse(&text));
            assert!(message.contains("ci_env"), "{entry}: {message}");
        }
        let check = "[[fast]]\nid='links'\ncheck='links'\nci_env={MODE='worker'}\n";
        assert!(config_message(parse(check)).contains("ci_env"));
    }

    #[test]
    fn ci_env_rejections_explain_how_to_fix_the_name_or_value() {
        for (fields, hint) in [
            ("'NAME_*' = 'x'", "ASCII"),
            ("gh_token = 'x'", "`GH_TOKEN`"),
            ("Name = 'x', NAME = 'y'", "case"),
            ("MODE = '{packages}'", "literal"),
        ] {
            let text = format!("{PROGRAM}ci_env = {{ {fields} }}\n");
            let message = config_message(parse(&text));
            let (_, help) = message
                .split_once("\nhelp: ")
                .unwrap_or_else(|| panic!("{message}"));
            assert!(help.contains(hint), "{message}");
        }
    }

    #[test]
    fn step_passthrough_requires_exact_program_inputs() {
        for name in ["", "TEST_*", "A=B", "1A", "A B", "GH_TOKEN", "gh_token"] {
            let text = format!("{PROGRAM}env_passthrough = ['{name}']\n");
            assert!(config_message(parse(&text)).contains("env_passthrough"));
        }
        let check =
            "[[fast]]\nid = 'links'\ncheck = 'links'\nenv_passthrough = ['TEST_ENDPOINT']\n";
        assert!(config_message(parse(check)).contains("env_passthrough"));
    }

    #[test]
    fn rejects_brace_in_env_value() {
        let text = "[[fast]]\nid = \"a\"\nprogram = \"cargo\"\nenv = { A = \"{packages}\" }\ntimeout_s = 5\n";
        assert!(config_message(parse(text)).contains("env"));
    }

    #[test]
    fn rejects_unknown_check_id() {
        let text = format!("{FMT}[[fast]]\nid = \"nope\"\ncheck = \"nope\"\n");
        let message = config_message(GatesFile::from_toml_with(&text, &[]));
        assert!(message.contains("`nope`"), "{message}");
    }

    /// The default branch's copy may name a check the branch deleted.
    #[test]
    fn any_check_reading_takes_an_unknown_check() {
        let text = format!("{FMT}[[fast]]\nid = \"nope\"\ncheck = \"nope\"\n");
        let file = GatesFile::from_toml_any_check(&text).unwrap();
        assert_eq!(file.fast[0].action, Action::Check("nope".to_owned()));
        let bad = format!("{FMT}[[fast]]\nid = \"Nope\"\ncheck = \"nope\"\n");
        let message = config_message(GatesFile::from_toml_any_check(&bad));
        assert!(message.contains("kebab case"), "{message}");
    }

    #[test]
    fn accepts_a_registered_check() {
        let registry = [CheckEntry {
            id: "layers",
            run: pass,
            harness: true,
            needs_merge_base: false,
        }];
        let text = format!("{FMT}[[fast]]\nid = \"layers\"\ncheck = \"layers\"\n");
        let file = GatesFile::from_toml_with(&text, &registry).unwrap();
        assert_eq!(file.fast[0].action, Action::Check("layers".to_owned()));
    }

    #[test]
    fn accepts_the_index_example_fields() {
        let text = "[[fast]]\nid = \"test\"\nprogram = \"cargo\"\n\
                    args = [\"nextest\", \"{packages}\"]\nscope = \"changed-crates\"\n\
                    when_changed = [\"**/*.rs\"]\nenv = { RUST_BACKTRACE = \"1\" }\n\
                    timeout_s = 240\n\
                    [[full]]\nid = \"mutants\"\nprogram = \"cargo\"\n\
                    args = [\"mutants\", \"{diff_file}\", \"{core_packages}\"]\n\
                    tool = \"cargo-mutants\"\ndefer_to_ci = true\ntimeout_s = 1800\n";
        let file = parse(text).unwrap();
        assert_eq!(file.fast[0].scope, Scope::ChangedCrates);
        assert_eq!(file.fast[0].when_changed, ["**/*.rs"]);
        assert_eq!(
            file.fast[0].env.get("RUST_BACKTRACE").map(String::as_str),
            Some("1")
        );
        assert!(file.full[0].defer_to_ci);
        assert_eq!(file.full[0].tool.as_deref(), Some("cargo-mutants"));
    }

    /// Ruling R-19: a fast tier over the deadline loads (it used to be refused); its budget
    /// shows the overrun, which `init` warns about and `verify` enforces on planned steps.
    #[test]
    fn fast_tier_over_the_deadline_loads_with_its_budget() {
        let text = "[[fast]]\nid = \"a\"\nprogram = \"cargo\"\ntimeout_s = 400\n\
                    [[fast]]\nid = \"b\"\nprogram = \"cargo\"\ntimeout_s = 81\n";
        let file = parse(text).unwrap();
        assert_eq!(file.fast_budget(), 481);
        assert!(file.fast_budget() > FAST_DEADLINE_S);
    }

    #[test]
    fn rejects_unknown_key_with_its_line() {
        let text = "[[fast]]\nid = \"a\"\nprogram = \"cargo\"\ntimeout = 5\n";
        match parse(text) {
            Err(HarnessError::Config { line, message, .. }) => {
                assert_eq!(line, Some(7));
                assert!(message.contains("timeout"), "{message}");
            }
            other => panic!("expected a config error, got {other:?}"),
        }
    }

    /// Only the checked-out file: a branch must be able to repair the value of its base.
    #[test]
    fn a_checked_out_report_stays_in_the_project() {
        let fixture = crate::fixture::Fixture::new("gates_report_inside");
        for (report, good) in [
            ("./out/a:b.xml", true),
            ("../r.xml", false),
            ("/r.xml", false),
        ] {
            let step = "[[fast]]\nid = \"scan\"\nprogram = \"true\"\ntimeout_s = 1\n\
                        parser = \"sarif\"\nmeasure = \"QM-05\"\n";
            let text = format!("{FMT}{step}report = \"{report}\"\n");
            GatesFile::from_toml(&text).unwrap();
            fixture.write("harness/gates.toml", &text);
            assert_eq!(GatesFile::load(fixture.root()).is_ok(), good, "{report}");
        }
    }

    #[test]
    fn dir_is_a_relative_folder_of_a_program_step() {
        let ok = "[[fast]]\nid = \"a\"\nprogram = \"go\"\ndir = \"svc/api\"\ntimeout_s = 5\n";
        assert_eq!(parse(ok).unwrap().fast[0].dir.as_deref(), Some("svc/api"));
        for bad in ["/abs", "../up", "a/../b", ""] {
            let text =
                format!("[[fast]]\nid = \"a\"\nprogram = \"go\"\ndir = \"{bad}\"\ntimeout_s = 5\n");
            assert!(
                config_message(parse(&text)).contains("relative folder"),
                "{bad}"
            );
        }
        let check = "[[fast]]\nid = \"a\"\ncheck = \"links\"\ndir = \"x\"\n";
        assert!(config_message(parse(check)).contains("takes no `dir`"));
    }
}
