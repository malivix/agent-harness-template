//! How often the program logs, including zero and excluding ordinary output.
use crate::engine::answer::{BaseValue, Bound, Outcome, Reason};
use crate::measures::Crossing;
use crate::measures::shape::tests::judged;
use std::fmt::Write;

const ROW: &str = "log-density";

fn expect(files: &[(&str, &str)], calls: u32, lines: u32) {
    let report = judged(ROW, files, Some(&[]));
    let Outcome::Found { rows, open, .. } = report.outcome else {
        panic!("{report:?}")
    };
    assert!(open.is_empty(), "{open:?}");
    let hit = &rows
        .iter()
        .find(|f| f.0.place.path.as_deref() == Some(std::path::Path::new(files[0].0)))
        .unwrap()
        .0;
    assert_eq!(hit.sides.head.bound, Bound::Exact);
    let value = f64::from(calls) * 1000.0 / f64::from(lines);
    assert!(
        (hit.sides.head.amount.as_number().unwrap() - value).abs() < 1e-10,
        "{hit:?}"
    );
    assert!(hit.text.contains(&format!("{calls} log")), "{hit:?}");
}

#[test]
fn rust_counts_macros_but_leaves_cli_output_alone() {
    expect(
        &[(
            "src/main.rs",
            "fn main(){\n    log::info!(\"ready\"); tracing::warn!(\"wait\");\n    println!(\"hello\");\n}\n",
        )],
        2,
        4,
    );
}

#[test]
fn rust_macro_aliases_count() {
    expect(
        &[(
            "src/lib.rs",
            "use tracing::warn as note;\nfn run(){ note!(\"here\"); }",
        )],
        1,
        2,
    );
}

#[test]
fn python_import_aliases_and_named_receivers() {
    expect(
        &[(
            "app.py",
            "import logging as log\nfrom logging import warning as alert\n\n# a comment\nnotice=log.getLogger(__name__)\nnotice.error('e')\nalert('w')\nlog.info('i')\n",
        )],
        3,
        6,
    );
}

#[test]
fn go_uses_the_imported_package_name() {
    expect(
        &[(
            "app.go",
            "package app\nimport trace \"log/slog\"\nfunc ping(){ trace.Info(\"here\") }",
        )],
        1,
        3,
    );
}

#[test]
fn typescript_follows_an_imported_factory() {
    expect(
        &[(
            "app.ts",
            "import pino from 'pino';\nconst audit=pino();\naudit.debug('event');\nconsole.log('output');",
        )],
        1,
        4,
    );
}

#[test]
fn a_function_named_like_a_log_method_has_no_effect() {
    expect(
        &[("app.py", "def info(text): return text\ninfo('hello')\n")],
        0,
        2,
    );
}

#[test]
fn a_local_receiver_hides_an_import() {
    expect(
        &[(
            "app.py",
            "import logging\ndef run(logging):\n    logging.info('help')\n",
        )],
        0,
        3,
    );
}

#[test]
fn a_declared_wrapper_needs_the_right_target() {
    let declaration = "[[log_wrapper]]\npath='app.py'\nfunction='note'";
    expect(
        &[
            ("app.py", "def note(message): pass\nnote('hi')\n"),
            ("harness/declared.toml", declaration),
        ],
        1,
        2,
    );
    expect(
        &[
            ("else.py", "def note(message): pass\nnote('hi')\n"),
            ("harness/declared.toml", declaration),
        ],
        0,
        2,
    );
}

#[test]
fn a_file_with_two_thousand_code_lines_can_have_zero_calls() {
    let mut source = String::new();
    for i in 0..2000 {
        writeln!(source, "value{i} = {i}").unwrap();
    }
    expect(&[("data.py", &source)], 0, 2000);
}

#[test]
fn a_doubtful_logger_does_not_count_as_zero() {
    let report = judged(
        ROW,
        &[(
            "app.py",
            "def run(x):\n    logger=x.lookup()\n    logger.info('hi')\n",
        )],
        Some(&[]),
    );
    assert!(
        matches!(report.outcome,Outcome::Unknown{ref why,..} if why.contains(&Reason::UnclearLink)),
        "{report:?}"
    );
}

#[test]
fn the_old_rate_is_available_even_if_the_code_length_changes() {
    let report = judged(
        ROW,
        &[(
            "app.py",
            "import logging\nlogging.info('hi')\nlogging.error('err')\n",
        )],
        Some(&[("app.py", "import logging\nlogging.info('hi')\n")]),
    );
    let Outcome::Found { rows, .. } = report.outcome else {
        panic!("{report:?}")
    };
    let [BaseValue::Known { value, .. }] = rows[0].0.sides.bases.as_slice() else {
        panic!("{rows:?}")
    };
    assert_eq!(value.amount.as_number(), Some(500.0));
}

#[test]
fn only_a_growing_rate_above_the_rank_of_thirty_files_is_marked() {
    let files = (0..29).map(|i| format!("module{i}.py")).collect::<Vec<_>>();
    for (count, expected) in [(28, Crossing::TooFew), (29, Crossing::Beyond)] {
        let mut old = files[..count]
            .iter()
            .map(|name| (name.as_str(), "print('out')\n"))
            .collect::<Vec<_>>();
        let mut now = old.clone();
        old.push(("main.py", "import logging\n"));
        now.push(("main.py", "import logging\nlogging.info('hi')\n"));
        let report = judged(ROW, &now, Some(&old));
        assert_eq!(report.crossings, [expected], "{report:?}");
    }
}

#[test]
fn an_explicit_console_import_still_writes_command_output() {
    expect(
        &[(
            "cli.ts",
            "import console from 'node:console';\nconsole.log('help');",
        )],
        0,
        2,
    );
}

#[test]
fn severity_methods_are_different_from_regular_console_output() {
    expect(
        &[(
            "view.ts",
            "console.info('here'); console.warn('retry');\nconsole.error('failure'); console.log('output');",
        )],
        3,
        2,
    );
    expect(
        &[(
            "app.ts",
            "import sink from 'node:console';\nsink.info('ready'); sink.log('output');",
        )],
        1,
        2,
    );
    expect(
        &[(
            "app.ts",
            "import { warn as alert, log as write } from 'node:console';\nalert('retry'); write('output');",
        )],
        1,
        2,
    );
}

#[test]
fn a_local_console_is_not_the_builtin_logger() {
    expect(
        &[(
            "view.ts",
            "function show(console: View) { console.info('help'); }",
        )],
        0,
        1,
    );
}
