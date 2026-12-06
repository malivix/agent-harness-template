//! `hook`: the agent hooks of harness.md section 5.2, run as `cargo xtask hook <name>` with
//! the hook payload as JSON on stdin.
//!
//! Each reporting hook never blocks, so it always exits 0. A problem, a usage error included,
//! prints one line on stderr, so a bad hook file never blocks the agent. The `policy` hook is
//! the one gate: it exits 2 to deny and fails closed ([`policy`]). Review finding 6: a usage
//! error, a panic ([`guarded`]) and a reply that cannot be written ([`exit_code`]) of the gate
//! deny as well, so no failure of the gate lets a call through. **Proposed** (R-64).

pub mod child;
pub mod clippy;
pub mod format;
mod patch;
mod payload;
pub mod policy;
mod reply;
mod reporting;
pub mod rules;
pub mod safety;
pub mod state;
pub mod test_runs;

use std::io::Read;
use std::path::Path;

use crate::repo;
pub use reply::Reply;

const USAGE: &str =
    "usage: cargo xtask hook <format|clippy|lint|policy|test-runs|pinned|doctor> < payload.json";

/// True when `args` name the gating hook, `policy`, whose every failure denies.
#[must_use]
pub fn gating(args: &[String]) -> bool {
    args.first().is_some_and(|name| name == "policy")
}

/// The reply of `body`, the run of the hook named by `args`, with a panic caught: the gating
/// hook denies with exit 2, a reporting hook passes with one line on stderr.
#[must_use]
pub fn guarded(args: &[String], body: impl FnOnce() -> Reply) -> Reply {
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(body)) {
        Ok(reply) => reply,
        Err(_) if gating(args) => policy::deny(
            "policy-hook",
            "denied: the policy hook panicked; it fails closed",
        ),
        Err(_) => Reply::err(vec!["hook: the hook panicked; nothing done".to_owned()]),
    }
}

/// The exit code of a hook run whose reply was printed with the result `written`: the
/// reply's, except that the gating hook exits 2 when a line could not be written.
#[must_use]
pub fn exit_code(args: &[String], reply: &Reply, written: &std::io::Result<()>) -> u8 {
    if written.is_err() && gating(args) {
        policy::BLOCK
    } else {
        reply.exit
    }
}

/// Runs the hook named by `args` on the payload read from stdin, and returns what to print.
#[must_use]
pub fn run(args: &[String]) -> Reply {
    let [name] = args else {
        if gating(args) {
            return policy::deny(
                "policy-hook",
                &format!("denied: the policy hook takes no arguments ({USAGE}); it fails closed"),
            );
        }
        return Reply::err(vec![USAGE.to_owned()]);
    };
    let gate = name == "policy";
    let root = match repo::main_checkout() {
        Ok(root) => root,
        // The policy hook judges from the payload's `cwd`; the process folder is a fallback.
        Err(_) if gate => std::env::current_dir().unwrap_or_default(),
        Err(error) => return Reply::err(vec![format!("hook {name}: {error}")]),
    };
    let cap = if gate {
        policy::MAX_POLICY_PAYLOAD_BYTES
    } else {
        payload::MAX_PAYLOAD_BYTES
    };
    let (reply, bytes) = match read_payload(cap) {
        Ok(bytes) => (run_with(name, &root, &bytes), bytes),
        Err(error) if gate => (
            policy::deny(
                "policy-hook",
                &format!(
                    "denied: the policy hook cannot read its payload ({error}); it fails closed"
                ),
            ),
            Vec::new(),
        ),
        Err(_) => (run_with(name, &root, b""), Vec::new()),
    };
    record_denial(&root, &bytes, &reply, crate::clock::now());
    reply
}

/// Appends a `hook` record for a denial of the policy hook (design D-7 item 1, finding S10),
/// to the ledger of the payload's `cwd`, else of `root`. A hook that could not judge the call
/// is a `config-error`; a rule's denial is a `policy-deny`. Writing never changes the reply.
fn record_denial(root: &Path, bytes: &[u8], reply: &Reply, now: u64) {
    let Some(check) = reply.denied.as_deref() else {
        return;
    };
    let home = payload::hook_cwd(bytes)
        .and_then(|cwd| repo::harness_root(&cwd))
        .unwrap_or_else(|| root.to_path_buf());
    let class = if check == "policy-hook" {
        crate::ledger::Class::ConfigError
    } else {
        crate::ledger::Class::PolicyDeny
    };
    let mut entry = crate::ledger::Entry::new("hook", check, class, now);
    entry.repo = crate::ledger::repo_name(&home);
    entry.session = crate::ledger::session_of(&std::env::vars_os().collect::<Vec<_>>());
    if check != "policy-hook" && check != "protected-edit" {
        entry.rules = vec![check.to_owned()];
    }
    entry.summary = reply
        .err
        .first()
        .map_or_else(String::new, |line| line.chars().take(300).collect());
    let _ignored = crate::ledger::append(&crate::ledger::root_for(&home), &entry).is_ok();
}

/// Runs the hook `name` for the main checkout `root` on the payload `bytes`.
fn run_with(name: &str, root: &Path, bytes: &[u8]) -> Reply {
    match name {
        "format" => both(
            reporting::format(root, bytes),
            rules::run(rules::Kind::Format, root, bytes),
        ),
        "clippy" => clippy::clippy(root, bytes),
        "lint" => both(
            clippy::clippy(root, bytes),
            rules::run(rules::Kind::Lint, root, bytes),
        ),
        "policy" => policy::policy(root, bytes),
        "test-runs" => test_runs::test_runs(root, bytes),
        "pinned" => reporting::pinned(bytes),
        "doctor" => reporting::doctor(root),
        _ => Reply::err(vec![format!("unknown hook `{name}`; {USAGE}")]),
    }
}

/// The lines of `first` then `second`, and the higher exit code.
fn both(mut first: Reply, second: Reply) -> Reply {
    first.out.extend(second.out);
    first.err.extend(second.err);
    first.exit = first.exit.max(second.exit);
    first
}

/// Reads stdin up to one byte over `cap`, so a payload over the cap shows as one.
fn read_payload(cap: usize) -> std::io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    std::io::stdin()
        .lock()
        .take(cap as u64 + 1)
        .read_to_end(&mut bytes)?;
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The hook process runs in the main checkout, so a payload with no absolute `cwd` must not
    /// place a relative path there. Exact form: an `apply_patch` with a relative `cwd`; another
    /// way: a `Write` with none, and a failing test run with none.
    #[test]
    fn a_payload_with_no_absolute_cwd_touches_nothing() {
        let patch = br#"{"tool_name":"apply_patch","cwd":"rel","tool_input":{"command":"*** Begin Patch\n*** Update File: src/a.rs\n*** End Patch"}}"#;
        assert_eq!(
            run_with("format", Path::new("/r"), patch).err,
            ["format: the payload has no absolute `cwd`; nothing formatted"]
        );
        let write = br#"{"tool_name":"Write","tool_input":{"file_path":"src/a.rs"}}"#;
        assert_eq!(
            run_with("clippy", Path::new("/r"), write).err,
            ["clippy: the payload has no absolute `cwd`; nothing linted"]
        );
        let test = br#"{"tool_name":"Bash","tool_input":{"command":"cargo test"},"error":"test tests::a ... FAILED"}"#;
        assert_eq!(
            run_with("test-runs", Path::new("/r"), test).err,
            ["test-runs: cannot tell which checkout ran the tests; nothing recorded"]
        );
    }

    /// Finding S10: a policy denial leaves a `hook` record in the ledger of its project; an
    /// allowed call leaves none.
    #[test]
    fn a_denial_leaves_a_hook_record() {
        let fixture = crate::fixture::Fixture::new("hook_denial_record");
        fixture.write(
            "harness/policy.toml",
            include_str!("../../template/harness/policy.toml"),
        );
        fixture.write("harness/project.toml", "version = 1\n");
        let root = fixture.root();
        let payload = serde_json::json!({
            "cwd": root,
            "tool_input": {"command": "gh release create v1"}
        })
        .to_string();
        let reply = run_with("policy", root, payload.as_bytes());
        record_denial(root, payload.as_bytes(), &reply, 1_795_000_000);
        let allowed = serde_json::json!({"cwd": root, "tool_input": {"command": "ls"}}).to_string();
        let quiet = run_with("policy", root, allowed.as_bytes());
        record_denial(root, allowed.as_bytes(), &quiet, 1_795_000_000);
        let lines = crate::ledger::read_all(root);
        assert_eq!(lines.len(), 1, "{lines:?}");
        assert_eq!(lines[0].kind, "hook");
        assert_eq!(lines[0].entry.check, "gh-release");
        assert_eq!(lines[0].entry.class, crate::ledger::Class::PolicyDeny);
        assert!(lines[0].entry.summary.contains("gh-release"));
    }

    #[test]
    fn unknown_hook_exits_zero_with_one_line() {
        let reply = run_with("command", Path::new("/r"), b"");
        assert_eq!(reply.exit, 0);
        assert_eq!(reply.out, Vec::<String>::new());
        assert_eq!(
            reply.err,
            [
                "unknown hook `command`; usage: cargo xtask hook <format|clippy|lint|policy|test-runs|pinned|doctor> < payload.json"
            ]
        );
    }

    #[test]
    fn bad_usage_exits_zero() {
        let reply = run(&[]);
        assert_eq!(reply.exit, 0);
        assert_eq!(reply.err, [USAGE]);
    }

    fn words(args: &[&str]) -> Vec<String> {
        args.iter().map(|arg| (*arg).to_owned()).collect()
    }

    /// Review finding 6: a usage error of the gate denies; a reporting hook's still passes.
    #[test]
    fn a_usage_error_of_the_gate_denies() {
        let reply = run(&words(&["policy", "extra"]));
        assert_eq!(reply.exit, policy::BLOCK, "{:?}", reply.err);
        assert_eq!(run(&words(&["format", "extra"])).exit, 0);
    }

    /// Review finding 6: a panic of the gate denies with exit 2; a reporting hook passes.
    #[test]
    fn a_panic_of_the_gate_denies() {
        let boom = || -> Reply { panic!("boom") };
        assert_eq!(guarded(&words(&["policy"]), boom).exit, policy::BLOCK);
        assert_eq!(guarded(&words(&["format"]), boom).exit, 0);
        let fine = guarded(&words(&["policy"]), Reply::default);
        assert_eq!(fine.exit, 0);
    }

    /// Review finding 6: a reply the gate cannot write denies; an allowed call that printed
    /// fine passes; a reporting hook never blocks.
    #[test]
    fn an_unwritten_reply_of_the_gate_denies() {
        let failed: std::io::Result<()> = Err(std::io::Error::other("closed"));
        let allowed = Reply::default();
        assert_eq!(
            exit_code(&words(&["policy"]), &allowed, &failed),
            policy::BLOCK
        );
        assert_eq!(exit_code(&words(&["policy"]), &allowed, &Ok(())), 0);
        assert_eq!(exit_code(&words(&["format"]), &allowed, &failed), 0);
        let denied = policy::deny("x", "denied");
        assert_eq!(
            exit_code(&words(&["policy"]), &denied, &failed),
            policy::BLOCK
        );
    }
}
