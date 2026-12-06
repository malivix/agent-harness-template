//! Reads the JSON payload that a reporting hook gets on stdin.
//!
//! Field names follow the hook docs of Claude Code (<https://code.claude.com/docs/en/hooks>)
//! and Codex (<https://developers.openai.com/codex/hooks>). [`hook_cwd`] reads only `cwd`,
//! which the `SessionStart` and `PostCompact` payloads carry. [`edited_files`] reads the files of a
//! `PostToolUse` edit payload: `tool_input.file_path`, `tool_input.notebook_path`, or the
//! paths of a Codex `apply_patch` body in `tool_input.command`.

use std::path::PathBuf;

use serde::Deserialize;

use super::patch::patch_paths;

/// The largest payload a hook reads, 1 MiB.
pub(crate) const MAX_PAYLOAD_BYTES: usize = 1024 * 1024;

/// The fields of an edit payload that the format hook reads. Other fields are ignored.
#[derive(Debug, Deserialize)]
struct EditPayload {
    tool_name: Option<String>,
    tool_input: Option<ToolInput>,
    cwd: Option<PathBuf>,
}

/// The `tool_input` fields that name a file.
#[derive(Debug, Default, Deserialize)]
struct ToolInput {
    command: Option<String>,
    file_path: Option<String>,
    notebook_path: Option<String>,
}

/// The one field of a reporting hook payload that [`hook_cwd`] reads.
#[derive(Debug, Deserialize)]
struct HookFolder {
    cwd: Option<PathBuf>,
}

/// The absolute `cwd` of a reporting hook payload. A payload that holds none, or is not JSON,
/// gives `None`.
pub(crate) fn hook_cwd(bytes: &[u8]) -> Option<PathBuf> {
    serde_json::from_slice::<HookFolder>(bytes)
        .ok()?
        .cwd
        .filter(|cwd| cwd.is_absolute())
}

/// The absolute `cwd` and the files of a `PostToolUse` edit payload. An empty payload, and a
/// tool with no file, name none.
///
/// # Errors
///
/// Returns the reason, on one line, for a payload that is over the cap or not JSON.
pub(crate) fn edited_files(bytes: &[u8]) -> Result<(Option<PathBuf>, Vec<PathBuf>), String> {
    if bytes.iter().all(u8::is_ascii_whitespace) {
        return Ok((None, Vec::new()));
    }
    edited_files_capped(bytes, MAX_PAYLOAD_BYTES)
}

/// [`edited_files`] with the cap `cap` in bytes, and an empty payload an error: the policy hook
/// judges every edit and fails closed.
///
/// # Errors
///
/// Returns the reason, on one line, for a payload that is over the cap or not JSON.
pub(crate) fn edited_files_capped(
    bytes: &[u8],
    cap: usize,
) -> Result<(Option<PathBuf>, Vec<PathBuf>), String> {
    if bytes.len() > cap {
        return Err(format!(
            "the payload is over the {} MiB cap",
            cap / (1024 * 1024)
        ));
    }
    let payload: EditPayload = serde_json::from_slice(bytes)
        .map_err(|e| format!("the payload is not a hook payload: {e}"))?;
    let cwd = payload.cwd.filter(|cwd| cwd.is_absolute());
    let input = payload.tool_input.unwrap_or_default();
    let files = if payload.tool_name.as_deref() == Some("apply_patch") {
        input.command.as_deref().map_or_else(Vec::new, patch_paths)
    } else {
        input
            .file_path
            .or(input.notebook_path)
            .filter(|path| !path.is_empty())
            .map(PathBuf::from)
            .into_iter()
            .collect()
    };
    Ok((cwd, files))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn edit_payload_names_its_file() {
        let bytes = br#"{"tool_name":"Edit","cwd":"/r","tool_input":{"file_path":"src/a.rs"}}"#;
        let (cwd, files) = edited_files(bytes).unwrap();
        assert_eq!(cwd, Some(PathBuf::from("/r")));
        assert_eq!(files, [PathBuf::from("src/a.rs")]);
    }

    #[test]
    fn notebook_payload_names_its_notebook() {
        let bytes = br#"{"tool_name":"NotebookEdit","tool_input":{"notebook_path":"n.ipynb"}}"#;
        assert_eq!(edited_files(bytes).unwrap().1, [PathBuf::from("n.ipynb")]);
    }

    #[test]
    fn apply_patch_payload_names_each_patched_file() {
        let bytes = br#"{"tool_name":"apply_patch","cwd":"rel","tool_input":{"command":"*** Begin Patch\n*** Update File: a.rs\n*** Add File: b.rs\n*** End Patch"}}"#;
        let (cwd, files) = edited_files(bytes).unwrap();
        assert_eq!(cwd, None);
        assert_eq!(files, [PathBuf::from("a.rs"), PathBuf::from("b.rs")]);
    }

    #[test]
    fn empty_payload_names_nothing_and_bad_json_is_an_error() {
        assert_eq!(edited_files(b" \n").unwrap(), (None, Vec::new()));
        let bad = edited_files(b"{").unwrap_err();
        assert!(
            bad.starts_with("the payload is not a hook payload"),
            "{bad}"
        );
    }

    #[test]
    fn hook_cwd_reads_an_absolute_cwd_only() {
        assert_eq!(hook_cwd(br#"{"cwd":"/r"}"#), Some(PathBuf::from("/r")));
        assert_eq!(hook_cwd(br#"{"cwd":"r"}"#), None);
        assert_eq!(hook_cwd(b"not json"), None);
    }
}
