//! Imports of Rust.

use super::world::World;

fn shop() -> World {
    World::new()
        .file("src/lib.rs", &["mod cart;", "mod util;", "fn start"])
        .file("src/cart.rs", &["mod line;", "fn total"])
        .file("src/cart/line.rs", &["fn price"])
        .file("src/util/mod.rs", &["mod text;", "fn trim"])
        .file("src/util/text.rs", &[])
}

fn found(world: World, path: &str, lines: &[&str]) -> Vec<String> {
    let world = world.file(path, lines);
    world.package("shop", "", "src/lib.rs", "serde").found(path)
}

#[test]
fn a_path_ends_at_the_last_module() {
    let lines = [
        "crate::cart::line::price",
        "crate::cart::total",
        "crate::cart {line, total}",
        "crate::util::text {self}",
        "crate::util::text {*}",
        "crate::start",
    ];
    let wanted = [
        "src/cart/line.rs",
        "src/cart.rs",
        "src/cart.rs, src/cart/line.rs",
        "src/util/text.rs",
        "src/util/text.rs",
        "src/lib.rs",
    ];
    assert_eq!(found(shop(), "src/util/deep.rs", &lines), wanted);
}

#[test]
fn super_and_self_count_from_the_module_of_the_file() {
    let deep = [
        "super::total",
        "super::super::util::trim",
        "self::part::x",
        "part {x}",
    ];
    let world = shop().files(&["src/cart/line/part.rs"]);
    let wanted = [
        "src/cart.rs",
        "src/util/mod.rs",
        "src/cart/line/part.rs",
        "src/cart/line/part.rs",
    ];
    assert_eq!(found(world, "src/cart/line.rs", &deep), wanted);
    let text = "src/util/text.rs";
    let beside = [
        "mod text;",
        "super::cart",
        "self::text",
        "super::super::x",
        "text::a",
    ];
    let near = [text, "src/cart.rs", text, "?", text];
    assert_eq!(found(shop(), "src/util/mod.rs", &beside), near);
}

#[test]
fn super_in_a_module_of_the_file_is_the_file() {
    let lines = [
        "fn price",
        "mod tests {",
        "super {*}",
        "super::super::total",
        "super::price",
        "mod deep {",
        "super::super::price",
        "}",
        "}",
        "super::total",
    ];
    let own = "src/cart/line.rs";
    let wanted = [own, "src/cart.rs", own, own, "src/cart.rs"];
    assert_eq!(found(shop(), own, &lines), wanted);
}

#[test]
fn packages_come_before_modules_of_the_same_name() {
    let world = shop().files(&["src/serde.rs", "src/std.rs"]);
    let lines = [
        "std::fmt",
        "serde::Deserialize",
        "serde_json::Value",
        "::core::mem",
        "alloc::vec",
    ];
    let wanted = [
        "out: std::fmt",
        "out: serde::Deserialize",
        "?",
        "out: core::mem",
        "out: alloc::vec",
    ];
    assert_eq!(found(world, "src/lib.rs", &lines), wanted);
}

#[test]
fn another_import_of_the_module_is_followed() {
    let lines = [
        "crate::util {text as words}",
        "words::Word",
        "std::io",
        "io::Read",
        "a::b",
        "b::a",
        "self::words::Other",
        "crate::cart {*}",
        "line::price",
    ];
    let world = shop().file("src/cart.rs", &["pub mod line;", "fn total"]);
    let wanted = [
        "src/util/text.rs",
        "src/util/text.rs",
        "out: std::io",
        "out: std::io",
        "?",
        "?",
        "src/util/text.rs",
        "src/cart.rs",
        "src/cart/line.rs",
    ];
    assert_eq!(found(world, "src/other.rs", &lines), wanted);
}

#[test]
fn crates_of_one_workspace_meet_at_the_library() {
    let world = World::new()
        .file("a/src/lib.rs", &["mod one;"])
        .files(&["a/src/one.rs", "b/src/main.rs"])
        .file(
            "b/src/main.rs",
            &["shop_a::one::X", "shop_a::Y", "shop_b::Z", "shop_a"],
        )
        .package("shop_a", "a", "a/src/lib.rs", "")
        .package("shop_b", "b", "b/src/main.rs", "shop_a");
    let wanted = ["a/src/one.rs", "a/src/lib.rs", "?", "a/src/lib.rs"];
    assert_eq!(
        world.found("b/src/main.rs"),
        wanted,
        "a program is no library"
    );
}

#[test]
fn tests_and_programs_are_crates_of_their_own() {
    let world = shop()
        .file(
            "tests/all.rs",
            &[
                "mod common;",
                "serde::X",
                "shop::cart::total",
                "common::make",
                "crate::common::make",
            ],
        )
        .file(
            "tests/common/mod.rs",
            &["super::helper", "crate::common::x"],
        )
        .files(&["tests/serde.rs"])
        .file("src/main.rs", &["shop::start", "crate::own", "fn own"])
        .package(
            "shop",
            "",
            "src/lib.rs src/main.rs tests/all.rs tests/serde.rs",
            "serde",
        );
    let own = "tests/common/mod.rs";
    assert_eq!(
        world.found("tests/all.rs"),
        [own, "out: serde::X", "src/cart.rs", own, own]
    );
    assert_eq!(world.found(own), ["tests/all.rs", own]);
    assert_eq!(world.found("src/main.rs"), ["src/lib.rs", "src/main.rs"]);
}

#[test]
fn a_root_is_known_only_through_mod() {
    // Library and program share a folder. The module belongs to the one that declares it.
    let world = |main: &[&str]| {
        shop()
            .file("src/cart/line.rs", &["crate::start"])
            .file("src/main.rs", main)
            .package("shop", "", "src/lib.rs src/main.rs", "")
    };
    assert_eq!(world(&[]).found("src/cart/line.rs"), ["src/lib.rs"]);
    let both = world(&["mod cart;"]).found("src/cart/line.rs");
    assert_eq!(both, ["src/lib.rs, src/main.rs"]);
    let nobody = world(&[]).file("src/lib.rs", &["fn start"]);
    assert_eq!(nobody.found("src/cart/line.rs"), ["?"]);
}

#[test]
fn a_module_without_its_file_is_a_doubt() {
    // A build can make `made.rs`.
    let world = shop()
        .file(
            "src/lib.rs",
            &["mod made;", "mod here {", "fn x", "}", "mod util;"],
        )
        .files(&["src/gone/part.rs"]);
    let lines = [
        "crate::made::X",
        "crate::made",
        "crate::here::x",
        "crate::here::y",
        "crate::gone::part::X",
        "crate::gone::X",
    ];
    let wanted = ["?", "?", "src/lib.rs", "?", "src/gone/part.rs", "?"];
    assert_eq!(found(world, "src/util/text.rs", &lines), wanted);
}

#[test]
fn an_older_edition_starts_at_the_crate() {
    let wanted = ["src/cart.rs", "?"];
    assert_eq!(
        found(shop(), "src/util/text.rs", &["cart::total", "nothing::x"]),
        wanted
    );
}

#[test]
fn without_a_manifest_only_the_near_is_certain() {
    let world = shop().file(
        "src/cart.rs",
        &[
            "line::x",
            "self::line::x",
            "crate::util::x",
            "super::x",
            "std::x",
        ],
    );
    let wanted = [
        "src/cart/line.rs",
        "src/cart/line.rs",
        "?",
        "?",
        "out: std::x",
    ];
    assert_eq!(world.found("src/cart.rs"), wanted);
}

#[test]
fn a_mod_line_leads_to_its_file_and_never_to_a_package() {
    let lines = [
        "mod std;",
        "mod serde;",
        "mod cart;",
        "mod util;",
        "mod gone;",
    ];
    let world = shop().files(&["src/std.rs", "src/serde/mod.rs"]);
    let wanted = [
        "src/std.rs",
        "src/serde/mod.rs",
        "src/cart.rs",
        "src/util/mod.rs",
        "?",
    ];
    assert_eq!(found(world, "src/lib.rs", &lines), wanted);
}

#[test]
fn a_mod_line_inside_of_a_module_looks_below_it() {
    let world = shop().files(&["src/cart/deep/line.rs", "src/cart/deep/far.rs"]);
    let lines = [
        "mod deep {",
        "mod line;",
        "mod far; line.rs",
        "}",
        "mod far; line.rs",
    ];
    let wanted = ["src/cart/deep/line.rs", "src/cart/deep/line.rs", "?"];
    assert_eq!(found(world, "src/cart.rs", &lines), wanted);
}

#[test]
fn a_path_attribute_moves_the_file_of_a_module() {
    let world = shop().files(&[
        "src/a.rs",
        "src/os/unix.rs",
        "src/os/deep.rs",
        "src/os/other.rs",
    ]);
    let world = world.file("src/os/unix.rs", &["mod deep;"]);
    let lines = [
        "mod a; os/unix.rs",
        "a::X",
        "a::deep::X",
        "mod b; os/unix.rs",
        "mod b; os/other.rs",
        "b::X",
        "mod c; ../../out.rs",
        "c::X",
    ];
    let (unix, deep, other) = ("src/os/unix.rs", "src/os/deep.rs", "src/os/other.rs");
    let wanted = [unix, unix, deep, unix, other, "?", "?", "?"];
    assert_eq!(found(world, "src/lib.rs", &lines), wanted);
}

#[test]
fn an_extern_crate_is_never_a_module() {
    let world = shop().files(&["src/serde.rs", "src/log.rs"]);
    let lines = [
        "extern serde as data",
        "extern log",
        "extern alloc",
        "extern self as shop",
        "data::X",
        "mod log;",
    ];
    let wanted = [
        "out: serde",
        "?",
        "out: alloc",
        "src/lib.rs",
        "out: serde",
        "src/log.rs",
    ];
    assert_eq!(found(world, "src/lib.rs", &lines), wanted);
}

#[test]
fn a_package_can_have_another_name_in_imports() {
    let world = World::new()
        .files(&["core/src/lib.rs", "core/src/one.rs"])
        .file("core/src/lib.rs", &["mod one;"])
        .file(
            "app/src/main.rs",
            &["base::one::X", "json::Value", "shop_core::one::X"],
        )
        .package("shop_core", "core", "core/src/lib.rs", "")
        .package(
            "app",
            "app",
            "app/src/main.rs",
            "base=shop_core json=serde_json",
        );
    // By its own name it is no dependency, so the last line does not compile.
    let wanted = ["core/src/one.rs", "out: json::Value", "?"];
    assert_eq!(world.found("app/src/main.rs"), wanted);
}

/// With `autotests = false` a file in `tests/` can be a module of the only test.
#[test]
fn a_file_in_tests_is_a_crate_only_when_the_manifest_says_so() {
    let world = |entries: &str| {
        World::new()
            .file("src/lib.rs", &[])
            .file("tests/all.rs", &["mod cart;", "mod util;", "fn start"])
            .file("tests/cart.rs", &["crate::util::x", "super::start"])
            .file("tests/util.rs", &["fn x"])
            .package("shop", "", entries, "")
            .found("tests/cart.rs")
    };
    let one = world("src/lib.rs tests/all.rs");
    assert_eq!(one, ["tests/util.rs", "tests/all.rs"]);
    let each = world("src/lib.rs tests/all.rs tests/cart.rs tests/util.rs");
    assert_eq!(each, ["?", "?"]);
}

/// The registry has a package with the name of one here, and the manifest wants that one.
#[test]
fn a_dependency_from_elsewhere_is_not_the_package_here() {
    let world = |needs: &str| {
        World::new()
            .file("app/src/lib.rs", &["tools::run"])
            .file("tools/src/lib.rs", &["fn run"])
            .package("tools", "tools", "tools/src/lib.rs", "")
            .package("app", "app", "app/src/lib.rs", needs)
            .found("app/src/lib.rs")
    };
    assert_eq!(world("tools"), ["tools/src/lib.rs"]);
    assert_eq!(world("tools=-"), ["out: tools::run"]);
}

#[test]
fn only_a_build_script_sees_what_is_needed_to_build() {
    let world = World::new()
        .file("app/src/lib.rs", &["mod version;", "version::Version"])
        .file("app/src/version.rs", &["struct Version"])
        .file(
            "app/build.rs",
            &["mod steps;", "version::stamp", "serde::X"],
        )
        .file("app/steps.rs", &["version::stamp"])
        .file("version/src/lib.rs", &["fn stamp"])
        .package("version", "version", "version/src/lib.rs", "")
        .package(
            "app",
            "app",
            "app/src/lib.rs build:app/build.rs",
            "build:version serde",
        );
    let (own, other) = ("app/src/version.rs", "version/src/lib.rs");
    assert_eq!(world.found("app/src/lib.rs"), [own, own]);
    assert_eq!(world.found("app/build.rs"), ["app/steps.rs", other, "?"]);
    assert_eq!(world.found("app/steps.rs"), [other]);
}

/// `use common::X` beside `mod common;` and a package `common` does not compile (E0659).
#[test]
fn a_name_of_a_package_and_of_a_module_beside_is_a_doubt() {
    let world = World::new()
        .file("app/src/lib.rs", &[])
        .file(
            "app/tests/all.rs",
            &[
                "mod common;",
                "::common::Shared",
                "common::Shared",
                "self::common::local",
            ],
        )
        .file("app/tests/common/mod.rs", &["fn local"])
        .file("common/src/lib.rs", &["struct Shared"])
        .package("common", "common", "common/src/lib.rs", "")
        .package("app", "app", "app/src/lib.rs app/tests/all.rs", "common");
    let own = "app/tests/common/mod.rs";
    let wanted = [own, "common/src/lib.rs", "?", own];
    assert_eq!(world.found("app/tests/all.rs"), wanted);
}

/// A path goes on behind a module or a type, and never behind a function.
#[test]
fn a_function_does_not_hide_the_module_that_an_import_brings() {
    let world = shop()
        .file("src/b.rs", &["mod kind {", "struct Real", "}"])
        .file("src/lib.rs", &["mod b;", "mod shadow;"]);
    let lines = ["crate::b::kind", "fn kind", "kind::Real"];
    let wanted = ["src/b.rs", "src/b.rs"];
    assert_eq!(found(world, "src/shadow.rs", &lines), wanted);
}

#[test]
fn a_module_in_the_file_comes_before_a_file_that_nobody_declares() {
    let world = shop().files(&["src/inl/unix.rs"]);
    let lines = ["mod unix {", "struct Inline", "}", "self::unix::Inline"];
    assert_eq!(found(world, "src/inl.rs", &lines), ["src/inl.rs"]);
}

/// Nothing in the text has the name, but the code compiles, so a macro made the module.
#[test]
fn a_file_that_nobody_declares_is_a_module_only_without_another_way() {
    let world = |lines: &[&str]| {
        let world = shop().file("src/util/mod.rs", lines);
        found(world, "src/cart/line.rs", &["crate::util::text::X"])
    };
    assert_eq!(world(&[]), ["src/util/text.rs"]);
    assert_eq!(world(&["fn text"]), ["?"]);
    assert_eq!(
        world(&["crate::cart {*}"]),
        ["src/util/mod.rs"],
        "the star can bring it"
    );
}

#[test]
fn a_star_brings_only_what_can_be_seen_and_only_when_no_other_can() {
    let world = |a: &[&str], b: &[&str]| {
        shop().file("src/a.rs", a).file("src/b.rs", b).file(
            "src/lib.rs",
            &["mod a;", "mod b;", "mod util;", "mod stars;"],
        )
    };
    let lines = ["crate::a {*}", "crate::b {*}", "kind::Real"];
    let last = |own: World| found(own, "src/stars.rs", &lines)[2].clone();
    let b = ["mod kind {", "struct Real", "}"];
    let private = world(&["crate::util as kind", "struct Other"], &b);
    assert_eq!(last(private), "src/b.rs");
    let both = world(&["pub crate::util as kind"], &b);
    assert_eq!(last(both), "?");
    let unknown = world(&["pub serde {*}"], &b);
    assert_eq!(last(unknown), "?", "its own star can bring it too");
}

#[test]
fn a_star_of_a_module_around_brings_also_what_is_private() {
    let lines = ["crate::util", "mod tests {", "super {*}", "util::X", "}"];
    let own = "src/own.rs";
    assert_eq!(found(shop(), own, &lines), ["src/util/mod.rs", own, own]);
}

/// `mod run; pub use run::run;` is common. From outside the name is the function.
#[test]
fn a_function_with_the_name_of_its_private_module_is_found_where_it_is_handed_on() {
    let world = |lines: &[&str]| {
        shop()
            .file("src/job.rs", lines)
            .file("src/job/run.rs", &["fn run"])
    };
    let lines = ["crate::job::run", "crate::job::run::run"];
    let (job, run) = ("src/job.rs", "src/job/run.rs");
    let private = world(&["mod run;", "pub run {run}"]);
    assert_eq!(found(private.clone(), "src/cart.rs", &lines), [job, job]);
    let below = found(private, run, &["fn run", "super::run"]);
    assert_eq!(below, [run], "below it the module can be seen");
    let open = world(&["pub mod run;", "pub run {run}"]);
    assert_eq!(found(open, "src/cart.rs", &lines), [run, run]);
}
