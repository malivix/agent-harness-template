//! Exercise the local decoder with the public CLI and a real Git tree.

#[cfg(test)]
mod support;

#[cfg(test)]
mod tests {
    use super::support::Scratch;
    use harness_runner::sha256::hex;
    use std::fs;
    use std::path::Path;
    use std::process::{Command, Output};

    fn git(folder: &Path, arguments: &[&str]) -> String {
        let result = Command::new("git")
            .current_dir(folder)
            .env_clear()
            .env("PATH", std::env::var_os("PATH").unwrap())
            .env("HOME", folder)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .args([
                "-c",
                "user.name=fixture",
                "-c",
                "user.email=fixture@example.invalid",
            ])
            .args(arguments)
            .output()
            .unwrap();
        assert!(result.status.success(), "{result:?}");
        String::from_utf8(result.stdout).unwrap().trim().to_owned()
    }

    fn repository() -> (Scratch, String) {
        let folder = Scratch::new("locations");
        git(&folder, &["init", "--quiet", "--template="]);
        fs::write(folder.join("cargo xtask.md"), "a\nb\nccccccc\n").unwrap();
        git(&folder, &["add", "."]);
        git(&folder, &["commit", "--quiet", "-m", "fixture"]);
        let commit = git(&folder, &["rev-parse", "HEAD"]);
        (folder, commit)
    }

    fn decode(folder: &Path, line: &str) -> Output {
        let path = folder.join("report.txt");
        fs::write(&path, line).unwrap();
        Command::new(env!("CARGO_BIN_EXE_harness"))
            .arg("link-locations")
            .current_dir(folder)
            .stdin(fs::File::open(path).unwrap())
            .output()
            .unwrap()
    }

    fn compact(commit: &str, groups: &str) -> String {
        let payload = format!("Link locations v2 {commit} {} {groups}", "a".repeat(64));
        format!("{payload} {}", hex(payload.as_bytes()))
    }

    #[test]
    fn both_formats_resolve_the_same_committed_positions() {
        let (folder, commit) = repository();
        let plain = format!(
            "Link locations v1 {commit} {} E1:1.1,3.1,3.7,3.7 T1:2.1",
            "a".repeat(64)
        );
        let short = compact(&commit, "E1:1.1,2,0.7,0 T1:2.1");
        for (line, version) in [(short, "v2"), (plain, "v1")] {
            let input = format!("FAIL      links-online: exited with 2. {line}\r\n");
            let result = decode(&folder, &input);
            assert!(result.status.success(), "{result:?}");
            let actual: serde_json::Value = serde_json::from_slice(&result.stdout).unwrap();
            assert_eq!(
                actual,
                serde_json::json!({
                    "commit":commit,"stdout_sha256":"a".repeat(64),"format":version,
                    "locations":[
                        {"path":"cargo xtask.md","kind":"error","positions":[[1,1],[3,1],[3,7],[3,7]]},
                        {"path":"cargo xtask.md","kind":"timeout","positions":[[2,1]]}
                    ]
                })
            );
        }
    }

    #[test]
    fn damaged_compact_reports_produce_no_locations() {
        let (folder, commit) = repository();
        let line = compact(&commit, "E1:1.1,2");
        for bad in [
            line.replace("E1:1.1", "E1:2.1"),
            line[..line.len() - 1].to_owned(),
            format!("{line}\n{line}"),
            compact(&"f".repeat(commit.len()), "E1:1.1"),
            compact(&commit, "E1:1.1 T1:1"),
            compact(&commit, "E1:4294967295.1,1"),
            compact(&commit, "E1:1.1 E1:3.1"),
            compact(&commit, "E1:3.7,0.1"),
            compact(&commit, "E1:1.1 E2:2.2"),
            compact(&commit, "E1:1.0"),
            compact(&commit, &format!("E1:1.1{}", ",0".repeat(1024))),
            compact(&commit, &format!("E1:1.1{}", ",1000".repeat(900))),
        ] {
            let result = decode(&folder, &bad);
            assert_eq!(result.status.code(), Some(2), "{result:?}");
            assert_eq!(result.stdout, b"");
            assert!(
                String::from_utf8_lossy(&result.stderr).contains("link report"),
                "{result:?}"
            );
        }
    }

    #[cfg(unix)]
    #[test]
    fn git_names_round_trip_without_emitting_workflow_commands() {
        let (folder, _) = repository();
        let name = "a::notice::##[warning]cargo xtask\n.md";
        fs::write(folder.join(name), "one\n").unwrap();
        git(&folder, &["add", name]);
        git(&folder, &["commit", "--quiet", "-m", "add a file"]);
        let commit = git(&folder, &["rev-parse", "HEAD"]);
        let result = decode(&folder, &compact(&commit, "E1:1.1"));
        assert!(result.status.success(), "{result:?}");
        let text = String::from_utf8(result.stdout).unwrap();
        let parsed: serde_json::Value = serde_json::from_str(&text).unwrap();
        assert_eq!(parsed["locations"][0]["path"], name);
        assert!(!text.contains("::") && !text.contains("##["), "{text}");
    }

    #[test]
    fn help_and_redirected_reports_respect_no_color() {
        let (folder, commit) = repository();
        let invocation = || {
            let mut command = Command::new(env!("CARGO_BIN_EXE_harness"));
            command
                .arg("link-locations")
                .current_dir(&folder)
                .env("NO_COLOR", "1");
            command
        };
        let help = invocation().arg("--help").output().unwrap();
        assert_eq!(help.status.code(), Some(0), "{help:?}");
        assert_eq!(help.stdout, b"usage: harness link-locations < report.txt\n");
        let file = folder.join("input");
        fs::write(&file, compact(&commit, "E1:1.1")).unwrap();
        let result = invocation()
            .stdin(fs::File::open(file).unwrap())
            .output()
            .unwrap();
        assert_eq!(result.status.code(), Some(0), "{result:?}");
        let report: serde_json::Value = serde_json::from_slice(&result.stdout).unwrap();
        assert_eq!(
            report["locations"][0]["positions"],
            serde_json::json!([[1, 1]])
        );
        assert_eq!(result.stderr, b"");
    }

    #[test]
    fn library_dispatch_does_not_consume_the_callers_stdin() {
        let error = harness_runner::commands::run(&["link-locations".to_owned()]).unwrap_err();
        assert_eq!(
            error.to_string(),
            "usage: cargo xtask link-locations < report.txt"
        );
    }

    #[test]
    fn private_reader_is_not_a_cli_command() {
        let result = Command::new(env!("CARGO_BIN_EXE_harness"))
            .arg("harness:read-link-report")
            .output()
            .unwrap();
        assert_eq!(result.status.code(), Some(2), "{result:?}");
        assert_eq!(result.stdout, b"");
    }

    #[test]
    fn unfinished_input_pipe_has_a_deadline() {
        use std::io::Write;
        use std::process::Stdio;
        use std::time::Duration;
        const REPLIES: usize = 1;
        const WATCHDOG: Duration = Duration::from_secs(6);
        let folder = Scratch::new("held-open");
        let mut child = Command::new(env!("CARGO_BIN_EXE_harness"))
            .arg("link-locations")
            .current_dir(&folder)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let mut writer = child.stdin.take().unwrap();
        writer.write_all(b"Link locations v2 unfinished\n").unwrap();
        let (sender, receiver) = std::sync::mpsc::sync_channel(REPLIES);
        let waiter = std::thread::Builder::new()
            .name("wait-for-decoder".to_owned())
            .spawn(move || sender.send(child.wait_with_output()).unwrap())
            .unwrap();
        let reply = receiver.recv_timeout(WATCHDOG);
        drop(writer);
        waiter.join().unwrap();
        let output = reply
            .expect("decoder waited for the writer to close")
            .unwrap();
        assert_eq!(output.status.code(), Some(2), "{output:?}");
        assert_eq!(output.stdout, b"");
        assert!(
            String::from_utf8_lossy(&output.stderr).contains("input timed out"),
            "{output:?}"
        );
    }
}
