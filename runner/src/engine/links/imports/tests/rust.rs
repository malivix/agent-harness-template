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
    let beside = ["super::cart", "self::text", "super::super::x", "text::a"];
    let near = ["src/cart.rs", "src/util/text.rs", "?", "src/util/text.rs"];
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
        "out: ::core::mem",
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
    assert_eq!(found(shop(), "src/other.rs", &lines), wanted);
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
        .package("shop_a", "a", "", "")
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
        .package("shop", "", "src/lib.rs", "serde");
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
            .package("shop", "", "", "")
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
        .package("shop_core", "core", "", "")
        .package("app", "app", "", "base=shop_core json=serde_json");
    let wanted = ["core/src/one.rs", "out: json::Value", "core/src/one.rs"];
    assert_eq!(world.found("app/src/main.rs"), wanted);
}
