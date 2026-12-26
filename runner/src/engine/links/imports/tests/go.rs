//! Imports of Go.

use super::world::World;

fn shop() -> World {
    World::new()
        .files(&[
            "main.go",
            "cart/a.go",
            "cart/b_linux.go",
            "cart/a_test.go",
            "cart/_old.go",
        ])
        .files(&[
            "cart/readme.md",
            "only/x_test.go",
            "tool/go.mod",
            "tool/run/run.go",
        ])
        .package(
            "example.com/shop",
            "",
            "",
            "github.com/x/y gopkg.in/yaml.v3",
        )
        .package("example.com/shop/tool/v2", "tool", "", "")
}

fn found(world: World, path: &str, lines: &[&str]) -> Vec<String> {
    world.file(path, lines).found(path)
}

#[test]
fn a_package_is_all_files_of_its_folder() {
    let lines = [
        "example.com/shop/cart",
        "example.com/shop",
        "example.com/shop/only",
        "example.com/shop/none",
        "example.com/shop/tool/v2/run",
        "example.com/shop/tool/run",
    ];
    let wanted = [
        "cart/a.go, cart/b_linux.go",
        "main.go",
        "?",
        "?",
        "tool/run/run.go",
        "?",
    ];
    assert_eq!(found(shop(), "x/x.go", &lines), wanted);
}

#[test]
fn a_test_can_import_its_own_folder() {
    let wanted = ["cart/a.go, cart/b_linux.go"];
    assert_eq!(
        found(shop(), "cart/z_test.go", &["example.com/shop/cart"]),
        wanted
    );
}

#[test]
fn other_modules_and_the_standard_library_are_outside() {
    let lines = [
        "fmt",
        "encoding/json",
        "C",
        "github.com/x/y/z",
        "github.com/new/one",
        "corp/tool",
        "./cart",
    ];
    let wanted = [
        "out: fmt",
        "out: encoding/json",
        "out: C",
        "out: github.com/x/y/z",
        "out: github.com/new/one",
        "?",
        "?",
    ];
    assert_eq!(found(shop(), "x/x.go", &lines), wanted);
    let open = found(shop().gap(), "x/x.go", &lines);
    assert_eq!((&*open[3], &*open[4]), (wanted[3], "?"));
    // A manifest of another language says nothing about modules of Go.
    let with_gap = |manifest| found(shop().gap_in(manifest), "x/x.go", &lines);
    assert_eq!(with_gap("web/package.json"), wanted);
    assert_eq!(with_gap("tool/go.mod")[4], "?");
}
