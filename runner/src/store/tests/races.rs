//! Real processes that are killed: one at each step, and eight at once at any time.

use std::fs;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use super::super::{Kind, Store, StoreMode};
use super::context;
use super::faults::{assert_kept, each_step, prepare, run};
use super::life::{add, assert_right, files, made, open, read, rounds};
use super::steps::{STOP_AT, STOPPED};
use crate::fixture::{Fixture, Random};

/// What a child does: `run`, `clear`, or a number, the seed of an endless worker.
const TASK: &str = "HARNESS_TEST_STORE_TASK";
const ROOT: &str = "HARNESS_TEST_STORE_ROOT";

fn child(root: &Path, task: &str) -> Command {
    let mut command = Command::new(std::env::current_exe().unwrap());
    command
        .args(["--exact", "store::tests::races::work_of_a_child"])
        .env(TASK, task)
        .env(ROOT, root)
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    command
}

/// The body of each child. In a normal test run there is no task.
#[test]
fn work_of_a_child() {
    let (Ok(task), Some(root)) = (std::env::var(TASK), std::env::var_os(ROOT)) else {
        return;
    };
    let root = Path::new(&root);
    match &*task {
        "run" => assert_eq!(run(root), 10),
        "clear" => open(root).clear(Kind::Commits),
        seed => work_without_end(root, Random::new(seed.parse().unwrap())),
    }
}

fn work_without_end(root: &Path, mut random: Random) {
    loop {
        // A small store must drop tables all the time.
        let max_bytes = [20_000, 256 << 20][random.below(2) as usize];
        let store = Store::open(root, StoreMode::On { max_bytes });
        let rows = store.rows(Kind::Commits, &context());
        assert_right(&rows);
        for _ in 0..random.below(4) {
            let start = random.below(500);
            store.add(&rows, &made(start..start + random.below(30)));
        }
        if random.below(40) == 0 {
            store.clear(Kind::Commits);
        }
        let notes = store.finish().notes;
        assert!(!notes.iter().any(|note| note.contains("two values")));
    }
}

/// Starts a child that stops at step `at`, kills it there and returns true. False when it came
/// to its end first.
fn kill_at(root: &Path, task: &str, at: usize) -> bool {
    let marker = root.join("stopped");
    drop(fs::remove_file(&marker));
    let mut command = child(root, task);
    command.env(STOP_AT, at.to_string()).env(STOPPED, &marker);
    let mut process = command.spawn().unwrap();
    let start = Instant::now();
    loop {
        if marker.exists() {
            process.kill().unwrap();
            process.wait().unwrap();
            return true;
        }
        if let Some(status) = process.try_wait().unwrap() {
            assert!(status.success(), "step {at}");
            return false;
        }
        assert!(start.elapsed() < Duration::from_secs(30), "step {at}");
        std::thread::sleep(Duration::from_millis(1));
    }
}

#[test]
fn a_kill_at_any_step_loses_nothing() {
    let fixture = Fixture::new("store_kill_at_any_step");
    each_step(fixture.root(), &|root, at| {
        prepare(root);
        let killed = kill_at(root, "run", at);
        assert_kept(root, 0, &format!("killed at {at}"));
        killed
    });
}

#[test]
fn a_kill_while_a_kind_is_emptied_leaves_it_full_or_empty() {
    let fixture = Fixture::new("store_kill_while_emptied");
    let root = fixture.root();
    for at in 0.. {
        prepare(root);
        let killed = kill_at(root, "clear", at);
        let left = read(root);
        assert_right(&left);
        assert!([0, 8].contains(&left.len()), "{at}: {}", left.len());
        add(root, &made(0..12));
        assert_eq!(read(root).len(), 12, "{at}");
        if !killed {
            break;
        }
    }
}

/// Changes a byte in one of the tables, as a bad disk does.
fn damage(root: &Path, random: &mut Random) -> bool {
    let tables = files(root, "tab");
    let Some(table) = random.pick(&tables) else {
        return false;
    };
    let Ok(mut bytes) = fs::read(table) else {
        return false;
    };
    let at = random.below(u32::try_from(bytes.len()).unwrap()) as usize;
    bytes[at] ^= 1;
    fs::write(table, bytes).is_ok()
}

#[test]
fn eight_processes_that_are_killed_never_make_a_wrong_row() {
    let fixture = Fixture::new("store_eight_processes");
    let root = fixture.root();
    let rounds = rounds(20);
    let mut random = Random::new(rounds);
    let mut seen = 0;
    for round in 0..rounds {
        let start = |number: u64| child(root, &(round * 8 + number).to_string()).spawn();
        let mut all: Vec<Child> = (0..8).map(|number| start(number).unwrap()).collect();
        let until = Instant::now() + Duration::from_millis(30 + u64::from(random.below(90)));
        while Instant::now() < until {
            let rows = read(root);
            assert_right(&rows);
            seen += rows.len();
            if random.below(8) == 0 {
                damage(root, &mut random);
            }
        }
        for process in &mut all {
            let early = process.try_wait().unwrap();
            process.kill().unwrap();
            process.wait().unwrap();
            assert_eq!(early, None, "a child found a wrong row in round {round}");
        }
    }
    assert!(seen > 0, "no row was ever read");
    // The leftovers do not stop a later run.
    open(root).clear(Kind::Commits);
    add(root, &made(0..7));
    assert_eq!(read(root).len(), 7);
}
