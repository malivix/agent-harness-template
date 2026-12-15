//! Resolve one saved failure against the local Git commit. Never open a reported path.

use super::{DISPLAY_BYTES, MAX_POSITIONS, git, read_tree, run_step, sha256, sources};
use crate::commands::{Report, tool_probe};
use crate::exit::{ExitCode, HarnessError};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::io::{IsTerminal, Read};
use std::path::Path;
use std::process::Command;

const HEADER: &str = "FAIL      links-online: exited with 2. ";
const USAGE: &str = "usage: cargo xtask link-locations < report.txt";

fn invalid(reason: &str) -> HarnessError {
    HarnessError::Usage(format!(
        "link report {reason}. Copy one complete links-online failure line.\n{USAGE}"
    ))
}

const INPUT_SECONDS: u32 = 2;
const GIT_WAIT_SECONDS: u32 = 10;
// Accept the optional prefix and CRLF, then one extra byte to detect overflow.
const INPUT_BYTES: u64 = (DISPLAY_BYTES + HEADER.len() + 3) as u64;
const READER: &str = "harness:read-link-report";

/// Read one redirected report in the CLI. Keep stdin out of the library dispatcher.
///
/// # Errors
///
/// Returns an error on a stalled pipe, invalid report or unavailable Git tree.
pub fn read_link_report() -> Result<Report, HarnessError> {
    if std::io::stdin().is_terminal() {
        return Err(HarnessError::Usage(USAGE.to_owned()));
    }
    // A blocked stdin read cannot be cancelled by joining a thread. The CLI
    // owns this child and the normal command deadline stops and reaps it.
    let exe = std::env::current_exe()
        .map_err(|error| invalid(&format!("reader unavailable ({error})")))?;
    let mut reader = Command::new(exe);
    #[cfg(unix)]
    std::os::unix::process::CommandExt::arg0(&mut reader, READER);
    #[cfg(not(unix))]
    reader.env("HARNESS_INPUT_WORKER", READER);
    let result = run_step::bounded_output(
        reader.arg("link-locations"),
        tool_probe::setup_deadline(Some(INPUT_SECONDS)),
        run_step::OutputMode::CaptureInput,
    )
    .map_err(|error| {
        if error.kind() == std::io::ErrorKind::TimedOut {
            invalid(&format!("input timed out after {INPUT_SECONDS} s"))
        } else {
            invalid(&format!("cannot be read ({error})"))
        }
    })?;
    let run_step::Listing::Output(output) = result else {
        return Err(invalid("reader could not start"));
    };
    if output.status != Some(0) {
        return Err(invalid("cannot be read"));
    }
    let bytes: Vec<u8> = serde_json::from_slice(&output.stdout)
        .map_err(|_error| invalid("reader returned invalid data"))?;
    let text = std::str::from_utf8(&bytes).map_err(|_error| invalid("is not UTF-8"))?;
    decode(text)
}

/// Copy a bounded input prefix only for the CLI's private reader.
///
/// # Errors
///
/// Returns an error if the reader cannot copy either stream.
pub fn copy_link_input(args: &[String]) -> std::io::Result<bool> {
    #[cfg(unix)]
    let worker = std::env::args_os().next();
    #[cfg(not(unix))]
    let worker = std::env::var_os("HARNESS_INPUT_WORKER");
    if !matches!(args, [name] if name == "link-locations")
        || worker.is_none_or(|name| name != READER)
    {
        return Ok(false);
    }
    let mut input = std::io::stdin().lock().take(INPUT_BYTES);
    // Transport bytes as numbers. Raw input must never become console commands.
    let mut bytes = Vec::new();
    input.read_to_end(&mut bytes)?;
    crate::output::line(&serde_json::to_string(&bytes)?)?;
    Ok(true)
}

fn local_tree(commit: &str) -> Result<Vec<u8>, HarnessError> {
    let root = Path::new(".");
    let deadline = tool_probe::setup_deadline(Some(GIT_WAIT_SECONDS));
    let unavailable = || {
        HarnessError::Usage(format!(
            "link report tree unavailable within {GIT_WAIT_SECONDS} s. Use a complete local checkout."
        ))
    };
    let run_step::Listing::Output(head) = run_step::capture_output(
        &mut git::head_command(root),
        Some(deadline),
    )
    .map_err(|error| HarnessError::Environment {
        what: format!("cannot read HEAD for the link report within {GIT_WAIT_SECONDS} s ({error})"),
        install: "check Git and the local checkout".to_owned(),
    })?
    else {
        return Err(unavailable());
    };
    if head.status != Some(0) {
        return Err(unavailable());
    }
    if head.stdout.trim_ascii_end() != commit.as_bytes() {
        return Err(HarnessError::Usage(format!(
            "link report commit differs from HEAD. Open the checkout at {commit}."
        )));
    }
    read_tree(root, commit, deadline).ok_or_else(unavailable)
}

pub(in crate::commands) fn run(args: &[String]) -> Result<Report, HarnessError> {
    if matches!(args,[flag] if matches!(flag.as_str(),"--help"|"-h")) {
        return Ok(Report {
            code: ExitCode::Success,
            lines: vec![USAGE.to_owned()],
        });
    }
    Err(HarnessError::Usage(USAGE.to_owned()))
}

fn decode(text: &str) -> Result<Report, HarnessError> {
    let header = Header::parse(report_line(text)?)?;
    let tree = local_tree(header.commit)?;
    let result = header
        .resolve(&tree)
        .ok_or_else(|| invalid("has invalid positions or tree entries"))?;
    // Git names can contain workflow markers and the runner's command hint.
    // Escape them in the JSON string so a reader can still recover every byte.
    let output = result
        .to_string()
        .replace("cargo xtask", r"cargo\u0020xtask")
        .replace("::", r"\u003a\u003a")
        .replace("##[", r"\u0023\u0023[");
    Ok(Report {
        code: ExitCode::Success,
        lines: vec![output],
    })
}

/// Accept a single saved header or the location field alone.
fn report_line(text: &str) -> Result<&str, HarnessError> {
    let line = text
        .strip_suffix("\r\n")
        .or_else(|| text.strip_suffix('\n'))
        .unwrap_or(text);
    let line = line.strip_prefix(HEADER).unwrap_or(line);
    if line.len() > DISPLAY_BYTES
        || !line
            .bytes()
            .all(|byte| byte.is_ascii_graphic() || byte == b' ')
    {
        return Err(invalid("has invalid length or characters"));
    }
    Ok(line)
}

#[derive(Clone, Copy, serde::Serialize)]
enum Format {
    #[serde(rename = "v1")]
    Absolute,
    #[serde(rename = "v2")]
    Differences,
}

struct Header<'a> {
    version: Format,
    commit: &'a str,
    digest: &'a str,
    groups: &'a str,
}

impl<'a> Header<'a> {
    fn parse(line: &'a str) -> Result<Self, HarnessError> {
        let fields = line
            .strip_prefix("Link locations ")
            .ok_or_else(|| invalid("has no header"))?;
        let mut fields = fields.splitn(4, ' ');
        let (Some(version), Some(commit), Some(digest), Some(rest)) =
            (fields.next(), fields.next(), fields.next(), fields.next())
        else {
            return Err(invalid("has missing fields"));
        };
        if !git::is_object_id(commit) || digest.len() != 64 || !git::is_object_id(digest) {
            return Err(invalid("has invalid identifiers"));
        }
        let (version, groups) = match version {
            "v1" => (Format::Absolute, rest),
            "v2" => (
                Format::Differences,
                checked_groups(line, rest).ok_or_else(|| invalid("checksum mismatch"))?,
            ),
            _ => return Err(invalid("version is unknown")),
        };
        Ok(Self {
            version,
            commit,
            digest,
            groups,
        })
    }

    fn resolve(&self, tree: &[u8]) -> Option<Value> {
        let groups = self
            .groups
            .split(' ')
            .map(group)
            .collect::<Option<Vec<_>>>()?;
        let wanted: BTreeSet<_> = groups.iter().map(|(_, index, _)| *index).collect();
        let paths: BTreeMap<_, _> = sources(tree)
            .filter(|(index, _)| wanted.contains(index))
            .collect();
        let mut locations = Vec::new();
        let mut remaining = MAX_POSITIONS;
        let mut previous = None;
        for (kind, index, encoded) in groups {
            let path = *paths.get(&index)?;
            if previous.is_some_and(|last| last >= (kind, path)) {
                return None;
            }
            previous = Some((kind, path));
            let positions = positions(encoded, self.version)?;
            remaining = remaining.checked_sub(positions.len())?;
            locations.push(json!({"path":path,"kind":kind,"positions":positions}));
        }
        Some(
            json!({"commit":self.commit,"stdout_sha256":self.digest,"format":self.version,"locations":locations}),
        )
    }
}

fn checked_groups<'a>(line: &str, rest: &'a str) -> Option<&'a str> {
    let (payload, checksum) = line.rsplit_once(' ')?;
    let (groups, _) = rest.rsplit_once(' ')?;
    (sha256::hex(payload.as_bytes()) == checksum).then_some(groups)
}

fn number(text: &str) -> Option<u32> {
    if text.starts_with('0') && text.len() > 1 || !text.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    text.parse().ok()
}

fn group(text: &str) -> Option<(&'static str, usize, &str)> {
    let (label, positions) = text.split_once(':')?;
    let kind = match label.as_bytes().first()? {
        b'E' => "error",
        b'T' => "timeout",
        _ => return None,
    };
    Some((
        kind,
        usize::try_from(number(label.get(1..)?)?).ok()?,
        positions,
    ))
}

fn positions(encoded: &str, version: Format) -> Option<Vec<(u32, u32)>> {
    let mut result = Vec::new();
    let mut previous = (0, 0);
    for token in encoded.split(',') {
        let (line, column) = next_position(token, version, previous)?;
        if line == 0 || column == 0 || (line, column) < previous {
            return None;
        }
        previous = (line, column);
        result.push(previous);
    }
    Some(result)
}

fn next_position(token: &str, version: Format, previous: (u32, u32)) -> Option<(u32, u32)> {
    match (version, token.split_once('.')) {
        (Format::Absolute, Some((line, column))) => Some((number(line)?, number(column)?)),
        (Format::Differences, Some((difference, column))) => {
            let column = number(column)?;
            if column == previous.1 {
                return None;
            }
            Some((previous.0.checked_add(number(difference)?)?, column))
        }
        (Format::Differences, None) => Some((previous.0.checked_add(number(token)?)?, previous.1)),
        (Format::Absolute, None) => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fuzz_target(bytes: &[u8]) -> Option<Value> {
        let line = report_line(std::str::from_utf8(bytes).ok()?).ok()?;
        Header::parse(line)
            .ok()?
            .resolve(b"100644 blob 0000000000000000000000000000000000000000\ta.md\0")
    }

    #[test]
    fn compact_report_replay_and_mutations() {
        let sample = |group: &str| {
            let payload = format!(
                "Link locations v2 {} {} {group}",
                "a".repeat(40),
                "b".repeat(64)
            );
            format!("{payload} {}", sha256::hex(payload.as_bytes())).into_bytes()
        };
        let mut bytes = sample("E1:1.1,3,0.2,0");
        assert_eq!(
            fuzz_target(&bytes).unwrap()["locations"][0]["positions"],
            json!([[1, 1], [4, 1], [4, 2], [4, 2]])
        );
        for index in 0..bytes.len() {
            assert_eq!(fuzz_target(&bytes[..index]), None);
            for replacement in [0xff, b' ', b'7', b'x'] {
                if bytes[index] != replacement {
                    let saved = std::mem::replace(&mut bytes[index], replacement);
                    assert_eq!(fuzz_target(&bytes), None, "byte {index}");
                    bytes[index] = saved;
                }
            }
        }
        // A v1 group pasted into v2 repeats the column. Reading its absolute
        // line as a difference would silently turn line three into line four.
        assert_eq!(fuzz_target(&sample("E1:1.1,3.1")), None);
    }
}
