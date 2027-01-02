use crate::engine::answer::{Newness, Outcome};
use crate::measures::shape::tests::judged;

#[test]
fn ask_only_about_new_direct_delegations_and_limit_the_review() {
    use std::fmt::Write;
    let old = "def calc(x): return x+1\ndef existing(x): return calc(x)\n";
    let mut now = format!("{old}def transform(x): return calc(x)+1\n");
    for name in ["second", "first", "third", "fourth"] {
        writeln!(now, "def {name}(x): return calc(x)").unwrap();
    }
    let out = judged(
        "design-questions",
        &[("app.py", &now)],
        Some(&[("app.py", old)]),
    )
    .outcome;
    let Outcome::Found { rows, .. } = out else {
        panic!("{out:?}");
    };
    let mut names = Vec::new();
    for (hit, age) in &rows {
        assert_eq!(*age, Newness::New);
        assert!(
            hit.text.contains("calc") && hit.text.contains('?'),
            "{hit:?}"
        );
        names.push(hit.place.name.as_deref().unwrap());
    }
    assert_eq!(
        rows.iter()
            .map(|(hit, _)| hit.question.as_ref().unwrap().remaining)
            .sum::<usize>(),
        1
    );
    names.sort_unstable();
    assert_eq!(names, ["first", "second", "third"]);
}

fn question(tree: &str, answers: &str) -> crate::engine::answer::ReviewQuestion {
    use crate::measures::{Catalog, UNITS};
    use crate::parsers::facts::{Beside, RowCases};
    use std::path::Path;
    let text = format!(
        r#"[any.fault]
files={{"app.py"="def calc(x): return x+1\ndef wrap(x): return calc(x)\n"}}
base={{"app.py"="def calc(x): return x+1\n"}}
states=[["HEAD","aa"]]
[any.fault.work]
repo="demo"
[any.fault.work.review]
tree="{tree}"
answers=[{answers}]
"#
    );
    let mut cases = RowCases::read(&text, Path::new("cases.toml")).unwrap();
    let case = cases.remove("any").unwrap().fault.unwrap();
    let catalog = Catalog::load().unwrap();
    let row = catalog.find("design-questions").unwrap();
    let entry = UNITS
        .iter()
        .find(|entry| entry.unit.name() == row.unit)
        .unwrap();
    let result = case.judge(row, entry.unit, Beside::NOTHING).unwrap();
    let Outcome::Found { rows, .. } = result.outcome else {
        panic!("missing design question");
    };
    assert_eq!(rows.len(), 1);
    rows[0].0.question.as_deref().unwrap().clone()
}

#[test]
fn an_answer_needs_a_current_tree_a_reviewer_and_a_real_line() {
    let open = question("aa", "");
    assert_eq!(open.status, "Open");
    let key = open.key.as_str();
    let answer = format!(r#"["{key}","reviewer",false,"app.py",1]"#);
    let yes = answer.replace("false", "true");
    assert_eq!(question("aa", &answer).status, "No (app.py:1)");
    assert_eq!(question("aa", &yes).status, "Yes (app.py:1)");
    assert_eq!(question("bb", &yes), open);
    for bad in [
        format!("{answer},{yes}"),
        yes.replace("reviewer", "author"),
        yes.replace(key, "other"),
        yes.replace("app.py", "outside.py"),
        yes.replace("1]", "3]"),
        yes.replace("1]", "0]"),
    ] {
        assert_eq!(question("aa", &bad), open);
    }
}
