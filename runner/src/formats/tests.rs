//! Which reader gets which file.

use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use super::{FormatFile, FormatKind, Formats, SettingText};
use crate::engine::Work;
use crate::engine::answer::{Gap, Reason};
use crate::engine::facts::FactSet;

#[test]
fn the_name_decides_the_reader() {
    for (path, kind) in [
        ("a/Cargo.toml", Some(FormatKind::Manifest)),
        ("package.json", Some(FormatKind::Manifest)),
        ("Cargo.lock", Some(FormatKind::Lock)),
        ("web/pnpm-lock.yaml", Some(FormatKind::Lock)),
        ("tsconfig.json", Some(FormatKind::Setting)),
        (".env.example", Some(FormatKind::Setting)),
        ("docs/guide.md", Some(FormatKind::Document)),
        ("notes.txt", Some(FormatKind::Document)),
        ("requirements.txt", Some(FormatKind::Manifest)),
        ("api/requirements-dev.in", Some(FormatKind::Manifest)),
        ("requirements/base.txt", Some(FormatKind::Manifest)),
        ("setup.py", Some(FormatKind::Manifest)),
        ("Pipfile", Some(FormatKind::Manifest)),
        ("environment.yml", Some(FormatKind::Manifest)),
        ("CMakeLists.txt", None),
        (".github/workflows/ci.yml", Some(FormatKind::Yaml)),
        ("db/001.sql", Some(FormatKind::Sql)),
        ("api/openapi.yaml", Some(FormatKind::Contract)),
        ("api/shop.proto", Some(FormatKind::Contract)),
        ("api/swagger.json", Some(FormatKind::Contract)),
        ("events/order.schema.json", Some(FormatKind::Contract)),
        ("events/order.avsc", Some(FormatKind::Contract)),
        ("infra/main.tf", Some(FormatKind::Hcl)),
        ("web/app.css", Some(FormatKind::Style)),
        ("src/main.rs", None),
        ("logo.png", None),
    ] {
        assert_eq!(FormatKind::of(Path::new(path)), kind, "{path}");
    }
}

#[test]
fn a_file_without_a_reader_is_a_gap() {
    let path: Arc<Path> = Arc::from(Path::new("yarn.lock"));
    let work = Work::new(1_000, None, FactSet::ALL);
    let mut formats = Formats::default();
    formats.read(
        &FormatFile {
            path: &path,
            text: "# yarn lockfile v1",
        },
        &work,
    );
    assert_eq!(formats.gaps, [Gap::file(&path, Reason::NotBuilt)]);
    assert_eq!(formats.manifests, []);
}

#[test]
fn the_text_of_a_setting_is_never_printed() {
    let text = SettingText::new("hunter2");
    assert!(!format!("{text:?}").contains("hunter2"));
    assert_eq!(text.reveal(), "hunter2");
}

/// What a file gives with as much work as a side of its size may take.
fn reason(path: &str, text: &str) -> Option<Reason> {
    let path = Arc::from(Path::new(path));
    let work = Work::new(text.len() as u64 * 40, None, FactSet::ALL);
    let mut formats = Formats::default();
    let file = FormatFile { path: &path, text };
    formats.read(&file, &work);
    formats.gaps.first().map(|gap| gap.reason)
}

/// Fails when a text takes more than four times as long as its eight parts read one by one: a
/// reader that looks again at all that it has read takes eight times. Both sides run for about the
/// same time, so a busy machine slows both, and the least of several times counts.
pub(super) fn assert_linear<T>(name: &str, make: impl Fn(u32) -> T, run: impl Fn(&T)) {
    let (part, whole) = (make(1), make(8));
    let time = |input: &T, count: u32| {
        let start = Instant::now();
        (0..count).for_each(|_| run(input));
        start.elapsed()
    };
    let mut parts = Duration::MAX;
    let mut all = Duration::MAX;
    for _ in 0..20 {
        parts = parts.min(time(&part, 8));
        all = all.min(time(&whole, 1));
        if all < parts * 4 {
            return;
        }
    }
    panic!("{name}: {all:?} for the whole, {parts:?} for its parts");
}

/// One text for each place that once looked again at all that it had read.
#[test]
fn what_was_read_is_not_read_again_for_each_line() {
    let names = ["a.md", "b.md", "a.ini", "pnpm-lock.yaml", "Cargo.toml"];
    for (at, path) in names.into_iter().enumerate() {
        assert_linear(
            path,
            |size| long_texts(size).swap_remove(at),
            |text| assert_eq!(reason(path, text), None, "{path}"),
        );
    }
}

fn long_texts(size: u32) -> Vec<String> {
    let all = |count: u32, part: &dyn Fn(u32) -> String| {
        (0..count).map(part).collect::<Vec<_>>().concat()
    };
    let locked = all(1_250 * size, &|at| format!("  b{at}@1: {{}}\n"));
    let peers = all(1_250 * size, &|at| {
        format!("  a@1(c{at}): {{dependencies: {{b{at}: '1'}}}}\n")
    });
    let needs = all(3_750 * size, &|at| format!("b{at} = '1'\n"));
    let patches = all(3_750 * size, &|at| format!("c{at} = {{path = 'c'}}\n"));
    let size = size as usize;
    vec![
        "[a]\n".repeat(6_250 * size),
        "[a note] some words here\n".repeat(2_500 * size),
        format!("a = 1\n{}", " b\n".repeat(37_500 * size)),
        format!("lockfileVersion: '9.0'\npackages:\n  a@1: {{}}\n{locked}snapshots:\n{peers}"),
        format!("[package]\nname = 'a'\n[dependencies]\n{needs}[patch.crates-io]\n{patches}"),
    ]
}

/// Names that are written again for each row take the square of the text, so they draw work.
#[test]
fn a_long_name_that_many_rows_repeat_ends_the_work() {
    let long = "a".repeat(20_000);
    let rows = |row: &str| row.repeat(20_000);
    let answers: Vec<String> = (0..20_000)
        .map(|at| format!("  /a{at}: {{get: {{responses: {{'200': {{$ref: '#/components/responses/A'}}}}}}}}\n"))
        .collect();
    let answers = answers.concat();
    let shared = "openapi: 3.0.0\ncomponents: {responses: {A: {content: {j: {schema:";
    for (path, text) in [
        ("a.graphql", format!("type {long} {{\n{}}}", rows("b: I\n"))),
        (
            "a.proto",
            format!("package {long};\n{}", rows("enum A{}\n")),
        ),
        (
            "b.proto",
            format!("message M {{ oneof {long} {{\n{}}} }}", rows("I b=1;\n")),
        ),
        (
            "c.proto",
            format!("service {long} {{\n{}}}", rows("rpc A(B) returns (C);\n")),
        ),
        (
            "openapi.yaml",
            format!("{shared} {{pattern: '{long}'}}}}}}}}}}}}\npaths:\n{answers}"),
        ),
        ("a.md", "[](".repeat(100_000)),
    ] {
        assert_eq!(reason(path, &text), Some(Reason::WorkLimit), "{path}");
    }
    let sections = format!("[{long}]\n{}", rows("b=1\n"));
    assert_eq!(reason("a.ini", &sections), Some(Reason::OutOfFuel));
}
