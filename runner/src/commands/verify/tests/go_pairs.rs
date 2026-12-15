//! Exercise two pinned reporters with separate logs, reports and deadlines.

use super::*;
use crate::commands::verify::go_pairs::{Pair, pair};
use std::fmt::Write;
use std::os::unix::fs::PermissionsExt;

const GATE: &str = r#"
[[full]]
id = "go-race-NAME"
dir = "services/NAME"
program = "gotestsum"
tool = "gotestsum"
args = ["--format", "dots", "--junitfile", "{junit}", "--", "-race", "-count=1", "./..."]
parser = "junit"
measure = "QM-38"
timeout_s = 5
"#;

fn pair_fixture(name: &str, script: &str) -> Fixture {
    let gates = [
        GATES.to_owned(),
        GATE.replace("NAME", "api"),
        GATE.replace("NAME", "jobs"),
    ]
    .concat();
    let fixture = repository(name, &gates);
    let mut quality = String::from("version = 1\n");
    for unit in ["api", "jobs"] {
        write!(
            quality,
            "[[row]]\nqm='QM-38'\nstep='go-race-{unit}'\ntier='full'\nmode='gate'\n\
            stage='gate'\nthreshold='0'\ndirection='down'\ntool='gotestsum'\n"
        )
        .unwrap();
    }
    fixture.write("harness/quality.toml", &quality);
    fixture.write(
        "harness/tools.toml",
        "[tool.gotestsum]\nversion='1.13.0'\nsource='https://example.test'\n",
    );
    fixture.write("services/api/go.mod", "module example.test/api\n");
    let made = std::process::Command::new("mkfifo")
        .arg(fixture.root().join("services/api/rendezvous"))
        .arg(fixture.root().join("services/api/stall"))
        .status()
        .unwrap();
    assert!(made.success(), "{made}");
    fixture.write("services/jobs/go.mod", "module example.test/jobs\n");
    let path = crate::config::tools::binary_path(fixture.root(), "gotestsum");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let command = format!(
        "#!/bin/sh\nset -eu\nif [ \"$1\" = --version ]; then echo 'gotestsum 1.13.0'; exit 0; fi\n{script}\n"
    );
    std::fs::write(&path, command).unwrap();
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
    fixture
}

fn verify_pair(fixture: &Fixture, setting: &str) -> Report {
    let options = parse_options(&args(&[
        "full",
        "--step",
        "go-race-api",
        "--step",
        "go-race-jobs",
    ]))
    .unwrap();
    let environment = vars(&[
        ("PATH", "/usr/bin:/bin"),
        ("HARNESS_GO_RACE_PAIRS", setting),
    ]);
    run_in(fixture.root(), &options, &environment, Instant::now()).unwrap()
}

#[test]
fn paired_go_races_overlap_and_report_both_results_in_order() {
    // The pipe needs both processes at once. The step deadline bounds the wait.
    let fixture = pair_fixture(
        "pair_overlap",
        r#"
if [ "$PWD" = "${PWD%/jobs}" ]; then
    read -r message < rendezvous
    test "$message" = ready
    echo "$message" > result
    echo '<testsuite tests="1"><testcase name="clean"/></testsuite>' > "$4"
else
    echo ready > ../api/rendezvous
    echo sent > result
    echo '<testsuite tests="1" failures="1"><testcase name="TestCounter"><failure>race</failure></testcase></testsuite>' > "$4"
    exit 1
fi
"#,
    );
    let report = verify_pair(&fixture, "1");
    assert_eq!(report.code, ExitCode::Failed, "{:?}", report.lines);
    for unit in ["api", "jobs"] {
        assert!(
            fixture
                .root()
                .join(format!("services/{unit}/result"))
                .exists(),
            "{unit} missed its peer: {:?}",
            report.lines
        );
    }
    let runs = std::fs::read_dir(fixture.root().join(".artifacts/verify")).unwrap();
    let attempts: Vec<_> = runs.map(|entry| entry.unwrap().path()).collect();
    assert_eq!(attempts.len(), 1);
    let record = GateRecord::read(&attempts[0]).unwrap().unwrap();
    let rows = record.lines.join("\n");
    assert!(rows.contains("TestCounter"), "{rows}");
    assert!(
        rows.contains("1 passed, 1 failed, 0 unknown, 0 deferred, 0 skipped."),
        "{rows}"
    );
    assert!(
        rows.find("PASS      go-race-api").unwrap() < rows.find("FAIL      go-race-jobs").unwrap()
    );
}

#[test]
fn paired_go_races_keep_the_other_result_after_timeout() {
    let fixture = pair_fixture(
        "pair_timeout",
        r#"
case "$PWD" in
    */api) read -r message < rendezvous; read -r next < stall ;;
    */jobs) echo ready > ../api/rendezvous; echo '<testsuite tests="1"><testcase name="clean"/></testsuite>' > "$4" ;;
esac
"#,
    );
    let path = fixture.root().join("harness/gates.toml");
    let gates = std::fs::read_to_string(&path).unwrap();
    std::fs::write(path, gates.replacen("timeout_s = 5", "timeout_s = 1", 1)).unwrap();
    let report = verify_pair(&fixture, "1");
    assert_eq!(report.code, ExitCode::Failed, "{:?}", report.lines);
    let text = report.lines.join("\n");
    assert!(text.contains("go-race-api: timeout after 1 s"), "{text}");
    assert!(
        text.contains("1 passed, 1 failed, 0 unknown, 0 deferred, 0 skipped."),
        "{text}"
    );
}

fn generated_modules() -> Vec<PlannedStep> {
    use crate::pack::merge::{Application, merge};
    use crate::pack::render::Unit;
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../packs");
    let go = crate::pack::load(&folder, "go").unwrap();
    let applications = ["api", "jobs"].map(|name| Application {
        pack: &go,
        unit: Unit {
            name: name.to_owned(),
            path: format!("services/{name}"),
        },
        new: true,
    });
    let merged = merge(&applications, "main").unwrap();
    GatesFile::from_toml(&merged.gates)
        .unwrap()
        .full
        .into_iter()
        .map(|step| PlannedStep {
            step,
            verdict: Verdict::Run,
            gate_diff: false,
        })
        .collect()
}

#[test]
fn paired_go_races_require_independent_modules_and_matching_steps() {
    let fixture = Fixture::new("go_pair_plan");
    let root = fixture.root();
    for folder in ["services/api", "services/jobs", "services/api/nested"] {
        fixture.write(&format!("{folder}/go.mod"), "module sample\n");
    }
    let modules = generated_modules();
    let plan = &modules[1..5];
    let context = context(root);
    let quality = QualityFile::from_toml("version = 1\n").unwrap();
    let run = input(root, plan, &context, &quality, &[]);
    let mut steps = per_unit::split(&run);
    assert_eq!(pair(root, &steps), Some(Pair { split: 2, end: 4 }));
    steps[1].planned.verdict = Verdict::Defer;
    steps[2].planned.verdict = Verdict::Skip("no changes".to_owned());
    assert_eq!(pair(root, &steps), Some(Pair { split: 2, end: 4 }));
    steps[2].planned.step.id = "prepare-other".to_owned();
    assert_eq!(pair(root, &steps), None);
    steps.retain(|entry| entry.planned.step.id.starts_with("go-race-"));
    assert_eq!(pair(root, &steps), Some(Pair { split: 1, end: 2 }));
    for folder in ["services/api", "services/api/nested", "services/absent"] {
        steps[1].planned.step.dir = Some(folder.to_owned());
        assert_eq!(pair(root, &steps), None, "{folder}");
    }
    steps[1].planned.step.dir = Some("services/jobs".to_owned());
    steps[1].planned.step.parse.report = Some("fixed.xml".to_owned());
    assert_eq!(pair(root, &steps), None);
    steps[1].planned.step.parse.report = None;
    steps[1]
        .planned
        .step
        .env
        .insert("GOFLAGS".to_owned(), "-v".to_owned());
    assert_eq!(pair(root, &steps), None);
    steps[1].planned.step.env.clear();
    std::os::unix::fs::symlink("jobs", root.join("services/link")).unwrap();
    steps[1].planned.step.dir = Some("services/link".to_owned());
    assert_eq!(pair(root, &steps), None);
    steps[1].planned.step.dir = Some("services/jobs".to_owned());
    steps[1].planned.verdict = Verdict::Removed;
    assert_eq!(pair(root, &steps), None);
}

#[test]
fn pairing_keeps_the_cargo_lock_lookup_for_the_entire_pass() {
    // The second Cargo command must reuse the base answer even if Git goes offline.
    let fixture = pair_fixture(
        "pair_base_lock",
        r#"
if [ "$PWD" = "${PWD%/jobs}" ]; then mv ../../.git ../../offline; fi
echo '<testsuite tests="1"><testcase name="clean"/></testsuite>' > "$4"
"#,
    );
    let root = fixture.root();
    let probe = crate::config::tools::binary_path(root, "cargo-probe");
    std::fs::write(&probe, "#!/bin/sh\ntest \"$#\" = 0\n").unwrap();
    std::fs::set_permissions(probe, std::fs::Permissions::from_mode(0o755)).unwrap();
    let cargo = |id| {
        let mut step = check_step(id, Verdict::Run);
        step.step.action = Action::Program {
            program: "cargo-probe".to_owned(),
            args: args(&["--locked"]),
        };
        step.step.parse.parser = Some("exit-code".to_owned());
        step.step.parse.measure = Some("QM-38".to_owned());
        step
    };
    let modules = generated_modules();
    let plan = [
        cargo("before"),
        modules[1].clone(),
        modules[4].clone(),
        cargo("after"),
    ];
    let base = git::commit_of(root, "HEAD").unwrap().unwrap();
    let mut context = context(root);
    context.merge_base = Some(&base);
    let quality = QualityFile::load(root).unwrap();
    let environment = vars(&[("PATH", "/usr/bin:/bin")]);
    let mut run = input(root, &plan, &context, &quality, &[]);
    run.parent_env = &environment;
    run.parsers = PARSERS;
    let records = RecordPaths::new(root, context.project);
    let result =
        crate::commands::verify::go_pairs::run(&run, &records, &per_unit::split(&run)).unwrap();
    assert!(root.join("offline").is_dir());
    let kinds: Vec<_> = result.rows.iter().map(|row| row.kind).collect();
    assert_eq!(kinds, [RowKind::Pass; 4]);
}
