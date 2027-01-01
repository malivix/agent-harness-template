//! Runs a program of the project so that nothing of it stays, also when the adapter is killed.
//!
//! Tests start servers and helpers, and those outlive their parent. So the program leads a process
//! group of its own, and a guard beside it kills that group when it is told to or when the adapter
//! is gone: then its standard input ends. In the second case the guard also removes the folder.
//!
//! The leader waits after the program has ended. Its number stays taken until the group is killed,
//! so no other process can get that signal. A program that leaves its group on purpose escapes.

use std::fs::File;
use std::io::Write;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::time::Instant;

use crate::child;
use crate::engine::answer::Reason;

/// Waits for a word, runs the program, writes its status and waits for the end.
const LEADER: &str = r#"
status=$1
shift
read -r word || exit 1
"$@" </dev/null
echo "$?" >"$status.part"
mv "$status.part" "$status"
exec sleep 86400
"#;

/// Waits for a word or for the end of the adapter. `kill -KILL --` is an error in `dash`.
const GUARD: &str = r#"
read -r word
kill -s KILL -- "-$1" 2>/dev/null
if [ "$word" != keep ]; then
    rm -rf -- "$2"
    sleep 1
    rm -rf -- "$2"
fi
"#;

/// What a program did.
#[derive(Debug)]
pub(crate) struct Ended {
    /// Its status, as a shell gives it. [`STOPPED`] when the caller had seen enough.
    pub(crate) status: i32,
    /// What it wrote on both of its outputs.
    pub(crate) text: String,
}

/// The status of a program that was stopped because the caller had seen enough. No shell gives it.
pub(crate) const STOPPED: i32 = -1;

/// The most that is read of an output.
const BYTES: u64 = 64 << 20;

/// Runs `command`, whose output and status go into `folder`. Without the adapter `folder` goes too.
///
/// # Errors
///
/// [`Reason::Deadline`] when `until` comes first, [`Reason::ToolFailed`] when it cannot be run, and
/// [`Reason::TooLarge`] for too much output.
pub(crate) fn run(command: &Command, folder: &Path, until: Instant) -> Result<Ended, Reason> {
    watch(command, folder, until, |_output| false)
}

/// As [`run`]. It stops the program as soon as `is_enough` says so. That is asked again and again
/// with the path of the output so far.
///
/// # Errors
///
/// As [`run`].
pub(crate) fn watch(
    command: &Command,
    folder: &Path,
    until: Instant,
    mut is_enough: impl FnMut(&Path) -> bool,
) -> Result<Ended, Reason> {
    let failed = |_error: std::io::Error| Reason::ToolFailed;
    let (output, status) = (folder.join("output"), folder.join("status"));
    let _old = std::fs::remove_file(&status);
    let into = File::create(&output).map_err(failed)?;
    let mut leader = shell(LEADER);
    leader.arg(&status).arg(command.get_program());
    leader.args(command.get_args());
    if let Some(place) = command.get_current_dir() {
        leader.current_dir(place);
    }
    for (name, value) in command.get_envs() {
        match value {
            Some(value) => leader.env(name, value),
            None => leader.env_remove(name),
        };
    }
    leader
        .stderr(into.try_clone().map_err(failed)?)
        .stdout(into);
    let mut leader = crate::launch::spawn(&mut leader).map_err(failed)?;
    let mut guard = shell(GUARD);
    guard.arg(leader.id().to_string()).arg(folder);
    let guard = crate::launch::spawn(guard.stdout(Stdio::null()).stderr(Stdio::null()));
    let Ok(mut guard) = guard else {
        // Nothing runs yet: the leader waits for its word.
        drop(leader.stdin.take());
        let _status = leader.wait();
        return Err(Reason::ToolFailed);
    };
    say(&mut leader, "go");
    let start = Instant::now();
    let limit = until.saturating_duration_since(start);
    let ended = child::poll_until(
        || limit.saturating_sub(start.elapsed()),
        || {
            let is_over = status.exists();
            Ok((is_over || is_enough(&output)).then_some(is_over))
        },
        std::thread::sleep,
    );
    say(&mut guard, "keep");
    let _killed = guard.wait();
    let _reaped = child::stop_child(&mut leader);
    let is_over = ended.map_err(failed)?.ok_or(Reason::Deadline)?;
    let status = if is_over {
        let status = std::fs::read_to_string(&status).map_err(failed)?;
        status.trim().parse().map_err(|_error| Reason::ToolFailed)?
    } else {
        STOPPED
    };
    if output.metadata().map_err(failed)?.len() > BYTES {
        return Err(Reason::TooLarge);
    }
    let text = std::fs::read(&output).map_err(failed)?;
    Ok(Ended {
        status,
        text: String::from_utf8_lossy(&text).into_owned(),
    })
}

fn say(child: &mut Child, word: &str) {
    // The other side ends as well when it hears nothing more.
    if let Some(mut input) = child.stdin.take() {
        let _heard = writeln!(input, "{word}");
    }
}

fn shell(script: &str) -> Command {
    shell_at("/bin/sh", script)
}

fn shell_at(program: &str, script: &str) -> Command {
    let mut command = Command::new(program);
    command.args(["-c", script, "sh"]).stdin(Stdio::piped());
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(&mut command, 0);
    command
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;
    use crate::fixture::Fixture;

    fn script(text: &str) -> Command {
        let mut command = Command::new("/bin/sh");
        command.args(["-c", text]);
        command
    }

    fn in_seconds(count: u64) -> Instant {
        Instant::now() + Duration::from_secs(count)
    }

    /// Whether the process whose number stands in `path` is gone.
    fn is_gone(path: &Path) -> bool {
        let number = std::fs::read_to_string(path).unwrap();
        let mut ask = Command::new("/bin/kill");
        ask.args(["-0", number.trim()]).stderr(Stdio::null());
        // A process that nobody has reaped yet can still get a signal.
        (0..100).any(|_| {
            std::thread::sleep(Duration::from_millis(20));
            !ask.status().unwrap().success()
        })
    }

    #[test]
    fn a_program_says_its_words_and_its_status() {
        let fixture = Fixture::new("overlay_guard_status");
        let command = script("echo one; echo two >&2; read -r word || echo none; exit 7");
        let ended = run(&command, fixture.root(), in_seconds(60)).unwrap();
        assert_eq!((ended.status, &*ended.text), (7, "one\ntwo\nnone\n"));
        let absent = Command::new("no-such-program");
        let status = run(&absent, fixture.root(), in_seconds(60)).map(|own| own.status);
        assert_eq!(status, Ok(127));
    }

    #[test]
    fn a_caller_that_has_seen_enough_ends_the_program() {
        let fixture = Fixture::new("overlay_guard_enough");
        let child = fixture.root().join("child");
        let text = format!("echo $$ >'{}'; echo word; sleep 600", child.display());
        let has_word = |output: &Path| std::fs::read(output).is_ok_and(|own| !own.is_empty());
        let ended = watch(&script(&text), fixture.root(), in_seconds(60), has_word).unwrap();
        assert_eq!((ended.status, &*ended.text), (STOPPED, "word\n"));
        assert!(is_gone(&child));
    }

    #[test]
    fn nothing_that_a_test_started_stays() {
        let fixture = Fixture::new("overlay_guard_children");
        let child = fixture.root().join("child");
        let start = format!("sleep 600 & echo $! >'{}'", child.display());
        run(&script(&start), fixture.root(), in_seconds(60)).unwrap();
        assert!(is_gone(&child));
        let command = script(&format!("{start}; wait"));
        let late = run(&command, fixture.root(), in_seconds(1)).unwrap_err();
        assert_eq!(late, Reason::Deadline);
        assert!(is_gone(&child));
    }

    /// `/bin/sh` is another program on each system, and `dash` of Ubuntu knows fewer forms.
    #[test]
    fn without_the_adapter_the_guard_removes_program_and_folder() {
        let shells = ["/bin/sh", "/bin/dash", "/bin/bash"];
        for program in shells.into_iter().filter(|path| Path::new(path).exists()) {
            guard_alone(program);
        }
    }

    fn guard_alone(program: &str) {
        let fixture = Fixture::new("overlay_guard_killed");
        let room = fixture.root().join("room");
        std::fs::create_dir(&room).unwrap();
        let number = fixture.root().join("number");
        let mut leader = shell("sleep 600").spawn().unwrap();
        std::fs::write(&number, leader.id().to_string()).unwrap();
        let mut guard = shell_at(program, GUARD);
        guard.arg(leader.id().to_string()).arg(&room);
        let mut guard = guard.spawn().unwrap();
        // The system closes the input of a guard whose adapter is gone.
        drop(guard.stdin.take());
        guard.wait().unwrap();
        let limit = Duration::from_secs(10);
        let start = Instant::now();
        let ended = child::poll_until(
            || limit.saturating_sub(start.elapsed()),
            || leader.try_wait(),
            std::thread::sleep,
        );
        // A program that the guard forgot must not hold up the test, nor outlive it.
        let _reaped = child::stop_child(&mut leader);
        let status = ended.unwrap().expect("the guard stops the program");
        assert!(!status.success(), "{program}");
        assert!(is_gone(&number), "{program}");
        assert!(!room.exists(), "{program}");
    }
}
