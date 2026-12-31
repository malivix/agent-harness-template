//! Qualified bans are resolved through the imports in the same file.
use crate::engine::answer::{Newness, Outcome, Reason};
use crate::measures::shape::tests::judged;

const ROW: &str = "banned-types-and-calls";
const RULES: &str = "harness/declared.toml";
const CALL: &str = "[[ban]]\npath='os.getcwd'\nkind='call'\n";
const TYPE: &str = "[[ban]]\npath='pathlib.Path'\nkind='type'\n";

fn scan(rule: &str, file: &str, body: &str) -> Outcome {
    let config = (RULES, rule);
    judged(ROW, &[config, (file, body)], Some(&[config])).outcome
}
fn expect(out: Outcome, file: &str, line: u32, kind: &str) {
    let Outcome::Found { rows, open, .. } = out else {
        panic!("{out:?}")
    };
    assert!(open.is_empty(), "{open:?}");
    let hits = rows
        .iter()
        .filter(|(_, n)| *n == Newness::New)
        .map(|(f, _)| f)
        .collect::<Vec<_>>();
    let [hit] = hits.as_slice() else {
        panic!("{rows:?}")
    };
    assert_eq!(hit.place.path.as_deref(), Some(std::path::Path::new(file)));
    assert_eq!(hit.place.lines.unwrap().first, line);
    assert!(hit.text.to_lowercase().contains(kind), "{hit:?}");
}
fn quiet(out: Outcome) {
    if matches!(out, Outcome::Clear { .. }) {
        return;
    }
    let Outcome::Found { rows, open, .. } = out else {
        panic!("{out:?}")
    };
    assert!(
        open.is_empty() && rows.iter().all(|(_, n)| *n == Newness::Old),
        "{rows:?} {open:?}"
    );
}

#[test]
fn python_function_imported_under_an_alias() {
    expect(
        scan(
            CALL,
            "main.py",
            "from os import getcwd as cwd\ndef run(): return cwd()",
        ),
        "main.py",
        2,
        "call",
    );
}
#[test]
fn python_module_alias() {
    expect(
        scan(
            CALL,
            "main.py",
            "import os as system\nhere = system.getcwd()",
        ),
        "main.py",
        2,
        "call",
    );
}
#[test]
fn an_unrelated_project_function_is_allowed() {
    quiet(scan(
        CALL,
        "main.py",
        "def getcwd(): return '.'\nhere=getcwd()",
    ));
}
#[test]
fn a_parameter_hides_the_import_in_its_scope() {
    quiet(scan(
        CALL,
        "main.py",
        "import os\ndef read(os): return os.getcwd()",
    ));
}
#[test]
fn a_string_or_comment_is_not_a_call() {
    quiet(scan(
        CALL,
        "main.py",
        "import os\nexample = 'os.getcwd()'\n# os.getcwd()",
    ));
}
#[test]
fn an_import_alone_is_not_a_call() {
    quiet(scan(CALL, "main.py", "from os import getcwd"));
}
#[test]
fn a_type_annotation_is_a_use_even_without_a_constructor() {
    expect(
        scan(
            TYPE,
            "main.py",
            "from pathlib import Path as File\ndef read(path: File): return str(path)",
        ),
        "main.py",
        2,
        "type",
    );
}
#[test]
fn a_typescript_named_import_can_rename_a_type() {
    let rule = "[[ban]]\npath='library.Client'\nkind='type'";
    expect(
        scan(
            rule,
            "app.ts",
            "import type {Client as Remote} from 'library';\nfunction show(c:Remote){return c;}",
        ),
        "app.ts",
        2,
        "type",
    );
}
#[test]
fn rust_module_separators_are_preserved() {
    let rule = "[[ban]]\npath='std::env::current_dir'\nkind='call'";
    expect(
        scan(
            rule,
            "app.rs",
            "use std::env::current_dir as here;\nfn go(){let _=here();}",
        ),
        "app.rs",
        2,
        "call",
    );
}
#[test]
fn go_renamed_package_syntax() {
    let rule = "[[ban]]\npath='fmt.Sprintf'\nkind='call'";
    expect(
        scan(
            rule,
            "app.go",
            "package app\nimport format \"fmt\"\nfunc msg() string{return format.Sprintf(\"ok\")}",
        ),
        "app.go",
        3,
        "call",
    );
}
#[test]
fn an_old_call_with_a_new_alias_is_still_old() {
    let config = (RULES, CALL);
    let old = [config, ("main.py", "import os\nhere=os.getcwd()")];
    let new = [
        config,
        ("main.py", "from os import getcwd as cwd\nhere=cwd()"),
    ];
    quiet(judged(ROW, &new, Some(&old)).outcome);
}
#[test]
fn duplicate_calls_do_not_share_a_single_old_match() {
    let config = (RULES, CALL);
    let old = [config, ("main.py", "import os\nhere=os.getcwd()")];
    let new = [
        config,
        ("main.py", "import os\nhere=os.getcwd()\nthere=os.getcwd()"),
    ];
    expect(judged(ROW, &new, Some(&old)).outcome, "main.py", 3, "call");
}
#[test]
fn removing_the_rule_cannot_hide_a_new_call() {
    let old = [(RULES, CALL)];
    let new = [("main.py", "import os\nhere=os.getcwd()")];
    expect(judged(ROW, &new, Some(&old)).outcome, "main.py", 2, "call");
}
#[test]
fn a_new_ban_that_names_nothing_points_to_the_header() {
    let file = ("main.py", "def done(): return True");
    let new = [
        file,
        (
            RULES,
            "# unknown path\n\n[[ban]]\npath='missing.mod.member'\nkind='type'",
        ),
    ];
    expect(
        judged(ROW, &new, Some(&[file])).outcome,
        RULES,
        3,
        "unknown",
    );
}
#[test]
fn absent_rules_do_not_claim_success() {
    let out = judged(
        ROW,
        &[("main.py", "import os\nhere=os.getcwd()")],
        Some(&[]),
    )
    .outcome;
    assert!(
        matches!(out,Outcome::Unknown{ref why,..} if why.contains(&Reason::NothingDeclared)),
        "{out:?}"
    );
}
#[test]
fn missing_history_is_distinct_from_having_no_bans() {
    let out = judged(
        ROW,
        &[(RULES, CALL), ("main.py", "import os\nhere=os.getcwd()")],
        None,
    )
    .outcome;
    assert!(
        matches!(out,Outcome::Unknown{ref why,..} if why.contains(&Reason::NoMergeBase)),
        "{out:?}"
    );
}
#[test]
fn an_explicit_rust_path_does_not_need_a_use_statement() {
    let rule = "[[ban]]\npath='std::env::current_dir'\nkind='call'";
    expect(
        scan(rule, "app.rs", "fn go(){let _=std::env::current_dir();}"),
        "app.rs",
        1,
        "call",
    );
}
#[test]
fn a_go_package_name_defaults_to_the_last_component() {
    let rule = "[[ban]]\npath='net/url.Parse'\nkind='call'";
    expect(
        scan(
            rule,
            "app.go",
            "package app\nimport \"net/url\"\nfunc uri(){_,_=url.Parse(\"a\")}",
        ),
        "app.go",
        3,
        "call",
    );
}
#[test]
fn a_parameter_hides_a_type_constructor_too() {
    quiet(scan(
        TYPE,
        "main.py",
        "from pathlib import Path\ndef read(Path): return Path('here')",
    ));
}
#[test]
fn a_rust_type_can_be_named_in_a_constructor_path() {
    let rule = "[[ban]]\npath='std::path::PathBuf'\nkind='type'";
    expect(
        scan(
            rule,
            "app.rs",
            "use std::path::PathBuf;\nfn get(){let _=PathBuf::new();}",
        ),
        "app.rs",
        2,
        "type",
    );
}
#[test]
fn conflicting_import_bindings_are_not_a_certainty() {
    let out = scan(
        CALL,
        "main.py",
        "if flag:\n    from os import getcwd as locate\nelse:\n    from alternate import getcwd as locate\nhere=locate()",
    );
    assert!(
        matches!(out,Outcome::Unknown{ref why,..} if why.contains(&Reason::UnclearLink)),
        "{out:?}"
    );
}
#[test]
fn a_go_dot_import_brings_the_call_into_local_scope() {
    let rule = "[[ban]]\npath='fmt.Sprintf'\nkind='call'";
    expect(
        scan(
            rule,
            "app.go",
            "package app\nimport . \"fmt\"\nfunc msg()string{return Sprintf(\"hi\")}",
        ),
        "app.go",
        3,
        "call",
    );
}
#[test]
fn explicit_alias_definitions_name_the_type() {
    let rust = "[[ban]]\npath='std::time::Duration'\nkind='type'";
    expect(
        scan(
            rust,
            "lib.rs",
            "use std::time as clock;\npub type Tick = clock::Duration;",
        ),
        "lib.rs",
        2,
        "type",
    );
    let go = "[[ban]]\npath='time.Time'\nkind='type'";
    expect(
        scan(
            go,
            "time.go",
            "package clock\nimport t \"time\"\ntype Tick = t.Time",
        ),
        "time.go",
        3,
        "type",
    );
    expect(
        scan(
            TYPE,
            "main.py",
            "from typing import TypeAlias\nimport pathlib as paths\nSource: TypeAlias = paths.Path",
        ),
        "main.py",
        3,
        "type",
    );
}
#[test]
fn local_annotations_can_nest_the_name() {
    let rust = "[[ban]]\npath='std::time::Duration'\nkind='type'";
    expect(
        scan(
            rust,
            "lib.rs",
            "use std::time::Duration as Tick;\nfn get(){let _slot: Option<Tick> = None;}",
        ),
        "lib.rs",
        2,
        "type",
    );
    let go = "[[ban]]\npath='time.Time'\nkind='type'";
    expect(
        scan(
            go,
            "time.go",
            "package clock\nimport t \"time\"\nfunc Read(){var _ *t.Time}",
        ),
        "time.go",
        3,
        "type",
    );
}
#[test]
fn a_new_local_class_hides_a_previously_imported_type() {
    let old = "from pathlib import Path\ndef read(x: Path): return x";
    let new = format!("{old}\nclass Path: pass\ndef show(y: Path): return y");
    let config = (RULES, TYPE);
    quiet(
        judged(
            ROW,
            &[config, ("main.py", &new)],
            Some(&[config, ("main.py", old)]),
        )
        .outcome,
    );
}
#[test]
fn a_type_name_in_a_comparison_is_not_a_local_annotation() {
    let rule = "[[ban]]\npath='library.Tick'\nkind='type'";
    quiet(scan(
        rule,
        "app.ts",
        "import {Tick} from 'library';\nconst x = now < Tick;",
    ));
}
#[test]
fn go_typedefs_include_element_types() {
    let rule = "[[ban]]\npath='time.Time'\nkind='type'";
    for spelling in [
        "[]clock.Time",
        "[4]clock.Time",
        "map[string]*clock.Time",
        "[][]*clock.Time",
    ] {
        let body = format!("package app\nimport clock \"time\"\ntype Calendar = {spelling}");
        expect(scan(rule, "app.go", &body), "app.go", 3, "type");
    }
}
#[test]
fn a_local_generic_type_ends_at_its_closing_bracket() {
    let rule = "[[ban]]\npath='library.Tick'\nkind='type'";
    quiet(scan(
        rule,
        "app.ts",
        "import {Tick} from 'library';\nlet x: Array<number> = [Tick];",
    ));
}
