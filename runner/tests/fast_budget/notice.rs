use super::{AGENTS, GATES, PROJECT, QUALITY, folder, write};
use harness_runner::checks::ProgramOutput;
use harness_runner::verify::run_step::{ProgramSpec, run_program};
use std::os::unix::fs::{DirBuilderExt, symlink};
use std::os::unix::net::UnixDatagram;
use std::path::{Path, PathBuf};
use std::time::Duration;

struct Reader {
    path: PathBuf,
    socket: UnixDatagram,
}

impl Reader {
    fn new(name: &str) -> Self {
        // Keep the address shorter than the Unix socket path limit on macOS.
        let dir = Path::new("/tmp").join(format!("harness-{name}-{}", std::process::id()));
        std::fs::DirBuilder::new().mode(0o700).create(&dir).unwrap();
        let path = dir.join("notice");
        let socket = UnixDatagram::bind(&path).unwrap();
        socket
            .set_read_timeout(Some(Duration::from_secs(5)))
            .unwrap();
        Self { path, socket }
    }

    fn receive(&self) -> Vec<u8> {
        let mut buf = [0; 128];
        let count = self.socket.recv(&mut buf).unwrap();
        buf[..count].to_vec()
    }

    fn quiet(&self) {
        self.socket.set_nonblocking(true).unwrap();
        assert_eq!(
            self.socket.recv(&mut [0; 128]).unwrap_err().kind(),
            std::io::ErrorKind::WouldBlock
        );
    }

    fn command(&self, root: &Path) -> ProgramSpec {
        ProgramSpec {
            program: env!("CARGO_BIN_EXE_harness").into(),
            args: vec!["verify".into(), "fast".into()],
            cwd: root.to_owned(),
            env: [
                ("PATH".into(), std::env::var_os("PATH").unwrap()),
                ("HOME".into(), root.into()),
                ("HARNESS_SESSION".into(), "reader".into()),
                ("HARNESS_NOTICE_SOCKET".into(), self.path.clone().into()),
            ]
            .into(),
            timeout: Duration::from_secs(10),
            log: root.join(".artifacts/reader.log"),
        }
    }
}

impl Drop for Reader {
    fn drop(&mut self) {
        std::fs::remove_file(&self.path).unwrap();
        std::fs::remove_dir(self.path.parent().unwrap()).unwrap();
    }
}

fn run(spec: &ProgramSpec, expected: i32) -> ProgramOutput {
    std::fs::create_dir_all(spec.log.parent().unwrap()).unwrap();
    let result = run_program(spec);
    assert!(!result.timed_out && result.fault.is_none(), "{result:?}");
    assert_eq!(result.output.status, Some(expected), "{result:?}");
    result.output
}

#[test]
fn first_notice_precedes_the_next_steps_end_and_does_not_replace_the_gate() {
    let root = folder("notice");
    let reader = Reader::new("notice");
    let spec = reader.command(&root);
    symlink(env!("CARGO_BIN_EXE_step-probe"), root.join("probe")).unwrap();
    let lock = std::fs::File::create(root.join("build.lock")).unwrap();
    lock.try_lock().unwrap();
    let gates = GATES
        .replacen("true", "echo private-detail; exit 1", 1)
        .replace("true", "./probe next; exit 1")
        .replace("timeout_s = 300", "timeout_s = 7");
    write(&root, "harness/gates.toml", &gates);
    let output = std::thread::scope(|scope| {
        let verifier = scope.spawn(|| run(&spec, 1));
        let message = reader.receive();
        lock.unlock().unwrap();
        assert_eq!(message, b"provisional FAIL one");
        verifier.join().unwrap()
    });
    let text = String::from_utf8_lossy(&output.stdout);
    assert!(text.contains("2 failed"), "{text}");
    assert!(!text.contains("provisional"), "{text}");
    assert!(root.join("acquired").is_file());
    reader.quiet();
    std::fs::remove_dir_all(&root).unwrap();
}

#[test]
fn disconnected_reader_leaves_a_diagnostic_and_does_not_skip_the_next_step() {
    let root = folder("closed");
    let reader = Reader::new("closed");
    let command = reader.command(&root);
    let path = reader.path.clone();
    drop(reader);
    write(
        &root,
        "harness/gates.toml",
        &GATES
            .replacen("true", "exit 1", 1)
            .replace("true", "touch done"),
    );
    run(&command, 1);
    assert!(root.join("done").exists());
    let mut runs = std::fs::read_dir(root.join(".artifacts/verify")).unwrap();
    let run = runs.next().unwrap().unwrap().path();
    let note = std::fs::read_to_string(run.join("notice.loss")).unwrap();
    assert!(note.starts_with("1 notice unavailable"));
    assert!(!note.contains(&path.to_string_lossy()[..]));
    std::fs::remove_dir_all(&root).unwrap();
}

#[test]
fn stale_advisory_and_assignable_results_stay_quiet() {
    let root = folder("quiet");
    let reader = Reader::new("quiet");
    let command = reader.command(&root);
    write(
        &root,
        ".harness/out/quality/one.json",
        r#"{"state":"fail","step":"one","examined":1,"findings":[]}"#,
    );
    run(&command, 0);
    let failed = GATES.replacen("true", "exit 1", 1);
    write(&root, "harness/gates.toml", &failed);
    let mut report = command.clone();
    report.args.push("--report-only".into());
    run(&report, 0);
    let mut ci = command.clone();
    ci.env.insert("CI".into(), "true".into());
    run(&ci, 1);
    let advisory = failed.replacen("id = \"one\"", "id = \"one\"\nreport_only = true", 1);
    write(&root, "harness/gates.toml", &advisory);
    run(&command, 0);
    let named = failed
        .replace("exit 1", "echo src/a:issue; exit 1")
        .replacen(
            "parser = \"exit-code\"",
            "parser = \"lines\"\npattern = '^(?P<path>[^:]+):(?P<msg>.+)$'",
            1,
        );
    write(&root, "harness/gates.toml", &named);
    harness_runner::lease::take(
        &root,
        "other",
        &["src/a".into()],
        (harness_runner::clock::now(), 600),
    )
    .unwrap();
    let assigned = run(&command, 0);
    assert!(String::from_utf8_lossy(&assigned.stdout).contains("1 THEIRS"));
    reader.quiet();
    write(&root, "harness/gates.toml", &failed);
    run(&command, 1);
    assert_eq!(reader.receive(), b"provisional FAIL one");
    std::fs::remove_dir_all(&root).unwrap();
}

#[test]
fn nested_failure_cannot_notify_the_outer_reader() {
    let root = folder("nested");
    let reader = Reader::new("nested");
    let command = reader.command(&root);
    let inner = root.join("child");
    write(&inner, "harness/project.toml", PROJECT);
    write(
        &inner,
        "harness/gates.toml",
        &GATES.replacen("true", "exit 1", 1),
    );
    write(&inner, "harness/quality.toml", QUALITY);
    write(&inner, "AGENTS.md", AGENTS);
    write(&inner, "CLAUDE.md", "@AGENTS.md\n");
    symlink(env!("CARGO_BIN_EXE_harness"), inner.join("harness-cli")).unwrap();
    let nested = GATES.replacen(
        "true",
        "cd child && ./harness-cli verify fast; test $? = 1",
        1,
    );
    let exact = nested.replacen(
        "id = \"one\"",
        "id = \"one\"\nenv_passthrough = ['HARNESS_NOTICE_SOCKET']",
        1,
    );
    write(&root, "harness/gates.toml", &exact);
    run(&command, 0);
    reader.quiet();
    write(&root, "harness/gates.toml", &nested);
    write(
        &root,
        "harness/project.toml",
        &format!("{PROJECT}[repo]\nenv_passthrough = ['HARNESS_*']\n"),
    );
    run(&command, 0);
    reader.quiet();
    write(
        &root,
        "harness/gates.toml",
        &GATES.replacen("true", "exit 1", 1),
    );
    run(&command, 1);
    assert_eq!(reader.receive(), b"provisional FAIL one");
    std::fs::remove_dir_all(&root).unwrap();
}
