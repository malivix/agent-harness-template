//! Imports of TypeScript and JavaScript.

use super::world::World;

fn shop() -> World {
    World::new()
        .files(&[
            "app/src/a.ts",
            "app/src/b.tsx",
            "app/src/dir/index.ts",
            "app/src/data.json",
        ])
        .files(&[
            "app/src/old.js",
            "app/src/old.d.ts",
            "app/src/both.ts",
            "app/src/both.js",
        ])
        .files(&[
            "core/lib/main.ts",
            "core/util.ts",
            "core/package.json",
            "app/src/icon.svg",
        ])
        .package("@shop/app", "app", "", "react")
        .package("@shop/core", "core", "core/lib/main.ts", "")
}

fn found(world: World, path: &str, lines: &[&str]) -> Vec<String> {
    world.file(path, lines).found(path)
}

#[test]
fn a_path_is_a_file_then_with_an_ending_then_a_folder() {
    let lines = [
        "./a",
        "./a.js",
        "./b",
        "./b.jsx",
        "./dir",
        "./dir/",
        "./data.json",
        "./icon.svg?raw",
        "../src/a",
        "./none",
        "./dir/none",
        "../../../a",
        "./both",
        "./both.js",
        ".",
        "/a",
    ];
    let wanted = [
        "app/src/a.ts",
        "app/src/a.ts",
        "app/src/b.tsx",
        "app/src/b.tsx",
        "app/src/dir/index.ts",
        "app/src/dir/index.ts",
        "app/src/data.json",
        "app/src/icon.svg",
        "app/src/a.ts",
        "?",
        "?",
        "?",
        "app/src/both.ts",
        "app/src/both.ts",
        "?",
        "?",
    ];
    assert_eq!(found(shop(), "app/src/x.ts", &lines), wanted);
}

#[test]
fn javascript_takes_what_is_written_first() {
    let lines = ["./both.js", "./both", "./a.js", "./old"];
    let wanted = [
        "app/src/both.js",
        "app/src/both.js",
        "app/src/a.ts",
        "app/src/old.js",
    ];
    assert_eq!(found(shop(), "app/src/x.mjs", &lines), wanted);
}

#[test]
fn types_lead_to_the_code_too() {
    let wanted = ["app/src/old.d.ts, app/src/old.js"; 2];
    assert_eq!(
        found(shop(), "app/src/x.tsx", &["./old", "./old.js"]),
        wanted
    );
}

#[test]
fn a_name_is_a_package_of_the_project_or_from_outside() {
    let lines = [
        "@shop/core",
        "@shop/core/util",
        "@shop/core/none",
        "react",
        "react/jsx-runtime",
        "node:fs",
        "fs/promises",
        "undeclared",
        "#own",
        "@/a",
        "~/a",
        "app/src/a",
        "@shop/other",
    ];
    let wanted = [
        "core/lib/main.ts",
        "core/util.ts",
        "?",
        "out: react",
        "out: react/jsx-runtime",
        "out: node:fs",
        "out: fs/promises",
        "out: undeclared",
        "?",
        "?",
        "?",
        "?",
        "out: @shop/other",
    ];
    assert_eq!(found(shop(), "app/src/x.ts", &lines), wanted);
    let open = found(shop().gap(), "app/src/x.ts", &lines);
    assert_eq!(
        (&*open[7], &*open[12]),
        ("?", "?"),
        "an unread manifest could name them"
    );
    assert_eq!(
        (&*open[0], &*open[3], &*open[5]),
        (wanted[0], wanted[3], wanted[5])
    );
}

#[test]
fn aliases_that_were_not_read_count_below_their_folder() {
    let of = |config: &str| {
        found(
            shop().gap_in(config),
            "app/src/x.ts",
            &["undeclared", "react"],
        )
    };
    for around in [
        "tsconfig.json",
        "app/jsconfig.json",
        "app/src/tsconfig.json",
    ] {
        assert_eq!(of(around), ["?", "out: react"], "{around}");
    }
    let read = ["out: undeclared", "out: react"];
    assert_eq!(of("core/tsconfig.json"), read);
    assert_eq!(of("no/source/tsconfig.json"), read);
    assert_eq!(of("core/package.json")[0], "?", "it may have that name");
}

#[test]
fn the_longest_alias_of_the_nearest_folder_wins() {
    let world = shop()
        .files(&["app/other/a.ts", "app/src/dir/deep.ts"])
        .alias("app", "*", &["app/none/*"])
        .alias("app", "@/*", &["app/gone/*", "app/src/*"])
        .alias("app", "@/dir/*", &["app/src/dir/*"])
        .alias("app", "one", &["app/other/a"])
        .alias("", "@/*", &["core/*"]);
    let lines = [
        "@/a",
        "@/dir/deep",
        "one",
        "@/none",
        "react",
        "undeclared",
        "@/util",
    ];
    let wanted = [
        "app/src/a.ts",
        "app/src/dir/deep.ts",
        "app/other/a.ts",
        "?",
        "out: react",
        "out: undeclared",
        "?",
    ];
    assert_eq!(found(world.clone(), "app/src/x.ts", &lines), wanted);
    assert_eq!(found(world, "core/x.ts", &["@/util"]), ["core/util.ts"]);
}

#[test]
fn two_packages_with_one_name_are_a_doubt() {
    let world = shop()
        .files(&["copy/index.ts"])
        .package("@shop/core", "copy", "", "");
    assert_eq!(found(world.clone(), "app/src/x.ts", &["@shop/core"]), ["?"]);
    assert_eq!(
        found(world, "copy/x.ts", &["@shop/core"]),
        ["copy/index.ts"]
    );
}

#[test]
fn a_package_above_lends_what_it_needs() {
    let world = shop()
        .files(&["tool.ts"])
        .package("root", "", "", "lodash")
        .gap();
    assert_eq!(
        found(world, "app/src/x.ts", &["lodash", "react"]),
        ["out: lodash", "out: react"]
    );
}

/// A bundler can look for modules in any folder around the code, and its settings are a program.
#[test]
fn own_folders_are_never_outside() {
    let world = shop().files(&["app/src/lib/a.ts", "app/src/pages/deep/p.ts"]);
    let lines = ["lib/a", "pages/none", "deep/p", "react/x", "undeclared"];
    let wanted = ["?", "?", "out: deep/p", "out: react/x", "out: undeclared"];
    let near = found(world.clone(), "app/src/x.ts", &lines);
    assert_eq!(near, wanted);
    assert_eq!(
        found(world.clone(), "app/src/pages/x.ts", &lines)[..2],
        ["?", "?"]
    );
    assert_eq!(found(world, "app/test/x.ts", &lines), wanted);
}

/// `null` in `exports` takes a path away, also when a file stands there.
#[test]
fn an_alias_without_targets_ends_the_search() {
    let world = shop().alias("", "@shop/core/util", &[]);
    let lines = ["@shop/core/util", "@shop/core"];
    assert_eq!(
        found(world, "app/src/x.ts", &lines),
        ["?", "core/lib/main.ts"]
    );
}
