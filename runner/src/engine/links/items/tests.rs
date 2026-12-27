//! Who uses an item, from the text of files to the join.

pub(in crate::engine::links) mod code;
mod hidden;

use std::fmt::Write as _;

use crate::engine::answer::LinkCount;

use code::Code;

/// A parameter or variable with the name of an item is no certain use of it, in each language.
#[test]
fn a_parameter_with_the_name_of_an_item_is_no_certain_use() {
    for (path, item, user) in [
        ("a.rs", "fn total() {}", "fn f(total: u8) -> u8 { total }"),
        (
            "a.rs",
            "fn total() {}",
            "fn f() { let total = 1; g(total); }",
        ),
        ("a.rs", "struct T;", "fn f<T>(a: T) {}"),
        (
            "a.go",
            "package a\nfunc total() {}",
            "func f(total int) int { return total }",
        ),
        (
            "a.go",
            "package a\nfunc total() {}",
            "func f() { total := 1; g(total) }",
        ),
        ("a.py", "def total(): pass", "def f(total): return total"),
        (
            "a.py",
            "def total(): pass",
            "def f():\n  total = 1\n  return total",
        ),
        (
            "a.ts",
            "function total() {}",
            "function f(total) { return total }",
        ),
        (
            "a.ts",
            "function total() {}",
            "function f({ total }) { return total }",
        ),
        ("a.js", "function total() {}", "const f = (total) => total"),
    ] {
        let code = Code::new().file(path, &format!("{item}\n{user}"));
        let name = if item.contains("total") { "total" } else { "T" };
        let (certain, _) = code.users(path, name);
        assert_eq!(certain, [""; 0], "{user}");
    }
}

/// The function around makes the name, and the one inside uses it.
#[test]
fn a_name_of_the_function_around_is_no_certain_use() {
    for (path, text) in [
        (
            "a.py",
            "def total(): pass\ndef f(total):\n  def g(): return total\n  return total\n",
        ),
        (
            "a.ts",
            "function total() {}\nfunction f(total) { function g() { return total } return total }",
        ),
    ] {
        let code = Code::new().file(path, text);
        let (certain, doubtful) = code.users(path, "total");
        assert_eq!(
            (certain.len(), &*doubtful),
            (0, &["a:f".to_owned(), "a:g".to_owned()][..])
        );
    }
}

#[test]
fn a_plain_name_is_a_certain_use_of_the_only_item() {
    for (path, text) in [
        ("a.rs", "fn total() {} fn f() { total(); }"),
        ("a.go", "package a\nfunc total() {}\nfunc f() { total() }"),
        ("a.py", "def total(): pass\ndef f(): total()"),
        ("a.ts", "function total() {}\nfunction f() { total() }"),
    ] {
        let code = Code::new().file(path, text);
        let users = code.users(path, "total");
        assert_eq!(users, (vec!["a:f".to_owned()], vec![]), "{text}");
    }
}

/// A key can be a field of anything, so it is a doubtful use of every item with the name.
#[test]
fn a_key_is_a_doubtful_use_of_all_items_with_the_name() {
    let code = Code::new()
        .file("a.ts", "export function total() {}")
        .file("b.ts", "class A { total() {} }")
        .file(
            "c.ts",
            "function f(a) { a.total() }\nfunction g() { return { total: 1 } }",
        );
    let both = vec!["c:f".to_owned(), "c:g".to_owned()];
    assert_eq!(code.users("a.ts", "total"), (vec![], both.clone()));
    assert_eq!(code.users("b.ts", "total"), (vec![], both));
}

/// No other function can write the name of a local item.
#[test]
fn a_local_item_is_seen_only_inside_of_the_function_around_it() {
    for (path, text, wanted) in [
        (
            "a.rs",
            "fn f() { fn total() {} total(); } fn g() { total(); } fn total() {}",
            ["a:f", "a:g"],
        ),
        (
            "a.py",
            "def f():\n  def total(): pass\n  total()\ndef g(): total()\ndef total(): pass",
            ["a:f", "a:g"],
        ),
        (
            // It could be the method of an object, which hides nothing.
            "a.ts",
            "function f() { function total() {} total() }\nfunction g() { total() }\nfunction total() {}",
            [", ?", "a:g, ?"],
        ),
    ] {
        let code = Code::new().file(path, text);
        assert_eq!(code.all_users(path, "total"), wanted, "{text}");
    }
    let only_local = Code::new().file("a.rs", "fn f() { fn total() {} } fn g() { total(); }");
    assert_eq!(only_local.users("a.rs", "total").0, [""; 0]);
}

/// The item keeps its users when an import gives it another name or hands it on.
#[test]
fn a_new_name_leads_to_the_old_item() {
    let code = Code::new()
        .file(
            "a.ts",
            "export function total() {}\nexport function sum() {}",
        )
        .file(
            "b.ts",
            "import { total as all } from './a'\nfunction f() { all() }",
        )
        .file("c.ts", "export { sum as plus } from './a'")
        .file(
            "d.ts",
            "import { plus } from './c'\nfunction g() { plus() }",
        )
        .file(
            "e.ts",
            "import * as c from './c'\nfunction h() { c.plus() }",
        );
    assert_eq!(
        code.users("a.ts", "total"),
        (vec!["b:f".to_owned()], vec![])
    );
    let doubtful = vec!["d:g".to_owned(), "e:h".to_owned()];
    assert_eq!(code.users("a.ts", "sum"), (vec![], doubtful));
}

/// `export { a as b }` gives the item a name that only other files know.
#[test]
fn an_export_with_a_new_name_leads_to_the_item() {
    let code = Code::new()
        .file(
            "a.ts",
            "function total() {}\nfunction all() {}\nfunction sum() {}\n\
             export { total as all, sum as default }",
        )
        .file(
            "b.ts",
            "import plus, { all } from './a'\nfunction f() { all() }\nfunction g() { plus() }",
        )
        .file("c.ts", "import { all } from './a'\nexport { all as every }")
        .file(
            "d.ts",
            "import { every } from './c'\nfunction h() { every() }",
        );
    let (certain, doubtful) = code.users("a.ts", "total");
    assert_eq!(certain, ["a", "b:f", "c"]);
    assert_eq!(doubtful, ["d:h"]);
    let own = code.users("a.ts", "all").0;
    assert_eq!(own, [""; 0], "it is not exported");
    assert_eq!(code.users("a.ts", "sum").0, ["a", "b:g"]);
}

/// A variant is no item of its own, so its name is a use of the type.
#[test]
fn a_variant_by_its_plain_name_is_a_use_of_its_type() {
    for (path, brings) in [
        ("b.rs", "use crate::a::Color::Red;"),
        ("b.rs", "use crate::a::Color::*;"),
        ("b.rs", "use crate::a::Color::{Blue, Red};"),
    ] {
        let code = Code::new()
            .file("lib.rs", "mod a; mod b;")
            .file("a.rs", "pub enum Color { Red, Blue } pub fn other() {}")
            .file(path, &format!("{brings}\nfn f() -> u8 {{ g(Red) }}"))
            .crate_at("lib.rs");
        assert_eq!(code.users("a.rs", "Color").0, ["b:f"], "{brings}");
    }
}

/// A block of methods is no use of its type, else no dead type could be found. It says apart which
/// type it is for.
#[test]
fn a_block_of_methods_knows_its_type() {
    let code = Code::new()
        .file("lib.rs", "mod a; mod b;")
        .file("a.rs", "pub struct Bag; pub trait Pack {} impl Bag {}")
        .file(
            "b.rs",
            "use crate::a::{Bag, Pack}; impl Pack for Bag {} impl Pack for u8 {}",
        )
        .crate_at("lib.rs");
    assert_eq!(code.users("a.rs", "Bag"), (vec![], vec![]));
    assert_eq!(code.users("a.rs", "Pack").0, ["b"]);
    assert_eq!(code.types_of_blocks("a.rs"), ["Bag"]);
    assert_eq!(code.types_of_blocks("b.rs"), ["Bag", "?"]);
}

/// A file without imports and exports can say what a package is, and the project takes its word.
#[test]
fn a_declared_module_is_found_by_its_name() {
    let code = |types: &str| {
        Code::new().file("types/shop.d.ts", types).file(
            "a.ts",
            "import { total } from 'shop'\nfunction f() { total() }",
        )
    };
    let own = "declare module \"shop\" { export function total(): number }";
    let users = code(own).users("types/shop.d.ts", "total");
    assert_eq!(users, (vec!["a:f".to_owned()], vec![]));
    // It adds something to a package from elsewhere.
    let graph = code(&format!("export {{}}\n{own}")).joined().1;
    assert_eq!((graph.edges.len(), graph.outside.len()), (0, 1));
}

/// With many users and many items of one name the users are kept once for the name.
#[test]
fn a_common_name_takes_linear_work() {
    let work = |count: usize| {
        let mut text = String::new();
        for row in 0..count {
            writeln!(
                text,
                "class A{row} {{ get() {{ return b.get() + get() }} }}"
            )
            .unwrap();
        }
        let code = Code::new().file("a.ts", &text);
        let (project, graph) = code.joined();
        let work = Code::work();
        let uses = super::name_uses(&project, &graph, &work).unwrap();
        super::super::call_links(&project, &graph, &uses, &work).unwrap();
        work.spent()
    };
    let (small, large) = (work(1_000), work(2_000));
    assert!(large <= small * 21 / 10, "{small} {large}");
}

/// Without an answer about an import nothing through it is certain, and no use is lost.
#[test]
fn an_import_that_fits_nothing_gives_doubtful_uses() {
    let code = Code::new()
        .file("lib/a.py", "def total(): pass")
        .file("b.py", "from ..none import total\ndef f(): total()");
    assert_eq!(
        code.users("lib/a.py", "total"),
        (vec![], vec!["b:f".to_owned()])
    );
}

/// `catch` is a word of the language, so the reader has no row for it as a name.
#[test]
fn a_word_of_the_language_as_a_method_has_users() {
    let code = Code::new()
        .file("a.ts", "class A { catch() {} }")
        .file("b.ts", "function f(a) { a.catch() }")
        .file("c.go", "package c\nfunc f() { catch() }");
    let users = vec!["b:f".to_owned(), "c:f".to_owned()];
    assert_eq!(code.users("a.ts", "catch"), (vec![], users));
}

/// Rust has a name for modules beside the one for functions, and a file can hand both on.
#[test]
fn a_function_with_the_name_of_its_module_has_users() {
    let code = Code::new()
        .file("lib.rs", "mod time; mod b;")
        .file("time/mod.rs", "mod sleep; pub use sleep::sleep;")
        .file("time/sleep.rs", "pub fn sleep() {}")
        .file("b.rs", "use crate::time::sleep; fn f() { sleep() }")
        .crate_at("lib.rs");
    assert_eq!(code.users("time/sleep.rs", "sleep").1, ["b:f"]);
}

/// Each system has a type of its own, and only one of them is there at a time.
#[test]
fn all_that_a_file_hands_on_under_one_name_has_users() {
    let twins = "#[cfg(unix)] pub use crate::a::Run; #[cfg(windows)] pub use crate::b::Run;";
    let code = Code::new()
        .file("lib.rs", "mod a; mod b; mod c; mod d;")
        .file("a.rs", "pub struct Run;")
        .file("b.rs", "pub struct Run;")
        .file("c.rs", twins)
        .file("d.rs", "use crate::c::Run; fn f(run: Run) {}")
        .crate_at("lib.rs");
    for path in ["a.rs", "b.rs"] {
        assert!(
            code.users(path, "Run").1.contains(&"d:f".to_owned()),
            "{path}"
        );
    }
}

/// Nobody knows which default the import means, so it can be each of them.
#[test]
fn an_unknown_default_is_a_doubtful_use_of_every_default() {
    let mut code = Code::new().file("z.ts", "import x from './gone'\nfunction f() { x() }");
    for row in 0..12 {
        let text = format!("function g{row}() {{}}\nexport default g{row}");
        code = code.file(&format!("a{row}.ts"), &text);
    }
    for row in 0..12 {
        let (_, doubtful) = code.users(&format!("a{row}.ts"), &format!("g{row}"));
        assert_eq!(doubtful, ["z:f"], "{row}");
    }
}

#[test]
fn a_declaration_that_is_the_default_has_certain_users() {
    for text in [
        "export default class Shop {}",
        "export default function Shop() {}",
        "export default abstract class Shop {}",
    ] {
        let code = Code::new()
            .file("a.ts", &format!("{text}\nexport function other() {{}}"))
            .file("b.ts", "import Own from './a'\nfunction f() { Own() }");
        assert_eq!(
            code.users("a.ts", "Shop"),
            (vec!["b:f".to_owned()], vec![]),
            "{text}"
        );
    }
}

/// Each file gives the item one more name.
#[test]
fn a_name_that_changes_twice_leads_to_the_item() {
    let code = Code::new()
        .file("a.ts", "function one() {}\nexport { one as two }")
        .file("b.ts", "export { two as three } from './a'")
        .file(
            "c.ts",
            "import { three } from './gone'\nfunction f() { three() }",
        );
    let (_, doubtful) = code.users("a.ts", "one");
    assert!(doubtful.contains(&"c:f".to_owned()), "{doubtful:?}");
}

/// What a bundler makes of a picture stands in a pattern for all of them.
#[test]
fn a_declared_pattern_and_a_whole_export_are_found() {
    let types = "declare module '*.svg' { const src: string; export default src }
declare module '*?raw' { const text: string; export default text }
declare module 'connect' { const connect: number; export = connect }";
    let code = Code::new()
        .file("types.d.ts", types)
        .file("b.ts", "export {}")
        .file(
            "a.ts",
            "import logo from './logo.svg'
import raw from './b?raw'
import connect from 'connect'
function f() { g(logo) }
function h() { g(raw) }
function k() { g(connect) }",
        );
    for (name, user) in [("src", "a:f"), ("text", "a:h"), ("connect", "a:k")] {
        let (certain, doubtful) = code.users("types.d.ts", name);
        assert!(
            [certain, doubtful].concat().contains(&user.to_owned()),
            "{name}"
        );
    }
}

/// No file has the word `default` here.
#[test]
fn a_whole_export_of_node_has_users() {
    let code = Code::new()
        .file("a.js", "function g() {}\nmodule.exports = g")
        .file("b.ts", "import own from './a'\nfunction f() { own() }");
    assert_eq!(code.users("a.js", "g").1, ["b:f"]);
}

/// The file of the module has the name too, from elsewhere. That is not what others get.
#[test]
fn a_module_that_imports_its_own_name_stays_certain() {
    let code = Code::new()
        .file("utils/__init__.py", "")
        .file(
            "utils/zone.py",
            "from datetime import zone\ndef now(): pass",
        )
        .file("b.py", "from utils import zone\ndef f(): zone.now()");
    assert_eq!(code.calls("b.py"), ["= utils/zone.py:2"]);
    // Another module of the same import has it too, and means the same.
    let code = code
        .file("utils/other.py", "from . import zone")
        .file("b.py", "from utils import other, zone\ndef f(): zone.now()");
    assert_eq!(code.calls("b.py"), ["= utils/zone.py:2"]);
}

#[test]
fn the_sums_say_how_sure_all_links_are() {
    let code = Code::new()
        .file("a.ts", "export function g() {}\nclass A { run() {} }")
        .file(
            "b.ts",
            "import { g } from './a'\nimport { gone } from './none'\nfunction f(a) { g(); a.run(); gone() }",
        );
    let (project, graph) = code.joined();
    let uses = super::name_uses(&project, &graph, &Code::work()).unwrap();
    let calls = super::super::call_links(&project, &graph, &uses, &Code::work()).unwrap();
    let count = |own: LinkCount| (own.certain, own.doubtful, own.missing);
    assert_eq!(count(calls.count()), (1, 1, 1));
    assert_eq!(count(uses.count()), (1, 1, 0));
}
