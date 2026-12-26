//! SHA-256 of a file, through the operating system's own hash program.
//!
//! The guard has no hash crate, so it runs `shasum -a 256`. `xtask` calls the same functions,
//! so both read a digest the same way.

use std::ffi::OsStr;
use std::path::Path;
use std::process::{Command, Stdio};

/// The program and arguments that print the SHA-256 of `path`.
#[must_use]
pub(crate) fn hash_command(path: &Path) -> (&'static str, [&OsStr; 3]) {
    let path = path.as_os_str();
    ("shasum", [OsStr::new("-a"), OsStr::new("256"), path])
}

/// Finds the 64-digit hex digest in the output of `shasum`, in lower case. It stands first
/// on a line.
#[must_use]
pub(crate) fn digest_in(text: &str) -> Option<String> {
    let is_digest =
        |candidate: &str| candidate.len() == 64 && candidate.chars().all(|c| c.is_ascii_hexdigit());
    text.lines().find_map(|line| {
        let first = line.split_whitespace().next().unwrap_or_default();
        if is_digest(first) {
            return Some(first.to_ascii_lowercase());
        }
        // A backslash before the digest marks an escaped filename in shasum.
        if let Some((digest, name)) = line.strip_prefix('\\').and_then(|row| row.split_once("  "))
            && is_digest(digest)
            && (name.contains("\\\\") || name.contains("\\n"))
        {
            return Some(digest.to_ascii_lowercase());
        }
        None
    })
}

/// The lowercase hex SHA-256 of the file at `path`.
///
/// # Errors
///
/// Returns the reason when the hash program is missing, fails or prints no digest.
pub(crate) fn sha256_file(path: &Path) -> Result<String, String> {
    let (program, args) = hash_command(path);
    let output = Command::new(program)
        .env_remove("GH_TOKEN")
        .args(args)
        .stdin(Stdio::null())
        .output()
        .map_err(|error| format!("{program} did not run: {error}"))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(format!("{program} failed: {}", stderr.trim()));
    }
    digest_in(&String::from_utf8_lossy(&output.stdout))
        .ok_or_else(|| format!("{program} printed no SHA-256 digest"))
}

#[cfg(test)]
mod tests {
    use super::*;

    const ABC: &str = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";

    #[test]
    fn digest_in_reads_upper_case() {
        let text = format!("{}  f\n", ABC.to_ascii_uppercase());
        assert_eq!(digest_in(&text).as_deref(), Some(ABC));
    }

    #[cfg(unix)]
    #[test]
    fn shasum_accepts_a_file_with_an_escaped_name() {
        let line = format!("\\{ABC}  path\\\\to\\nfile\n");
        assert_eq!(digest_in(&line).as_deref(), Some(ABC));
        for malformed in [
            format!("\\{ABC}"),
            format!("\\{ABC}  plain"),
            format!("x{line}"),
        ] {
            assert_eq!(digest_in(&malformed), None);
        }
    }

    #[cfg(unix)]
    #[test]
    fn hash_command_preserves_the_binary_path() {
        use std::os::unix::ffi::OsStrExt;
        let file = OsStr::from_bytes(b"/project-\xff/tool");
        let (_, args) = hash_command(Path::new(file));
        assert_eq!(OsStr::new(args.last().unwrap()), file);
    }

    #[cfg(unix)]
    #[test]
    fn missing_file_gives_reason() {
        let error = sha256_file(Path::new("/nonexistent/xtask-sha256-probe")).unwrap_err();
        assert!(error.starts_with("shasum failed: "), "{error}");
    }
}
