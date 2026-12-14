//! SHA-256 of a file, through the operating system's own tool.

use std::path::Path;

use crate::exit::HarnessError;

mod sha256;
pub(crate) use sha256::{digest_in, hash_command};

fn environment(what: String) -> HarnessError {
    HarnessError::Environment {
        what,
        install: "install shasum (macOS, Linux) or certutil (Windows)".to_owned(),
    }
}

/// The lowercase hex SHA-256 of the file at `path`, from `sha256::sha256_file`.
///
/// # Errors
///
/// Returns [`HarnessError::Environment`] when the hash program is missing, fails or prints no
/// digest.
pub fn sha256_file(path: &Path) -> Result<String, HarnessError> {
    sha256::sha256_file(path).map_err(environment)
}

/// Finds the 64-digit hex digest in the output of `shasum` or `certutil`.
#[cfg(test)]
fn extract_digest(text: &str) -> Option<String> {
    sha256::digest_in(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    const ABC: &str = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";

    #[test]
    fn reads_the_shasum_line() {
        let text = format!("{ABC}  some/file\n");
        assert_eq!(extract_digest(&text).as_deref(), Some(ABC));
    }

    #[test]
    fn reads_the_certutil_lines() {
        let spaced: Vec<String> = ABC
            .as_bytes()
            .chunks(2)
            .map(|pair| String::from_utf8_lossy(pair).into_owned())
            .collect();
        let text = format!(
            "SHA256 hash of f:\r\n{}\r\nCertUtil: -hashfile command completed successfully.\r\n",
            spaced.join(" ")
        );
        assert_eq!(extract_digest(&text).as_deref(), Some(ABC));
    }

    #[test]
    fn rejects_text_without_a_digest() {
        assert_eq!(extract_digest("nothing here\n"), None);
    }

    #[cfg(unix)]
    #[test]
    fn hashes_a_fixture_file() {
        let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("target/xtask-fixtures/hashes_a_fixture_file");
        std::fs::create_dir_all(&folder).unwrap();
        let file = folder.join("abc.txt");
        std::fs::write(&file, b"abc").unwrap();
        let digest = sha256_file(&file);
        std::fs::remove_dir_all(&folder).unwrap();
        assert_eq!(digest.unwrap(), ABC);
    }
}
