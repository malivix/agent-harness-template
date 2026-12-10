//! `harness doctor` in a folder with no project, the first command the README gives.

#[cfg(test)]
mod tests {
    use std::path::Path;
    use std::process::{Command, Output};

    /// Runs `harness` with `args` in `folder`.
    fn harness(folder: &Path, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_harness"))
            .args(args)
            .current_dir(folder)
            .output()
            .unwrap()
    }

    /// The folder is outside this checkout, which is itself a project.
    #[test]
    fn doctor_works_where_there_is_no_project() {
        let folder =
            std::env::temp_dir().join(format!("harness-doctor-outside-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let output = harness(&folder, &["doctor"]);
        let text = String::from_utf8_lossy(&output.stdout).into_owned();
        let quiet = harness(&folder, &["doctor", "--quiet"]);
        let usage = harness(&folder, &["nonsense"]);
        std::fs::remove_dir_all(&folder).unwrap();
        assert_eq!(output.status.code(), Some(0), "{output:?}");
        assert!(text.contains("no harness project here"), "{text}");
        assert!(text.contains("harness init"), "{text}");
        assert_eq!(quiet.status.code(), Some(0), "{quiet:?}");
        assert!(quiet.stdout.is_empty(), "{quiet:?}");
        let error = String::from_utf8_lossy(&usage.stderr).into_owned();
        assert!(error.contains("usage: harness <"), "{error}");
    }
}
