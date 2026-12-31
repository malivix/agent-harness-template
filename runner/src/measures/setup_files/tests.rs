//! CI practices are counted once per kind, even when jobs repeat them.
use crate::engine::answer::Outcome;
use crate::measures::shape::tests::judged;

const WORKFLOW: &str = ".github/workflows/check.yml";
const ROW: &str = "ci-smells";

fn check(text: &str) -> Outcome {
    judged(ROW, &[(WORKFLOW, text)], None).outcome
}

#[test]
fn missing_timeouts_are_one_kind_with_the_first_job_location() {
    let answer = check(
        "jobs:\n  a:\n    runs-on: linux\n    steps: [{run: echo ok}]\n  b:\n    runs-on: mac\n    steps: [{run: pwd}]\n",
    );
    let Outcome::Found { rows, open, .. } = answer else {
        panic!("{answer:?}");
    };
    assert!(open.is_empty(), "{open:?}");
    assert_eq!(rows.len(), 1);
    let hit = &rows[0].0;
    assert_eq!(hit.place.lines.unwrap().first, 2);
    assert!(hit.text.contains("timeout-minutes"), "{hit:?}");
    assert!(hit.text.contains('2'));
}

#[test]
fn three_distinct_kinds_can_stand_together() {
    let answer = check(
        "jobs:\n  build:\n    runs-on: linux\n    steps:\n      - run: cargo test\n        continue-on-error: true\n",
    );
    let Outcome::Found { rows, .. } = answer else {
        panic!("{answer:?}");
    };
    assert_eq!(rows.len(), 3);
    for kind in ["cache", "timeout-minutes", "continue-on-error"] {
        assert!(rows.iter().any(|(hit, _)| hit.text.contains(kind)));
    }
}

#[test]
fn a_reusable_workflow_is_not_a_local_job() {
    let answer = check(
        "jobs:\n  external:\n    uses: ./other.yml\n  test:\n    timeout-minutes: 5\n    steps:\n      - uses: actions/cache@v4\n      - run: pnpm install\n",
    );
    assert!(matches!(answer, Outcome::Clear { .. }), "{answer:?}");
}

#[test]
fn cache_is_per_job_and_setup_actions_can_enable_it() {
    let answer = check(
        "jobs:\n  test:\n    timeout-minutes: 10\n    steps:\n      - uses: actions/setup-node@v4\n        with: {cache: pnpm}\n      - run: pnpm install\n  other:\n    timeout-minutes: 10\n    steps: [{run: go test ./...}]\n",
    );
    let Outcome::Found { rows, .. } = answer else {
        panic!("{answer:?}");
    };
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].0.place.lines.unwrap().first, 8);
}

#[test]
fn report_only_jobs_and_nested_inputs_do_not_hide_build_failures() {
    let answer = check(
        "jobs:\n  report-only:\n    timeout-minutes: 1\n    continue-on-error: true\n    steps: [{run: echo ok}]\n  test:\n    timeout-minutes: 5\n    steps:\n      - uses: org/tool@v1\n        with: {continue-on-error: true}\n",
    );
    assert!(matches!(answer, Outcome::Clear { .. }), "{answer:?}");
}

#[test]
fn an_unreadable_workflow_is_not_a_clean_workflow() {
    assert!(matches!(check("jobs: ["), Outcome::Unknown { .. }));
}

#[test]
fn unrelated_yaml_is_out_of_scope() {
    let answer = judged(ROW, &[("docs/example.yaml", "jobs: {build: {}}")], None);
    assert!(matches!(answer.outcome, Outcome::NotHere));
}

#[test]
fn disabled_jobs_are_not_counted_and_an_anchor_can_supply_a_time_limit() {
    let answer = check(
        "jobs:\n  disabled:\n    if: false\n    steps: [{run: cargo build}]\n  build:\n    timeout-minutes: &limit 10\n    steps: [{run: pwd}]\n  test:\n    timeout-minutes: *limit\n    steps: [{run: pwd}]\n",
    );
    assert!(
        matches!(answer, Outcome::Clear { examined: 2, .. }),
        "{answer:?}"
    );
}

#[test]
fn a_computed_policy_is_open() {
    let answer = check(
        "jobs:\n  matrix:\n    timeout-minutes: 10\n    continue-on-error: ${{ matrix.experimental }}\n    steps: [{run: pwd}]\n",
    );
    assert!(matches!(answer, Outcome::Unknown { .. }), "{answer:?}");
}

mod pins {
    use super::{Outcome, WORKFLOW, judged};
    use crate::engine::answer::{Newness, Reason};
    const ROW: &str = "pinned-actions-images";
    const SHA: &str = "0123456789abcdef0123456789abcdef01234567";
    const DIGEST: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

    fn run(path: &str, head: &str) -> Outcome {
        judged(ROW, &[(path, head)], Some(&[])).outcome
    }
    fn clear(answer: &Outcome) {
        assert!(matches!(answer, Outcome::Clear { .. }), "{answer:?}");
    }
    fn fresh(answer: Outcome, lines: &[u32]) {
        let Outcome::Found { rows, open, .. } = answer else {
            panic!("{answer:?}")
        };
        assert!(open.is_empty(), "{open:?}");
        let mut got = vec![];
        for (hit, age) in rows {
            assert_eq!(age, Newness::New);
            assert!(!hit.text.contains("private-example"));
            got.push(hit.place.lines.unwrap().first);
        }
        got.sort_unstable();
        assert_eq!(got, lines);
    }
    #[test]
    fn actions_reusable_jobs_container_and_service_references() {
        fresh(
            run(
                WORKFLOW,
                "jobs:\n  caller:\n    uses: example/private-example/.github/workflows/build.yml@main\n  test:\n    container: ubuntu:latest\n    services:\n      db: {image: postgres:17}\n    steps:\n      - uses: org/tool@abc123\n        with: {image: preset, uses: ignored}\n      - uses: docker://name:1\n      - run: echo 'uses:'\n",
            ),
            &[3, 5, 7, 9, 11],
        );
    }
    #[test]
    fn immutable_local_and_composite_references() {
        clear(&run(
            "tools/action.yml",
            &format!(
                "runs:\n  using: composite\n  steps:\n    - uses: actions/checkout@{SHA}\n    - uses: ./local\n    - uses: docker://org/name:1@sha256:{DIGEST}\n"
            ),
        ));
        fresh(
            run(
                "action.yaml",
                "runs:\n  using: composite\n  steps: [{uses: actions/checkout@v4}]",
            ),
            &[3],
        );
    }
    #[test]
    fn docker_stages_are_only_local_after_declaration() {
        fresh(
            run(
                "docker/Dockerfile.dev",
                &format!(
                    "# FROM ignored\nFROM --platform=linux/arm64 toolchain:latest AS build\nfrom build as final\nFROM scratch\nFROM tool:1@sha256:{DIGEST}\nFROM ubuntu@sha256:0123\n"
                ),
            ),
            &[2, 6],
        );
    }
    #[test]
    fn compose_images_and_unrelated_yaml() {
        fresh(
            run(
                "compose.yaml",
                "services:\n  db:\n    image: postgres:17\n    environment: {image: ignore-me}\n",
            ),
            &[3],
        );
        assert!(matches!(
            run("docs/examples.yml", "image: illustration\n"),
            Outcome::NotHere
        ));
    }
    #[test]
    fn an_unknown_reference_or_base_does_not_pass() {
        for answer in [
            run("Containerfile", "FROM ${BASE}\n"),
            run(
                WORKFLOW,
                "jobs:\n  a:\n    container: ${{ matrix.image }}\n",
            ),
            run(WORKFLOW, "jobs: ["),
        ] {
            assert!(matches!(answer, Outcome::Unknown { .. }), "{answer:?}");
        }
        let answer = judged(ROW, &[("Dockerfile", "FROM ubuntu:latest")], None).outcome;
        assert!(
            matches!(&answer,Outcome::Unknown{why,..} if why.contains(&Reason::NoMergeBase)),
            "{answer:?}"
        );
    }
    #[test]
    fn another_copy_is_new_even_when_lines_shift() {
        let answer = judged(
            ROW,
            &[("Dockerfile", "# heading\nFROM test:1\nFROM test:1\n")],
            Some(&[("Dockerfile", "FROM test:1\n")]),
        )
        .outcome;
        assert!(
            matches!(&answer,Outcome::Found{rows,..} if matches!(rows.as_slice(),[(_,Newness::Old),(_,Newness::New)])),
            "{answer:?}"
        );
    }
    #[test]
    fn a_tag_change_needs_a_new_pin() {
        fresh(
            judged(
                ROW,
                &[("Dockerfile", "FROM test:2\n")],
                Some(&[("Dockerfile", "FROM test:1\n")]),
            )
            .outcome,
            &[1],
        );
    }
}

#[test]
fn moved_container_file_keeps_its_previous_reference() {
    let version = "FROM image:1\n";
    let answer = judged(
        "pinned-actions-images",
        &[("build/Dockerfile", version)],
        Some(&[("Dockerfile", version)]),
    )
    .outcome;
    assert!(
        matches!(&answer,Outcome::Found{rows,..} if matches!(rows.as_slice(),[(_,crate::engine::answer::Newness::Old)])),
        "{answer:?}"
    );
}

#[test]
fn report_the_image_line_on_a_continued_from_instruction() {
    let source = "FROM --platform=linux/arm64 \\\n   # image below\n   test:1 \\\n   AS build\n";
    let answer = judged(
        "pinned-actions-images",
        &[("Dockerfile", source)],
        Some(&[]),
    )
    .outcome;
    let Outcome::Found { rows, .. } = answer else {
        panic!("{answer:?}")
    };
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].0.place.lines.unwrap().first, 3);
}

#[test]
fn an_unresolved_image_cannot_hide_a_new_action() {
    use crate::engine::answer::Newness;
    let base = "jobs:\n  test:\n    container: ${{ matrix.image }}\n";
    let head = format!("{base}    steps:\n      - uses: org/tool@v3\n");
    let answer = judged(
        "pinned-actions-images",
        &[(WORKFLOW, &head)],
        Some(&[(WORKFLOW, base)]),
    )
    .outcome;
    let Outcome::Found { rows, open, .. } = answer else {
        panic!("{answer:?}")
    };
    assert_eq!(open.len(), 1);
    assert!(matches!(rows.as_slice(), [(_, Newness::New)]), "{rows:?}");
}

#[test]
fn a_previous_dynamic_image_can_hide_the_same_image() {
    use crate::engine::answer::Newness;
    let answer = judged(
        "pinned-actions-images",
        &[("Dockerfile", "FROM sample:3")],
        Some(&[("Dockerfile", "FROM ${BASE}")]),
    )
    .outcome;
    assert!(
        matches!(&answer,Outcome::Found{rows,..} if matches!(rows.as_slice(),[(_,Newness::NotKnown(_))])),
        "{answer:?}"
    );
}

#[test]
fn a_computed_action_image_is_not_a_local_build_file() {
    let run = |image| {
        let file = format!("runs:\n  using: docker\n  image: {image}\n");
        judged("pinned-actions-images", &[("action.yml", &file)], Some(&[])).outcome
    };
    assert!(matches!(run("Dockerfile"), Outcome::Clear { .. }));
    assert!(matches!(
        run("${{ inputs.image }}"),
        Outcome::Unknown { .. }
    ));
}

#[test]
fn checking_build_files_adds_no_work_to_default_verification() {
    use crate::measures::{Catalog, RunWhen};
    let catalog = Catalog::load().unwrap();
    for name in [ROW, "pinned-actions-images"] {
        let row = catalog.find(name).unwrap();
        assert!(row.is_built());
        assert_eq!(row.text.run, RunWhen::Schedule);
    }
}

#[test]
fn replacing_a_computed_docker_action_with_composite_steps() {
    use crate::engine::answer::Newness;
    let base = "runs:\n  using: docker\n  image: ${{ inputs.image }}\n";
    let head = "runs:\n  using: composite\n  steps: [{uses: org/tool@v3}]\n";
    let answer = judged(
        "pinned-actions-images",
        &[("action.yml", head)],
        Some(&[("action.yml", base)]),
    )
    .outcome;
    assert!(
        matches!(&answer,Outcome::Found{rows,..} if matches!(rows.as_slice(),[(_,Newness::New)])),
        "{answer:?}"
    );
}
