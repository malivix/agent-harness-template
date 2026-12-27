use std::path::{Path, PathBuf};

use super::*;
use crate::config::gates::{Action, GatesFile};
use crate::config::quality::{QualityFile, QualityRow, Stage};
use crate::config::tools::ToolsFile;
use crate::fixture::Fixture;

fn packs_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../packs")
}

fn pack(name: &str) -> Pack {
    super::super::load(&packs_dir(), name).unwrap()
}

fn root() -> Unit {
    Unit {
        name: "app".to_owned(),
        path: ".".to_owned(),
    }
}

fn unit(name: &str, path: &str) -> Unit {
    Unit {
        name: name.to_owned(),
        path: path.to_owned(),
    }
}

fn rust_core() -> Merged {
    let (rust, core) = (pack("rust"), pack("core"));
    let apps = [
        Application {
            pack: &rust,
            unit: root(),
            new: true,
        },
        Application {
            pack: &core,
            unit: root(),
            new: true,
        },
    ];
    merge_for(&apps, "main", &roundtrip_crate_dir()).unwrap()
}

/// `[harness] crate_dir` of the written-out round-trip project file: `xtask`.
fn roundtrip_crate_dir() -> String {
    let text = include_str!("../../../tests/data/project.roundtrip.toml");
    let project =
        crate::config::project::Project::parse(text, Path::new("harness/project.toml")).unwrap();
    project.harness.crate_dir
}

/// Ruling R-18: the rust `diff-coverage` glob follows `[harness] crate_dir`; with none it is
/// the generic `src/**`.
#[test]
fn diff_coverage_follows_the_crate_dir() {
    let (rust, core) = (pack("rust"), pack("core"));
    let apps = [
        Application {
            pack: &rust,
            unit: root(),
            new: true,
        },
        Application {
            pack: &core,
            unit: root(),
            new: true,
        },
    ];
    let globs = |crate_dir: &str| {
        let merged = merge_for(&apps, "main", crate_dir).unwrap();
        let gates = GatesFile::from_toml(&merged.gates).unwrap();
        let step = gates.full.iter().find(|step| step.id == "diff-coverage");
        step.unwrap().when_changed.clone()
    };
    assert_eq!(globs(""), ["crates/*/src/**", "src/**"]);
    assert_eq!(
        globs("tools/runner/"),
        ["crates/*/src/**", "tools/runner/src/**"]
    );
    assert_eq!(globs("xtask"), ["crates/*/src/**", "xtask/src/**"]);
}

/// The rust pack's commit globs and rule paths reach each workspace member, not only `crates/`.
#[test]
fn rust_globs_reach_each_workspace_member() {
    let seeds = rust_core().seeds;
    let rule = std::fs::read_to_string(packs_dir().join("rust/rules/rust.md")).unwrap();
    let paths: Vec<&str> = rule
        .split("---")
        .nth(1)
        .unwrap()
        .lines()
        .filter_map(|line| line.trim().strip_prefix("- \"")?.strip_suffix('"'))
        .collect();
    let matches = |list: &[&str], path: &str| {
        list.iter()
            .any(|glob| crate::walk::glob_matches(glob, path))
    };
    let globs: Vec<&str> = seeds.code_globs.iter().map(String::as_str).collect();
    for path in [
        "xtask/src/main.rs",
        "bin/tool/src/main.rs",
        "crates/a/src/lib.rs",
    ] {
        assert!(matches(&globs, path), "code_globs {globs:?} miss {path}");
        assert!(matches(&paths, path), "rule paths {paths:?} miss {path}");
    }
    assert!(!matches(&globs, "docs/guide.md"));
    assert!(!matches(&paths, "docs/guide.md"));
}

#[test]
fn rust_and_core_reproduce_the_roundtrip_gates() {
    let roundtrip = GatesFile::from_toml(include_str!(
        "../../../tests/data/roundtrip/harness/gates.toml"
    ))
    .unwrap();
    let merged = GatesFile::from_toml(&rust_core().gates).unwrap();
    for (tier, theirs, ours) in [
        ("fast", &roundtrip.fast, &merged.fast),
        ("full", &roundtrip.full, &merged.full),
        ("scheduled", &roundtrip.scheduled, &merged.scheduled),
    ] {
        // Ruling R-93 retired `fails-first` with the hook that fed it. `test-integrity` moved to
        // the fast tier of the core pack.
        let moved = ["fails-first", "test-integrity"];
        for step in theirs
            .iter()
            .filter(|step| !moved.contains(&step.id.as_str()))
        {
            let found = ours.iter().find(|candidate| candidate.id == step.id);
            assert_eq!(found, Some(step), "{tier} step {}", step.id);
        }
        let extra: Vec<&str> = ours
            .iter()
            .filter(|step| !theirs.iter().any(|known| known.id == step.id))
            .map(|step| step.id.as_str())
            .collect();
        let expected: &[&str] = match tier {
            "fast" => &[
                "generated-drift",
                "duplicates",
                "test-integrity",
                "measures",
            ],
            "scheduled" => &["links-online"],
            _ => &[],
        };
        assert_eq!(extra, expected, "{tier}");
    }
}

#[test]
fn rust_and_core_reproduce_the_roundtrip_quality_rows_and_tools() {
    let roundtrip = QualityFile::from_toml(include_str!(
        "../../../tests/data/roundtrip/harness/quality.toml"
    ))
    .unwrap();
    let merged = QualityFile::from_toml(&rust_core().quality).unwrap();
    // In the rows of the core steps the round-trip project names its runner `xtask` and its nested AGENTS.md
    // files `crate AGENTS.md`; the core pack says `harness` and `nested AGENTS.md`.
    let roundtrip_rows: Vec<_> = roundtrip
        .rows
        .iter()
        .map(|row| {
            let mut row = row.clone();
            if ["commits", "agents-md", "links", "protected-diff"].contains(&row.step.as_str()) {
                row.tool = row.tool.replace("xtask", "harness");
                row.threshold = row.threshold.replace("crate AGENTS.md", "nested AGENTS.md");
            }
            row
        })
        .collect();
    // The path rows have project-specific descriptions. Check their stages below.
    let differs = |row: &QualityRow| {
        row.step == "protected-diff"
            && ["QM-108.unapproved", "QM-108.core", "QM-108.core-local"].contains(&row.qm.as_str())
    };
    for row in roundtrip_rows.iter().filter(|row| {
        !differs(row) && !["fails-first", "test-integrity"].contains(&row.step.as_str())
    }) {
        assert!(merged.rows.contains(row), "{row:?}");
    }
    let local = QualityFile::from_toml(include_str!("../../../../harness/quality.toml")).unwrap();
    for quality in [&merged, &local] {
        for (qm, stage) in [
            ("QM-108", Stage::Gate),
            ("QM-108.core", Stage::Report),
            ("QM-108.unapproved", Stage::Report),
        ] {
            let item = quality.rows.iter().find(|row| row.qm == qm).unwrap();
            assert_eq!(item.stage, stage, "{qm}");
        }
    }
    let extra: Vec<&str> = merged
        .rows
        .iter()
        .filter(|row| !differs(row) && !roundtrip_rows.contains(row))
        .map(|row| row.step.as_str())
        .collect();
    let core = [
        "generated-drift",
        "duplicates",
        "links-online",
        "test-integrity",
        "test-integrity",
    ];
    assert_eq!(extra, core);

    let fixture = Fixture::new("pack_merge_tools");
    fixture.write(
        "harness/tools.toml",
        include_str!("../../../tests/data/roundtrip/harness/tools.toml"),
    );
    let theirs = ToolsFile::load(fixture.root()).unwrap();
    fixture.write("harness/tools.toml", &rust_core().tools);
    let ours = ToolsFile::load(fixture.root()).unwrap();
    // The extra links-online step brings its own pinned tool; every other tool matches the round-trip project.
    let (extra_tools, same): (Vec<_>, Vec<_>) =
        ours.tools().iter().partition(|tool| tool.key == "lychee");
    assert_eq!(extra_tools.len(), 1);
    assert_eq!(same, theirs.tools().iter().collect::<Vec<_>>());
}

#[test]
fn a_test_list_keeps_the_test_lists_step() {
    let (python, core) = (pack("python"), pack("core"));
    let apps = [
        Application {
            pack: &python,
            unit: root(),
            new: true,
        },
        Application {
            pack: &core,
            unit: root(),
            new: true,
        },
    ];
    let merged = merge(&apps, "main").unwrap();
    let gates = GatesFile::from_toml(&merged.gates).unwrap();
    assert!(gates.full.iter().any(|step| step.id == "test-lists"));
    assert_eq!(merged.seeds.test_lists.len(), 1);
    assert!(!rust_core().gates.contains("test-lists"));
}

#[test]
fn a_unit_pack_moves_its_steps_under_the_unit() {
    let (rust, typescript, core) = (pack("rust"), pack("typescript"), pack("core"));
    let apps = [
        Application {
            pack: &rust,
            unit: root(),
            new: true,
        },
        Application {
            pack: &typescript,
            unit: unit("web", "apps/web"),
            new: true,
        },
        Application {
            pack: &core,
            unit: root(),
            new: true,
        },
    ];
    let merged = merge(&apps, "main").unwrap();
    let gates = GatesFile::from_toml(&merged.gates).unwrap();
    let step = gates
        .fast
        .iter()
        .find(|step| step.id == "ts-format-web")
        .unwrap();
    assert_eq!(step.dir.as_deref(), Some("apps/web"));
    assert!(
        step.when_changed
            .iter()
            .all(|glob| glob.starts_with("apps/web/")),
        "{:?}",
        step.when_changed
    );
    let quality = QualityFile::from_toml(&merged.quality).unwrap();
    assert!(quality.rows.iter().any(|row| row.step == "ts-test-web"));
    assert_eq!(merged.seeds.test_lists[0].path, "apps/web");
    assert!(
        merged
            .seeds
            .ci_setup
            .iter()
            .any(|line| line.contains("apps/web")),
        "{:?}",
        merged.seeds.ci_setup
    );
}

#[test]
fn svelte_checks_each_unit_and_keeps_reference_builds() {
    use crate::verify::uses::{Uses, uses};
    let fixture = Fixture::new("svelte_unit");
    let app = Application {
        pack: &pack("typescript"),
        unit: unit("web", "apps/web"),
        new: false,
    };
    let gates = GatesFile::from_toml(&merge(&[app], "main").unwrap().gates).unwrap();
    let active = || {
        gates
            .fast
            .iter()
            .filter(|step| uses(fixture.root(), step) == Uses::Yes)
            .map(|step| step.id.as_str())
            .collect::<Vec<_>>()
    };
    fixture.write("package.json", r#"{"dependencies":{"svelte-check":"4"}}"#);
    fixture.write("apps/web/tsconfig.json", "{}");
    assert_eq!(active(), ["ts-types-web"]);
    for key in ["dependencies", "devDependencies"] {
        let manifest = format!(r#"{{"{key}":{{"svelte-check":"4"}}}}"#);
        fixture.write("apps/web/package.json", &manifest);
        assert_eq!(active(), ["ts-types-web", "ts-svelte-web"]);
    }
    fixture.write(
        "apps/web/tsconfig.json",
        r#"{"references":[{"path":"lib"}]}"#,
    );
    assert_eq!(active(), ["ts-types-build-web", "ts-svelte-web"]);
}

/// The typescript format step checks the unit's code, not every file prettier knows: the
/// markdown and JSON the harness installs are not prettier's style, so `prettier --check .`
/// failed a new folder project on its own AGENTS.md.
#[test]
fn the_typescript_format_step_checks_code_files_only() {
    let (typescript, core) = (pack("typescript"), pack("core"));
    let apps = [
        Application {
            pack: &typescript,
            unit: root(),
            new: true,
        },
        Application {
            pack: &core,
            unit: root(),
            new: true,
        },
    ];
    let merged = merge(&apps, "main").unwrap();
    let gates = GatesFile::from_toml(&merged.gates).unwrap();
    let step = gates
        .fast
        .iter()
        .find(|step| step.id == "ts-format")
        .unwrap();
    let Action::Program { args, .. } = &step.action else {
        panic!("ts-format is a program step");
    };
    let patterns: Vec<&String> = args.iter().filter(|arg| !arg.starts_with("--")).collect();
    assert!(!patterns.is_empty(), "{args:?}");
    let checked = |path: &str| {
        patterns
            .iter()
            .any(|glob| crate::walk::glob_matches(glob, path))
    };
    for code in [
        "src/sum.ts",
        "src/view.tsx",
        "src/double.js",
        "eslint.config.mjs",
    ] {
        assert!(checked(code), "{code} in {args:?}");
    }
    for other in [
        "AGENTS.md",
        "docs/standards/testing.md",
        ".claude/settings.json",
    ] {
        assert!(!checked(other), "{other} in {args:?}");
    }
    assert!(
        args.iter()
            .any(|arg| arg == "--no-error-on-unmatched-pattern"),
        "a unit with no .tsx file still passes: {args:?}"
    );
}

#[test]
fn go_race_checks_each_module_in_full_only() {
    let go = pack("go");
    let applications = ["api", "jobs"].map(|name| Application {
        pack: &go,
        unit: unit(name, &format!("services/{name}")),
        new: true,
    });
    let merged = merge(&applications, "main").unwrap();
    let gates = GatesFile::from_toml(&merged.gates).unwrap();
    let quality = QualityFile::from_toml(&merged.quality).unwrap();
    for name in ["api", "jobs"] {
        let id = format!("go-race-{name}");
        assert!(gates.fast.iter().all(|step| step.id != id));
        let step = gates
            .full
            .iter()
            .find(|step| step.id == id)
            .expect("missing full Go race gate");
        assert_eq!(step.dir, Some(format!("services/{name}")));
        assert_eq!(step.tool.as_deref(), Some("gotestsum"));
        assert!(
            !step.report_only
                && !step.defer_to_ci
                && step.when_changed.is_empty()
                && step.uses.is_empty()
        );
        assert_eq!(step.parse.parser.as_deref(), Some("junit"));
        assert_eq!(step.parse.measure.as_deref(), Some("QM-38"));
        assert!(step.parse.report.is_none());
        let Action::Program { program, args } = &step.action else {
            panic!("go-race needs a program");
        };
        assert_eq!(program, "gotestsum");
        assert_eq!(
            args,
            &[
                "--format",
                "standard-verbose",
                "--junitfile",
                "{junit}",
                "--",
                "-race",
                "-count=1",
                "./..."
            ]
        );
        assert!(
            quality
                .rows
                .iter()
                .any(|row| row.step == id && row.qm == "QM-38" && row.stage == Stage::Gate)
        );
    }
}

#[test]
fn go_and_python_units_merge_with_core() {
    let (go, python, core) = (pack("go"), pack("python"), pack("core"));
    let apps = [
        Application {
            pack: &go,
            unit: unit("api", "services/api"),
            new: true,
        },
        Application {
            pack: &python,
            unit: unit("ml", "services/ml"),
            new: true,
        },
        Application {
            pack: &core,
            unit: root(),
            new: true,
        },
    ];
    let merged = merge(&apps, "trunk").unwrap();
    let gates = GatesFile::from_toml(&merged.gates).unwrap();
    assert_eq!(gates.default_branch, "trunk");
    for id in ["go-test-api", "py-test-ml", "commits"] {
        assert!(gates.fast.iter().any(|step| step.id == id), "{id}");
    }
    assert_eq!(merged.seeds.test_lists.len(), 2);
}

/// R-336: in every language pack the format step, and only it, runs in the pre-commit hook
/// (`verify --pre-commit`), and the merged `harness/gates.toml` keeps the key.
#[test]
fn only_the_format_step_of_each_pack_runs_before_a_commit() {
    for (name, format) in [
        ("rust", "fmt"),
        ("python", "py-format"),
        ("go", "go-format"),
        ("typescript", "ts-format"),
    ] {
        let language = pack(name);
        let apps = [Application {
            pack: &language,
            unit: root(),
            new: true,
        }];
        let merged = merge(&apps, "main").unwrap();
        let gates = GatesFile::from_toml(&merged.gates).unwrap();
        let marked: Vec<&str> = [&gates.fast, &gates.full, &gates.scheduled]
            .into_iter()
            .flatten()
            .filter(|step| step.pre_commit == crate::config::gates::PreCommit::Run)
            .map(|step| step.id.as_str())
            .collect();
        assert_eq!(marked, [format], "{name}");
    }
}

#[test]
fn two_different_steps_with_one_id_are_a_config_error() {
    let mut first = pack("core");
    let mut second = first.clone();
    first.meta.name = "a".to_owned();
    second.meta.name = "b".to_owned();
    if let Some(step) = second.gates.fast.first_mut() {
        step.insert("timeout_s".to_owned(), toml::Value::Integer(7));
    }
    let apps = [
        Application {
            pack: &first,
            unit: root(),
            new: true,
        },
        Application {
            pack: &second,
            unit: root(),
            new: true,
        },
    ];
    let error = merge(&apps, "main").unwrap_err();
    assert!(error.to_string().contains("different"), "{error}");
}

/// Code that was there before the harness keeps a step conditional on the project's own
/// settings; a new unit starts with every strict step.
#[test]
fn a_new_unit_gets_the_strict_steps_at_once() {
    let python = pack("python");
    let uses = |new: bool| {
        let apps = [Application {
            pack: &python,
            unit: root(),
            new,
        }];
        let gates = GatesFile::from_toml(&merge(&apps, "main").unwrap().gates).unwrap();
        let step = gates.fast.into_iter().find(|step| step.id == "py-types");
        step.unwrap().uses
    };
    assert_eq!(uses(true), Vec::<String>::new());
    let existing = uses(false);
    assert!(existing.contains(&"pyproject.toml#tool.mypy".to_owned()));
    assert!(!existing.contains(&"new".to_owned()), "{existing:?}");
}

/// Ruling R-15: each program a python, typescript or go step calls has a pin in the merged
/// `tools.toml`, with an install kind, unless the project pins it itself: a part of the
/// language toolchain (`go.mod`, `engines`), or a tool that must see the project's own
/// dependencies, which its lockfile pins (ruling R-97).
#[test]
fn every_language_step_tool_is_pinned() {
    const PROJECT_OWN: &[&str] = &[
        "go",
        "gofmt",
        "npm",
        "pnpm",
        "prettier",
        "eslint",
        "tsc",
        "svelte-check",
        "pytest",
        "mypy",
    ];
    for name in ["python", "typescript", "go"] {
        let (language, core) = (pack(name), pack("core"));
        let apps = [
            Application {
                pack: &language,
                unit: root(),
                new: true,
            },
            Application {
                pack: &core,
                unit: root(),
                new: true,
            },
        ];
        let merged = merge(&apps, "main").unwrap();
        let gates = GatesFile::from_toml(&merged.gates).unwrap();
        let fixture = Fixture::new(&format!("pack_tools_pinned_{name}"));
        fixture.write("harness/tools.toml", &merged.tools);
        let tools = ToolsFile::load(fixture.root()).unwrap();
        let steps = gates.fast.iter().chain(&gates.full);
        for step in steps {
            let crate::config::gates::Action::Program { program, .. } = &step.action else {
                continue;
            };
            if PROJECT_OWN.contains(&program.as_str()) {
                assert_eq!(step.tool, None, "{name}: {}", step.id);
                continue;
            }
            let key = step.tool.as_deref();
            assert_eq!(key, Some(program.as_str()), "{name}: step {}", step.id);
            let tool = tools
                .tool(program)
                .unwrap_or_else(|| panic!("{name}: no pin {program}"));
            assert_ne!(
                tool.install,
                crate::config::tools::Install::Cargo,
                "{name}: {program} needs a non-cargo install kind"
            );
        }
    }
}

/// The rust pack on a crate below the root runs there, on that crate's whole workspace.
#[test]
fn a_crate_in_a_subfolder_runs_its_own_cargo() {
    let (rust, core) = (pack("rust"), pack("core"));
    let unit = Unit {
        name: "api".to_owned(),
        path: "services/api".to_owned(),
    };
    let apps = [
        Application {
            pack: &rust,
            unit,
            new: false,
        },
        Application {
            pack: &core,
            unit: root(),
            new: false,
        },
    ];
    let merged = merge(&apps, "main").unwrap();
    let gates = GatesFile::from_toml(&merged.gates).unwrap();
    let step = |id: &str| {
        gates
            .fast
            .iter()
            .chain(&gates.full)
            .find(|step| step.id == id)
    };
    let program = |id: &str| {
        let found = step(id).unwrap();
        assert_eq!(found.dir.as_deref(), Some("services/api"), "{id}");
        let crate::config::gates::Action::Program { args, .. } = &found.action else {
            panic!("{id} is a program step");
        };
        (args.join(" "), found.parse.clone())
    };
    let (clippy, clippy_parse) = program("clippy-api");
    assert!(clippy.contains("--workspace"), "{clippy}");
    assert_eq!(clippy_parse.parser_of("clippy-api"), "clippy");
    let (test, parse) = program("test-api");
    assert!(
        test.starts_with("nextest run --config-file ../../.config/nextest.toml"),
        "{test}"
    );
    assert_eq!(
        parse.report.as_deref(),
        Some("services/api/target/nextest/default/junit.xml")
    );
    assert!(step("doctest-api").is_some() && step("unsafe-scope-api").is_some());
    assert!(step("test").is_none());
    assert!(merged.quality.contains("step = \"test-api\""));
}
