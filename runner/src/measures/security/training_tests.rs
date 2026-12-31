use crate::engine::answer::{Newness, Outcome, Reason};
use crate::measures::Catalog;
use crate::parsers::facts::{Beside, Case};

const ROW: &str = "test-data-leakage";

fn result(path: &str, old: &str, now: &str) -> Outcome {
    let case = Case {
        files: [(path.into(), now.into())].into(),
        base: Some([(path.into(), old.into())].into()),
        ..Case::default()
    };
    let catalog = Catalog::load().unwrap();
    case.judge(catalog.find(ROW).unwrap(), &super::UNIT, Beside::NOTHING)
        .unwrap()
        .outcome
}
fn finding(outcome: &Outcome, line: u32, call: &str) {
    let Outcome::Found { rows, open, .. } = outcome else {
        panic!("{outcome:?}")
    };
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].1, Newness::New);
    assert_eq!(rows[0].0.place.lines.unwrap().first, line);
    assert_eq!(rows[0].0.place.name.as_deref(), Some(call));
    assert!(
        open.iter().any(|g| g.reason == Reason::NoSamples),
        "{open:?}"
    );
}
fn missing_samples(outcome: &Outcome) {
    let Outcome::Unknown { why, .. } = outcome else {
        panic!("{outcome:?}")
    };
    assert_eq!(why, &[Reason::NoSamples]);
}
#[test]
fn report_the_fit_before_the_split_and_keep_the_sample_question_open() {
    let result = result(
        "learn.py",
        "",
        "scaler.fit(X)\ntrain, test = train_test_split(X)\n",
    );
    finding(&result, 1, "fit");
}
#[test]
fn follow_a_fitted_result_and_an_alias_to_the_split() {
    for (name, code) in [
        (
            "fit_transform",
            "def prepare(raw):\n    scaled = scaler.fit_transform(raw)\n    return train_test_split(scaled)\n",
        ),
        (
            "select",
            "def prepare(raw):\n    selector.select(raw)\n    features = raw\n    train_test_split(features)\n",
        ),
        (
            "fit",
            "def prepare(raw):\n    scaler.fit(raw)\n    return train_test_split(labels, raw)\n",
        ),
    ] {
        finding(&result("learn.py", "", code), 2, name);
    }
}
#[test]
fn separate_values_and_eval_only_transforms_do_not_leak() {
    for source in [
        "train, test = train_test_split(X)\nencoder.fit(train)\nencoder.transform(test)\n",
        "model = Pipeline(steps)\ncross_val_score(model, X, y)\n",
        "def prepare(raw):\n    encoder.fit(raw)\n    raw = load_other_data()\n    return train_test_split(raw)\n",
        "scaler.fit(other)\ntrain_test_split(values)\n",
        "def fit_data(data):\n    scaler.fit(data)\ndef evaluate(data):\n    train_test_split(data)\n",
        "scaler.transform(X)\ntrain_test_split(X)\n",
        "scaler.fit(X)\nX = fresh\ntrain_test_split(X)\n",
        "train_test_split(X)\n# model.fit(X)\n",
    ] {
        missing_samples(&result("learn.py", "", source));
    }
}
#[test]
fn a_new_fit_stands_out_beside_an_existing_one() {
    let before = "encode.fit(rows)\ntrain_test_split(rows)\n";
    let after = "encode.fit(rows)\nother.fit(rows)\ntrain_test_split(rows)\n";
    let outcome = result("learn.py", before, after);
    let Outcome::Found { rows, .. } = outcome else {
        panic!("{outcome:?}")
    };
    let added: Vec<_> = rows
        .iter()
        .filter(|(_, new)| *new == Newness::New)
        .map(|(f, _)| f.place.lines.unwrap().first)
        .collect();
    assert_eq!(added, vec![2]);
}
#[test]
fn notebook_checks_follow_executed_code_without_reading_display_text() {
    let old = r#"{"nbformat":4,"cells":[]}"#;
    let now = r#"{"nbformat":4,"cells":[{"cell_type":"markdown","source":"bad.fit(X)"},{"cell_type":"code","execution_count":2,"source":["train_test_split(X)"]},{"cell_type":"code","execution_count":1,"source":"scaler.fit(X)","outputs":[{"text":"other.fit(X)"}]}]}"#;
    let outcome = result("learn.ipynb", old, now);
    let Outcome::Found { rows, .. } = outcome else {
        panic!("{outcome:?}")
    };
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].1, Newness::New);
    let reversed = now
        .replace("count\":2", "count\":0")
        .replace("count\":1", "count\":2")
        .replace("count\":0", "count\":1");
    missing_samples(&result("learn.ipynb", old, &reversed));
    let uncertain = now.replace("count\":1", "count\":null");
    let missing_order = result("learn.ipynb", old, &uncertain);
    assert!(matches!(missing_order,Outcome::Unknown{why,..} if why.contains(&Reason::UnknownForm)));
}
#[test]
fn uncertain_calls_and_branches_cannot_prove_a_fit() {
    for source in [
        "def learn(train_test_split, X):\n    scaler.fit(X)\n    train_test_split(X)\n",
        "def learn(X):\n    scaler.fit(X)\n    if changed:\n        X = load_other()\n    train_test_split(X)\n",
    ] {
        let outcome = result("learn.py", "", source);
        let Outcome::Unknown { why, .. } = outcome else {
            panic!("{outcome:?}")
        };
        assert!(why.contains(&Reason::UnclearLink), "{why:?}");
    }
}

#[test]
fn evaluation_cannot_reach_a_later_fit_through_a_derived_value() {
    let source = "scaled = scaler.fit_transform(raw)\nother.fit(scaled)\ntrain_test_split(raw)\n";
    finding(&result("learn.py", "", source), 1, "fit_transform");
}
#[test]
fn a_new_method_does_not_inherit_the_old_method_comparison() {
    let old = "class A:\n    def run(self, rows):\n        scaler.fit(rows)\n        return train_test_split(rows)\n";
    finding(
        &result("learn.py", old, &old.replace("class A", "class B")),
        3,
        "fit",
    );
}
#[test]
fn reusing_a_fitted_transform_before_a_split_is_visible() {
    let source =
        "scaler.fit(features)\nscaled = scaler.transform(features)\ntrain_test_split(scaled)\n";
    finding(&result("learn.py", "", source), 1, "fit");
}
#[test]
fn splitting_the_result_twice_reports_a_fit_only_once() {
    let source =
        "scaled = scaler.fit_transform(raw)\ntrain_test_split(raw)\ntrain_test_split(scaled)\n";
    finding(&result("learn.py", "", source), 1, "fit_transform");
}
#[test]
fn the_split_argument_must_resolve_to_the_dataset() {
    let source = "train_test_split = custom_split\nscaler.fit(rows)\ntrain_test_split(rows)\n";
    let outcome = result("learn.py", "", source);
    let Outcome::Unknown { why, .. } = outcome else {
        panic!("{outcome:?}")
    };
    assert!(why.contains(&Reason::UnclearLink));
}
#[test]
fn charges_for_training_steps_grow_with_the_script() {
    use std::fmt::Write as _;
    crate::counted::assert_linear(32, |count| {
        let mut code = String::new();
        for n in 0..count {
            writeln!(code, "scaler.fit(sample{n})\ntrain_test_split(sample{n})").unwrap();
        }
        let outcome = result("learn.py", "", &code);
        let Outcome::Found { rows, .. } = outcome else {
            panic!("{outcome:?}")
        };
        assert_eq!(rows.len(), count);
    });
}

#[test]
fn a_gap_in_notebook_history_can_hide_a_reassignment() {
    let old = r#"{"nbformat":4,"cells":[]}"#;
    let now = r#"{"nbformat":4,"cells":[{"cell_type":"code","execution_count":1,"source":"scaler.fit(X)"},{"cell_type":"code","execution_count":3,"source":"train_test_split(X)"}]}"#;
    let outcome = result("learn.ipynb", old, now);
    assert!(matches!(outcome,Outcome::Unknown{why,..} if why.contains(&Reason::UnknownForm)));
}
#[test]
fn keep_current_findings_even_when_the_base_is_unavailable() {
    let catalog = Catalog::load().unwrap();
    for (row, code) in [
        (ROW, "scaler.fit(X)\ntrain_test_split(X)\n"),
        (
            "split-effect",
            "def handle():\n    tx.commit()\n    queue.publish(event)\n",
        ),
    ] {
        let case = Case {
            files: [("app.py".into(), code.into())].into(),
            ..Case::default()
        };
        let outcome = case
            .judge(catalog.find(row).unwrap(), &super::UNIT, Beside::NOTHING)
            .unwrap()
            .outcome;
        let Outcome::Found { rows, .. } = outcome else {
            panic!("{row} {outcome:?}")
        };
        assert_eq!(rows.len(), 1);
        assert!(matches!(rows[0].1, Newness::NotKnown(_)));
    }
}

#[test]
fn local_operations_are_not_assumed_to_have_library_semantics() {
    let py = "def select(x):\n    return x\nselect(rows)\ntrain_test_split(rows)\n";
    let book = r#"{"nbformat":4,"cells":[{"cell_type":"code","execution_count":1,"source":"def train_test_split(x):\n    return x\nscaler.fit(X)\ntrain_test_split(X)"}]}"#;
    for (name, old, now) in [
        ("learn.py", "", py),
        ("learn.ipynb", r#"{"nbformat":4,"cells":[]}"#, book),
    ] {
        let outcome = result(name, old, now);
        let Outcome::Unknown { why, .. } = outcome else {
            panic!("{outcome:?}")
        };
        assert!(why.contains(&Reason::UnclearLink));
    }
}
#[test]
fn assignment_changes_the_target_but_not_its_container() {
    for source in [
        "scaler.fit(X)\n(X, y) = fresh_pair()\ntrain_test_split(X)\n",
        "scaler.fit(X)\nX, y = fresh_pair()\ntrain_test_split(X)\n",
        "scaler.fit(X)\nX: Table = new_data\ntrain_test_split(X)\n",
        "out = (scaler.fit_transform(X), other)[1]\ntrain_test_split(out)\n",
    ] {
        let outcome = result("learn.py", "", source);
        assert!(
            matches!(outcome, Outcome::Unknown { .. }),
            "{source} {outcome:?}"
        );
    }
    let source = "scaler.fit(X)\nX.tag = value\ntrain_test_split(X)\n";
    finding(&result("learn.py", "", source), 1, "fit");
}
#[test]
fn the_first_of_two_identical_fits_matches_the_earlier_change() {
    let before = "scaler.fit(X)\ntrain_test_split(X)\n";
    let after = "scaler.fit(X)\nscaler.fit(X)\ntrain_test_split(X)\n";
    let outcome = result("learn.py", before, after);
    let Outcome::Found { rows, .. } = outcome else {
        panic!("{outcome:?}")
    };
    let added: Vec<_> = rows
        .iter()
        .filter(|(_, new)| *new == Newness::New)
        .map(|(f, _)| f.place.lines.unwrap().first)
        .collect();
    assert_eq!(added, vec![2]);
}

#[test]
fn reset_every_target_in_a_chain_and_follow_a_constructor() {
    missing_samples(&result(
        "learn.py",
        "",
        "scaler.fit(X)\nbackup = X = fresh\ntrain_test_split(X)\n",
    ));
    finding(
        &result(
            "learn.py",
            "",
            "scaled = StandardScaler().fit_transform(X)\ntrain_test_split(scaled)\n",
        ),
        1,
        "fit_transform",
    );
}
#[test]
fn an_uncertain_operation_does_not_hide_an_earlier_fit() {
    let source = "def select(x):\n    return x\nscaler.fit(X)\ntrain_test_split(X)\nselect(y)\n";
    let outcome = result("learn.py", "", source);
    finding(&outcome, 3, "fit");
    let Outcome::Found { open, .. } = outcome else {
        panic!("{outcome:?}")
    };
    assert!(open.iter().any(|g| g.reason == Reason::UnclearLink));
}
#[test]
fn constructor_results_reach_the_split() {
    let source =
        "scaled = prep.StandardScaler(with_mean=True).fit_transform(X)\ntrain_test_split(scaled)\n";
    finding(&result("learn.py", "", source), 1, "fit_transform");
}
