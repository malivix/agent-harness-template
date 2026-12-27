//! What is new, what is a doubt, and input that cannot be judged. The faults and look-alikes of
//! the rows stand in `fixtures/measures/words/`.

use std::fmt::Write as _;

use crate::counted::assert_linear;
use crate::engine::answer::{Newness, Outcome, Reason};
use crate::measures::{Catalog, UNITS};
use crate::parsers::facts::{Beside, Case};

const ROWS: [&str; 4] = [
    "stale-comment",
    "name-contradicts-code",
    "spelling",
    "unit-missing-in-name",
];

type Files<'a> = &'a [(&'a str, &'a str)];

fn outcome(row: &str, base: Option<Files<'_>>, files: Files<'_>) -> Outcome {
    let owned = |side: Files<'_>| {
        let all = side.iter();
        all.map(|(path, text)| ((*path).to_owned(), (*text).to_owned()))
            .collect()
    };
    let case = Case {
        files: owned(files),
        base: base.map(owned),
        ..Case::default()
    };
    let catalog = Catalog::load().unwrap();
    let row = catalog.find(row).unwrap();
    let unit = UNITS.iter().find(|entry| entry.unit.name() == row.unit);
    let judged = case.judge(row, unit.unwrap().unit, Beside::NOTHING);
    judged.unwrap().outcome
}

/// The places and names of what is new.
fn new(outcome: &Outcome) -> Vec<String> {
    let Outcome::Found { rows, .. } = outcome else {
        return Vec::new();
    };
    let new = rows.iter().filter(|(_, newness)| *newness == Newness::New);
    let text = new.map(|(finding, _)| {
        let place = &finding.place;
        let path = place.path.as_ref().unwrap().display();
        let line = place.lines.unwrap().first;
        format!(
            "{path}:{line} {}",
            place.name.as_deref().unwrap_or_default()
        )
    });
    text.collect()
}

/// One file before and after.
fn change(row: &str, path: &str, old: &str, text: &str) -> Outcome {
    outcome(row, Some(&[(path, old)]), &[(path, text)])
}

#[test]
fn what_moved_is_old_and_a_second_one_is_new() {
    let wrong = "fn is_valid(name: &str) -> String {\n    check(name)\n}\n";
    let base: Files<'_> = &[("a.rs", wrong), ("b.rs", "fn size() {}\n")];
    let moved = outcome(
        "name-contradicts-code",
        Some(base),
        &[("a.rs", ""), ("b.rs", wrong)],
    );
    assert_eq!(new(&moved), [""; 0]);
    let copied = [("a.rs", wrong), ("b.rs", wrong)];
    let copied = outcome("name-contradicts-code", Some(base), &copied);
    assert_eq!(new(&copied), ["b.rs:1 is_valid"]);
}

#[test]
fn a_mistake_that_stood_there_is_old() {
    let old = "# We recieve it.\nA = 1\n";
    let both = "# We recieve it.\nA = 2\n# They recieve it.\n";
    assert_eq!(
        new(&change("spelling", "a.py", old, both)),
        ["a.py:3 recieve"]
    );
}

#[test]
fn only_plain_words_of_people_are_spelled() {
    for quiet in [
        "# See docs/recieve.md and `recieve`.\n",
        "# The key recieve_all and the type RecieveAll.\n",
        "# Mail to recieve@example.org, or \"recieve\".\n",
        "a = \"recieve\"\n",
        "# The field recieve.\na = b.recieve\n",
    ] {
        let judged = change("spelling", "a.py", "", quiet);
        assert_eq!(new(&judged), [""; 0], "{quiet}");
    }
    for loud in [
        "# Recieve it.\n",
        "\"\"\"To recieve.\"\"\"\n",
        "def recieve_all():\n    pass\n",
    ] {
        let judged = change("spelling", "a.py", "", loud);
        assert_eq!(new(&judged), ["a.py:1 recieve"], "{loud}");
    }
}

/// The new parameter can hold the old name, and nobody wrote which names it holds.
#[test]
fn a_name_that_can_still_come_in_is_a_doubt() {
    let doc = "    \"\"\"Pay.\n\n    :param rate: the share.\n    \"\"\"\n    return send(price)\n";
    let old = format!("def pay(price, rate):\n{doc}");
    let text = format!("def pay(price, **options):\n{doc}");
    let judged = change("stale-comment", "a.py", &old, &text);
    assert!(matches!(judged, Outcome::Unknown { .. }), "{judged:?}");
}

/// The pattern can take the old name out of what is given.
#[test]
fn a_pattern_is_a_doubt() {
    let script = |given: &str| {
        format!("/** @param rate the share */\nexport function pay({given}) {{\n  send(1);\n}}\n")
    };
    let judged = change(
        "stale-comment",
        "a.ts",
        &script("rate"),
        &script("{ share }"),
    );
    assert!(matches!(judged, Outcome::Unknown { .. }), "{judged:?}");
}

#[test]
fn a_comment_that_was_wrong_before_is_not_blamed_on_the_change() {
    let doc = "/// Adds `rate`.\n";
    let old = format!("{doc}fn pay(price: u32) -> u32 {{\n    price\n}}\n");
    let text = format!("{doc}fn pay(cents: u32) -> u32 {{\n    cents\n}}\n");
    let judged = change("stale-comment", "a.rs", &old, &text);
    assert!(matches!(judged, Outcome::Clear { .. }), "{judged:?}");
}

#[test]
fn a_comment_belongs_to_the_function_right_below_it() {
    let text = |name: &str| {
        format!(
            "/// Adds `rate`.\n\nfn pay({name}: u32) -> u32 {{\n    {name}\n}}\n\n\
             // Of `rate`.\n#[inline]\n#[must_use]\nfn cut({name}: u32) -> u32 {{\n    {name}\n}}\n"
        )
    };
    let judged = change("stale-comment", "a.rs", &text("rate"), &text("share"));
    assert_eq!(new(&judged), ["a.rs:7 rate"]);
}

#[test]
fn the_forms_of_a_parameter_in_a_comment() {
    for form in [
        "@param {{ a: number }} rate the share",
        "@param {number} [rate=1] the share",
        "@param rate.part the share",
        "@param rate - the share",
    ] {
        let text = |name: &str| {
            format!("/**\n * {form}\n */\nexport function pay({name}) {{\n  send({name});\n}}\n")
        };
        let judged = change("stale-comment", "a.js", &text("rate"), &text("share"));
        assert_eq!(new(&judged), ["a.js:2 rate"], "{form}");
    }
}

#[test]
fn a_type_that_nobody_can_judge_is_left_alone() {
    for quiet in [
        "fn is_valid(a: u8) -> Result<bool, String> {\n    b(a)\n}\n",
        "fn is_valid(a: u8) -> Self {\n    b(a)\n}\n",
        "fn is_valid<T: Send>() {}\n",
        "fn can_id(a: u8) -> u32 {\n    b(a)\n}\n",
        "#[test]\nfn is_valid() {\n    b(1);\n}\n",
        "fn get_all(a: Sender<u8>) {\n    b(a);\n}\n",
        "fn is(a: u8) -> u32 {\n    b(a)\n}\n",
        "fn is_ok(a: Answer) {\n    b(a);\n}\n",
    ] {
        let judged = change("name-contradicts-code", "a.rs", "", quiet);
        assert_eq!(new(&judged), [""; 0], "{quiet}");
    }
}

/// Both carry the answer out in another way.
#[test]
fn a_question_with_a_callback_or_an_error_is_answered() {
    let script = "export function isOpen(done: (open: boolean) => void): void {\n  ask(done);\n}\n";
    let judged = change("name-contradicts-code", "a.ts", "", script);
    assert_eq!(new(&judged), [""; 0]);
    let go = "package shop\n\nfunc IsOpen(name string) error {\n\treturn ask(name)\n}\n";
    let from_go = change("name-contradicts-code", "a.go", "", go);
    assert_eq!(new(&from_go), [""; 0]);
}

/// `can_run_files` says there what is tested, whatever makes the function a test.
#[test]
fn the_names_in_a_test_file_are_no_questions() {
    let text = "#[outside::cases(1)]\nfn can_run_files(prefix: &str) {\n    run(prefix);\n}\n";
    let of = |path: &str| new(&change("name-contradicts-code", path, "", text));
    assert_eq!(of("tests/run.rs"), [""; 0]);
    assert_eq!(of("src/run.rs"), ["src/run.rs:2 can_run_files"]);
}

#[test]
fn without_a_merge_base_nothing_is_said() {
    for row in ROWS {
        let judged = outcome(row, None, &[("a.rs", "fn is_valid() -> String {\n}\n")]);
        let is_silent = matches!(judged, Outcome::Unknown { .. } | Outcome::NotHere);
        assert!(is_silent, "{row}: {judged:?}");
    }
}

/// A file that the lexer gives up on holds everything or nothing.
#[test]
fn damaged_input_is_never_clear() {
    let files = [
        ("a.rs", "fn load() {\n    let a = \"recieve"),
        ("a.py", "def load():\n    a = '''recieve"),
        ("a.ts", "export function load() {\n  return `recieve ${"),
        ("a.go", "package app\n\nfunc load() {\n\ta := `recieve"),
    ];
    for (path, text) in files {
        for row in ROWS {
            let judged = change(row, path, "", text);
            let is_clear = matches!(judged, Outcome::Clear { .. } | Outcome::Unchanged { .. });
            assert!(!is_clear, "{row} on {path}: {judged:?}");
        }
    }
}

#[test]
fn a_document_that_nobody_reads_is_a_doubt() {
    let judged = change("spelling", "guide.rst", "Hi\n", "We recieve it.\n");
    let Outcome::Unknown { why, .. } = &judged else {
        panic!("{judged:?}");
    };
    assert_eq!(why, &[Reason::NotBuilt]);
}

/// The names that the row finds in a new file.
fn found_in(row: &str, path: &str, text: &str) -> Vec<String> {
    let new = new(&change(row, path, "", text));
    let names = new.iter().filter_map(|own| own.split_once(' '));
    names.map(|(_, name)| name.to_owned()).collect()
}

/// Wherever somebody says the unit, it is said.
#[test]
fn a_unit_can_stand_in_each_comment_near_the_name() {
    for (path, quiet) in [
        (
            "a.rs",
            "struct A {\n    /// In seconds.\n    #[serde(default)]\n    timeout: u64,\n}\n",
        ),
        (
            "a.rs",
            "struct A {\n    /// In ms.\n    #[arg(\n        long,\n    )] // why\n    #[b]\n    delay: u64,\n}\n",
        ),
        (
            "a.rs",
            "/// All in seconds.\n#[derive(Debug)]\nstruct A {\n    timeout: u64,\n}\n",
        ),
        (
            "a.rs",
            "fn w(\n    // in ms\n    timeout: u64,\n    delay: u64, // in ms\n) {\n    s(1);\n}\n",
        ),
        (
            "a.ts",
            "class A {\n  /** In seconds. */\n  @Input()\n  timeout: number = 1;\n}\n",
        ),
        (
            "a.ts",
            "/** @param delay in seconds */\nclass A {\n  constructor(delay: number) {\n    s(1);\n  }\n}\n",
        ),
        (
            "a.ts",
            "interface A {\n  timeout: number; // default 30s\n}\n",
        ),
        (
            "a.py",
            "class A:\n    timeout: float = f(\n        1\n    )\n    \"\"\"In seconds.\"\"\"\n",
        ),
        (
            "a.py",
            "class A:\n    \"\"\"A.\n\n    timeout: seconds.\n    \"\"\"\n\n    timeout: float\n\n    \
             def __init__(self, delay: float):\n        s(delay)\n",
        ),
        (
            "a.py",
            "def w(\n    timeout: float,  # seconds\n):\n    s(timeout)\n",
        ),
        (
            "a.go",
            "package a\n\n// w waits for delay in us.\nfunc w(delay int) {\n\ts(delay)\n}\n",
        ),
    ] {
        let found = found_in("unit-missing-in-name", path, quiet);
        assert_eq!(found, [""; 0], "{quiet}");
    }
}

/// `min` is mostly the least, and `us` is mostly we.
#[test]
fn a_word_that_only_looks_like_a_unit_says_none() {
    for (path, loud) in [
        ("a.rs", "fn w(min_delay: u64) {\n    s(min_delay);\n}\n"),
        ("a.ts", "interface A {\n  minDelay: number;\n}\n"),
        (
            "a.py",
            "def w(delay: float):\n    \"\"\"The caller tells us the second step.\"\"\"\n    s(delay)\n",
        ),
        (
            "a.go",
            "package a\n\n// w waits between the min and the max.\nfunc w(delay int) {\n\ts(delay)\n}\n",
        ),
        (
            "a.go",
            "package a\n\ntype A struct {\n\tName int // seconds\n\tDelay int\n}\n",
        ),
        (
            "a.ts",
            "class A {\n  /** In seconds. */\n  @Input() name: number;\n  delay: number;\n}\n",
        ),
    ] {
        let found = found_in("unit-missing-in-name", path, loud);
        assert_eq!(found.len(), 1, "{loud}: {found:?}");
        assert!(found[0].to_lowercase().ends_with("delay"), "{found:?}");
    }
}

/// What a property gives is written at the first of its parts.
#[test]
fn a_part_of_a_property_gives_nothing_by_itself() {
    let text = "class A:\n    @property\n    def is_on(self) -> bool:\n        return a(self)\n\n    \
                @is_on.setter\n    def is_on(self, value: str) -> None:\n        put(self, value)\n\n    \
                @is_on.deleter\n    def is_on(self) -> None:\n        drop(self)\n";
    assert_eq!(found_in("name-contradicts-code", "a.py", text), [""; 0]);
    let forms = "function getA(a: number): void;\nfunction getA(a: string): string;\n\
                 function getA(a: any): any {\n  return b(a);\n}\n";
    assert_eq!(found_in("name-contradicts-code", "a.tsx", forms), [""; 0]);
    let unit = "fn can_go(a: u8) -> Option<()> {\n    b(a)\n}\n";
    assert_eq!(found_in("name-contradicts-code", "a.rs", unit), [""; 0]);
}

#[test]
fn what_somebody_else_wrote_is_not_spelled() {
    for (path, quiet) in [
        ("a.py", "# The server says \"we recieve it\" then.\n"),
        (
            "a.rs",
            "/// So:\n/// ```\n/// let recieve = 1;\n/// ```\nfn a() {}\n",
        ),
        ("a.py", "\"\"\"So:\n\n```\nlet recieve\n```\n\"\"\"\n"),
    ] {
        assert_eq!(found_in("spelling", path, quiet), [""; 0], "{quiet}");
    }
    for (path, loud) in [
        ("a.py", "# A 5\" pipe that we recieve.\n"),
        (
            "a.rs",
            "/// ```\n/// a();\n/// ```\n/// We recieve.\nfn a() {}\n",
        ),
        ("a.rs", "/// ```\nfn a() {}\n\n/// We recieve.\nfn b() {}\n"),
    ] {
        assert_eq!(found_in("spelling", path, loud), ["recieve"], "{loud}");
    }
}

/// A change of documents alone can be judged like any other.
#[test]
fn a_document_alone_is_clear_when_all_is_well() {
    let judged = change("spelling", "guide.md", "# A\n", "# A\n\nAll is well.\n");
    assert!(matches!(judged, Outcome::Clear { .. }), "{judged:?}");
    let other = change("stale-comment", "guide.md", "# A\n", "# B\n");
    assert!(matches!(other, Outcome::NotHere), "{other:?}");
}

/// Nobody can say which function it was, but one that is gone had the name.
#[test]
fn a_function_with_a_new_name_and_new_parameters_is_a_doubt() {
    let text = |head: &str| format!("/// Adds.\n///\n/// * `rate` - share\n{head}");
    let old = text("fn add_tax(a: u32, rate: u32) -> u32 {\n    a + rate\n}\n");
    let head = text("fn add_fee(a: u32, share: u32) -> u32 {\n    a + share * 2\n}\n");
    let judged = change("stale-comment", "a.rs", &old, &head);
    assert!(matches!(judged, Outcome::Unknown { .. }), "{judged:?}");
    // No function had this name, so the comment was as wrong before.
    let never = old.replace("rate: u32", "part: u32");
    let same = change("stale-comment", "a.rs", &never, &head);
    assert!(matches!(same, Outcome::Clear { .. }), "{same:?}");
}

#[test]
fn a_name_that_is_still_near_is_not_stale() {
    let old = "def pay(rate):\n    \"\"\"Add `rate`.\"\"\"\n    return a(rate)\n";
    for body in [
        "def b(rate):\n        return rate\n    return b(p)\n",
        "return a(p[\"rate\"])\n",
        "return a(rate=p)\n",
        "return a(p.rate)\n",
        "return a(p)\n\n\nrate = 3\n",
    ] {
        let text = format!("def pay(p):\n    \"\"\"Add `rate`.\"\"\"\n    {body}");
        let judged = change("stale-comment", "a.py", old, &text);
        assert_eq!(new(&judged), [""; 0], "{body}");
    }
}

#[test]
fn a_long_mark_does_not_part_a_comment_from_its_function() {
    for (path, head, below) in [
        (
            "a.rs",
            "// Adds `rate`.\n#[cfg_attr(\n    a,\n    b\n)]\n#[c] // why\n",
            "fn pay(NAME: u32) {\n    a(NAME);\n}\n",
        ),
        (
            "a.py",
            "# Adds `rate`.\n@route(\n    1,\n)\n@b.c\n",
            "def pay(NAME):\n    return a(NAME)\n",
        ),
    ] {
        let text = |name: &str| format!("{head}{}", below.replace("NAME", name));
        let judged = change("stale-comment", path, &text("rate"), &text("share"));
        assert_eq!(new(&judged), [format!("{path}:1 rate")], "{head}");
    }
}

#[test]
fn a_line_can_list_two_parameters() {
    for list in [
        "Parameters\n    ----------\n    rate, most : int\n        x",
        "Args:\n        rate, most (int): x",
    ] {
        let text = |name: &str| {
            format!(
                "def pay(rate, {name}):\n    \"\"\"Pay.\n\n    {list}\n    \"\"\"\n    \
                 return a(rate, {name})\n"
            )
        };
        let judged = change("stale-comment", "a.py", &text("most"), &text("share"));
        let new = new(&judged);
        assert!(new.len() == 1 && new[0].ends_with(" most"), "{judged:?}");
    }
}

/// The forms that documents of Python use: two backticks, `:arg`, and the class that lists what
/// its `__init__` takes.
#[test]
fn the_forms_of_python_name_a_parameter_too() {
    for text in [
        "def pay(NAME):\n    \"\"\"Uses ``rate``.\"\"\"\n    return a(NAME)\n",
        "def pay(NAME):\n    \"\"\"Pay.\n\n    :arg rate: x\n    \"\"\"\n    return a(NAME)\n",
        "class A:\n    \"\"\"A.\n\n    Args:\n        rate: x\n    \"\"\"\n\n    b = 1\n\n    \
         def __init__(self, NAME):\n        self.c = NAME\n",
        "class A:\n    \"\"\"\n    Parameters\n    ----------\n    rate : int\n    \"\"\"\n\n    \
         def __init__(self, NAME):\n        \"\"\"Make it.\"\"\"\n        self.c = NAME\n",
    ] {
        let of = |name: &str| text.replace("NAME", name);
        let judged = change("stale-comment", "a.py", &of("rate"), &of("share"));
        let new = new(&judged);
        assert!(new.len() == 1 && new[0].ends_with(" rate"), "{text}");
    }
}

#[test]
fn a_mistake_is_said_once_for_a_paragraph() {
    let judged = change(
        "spelling",
        "a.md",
        "# A\n",
        "# A\n\nWe recieve and\nrecieve.\n",
    );
    assert_eq!(new(&judged), ["a.md:3 recieve"]);
    let code = change(
        "spelling",
        "a.py",
        "",
        "# The word ``recieve`` and its form.\n",
    );
    assert_eq!(new(&code), [""; 0]);
}

#[test]
fn the_time_grows_with_the_text() {
    let text = |count: usize, name: &str| {
        let mut text = String::new();
        for at in 0..count {
            write!(
                text,
                "/// Adds `rate`.\n/// More of it.\n#[inline]\nfn is_{at}({name}: u32) -> String {{\n\
                 \x20   {name}\n}}\n"
            )
            .unwrap();
        }
        text
    };
    assert_linear(300, |count| {
        let (old, new_text) = (text(count, "rate"), text(count, "share"));
        let judged = change("stale-comment", "a.rs", &old, &new_text);
        assert_eq!(new(&judged).len(), count);
    });
}
