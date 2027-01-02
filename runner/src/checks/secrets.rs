//! `secrets` (QM-214, **Proposed**): a secret or a private key file that the change adds.
//!
//! The check reads each new or changed file, also a new one that Git does not track yet. It
//! reports a value with the form of a private key or a provider token (`secrets/shapes.rs`), and
//! a new file whose name says that it holds keys or environment values (`key_file`). `examined`
//! is the count of those files.
//!
//! A value that the same file had at the merge base is no finding, also after a rename. So a
//! project that adopts the harness does not turn red for its history. With no merge base, as on
//! the default branch, the change starts at `HEAD`; before the first commit every file is new.
//! With no version control nothing enters a commit and no older text exists, so the step is
//! `SKIP no VCS`.
//!
//! For a false alarm, a commit of the branch names the file and the reason in a
//! `Not-a-secret: <path> <why>` trailer, as `Test-change:` does for `test-integrity`. The
//! finding then moves to [`QM_DISCLOSED`], a report row, where the reviewer sees it. With no
//! merge base, one of the last 10 commits can hold the trailer.
//!
//! No finding holds the value or a part of it, because findings go to the terminal, the logs and
//! the JSON records.
//!
//! Limits:
//! - A value that one commit of the branch adds and a later one removes is not seen, and neither
//!   is a value inside a binary file, which includes UTF-16 text.
//! - Git knows a rename only after `git add`. Until then, a moved file with an old key is a
//!   finding. jj adds each file by itself.
//! - The old text is the one that Git stores. Behind a filter that encrypts, such as git-crypt,
//!   an old value is a finding when its file changes.

use std::collections::BTreeMap;
use std::io::{ErrorKind, Read};
use std::path::Path;
use std::sync::LazyLock;

use crate::checks::{CheckContext, CheckOutput};
use crate::config::project::Commits;
use crate::engine::answer::{Gap, Reason};
use crate::exit::HarnessError;
use crate::record::Finding;
use crate::walk::path_text;
use crate::{git, trailers, vcs};

mod shapes;
use shapes::{Hit, Scanner};

/// The measure of a finding.
pub const QM: &str = "QM-214";
/// The measure of a finding that a trailer calls a false alarm.
pub const QM_DISCLOSED: &str = "QM-214.disclosed";
/// The commit trailer `Not-a-secret: <path> <why>`.
const TRAILER: &str = "Not-a-secret";

/// With no merge base no range of commits exists, so the trailers of this many last commits
/// count. One is not enough, because each false alarm can have its own commit.
const LAST_COMMITS: usize = 10;

/// A file that can have a finding. The old text decides.
struct Suspect<'a> {
    path: &'a Path,
    /// What its name says that it holds.
    kind: Option<&'static str>,
    hits: Vec<Hit>,
}

/// Runs the check.
///
/// # Errors
///
/// Returns [`HarnessError::Environment`] when git cannot run or fails.
pub fn run(ctx: &CheckContext<'_>) -> Result<CheckOutput, HarnessError> {
    let mut output = CheckOutput::default();
    if !vcs::is_git(ctx.root, ctx.project) {
        output.skipped = Some(vcs::NO_VCS.to_owned());
        return Ok(output);
    }
    let scanner = Scanner::new()?;
    let mut suspects = Vec::new();
    for path in ctx.changed_files {
        let file = ctx.root.join(path);
        // A deleted path, a link and a submodule put no file content into a commit.
        if !std::fs::symlink_metadata(&file).is_ok_and(|entry| entry.is_file()) {
            continue;
        }
        output.examined += 1;
        match read(&file) {
            Ok((text, binary)) => {
                let kind = key_file(path, &text);
                let hits = if binary {
                    Vec::new()
                } else {
                    scanner.scan(&text)
                };
                if kind.is_some() || !hits.is_empty() {
                    suspects.push(Suspect { path, kind, hits });
                }
            }
            // It was there a moment ago, so nobody knows what it held.
            Err(error) if error.kind() == ErrorKind::NotFound => {
                let gone = Gap::file(&path.as_path().into(), Reason::ChangedMeanwhile);
                output.unread.push(gone);
            }
            Err(error) => {
                let message = format!("not examined, because it cannot be read: {}", error.kind());
                let fix = "make the file readable";
                output.findings.push(finding(ctx, path, None, message, fix));
            }
        }
    }
    output.expected = Some(output.examined);
    output.examined -= output.unread.len() as u64;
    if output.expected == Some(0) {
        output.skipped = Some("no new or changed file".to_owned());
    }
    // Most runs end here and start no git.
    if suspects.is_empty() && output.findings.is_empty() {
        return Ok(output);
    }
    let base = match ctx.merge_base {
        None if git::commit_of(ctx.root, "HEAD")?.is_some() => Some("HEAD"),
        base => base,
    };
    output.findings.extend(new_since(ctx, base, &suspects)?);
    if base.is_some() && !output.findings.is_empty() {
        disclose(ctx, &mut output.findings)?;
    }
    Ok(output)
}

/// The false alarms that commits name in a `Not-a-secret:` trailer.
pub(crate) struct Excuses<'a> {
    notes: Vec<String>,
    policy: &'a Commits,
}

impl<'a> Excuses<'a> {
    pub(crate) fn of<'m>(messages: impl Iterator<Item = &'m str>, policy: &'a Commits) -> Self {
        let notes = messages.flat_map(|message| trailers::find(message, TRAILER));
        Self {
            notes: notes.collect(),
            policy,
        }
    }

    /// True when one of them is about the file `path` and says enough.
    pub(crate) fn cover(&self, path: &Path) -> bool {
        let path = path_text(path);
        let (words, blocked) = (
            self.policy.trailer_min_words,
            &self.policy.trailer_blocklist,
        );
        let mut notes = self.notes.iter();
        notes.any(|note| {
            let why = note.strip_prefix(&*path);
            let why = why.and_then(|rest| rest.strip_prefix(' '));
            why.is_some_and(|why| trailers::meets_rules_with(why, words, blocked))
        })
    }
}

/// Finds the secrets of one file, for the row `new-secrets`.
pub(crate) struct SecretReader(Scanner);

/// A secret or a file of keys. It holds the value, so it has no `Debug`.
pub(crate) struct Secret {
    pub(crate) line: Option<u32>,
    /// What it is. It never shows the value.
    pub(crate) what: String,
    value: Option<String>,
}

/// `text` without the tokens and keys that it holds. A tool can print one, and the log of a CI run
/// can be public. The log of the step in the run folder keeps what the tool printed.
pub(crate) fn hidden(text: &str) -> String {
    static SCANNER: LazyLock<Option<Scanner>> = LazyLock::new(|| Scanner::new().ok());
    let hide = SCANNER.as_ref().map(|scanner| scanner.hide(text));
    hide.unwrap_or_else(|| text.to_owned())
}

impl SecretReader {
    /// # Errors
    ///
    /// When the patterns of the runner are broken.
    pub(crate) fn new() -> Result<Self, HarnessError> {
        Scanner::new().map(Self)
    }

    /// What `path` with `text` holds. As in Git, a binary file has a NUL byte near its start.
    pub(crate) fn read(&self, path: &Path, text: &[u8]) -> Vec<Secret> {
        let by_name = key_file(path, text).map(|kind| Secret {
            line: None,
            what: format!("new {kind}"),
            value: None,
        });
        let is_binary = text.iter().take(8000).any(|byte| *byte == 0);
        let hits = if is_binary {
            Vec::new()
        } else {
            self.0.scan(text)
        };
        let by_form = hits.into_iter().map(|hit| Secret {
            line: Some(hit.line),
            what: format!("new secret: {}", hit.shape),
            value: Some(hit.value),
        });
        by_name.into_iter().chain(by_form).collect()
    }
}

impl Secret {
    /// True when the old version of its file, at `path` with `text`, has it too. For a file of
    /// keys a name that promised no secret, such as `.env.example`, does not count.
    pub(crate) fn stands_in(&self, path: &Path, text: &[u8]) -> bool {
        let Some(value) = &self.value else {
            return key_file(path, b"").is_some();
        };
        // Git can store a line end other than the one in the working file.
        let unix = |lines: &str| lines.replace('\r', "");
        unix(&String::from_utf8_lossy(text)).contains(&unix(value))
    }
}

fn finding(
    ctx: &CheckContext<'_>,
    path: &Path,
    line: Option<u32>,
    message: String,
    fix: &str,
) -> Finding {
    // A commit hook runs before the message exists, so an earlier commit must hold the trailer.
    let how = if ctx.staged {
        "first run `git commit --allow-empty --only` with"
    } else {
        "add"
    };
    Finding {
        promoted_warning: false,
        test_id: None,
        columns: None,
        qm: QM.to_owned(),
        path: Some(path.to_path_buf()),
        line,
        value: None,
        limit: None,
        message,
        fix: format!(
            "{fix}; for a false alarm, {how} the commit trailer \
             `{TRAILER}: {} <why, at least {} words>`",
            path_text(path),
            ctx.policy.commits.trailer_min_words
        ),
    }
}

/// The findings of `suspects` that the commit `base` does not have. One list of the tree, one
/// list of the renames and one reader serve all files, because a project on its default branch
/// brings all its old test keys here in each run.
fn new_since(
    ctx: &CheckContext<'_>,
    base: Option<&str>,
    suspects: &[Suspect<'_>],
) -> Result<Vec<Finding>, HarnessError> {
    let (mut files, mut renames) = (BTreeMap::new(), BTreeMap::new());
    if let Some(base) = base {
        files = git::blobs::objects(ctx.root, base)?;
        if suspects.iter().any(|file| !files.contains_key(file.path)) {
            renames = git::renames(ctx.root, base)?;
        }
    }
    let blobs = git::blobs::Blobs::open(ctx.root)?;
    // Git can store a line end other than the one in the working file.
    let unix = |lines: &str| lines.replace('\r', "");
    let mut findings = Vec::new();
    for Suspect { path, kind, hits } in suspects {
        // A name that promised no secret, such as `.env.example`, does not make the file old.
        let moved = |from: &&std::path::PathBuf| kind.is_none() || key_file(from, b"").is_some();
        let old = files
            .get(*path)
            .or_else(|| files.get(renames.get(*path).filter(moved)?));
        if let (Some(kind), None) = (kind, old) {
            let fix = "move it out of the project or add it to .gitignore";
            findings.push(finding(ctx, path, None, format!("new {kind}"), fix));
            continue;
        }
        let old = match old {
            Some(id) if !hits.is_empty() => unix(&blobs.text(id)?),
            _ => String::new(),
        };
        let fix = "remove it, and replace it at its provider if a commit has it";
        findings.extend(
            hits.iter()
                .filter(|hit| !old.contains(&unix(&hit.value)))
                .map(|hit| {
                    let message = format!("new secret: {}", hit.shape);
                    finding(ctx, path, Some(hit.line), message, fix)
                }),
        );
    }
    blobs.finish()?;
    Ok(findings)
}

/// What the name of `path` says that it holds, or `None`. A `.pem` file is not here: it can hold
/// a certificate alone, so its content decides. A `.key` file can hold a secret of any form, so
/// its name counts until `text` says that it is public.
fn key_file(path: &Path, text: &[u8]) -> Option<&'static str> {
    let name = path.file_name()?.to_string_lossy().to_lowercase();
    let mut parts = name.split('.');
    let (first, last) = (parts.next()?, name.rsplit('.').next()?);
    // The second part of `.env.example`.
    let example = |part| {
        matches!(
            part,
            "example" | "sample" | "template" | "dist" | "defaults"
        )
    };
    match (first, last) {
        ("", _) if parts.next() == Some("env") => {
            (!parts.any(example)).then_some("environment file")
        }
        ("id_rsa" | "id_dsa" | "id_ecdsa" | "id_ed25519" | "id_ecdsa_sk" | "id_ed25519_sk", _)
            if !name.contains('.') =>
        {
            Some("SSH private key file")
        }
        // Each React Native project has this one, with a public password.
        ("debug", "keystore") => None,
        (_, "key") if is_public(text) => None,
        (_, "key" | "p12" | "pfx" | "jks" | "keystore" | "kdbx" | "ppk" | "keytab") => {
            Some("key file")
        }
        ("", "netrc" | "pgpass" | "git-credentials") => Some("password file"),
        _ => None,
    }
}

/// True for the text of slides (Keynote files are ZIP archives), a public key, a certificate and
/// a DNSSEC public key.
fn is_public(text: &[u8]) -> bool {
    text.starts_with(b"PK\x03\x04")
        || [&b"PUBLIC KEY"[..], b"CERTIFICATE", b"DNSKEY"]
            .iter()
            .any(|mark| text.windows(mark.len()).any(|part| part == *mark))
}

/// The content of a file, and true for a binary one: like Git, look for a NUL byte near the
/// start. Of a binary file this reads only the start.
fn read(path: &Path) -> std::io::Result<(Vec<u8>, bool)> {
    let mut file = std::fs::File::open(path)?;
    let mut text = Vec::new();
    file.by_ref().take(8000).read_to_end(&mut text)?;
    let binary = text.contains(&0);
    if !binary {
        file.read_to_end(&mut text)?;
    }
    Ok((text, binary))
}

/// Moves each finding whose file a [`TRAILER`] of the branch names to the report row.
fn disclose(ctx: &CheckContext<'_>, findings: &mut [Finding]) -> Result<(), HarnessError> {
    let policy = &ctx.policy.commits;
    let messages = match ctx.merge_base {
        Some(base) => {
            let commits = git::commits(ctx.root, base)?.into_iter();
            commits.map(|commit| commit.message).collect()
        }
        None => git::last_messages(ctx.root, LAST_COMMITS)?,
    };
    let excuses = Excuses::of(messages.iter().map(String::as_str), policy);
    for finding in findings {
        if finding
            .path
            .as_deref()
            .is_some_and(|path| excuses.cover(path))
        {
            QM_DISCLOSED.clone_into(&mut finding.qm);
            finding.fix = format!("a `{TRAILER}:` trailer calls this a false alarm; review it");
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests;
