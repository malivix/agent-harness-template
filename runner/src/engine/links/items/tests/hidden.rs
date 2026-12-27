//! Uses that somebody who looks at one name in one file does not see.

use std::fmt::Write as _;
use std::path::PathBuf;

use super::super::name_uses;
use super::code::Code;
use crate::engine::SourcePackage;
use crate::engine::facts::SourceLanguage;

fn users(code: &Code, path: &str, name: &str) -> String {
    let (certain, doubtful) = code.users(path, name);
    format!("{} ? {}", certain.join(" "), doubtful.join(" "))
}

fn crate_of(files: &[(&str, &str)]) -> Code {
    let code = files.iter();
    code.fold(Code::new(), |code, (path, text)| code.file(path, text))
        .crate_at("lib.rs")
}

/// Only one of both is there, and the file does not say which one.
#[test]
fn a_name_that_a_file_declares_and_imports_means_both() {
    let code = Code::new()
        .file("fast.py", "def f(): pass")
        .file(
            "mod.py",
            "try:\n  from fast import f\nexcept ImportError:\n  def f(): pass",
        )
        .file("a.py", "from mod import f\ndef one(): f()")
        .file("b.py", "import mod\ndef two(): mod.f()");
    assert_eq!(users(&code, "fast.py", "f"), " ? a:one b:two");
    assert_eq!(users(&code, "mod.py", "f"), " ? a:one b:two");
    assert_eq!(code.calls("a.py"), ["~ mod.py:4 2"]);
    assert_eq!(code.calls("b.py"), ["~ mod.py:4 2"]);

    let twins = "#[cfg(unix)] pub use crate::unix::go; #[cfg(not(unix))] pub fn go() {}";
    let inside = format!("pub mod own {{ {twins} }}");
    for (sys, path) in [(twins, "crate::sys"), (&inside, "crate::sys::own")] {
        let user = format!(
            "use {path}; fn f() {{ {}::go(); }}",
            path.rsplit("::").next().unwrap()
        );
        let own = crate_of(&[
            ("lib.rs", "mod unix; mod sys; mod b;"),
            ("unix.rs", "pub fn go() {}"),
            ("sys.rs", sys),
            ("b.rs", &user),
        ]);
        assert_eq!(own.calls("b.rs"), ["~ sys.rs:1 2"], "{sys}");
        assert!(users(&own, "unix.rs", "go").contains("b:f"), "{sys}");
    }
}

/// An import of all names stands for the item as one by name does, also seen from another file.
#[test]
fn an_import_of_all_names_beside_an_item_means_both() {
    let fast = "def f(): pass\ndef g(): pass\ndef h(): pass";
    let code = Code::new()
        .file("fast.py", fast)
        .file(
            "mod.py",
            "try:\n  from fast import *\nexcept ImportError:\n  def f(): pass",
        )
        .file("a.py", "from mod import f\ndef one(): f()")
        .file("b.py", "import mod\ndef two(): mod.f()")
        .file("c.py", "from mod import *\ndef three(): f()")
        .file(
            "own.py",
            "def g(): pass\ntry:\n  from fast import *\nexcept ImportError: pass\ndef four(): g()",
        )
        .file(
            "rest.py",
            "from fast import *\ndef k(): pass\ndef five(): k()",
        );
    let all = " ? a:one c:three b:two";
    assert_eq!(users(&code, "fast.py", "f"), all);
    assert_eq!(users(&code, "mod.py", "f"), all);
    assert_eq!(users(&code, "fast.py", "g"), " ? own:four");
    assert_eq!(users(&code, "own.py", "g"), " ? own:four");
    assert_eq!(users(&code, "rest.py", "k"), "rest:five ? ");

    let files = |sys: &str| {
        crate_of(&[
            ("lib.rs", "mod unix; mod sys; mod b;"),
            ("unix.rs", "pub fn go() {} pub fn run() {}"),
            ("sys.rs", sys),
            ("b.rs", "use crate::sys; fn f() { sys::go(); }"),
        ])
    };
    let twins = "#[cfg(unix)] pub use crate::unix::*; #[cfg(not(unix))] pub fn go() {}";
    let own = files(&format!("{twins} fn f() {{ go(); }}"));
    assert_eq!(users(&own, "unix.rs", "go"), " ? sys:f b:f");
    assert_eq!(users(&own, "sys.rs", "go"), " ? sys:f b:f");
    let other = files("pub use crate::unix::*; pub fn go() {} fn f() { run(); }");
    assert_eq!(users(&other, "unix.rs", "run"), "sys:f ? ");

    // The build tags of Go take one of both files away.
    let tagged = Code::new()
        .package(SourcePackage {
            language: SourceLanguage::Go,
            name: "a".to_owned(),
            folder: PathBuf::new(),
            entries: Vec::new(),
            dependencies: Vec::new(),
        })
        .file("fast/f.go", "package fast\nfunc Go() {}")
        .file(
            "sys/a.go",
            "package sys\nimport . \"a/fast\"\nfunc f() { Go() }",
        )
        .file("sys/b.go", "package sys\nfunc Go() {}");
    assert_eq!(users(&tagged, "sys/b.go", "Go"), " ? a:f");

    // In a script the name of the file itself wins.
    let script = Code::new()
        .file("fast.ts", "export function go() {}")
        .file("own.ts", "export * from './fast'; export function go() {}")
        .file("b.ts", "import { go } from './own'; function f() { go() }");
    assert_eq!(users(&script, "own.ts", "go"), "b:f ? ");
}

/// The import below wins, and it can stand for the name or not.
#[test]
fn an_import_of_all_names_beside_one_by_name_means_both() {
    let code = Code::new()
        .file("a.py", "def f(): pass")
        .file("b.py", "def f(): pass")
        .file("mod.py", "from a import f\nfrom b import *\ndef one(): f()")
        .file("c.py", "from mod import f\ndef two(): f()")
        .file("d.py", "import mod\ndef three(): mod.f()")
        .file("e.py", "from mod import *\ndef four(): f()");
    let all = " ? c:two e:four mod:one d:three";
    assert_eq!(users(&code, "a.py", "f"), all);
    assert_eq!(users(&code, "b.py", "f"), all);
}

/// Two files that import all of each other take no doubt from that.
#[test]
fn a_circle_of_imports_of_all_names_is_no_doubt() {
    let code = Code::new()
        .file("a.py", "from b import *\ndef f(): pass\ndef one(): f()")
        .file("b.py", "from a import *\ndef g(): pass\ndef two(): f()");
    assert_eq!(users(&code, "a.py", "f"), "a:one b:two ? ");
}

/// A function can import the name that it declares, and a nearer import hides what stands around.
#[test]
fn an_import_in_a_function_counts_beside_its_items() {
    let code = Code::new().file("fast.py", "def h(): pass").file(
        "a.py",
        "def one():
  try:
    from fast import h
  except ImportError:
    def h(): pass
  h()
def two():
  def h(): pass
  def inner():
    from fast import h
    h()
from fast import h
def three():
  def h(): pass
  h()",
    );
    assert_eq!(users(&code, "fast.py", "h"), " ? a:one a:inner");
    let own = crate_of(&[
        ("lib.rs", "mod a; mod b;"),
        ("a.rs", "pub fn go() {}"),
        (
            "b.rs",
            "fn go() {} fn f() { use crate::a::*; go(); } fn g() { go(); }",
        ),
    ]);
    assert_eq!(users(&own, "a.rs", "go"), " ? b:f");
    assert_eq!(users(&own, "b.rs", "go"), "b:g ? b:f");
}

/// The tests of a file import something with the name of an item. That is another place.
#[test]
fn an_import_of_a_module_inside_hides_nothing() {
    let code = crate_of(&[
        ("lib.rs", "mod a; mod b; mod c;"),
        ("a.rs", "pub fn go() {} mod tests { use crate::c::go; }"),
        ("b.rs", "use crate::a::go; fn f() { go(); }"),
        ("c.rs", "pub fn go() {}"),
    ]);
    assert_eq!(code.calls("b.rs"), ["= a.rs:1"]);
}

/// The last import wins, and it can only hand the name on.
#[test]
fn an_import_of_all_names_brings_those_that_are_handed_on() {
    for b in ["from c import go", "from c import *"] {
        let code = Code::new()
            .file("a.py", "def go(): pass")
            .file("b.py", b)
            .file("c.py", "def go(): pass")
            .file("d.py", "from a import *\nfrom b import *\ndef f(): go()");
        assert_eq!(code.calls("d.py"), ["~ a.py:1 2"], "{b}");
        assert_eq!(users(&code, "c.py", "go"), " ? d:f", "{b}");
    }
    let code = crate_of(&[
        ("lib.rs", "mod a; mod b; mod c; mod d;"),
        ("a.rs", "pub fn go() {} pub fn run() {}"),
        ("b.rs", "pub use crate::c::go; use crate::c::run;"),
        ("c.rs", "pub fn go() {} pub fn run() {}"),
        (
            "d.rs",
            "#[cfg(unix)] use crate::a::*; #[cfg(windows)] use crate::b::*; fn f() { go(); run(); }",
        ),
    ]);
    assert_eq!(code.calls("d.rs"), ["~ a.rs:1 2", "= a.rs:1"]);
}

#[test]
fn a_path_in_the_text_of_an_attribute_is_a_doubtful_use() {
    let code = crate_of(&[
        (
            "lib.rs",
            "mod other; fn wait() {} struct Old; fn total() {}
             #[serde(from = \"Vec<Old>\")]
             struct A { #[serde(default = \"wait\", with = \"other::secs\")] a: u8 }
             fn f() { g(\"total\"); }",
        ),
        (
            "other.rs",
            "pub mod secs { pub fn serialize() {} pub fn deserialize() {} pub fn more() {} }",
        ),
    ]);
    assert_eq!(users(&code, "lib.rs", "wait"), " ? lib");
    assert_eq!(users(&code, "lib.rs", "Old"), " ? lib");
    assert_eq!(users(&code, "lib.rs", "total"), " ? ", "it is no attribute");
    assert!(users(&code, "other.rs", "secs").contains("lib"));
    assert_eq!(users(&code, "other.rs", "serialize"), " ? lib");
    assert_eq!(users(&code, "other.rs", "deserialize"), " ? lib");
    assert_eq!(users(&code, "other.rs", "more"), " ? ");
}

/// A type in quotes, a list of all names, and what looks a name up.
#[test]
fn a_name_in_a_text_of_python_is_a_doubtful_use() {
    let code = Code::new()
        .file("a.py", "class Node: pass\nclass Other: pass")
        .file(
            "b.py",
            "from a import Node as N, Other
class Leaf: pass
class Prose: pass
def dead(): pass
__all__ = ['Leaf']
def f(x: \"N | None\", y: 'list[Other]') -> \"Leaf\":
  '''Prose is no code.'''
  return Leaf()
def g(): return h('b.dead')",
        );
    assert_eq!(users(&code, "a.py", "Node"), " ? b:f");
    assert_eq!(users(&code, "a.py", "Other"), " ? b:f");
    assert_eq!(users(&code, "b.py", "Leaf"), "b:f ? b:f b");
    assert_eq!(users(&code, "b.py", "dead"), " ? b:g");
    assert_eq!(users(&code, "b.py", "Prose"), " ? ");
    assert_eq!(code.calls("b.py")[0], "= b.py:2");
}

#[test]
fn a_parameter_of_a_test_uses_the_fixture_with_its_name() {
    let fixture = "@pytest.fixture\ndef shop(): pass\n@pytest.fixture\ndef till(shop): pass";
    let code = Code::new()
        .file("tests/conftest.py", fixture)
        .file("tests/test_a.py", "def test_sum(till): pass")
        .file("a.py", "def sell(till): pass");
    assert_eq!(
        users(&code, "tests/conftest.py", "till"),
        " ? test_a:test_sum"
    );
    assert_eq!(
        users(&code, "tests/conftest.py", "shop"),
        " ? conftest:till"
    );
}

/// pytest calls it for each test, and nobody writes its name.
#[test]
fn a_fixture_for_every_test_has_a_doubtful_user() {
    let code = Code::new().file(
        "tests/conftest.py",
        "import pytest
@pytest.fixture(
  scope='session', autouse=True)
@other
def clock(): pass
@pytest.fixture
def shop(): pass
class TestA:
  @pytest.fixture(autouse=True)
  def setup(self): pass
  def help(self): pass",
    );
    let users = |name| users(&code, "tests/conftest.py", name);
    assert_eq!(users("clock"), " ? conftest");
    assert_eq!(users("setup"), " ? conftest");
    assert_eq!(users("shop"), " ? ");
    assert_eq!(users("help"), " ? ");
}

/// Macros have names of their own.
#[test]
fn a_macro_is_no_use_of_a_function() {
    let code = Code::new().file(
        "a.rs",
        "fn write() {} fn vec() {} fn f() { write!(a, \"x\"); let b = vec![1]; vec(); }",
    );
    assert_eq!(users(&code, "a.rs", "write"), " ? ");
    assert_eq!(users(&code, "a.rs", "vec"), "a:f ? ");
    assert_eq!(code.calls("a.rs"), ["out write", "out vec", "= a.rs:1"]);
    let behind = Code::new().file("a.rs", "fn info() {} fn f() { log::info!(a); a != info; }");
    assert_eq!(users(&behind, "a.rs", "info"), "a:f ? ");
}

/// `default` is a name of each file and not one of the project.
#[test]
fn a_default_has_only_its_own_users() {
    let code = Code::new()
        .file("Dead.tsx", "export default function Dead() {}")
        .file("Card.tsx", "export default function Card() {}")
        .file("Lost.tsx", "function Lost() {}\nexport { Lost as default }")
        .file(
            "index.ts",
            "export { default as Tile } from './Card'\nexport { Tile as Late } from './index'",
        )
        .file(
            "b.ts",
            "function f(a) { a.Tile() }\nfunction g(a) { a.Late() }",
        );
    assert_eq!(users(&code, "Dead.tsx", "Dead"), " ? ");
    assert_eq!(users(&code, "Card.tsx", "Card"), " ? b:f b:g");
    assert_eq!(users(&code, "Lost.tsx", "Lost"), "Lost ? ");
}

/// `React.lazy(() => import('./Page'))`: nobody writes the name `default`.
#[test]
fn an_import_without_names_uses_the_default() {
    let code = Code::new()
        .file(
            "Page.tsx",
            "export default function Page() {}\nexport function other() {}",
        )
        .file("a.tsx", "const P = lazy(() => import('./Page'))")
        .file("b.tsx", "function f() { return import('./Page') }");
    assert_eq!(users(&code, "Page.tsx", "Page"), " ? a b:f");
    assert_eq!(users(&code, "Page.tsx", "other"), " ? ");
}

/// Two modules of one file have a type with one name, and only one has the method.
#[test]
fn a_method_of_one_of_two_types_with_a_name_is_doubtful() {
    let code = Code::new().file(
        "a.rs",
        "mod a { pub struct X; impl X { pub fn go(&self) {} } }
mod b { pub struct X; impl Tr for X {} fn f(x: X) { X::go(&x); } }",
    );
    assert_eq!(code.calls("a.rs"), ["~ a.rs:1 1"]);
}

/// Who asks for the users of all items pays for what the project has, also with a long chain of
/// new names.
#[test]
fn a_chain_of_new_names_takes_linear_work() {
    let work = |count: usize, path: &str| {
        let mut text = String::new();
        for row in 0..count {
            let next = row + 1;
            writeln!(
                text,
                "function a{row}() {{}} export {{ a{row} as a{next} }}{path};"
            )
            .unwrap();
        }
        let code = Code::new().file("a.ts", &text);
        let (project, graph) = code.joined();
        let work = Code::work();
        let uses = name_uses(&project, &graph, &work).unwrap();
        let lists: usize = (0..uses.items().len())
            .map(|item| uses.groups_of(item).count())
            .sum();
        assert!(lists <= 3 * count, "{lists}");
        work.spent()
    };
    for path in ["", " from './gone'"] {
        let (small, large) = (work(1_000, path), work(2_000, path));
        assert!(large <= small * 22 / 10, "{small} {large}");
    }
}
