//! New application keys should be read at startup.
use crate::engine::answer::{Newness, Outcome, Reason};
use crate::measures::shape::tests::judged;

const ROW: &str = "config-checked-early";
type Files<'a> = &'a [(&'a str, &'a str)];
fn run(files: Files<'_>) -> Outcome {
    judged(ROW, files, Some(&[])).outcome
}
fn late(out: Outcome, file: &str, line: u32, key: &str) {
    let Outcome::Found { rows, open, .. } = out else {
        panic!("{out:?}")
    };
    assert!(open.is_empty(), "{open:?}");
    let [(hit, Newness::New)] = rows.as_slice() else {
        panic!("{rows:?}")
    };
    assert_eq!(hit.place.path.as_deref(), Some(std::path::Path::new(file)));
    assert_eq!(hit.place.lines.unwrap().first, line);
    assert!(hit.text.contains(key), "{hit:?}");
    assert!(!hit.text.contains("sample-default"), "{hit:?}");
}
fn quiet(out: &Outcome) {
    assert!(
        matches!(out, Outcome::Clear { .. } | Outcome::NotHere),
        "{out:?}"
    );
}
#[test]
fn python_handler_reads_a_new_setting() {
    late(
        run(&[(
            "app.py",
            "import os\ndef serve():\n    return os.environ['PAGE_SIZE']",
        )]),
        "app.py",
        3,
        "PAGE_SIZE",
    );
}
#[test]
fn reads_during_import_are_early() {
    quiet(&run(&[(
        "app.py",
        "import os\nsize = os.getenv('PAGE_SIZE')",
    )]));
}
#[test]
fn rust_startup_reaches_a_recursive_helper() {
    let body = "fn load(x:bool)->String{if x{load(false)}else{std::env::var(\"JOB_LIMIT\").unwrap()}}\nfn prepare(){drop(load(true));}\nfn main(){prepare();}";
    quiet(&run(&[("src/main.rs", body)]));
}
#[test]
fn rust_read_in_a_handler_is_late() {
    late(
        run(&[(
            "src/main.rs",
            "use std::env;\nfn route()->String{env::var(\"JOB_LIMIT\").unwrap()}\nfn main(){}",
        )]),
        "src/main.rs",
        2,
        "JOB_LIMIT",
    );
}
#[test]
fn go_lookup_has_a_site() {
    late(
        run(&[(
            "api.go",
            "package main\nimport \"os\"\nfunc Handle(){_,_ = os.LookupEnv(\"CACHE_SIZE\")}\nfunc main(){}",
        )]),
        "api.go",
        3,
        "CACHE_SIZE",
    );
}
#[test]
fn go_init_reaches_a_read() {
    quiet(&run(&[(
        "api.go",
        "package main\nimport \"os\"\nfunc read(){_ = os.Getenv(\"CACHE_SIZE\")}\nfunc init(){read()}",
    )]));
}
#[test]
fn typescript_both_spellings_count_once() {
    late(
        run(&[(
            "index.ts",
            "export function serve(){\n const size=process.env.PAGE_SIZE;\n return size || process.env['PAGE_SIZE'];\n}",
        )]),
        "index.ts",
        2,
        "PAGE_SIZE",
    );
}
#[test]
fn typescript_bootstrap_reads_a_key_used_later() {
    quiet(&run(&[(
        "index.ts",
        "function check(){return process.env.PAGE_SIZE;}\nexport function serve(){return process.env['PAGE_SIZE'];}\ncheck();",
    )]));
}
#[test]
fn a_settings_class_counts_as_a_startup_read() {
    quiet(&run(&[(
        "cfg.py",
        "import os\nclass Settings:\n    def __init__(self):\n        self.size=os.getenv('PAGE_SIZE')\ndef main():\n    return Settings()",
    )]));
}
#[test]
fn changing_an_old_default_does_not_make_a_key_new() {
    let now = "import os\ndef serve(): return os.getenv('PAGE_SIZE','sample-default')";
    let base = now.replace("sample-default", "prior");
    quiet(&judged(ROW, &[("app.py", now)], Some(&[("app.py", &base)])).outcome);
}
#[test]
fn test_reads_are_not_startup_reads() {
    late(
        run(&[
            (
                "tests/test_page.py",
                "import os\nsize=os.getenv('PAGE_SIZE')",
            ),
            (
                "app.py",
                "import os\ndef run_page():return os.getenv('PAGE_SIZE','sample-default')",
            ),
        ]),
        "app.py",
        2,
        "PAGE_SIZE",
    );
}
#[test]
fn system_keys_are_not_application_keys() {
    quiet(&run(&[(
        "app.py",
        "import os\ndef handle():return os.getenv('PATH'),os.getenv('HOME'),os.getenv('CI')",
    )]));
}
#[test]
fn a_similar_method_on_an_unrelated_object_is_not_a_read() {
    quiet(&run(&[(
        "app.py",
        "def route(store):return store.get('PAGE_SIZE')",
    )]));
}
#[test]
fn a_built_key_is_unknown() {
    let out = run(&[(
        "app.py",
        "import os\ndef route(name):return os.getenv('SIZE_'+name)",
    )]);
    assert!(
        matches!(out,Outcome::Unknown{ref why,..} if why.contains(&Reason::UnknownForm)),
        "{out:?}"
    );
}
#[test]
fn an_unread_base_is_not_a_first_use() {
    let out = judged(
        ROW,
        &[("app.py", "import os\ndef route():return os.getenv('SIZE')")],
        None,
    )
    .outcome;
    assert!(
        matches!(out,Outcome::Unknown{ref why,..} if why.contains(&Reason::NoMergeBase)),
        "{out:?}"
    );
}

#[test]
fn rust_module_and_function_aliases_keep_their_keys() {
    for (import, read) in [
        ("use std::env as system;", "system::var"),
        ("use std::env::var as option;", "option"),
    ] {
        let body = format!("{import}\npub fn serve(){{drop({read}(\"MAX_PAGES\"));}}");
        late(run(&[("lib.rs", &body)]), "lib.rs", 2, "MAX_PAGES");
    }
}
#[test]
fn go_renamed_os_import_is_still_the_source() {
    let body = "package api\nimport host \"os\"\nfunc Handle(){_,_=host.LookupEnv(\"MAX_PAGES\")}";
    late(run(&[("api.go", body)]), "api.go", 3, "MAX_PAGES");
}
#[test]
fn aliases_of_the_environment_in_typescript() {
    let body = "import {env as vars} from 'node:process';\nexport function serve(){return vars['MAX_PAGES']}";
    late(run(&[("api.ts", body)]), "api.ts", 2, "MAX_PAGES");
}
#[test]
fn aliases_of_environment_and_getenv_in_python() {
    for (import, read) in [
        ("import os as host", "host.getenv"),
        ("from os import getenv as lookup", "lookup"),
        ("from os import environ as fields", "fields.get"),
    ] {
        let body = format!("{import}\ndef handle():return {read}('MAX_PAGES')");
        late(run(&[("app.py", &body)]), "app.py", 2, "MAX_PAGES");
    }
}
#[test]
fn unrelated_imports_of_similarly_named_objects_are_quiet() {
    quiet(&run(&[(
        "api.ts",
        "import {env} from './values';\nexport function serve(){return env.MAX_PAGES}",
    )]));
}
#[test]
fn an_old_read_was_examined_even_when_it_is_not_new() {
    let file = (
        "run.py",
        "import os\ndef serve():return os.getenv('MAX_PAGES')",
    );
    let out = judged(ROW, &[file], Some(&[file])).outcome;
    assert!(matches!(out, Outcome::Clear { .. }), "{out:?}");
}
