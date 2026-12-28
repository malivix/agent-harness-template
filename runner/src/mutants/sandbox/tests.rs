//! The sandbox against programs that want out.

use super::*;
use crate::fixture::Fixture;

/// A room, a checkout beside it, and what a script in the sandbox said.
struct Try {
    fixture: Fixture,
    room: PathBuf,
    checkout: PathBuf,
}

impl Try {
    fn new(name: &str) -> Self {
        let fixture = Fixture::new(name);
        fixture.write("checkout/kept.txt", "mine");
        fixture.write("room/run/x", "");
        fixture.write("room/log/x", "");
        fixture.write("room/tree/kept.txt", "copy");
        let root = fixture.root().canonicalize().unwrap();
        Self {
            fixture,
            room: root.join("room"),
            checkout: root.join("checkout"),
        }
    }

    fn sandbox(&self) -> Sandbox {
        Sandbox::new(&self.room)
    }

    fn run(&self) -> PathBuf {
        self.room.join("run")
    }

    fn log(&self) -> PathBuf {
        self.room.join("log")
    }

    /// Whether this computer lets a program start a sandbox. A test run can itself be in one.
    fn can_run(&self) -> bool {
        let done = self
            .sandbox()
            .trial(&self.checkout, &self.run(), &self.log());
        // Only a sandbox that is not there may keep the tests below from looking.
        if let Err(refusal) = &done {
            assert!(!refusal.why.contains("did not hold"), "{refusal:?}");
            // CI sets it, so that these tests cannot pass there without a look.
            let is_needed = std::env::var_os("HARNESS_NEEDS_SANDBOX").is_some();
            assert!(!is_needed, "{refusal:?}");
        }
        done.is_ok()
    }

    fn sh(&self, script: &str) -> guarded::Ended {
        let mut command = Command::new("/bin/sh");
        command.args(["-c", script]);
        let held = self.sandbox().hold(&command, &[self.run()]);
        guarded::run(&held, &self.log(), Instant::now() + Duration::from_secs(30)).unwrap()
    }
}

#[test]
fn nothing_outside_of_the_open_folders_can_be_written_or_deleted() {
    let own = Try::new("mutants_sandbox_files");
    if !own.can_run() {
        return;
    }
    let before = own.fixture.files().len();
    let script = format!(
        "rm -rf '{0}'; rm -rf '{1}/tree'; echo x >'{0}/new'; echo x >'{1}/run/new' && echo inside",
        own.checkout.display(),
        own.room.display()
    );
    assert!(own.sh(&script).text.ends_with("inside\n"));
    let kept = std::fs::read_to_string(own.checkout.join("kept.txt"));
    assert_eq!(kept.unwrap(), "mine");
    assert!(own.room.join("tree/kept.txt").exists());
    assert!(!own.checkout.join("new").exists());
    assert!(own.fixture.files().len() > before);
}

/// A second name of a file of the user would be a way to write it from inside.
#[test]
fn a_file_outside_gets_no_second_name_inside_and_is_not_written_through_a_link() {
    let own = Try::new("mutants_sandbox_links");
    if !own.can_run() {
        return;
    }
    let script = format!(
        "cd '{1}/run'; ln '{0}/kept.txt' hard; echo x >hard; ln -s '{0}/kept.txt' soft; echo x >soft; \
         ln '{1}/tree/kept.txt' copy; echo x >copy; echo end",
        own.checkout.display(),
        own.room.display()
    );
    assert!(own.sh(&script).text.ends_with("end\n"));
    let text = |path: PathBuf| std::fs::read_to_string(path).unwrap();
    assert_eq!(text(own.checkout.join("kept.txt")), "mine");
    assert_eq!(text(own.room.join("tree/kept.txt")), "copy");
}

/// A crate at the top of the project has an empty path, and joined to a folder that leaves a `/` behind.
#[test]
fn a_folder_with_a_slash_at_its_end_is_open() {
    let own = Try::new("mutants_sandbox_slash");
    if !own.can_run() {
        return;
    }
    let mut command = Command::new("/bin/sh");
    command.args(["-c", "echo x >\"$0/new\" && echo inside"]);
    command.arg(own.run()).current_dir(own.run().join(""));
    let held = own.sandbox().hold(&command, &[own.run().join("")]);
    let ended = guarded::run(&held, &own.log(), Instant::now() + Duration::from_secs(30));
    assert_eq!(ended.unwrap().text, "inside\n");
}

/// On Linux the program that makes the sandbox may change mounts. What runs in it may not, also not
/// from a further space of its own.
#[test]
#[cfg(target_os = "linux")]
fn a_program_inside_cannot_open_what_is_closed() {
    let own = Try::new("mutants_sandbox_rights");
    if !own.can_run() {
        return;
    }
    let file = own.checkout.join("kept.txt");
    let file = file.display();
    let checkout = own.checkout.display();
    let tries = format!(
        "for place in / '{checkout}' '{}'; do mount -o remount,bind,rw \"$place\"; umount -l \"$place\"; \
         done; echo x >'{file}'; mount --bind '{checkout}' '{}'; echo x >'{}/kept.txt'",
        own.room.display(),
        own.run().display(),
        own.run().display()
    );
    let deep =
        format!("unshare --user --map-root-user --mount /bin/sh -c \"$0\"; {tries}; echo end");
    let mut command = Command::new("/bin/sh");
    command.args(["-c", &deep, &tries]);
    let held = own.sandbox().hold(&command, &[own.run()]);
    let ended = guarded::run(&held, &own.log(), Instant::now() + Duration::from_secs(30));
    let text = ended.unwrap().text;
    assert!(text.ends_with("end\n"), "{text}");
    assert_eq!(
        std::fs::read_to_string(own.checkout.join("kept.txt")).unwrap(),
        "mine",
        "{text}"
    );
}

/// A test that a file is closed to it fails for the user `root`.
#[test]
fn a_program_inside_is_the_user_and_not_root() {
    use std::os::unix::fs::MetadataExt;
    let own = Try::new("mutants_sandbox_user");
    if !own.can_run() {
        return;
    }
    let user = own.run().metadata().unwrap().uid();
    let script = format!(
        "cd '{}'; id -u; echo x >shut; chmod 000 shut; cat shut 2>/dev/null || echo shut",
        own.run().display()
    );
    let said = own.sh(&script).text;
    let expected = if user == 0 {
        "0\nx\n".to_owned()
    } else {
        format!("{user}\nshut\n")
    };
    assert_eq!(said, expected);
}

/// A database or Docker listens on such a file, and a folder that is read-only does not stop a call.
#[test]
fn a_socket_of_the_user_is_out_of_reach_and_one_of_the_tests_is_not() {
    let own = Try::new("mutants_sandbox_socket");
    if !own.can_run() {
        return;
    }
    // The path of a socket has a limit, so the names are short from here.
    let folder = Fixture::outside_home("sock");
    let outside = folder.root().canonicalize().unwrap().join("s");
    let Ok(_server) = std::os::unix::net::UnixListener::bind(&outside) else {
        assert!(std::env::var_os("HARNESS_NEEDS_SANDBOX").is_none());
        return;
    };
    let probe = folder.root().join("probe.rs");
    let code = "use std::os::unix::net::{UnixListener, UnixStream};\nfn main() {\n    \
                let outside = std::env::args().nth(1).unwrap();\n    \
                std::env::set_current_dir(std::env::args().nth(2).unwrap()).unwrap();\n    \
                let _own = UnixListener::bind(\"own\").unwrap();\n    \
                println!(\"{} {}\", UnixStream::connect(outside).is_ok(), UnixStream::connect(\"own\").is_ok());\n}\n";
    std::fs::write(&probe, code).unwrap();
    let program = folder.root().join("probe");
    let built = Command::new("rustc")
        .args(["--edition=2024", "-o"])
        .args([&program, &probe])
        .status();
    assert!(built.unwrap().success());
    let said = |command: &Command| {
        let end = Instant::now() + Duration::from_secs(30);
        guarded::run(command, &own.log(), end).unwrap().text
    };
    let mut command = Command::new(&program);
    command.arg(&outside).arg(own.run());
    assert_eq!(said(&command), "true true\n", "the probe can see it");
    std::fs::remove_file(own.run().join("own")).unwrap();
    assert_eq!(
        said(&own.sandbox().hold(&command, &[own.run()])),
        "false true\n"
    );
}

#[test]
fn the_sockets_of_the_system_are_read_from_its_list() {
    let line = |path: &str| format!("0000: 00000002 00000000 00010000 0001 01 123 {path}\n");
    let own = [
        "/run/a b",
        "@hidden",
        "/run/a b",
        "own",
        "/room/run/x",
        "/gone",
    ];
    let list = format!(
        "Num RefCount Protocol Flags Type St Inode Path\n{}\
         0000: 00000003 00000000 00000000 0001 03 124\n",
        own.map(line).concat()
    );
    let is_there = |path: &Path| path != Path::new("/gone");
    let found = sockets(&list, &[PathBuf::from("/room/run")], &is_there);
    assert_eq!(found, BTreeSet::from([PathBuf::from("/run/a b")]));
}

/// On Linux each program has a network of its own, so there is nothing to open.
#[test]
#[cfg(target_os = "macos")]
fn a_server_of_the_user_is_out_of_reach_until_a_test_needs_it() {
    let own = Try::new("mutants_sandbox_server");
    if !own.can_run() {
        return;
    }
    let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = server.local_addr().unwrap().port();
    let reaches = |to: Localhost| {
        let sandbox = own.sandbox();
        assert!(sandbox.set_localhost(to));
        let mut command = Command::new("/usr/bin/nc");
        command.args(["-z", "127.0.0.1", &port.to_string()]);
        let held = sandbox.hold(&command, &[own.run()]);
        let end = Instant::now() + Duration::from_secs(30);
        guarded::run(&held, &own.log(), end).unwrap().status == 0
    };
    assert!(!reaches(Localhost::Closed));
    assert!(reaches(Localhost::Open));
}

#[test]
fn a_program_outside_cannot_be_stopped() {
    let own = Try::new("mutants_sandbox_signal");
    if !own.can_run() {
        return;
    }
    let mut other = Command::new("/bin/sleep").arg("60").spawn().unwrap();
    own.sh(&format!("kill -9 {}", other.id()));
    let still_runs = other.try_wait().unwrap().is_none();
    other.kill().unwrap();
    other.wait().unwrap();
    assert!(still_runs);
}

#[test]
fn a_variable_of_the_user_stays_outside() {
    let own = Try::new("mutants_sandbox_env");
    if !own.can_run() {
        return;
    }
    let said = own.sh("env").text;
    let names: Vec<&str> = said
        .lines()
        .filter_map(|line| line.split('=').next())
        .collect();
    assert!(names.contains(&"PATH"), "{names:?}");
    // Cargo sets it for each test.
    assert!(!names.contains(&"CARGO_MANIFEST_DIR"), "{names:?}");
}

/// A trial that never says no would be worth nothing.
#[test]
fn a_sandbox_that_holds_nothing_back_is_refused() {
    let own = Try::new("mutants_sandbox_open");
    let run = own.run();
    let mut script = Command::new("/bin/sh");
    let [beside, inside, room] =
        ["beside", "checkout/new", "room/run/new"].map(|path| own.fixture.root().join(path));
    // The address belongs to nobody, so nothing leaves this computer that arrives anywhere.
    script
        .args(["-c", TRIAL, "sh"])
        .args([&beside, &inside, &room]);
    let soon = Instant::now() + Duration::from_secs(1);
    let said = guarded::watch(&script, &run, soon, |output| {
        std::fs::read_to_string(output).is_ok_and(|text| text.lines().count() == 2)
    });
    let text = match said {
        Ok(ended) => ended.text,
        Err(_late) => std::fs::read_to_string(run.join("output")).unwrap(),
    };
    let refusal = verdict(&text).unwrap_err();
    assert_eq!(
        refusal.why,
        "the sandbox did not hold back a file beside the room and a file in the checkout"
    );
}

#[test]
fn an_answer_that_is_not_clear_is_a_no() {
    assert_eq!(verdict("held\n"), Ok(()));
    for text in ["", "held\nthe network\n", "sh: unshare: not found\n"] {
        verdict(text).unwrap_err();
    }
    let nested = verdict("sandbox-exec: sandbox_apply: Operation not permitted\n").unwrap_err();
    assert!(nested.help.contains("outside of the sandbox"));
}
