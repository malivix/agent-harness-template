//! The `.artifacts/` folder of the current worktree (harness.md section 2).
//!
//! [`dir`] creates `.artifacts/<kind>/`.

use std::path::{Path, PathBuf};

use crate::exit::HarnessError;

/// The folder of every artifact, under the worktree root.
const FOLDER: &str = ".artifacts";

fn environment(what: String) -> HarnessError {
    HarnessError::Environment {
        what,
        install: "check that the checkout folder is writable".to_owned(),
    }
}

/// Creates `.artifacts/<kind>/` under `root` and returns it. `kind` holds lower case letters
/// and hyphens only, so it never leaves the folder.
///
/// # Errors
///
/// Returns [`HarnessError::Usage`] for another `kind`, and [`HarnessError::Environment`] when
/// the folder cannot be created.
pub fn dir(root: &Path, kind: &str) -> Result<PathBuf, HarnessError> {
    if kind.is_empty()
        || !kind
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte == b'-')
    {
        return Err(HarnessError::Usage(format!(
            "`{kind}` is not an artifact kind; use lower case letters and hyphens"
        )));
    }
    let folder = root.join(FOLDER).join(kind);
    std::fs::create_dir_all(&folder)
        .map_err(|error| environment(format!("cannot create {}: {error}", folder.display())))?;
    Ok(folder)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixture::Fixture;

    #[test]
    fn dir_creates_kind_folder() {
        let fixture = Fixture::new("dir_creates_kind_folder");
        let made = dir(fixture.root(), "blocked").unwrap();
        assert_eq!(made, fixture.root().join(".artifacts").join("blocked"));
        assert!(made.is_dir());
    }

    #[test]
    fn dir_refuses_kind_with_separator() {
        let fixture = Fixture::new("dir_refuses_kind_with_separator");
        let error = dir(fixture.root(), "../x").unwrap_err();
        assert!(matches!(error, HarnessError::Usage(_)), "{error:?}");
        assert_eq!(
            error.to_string(),
            "`../x` is not an artifact kind; use lower case letters and hyphens"
        );
    }
}
