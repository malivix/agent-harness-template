//! Imports of Python.

use std::path::PathBuf;

use super::world::World;

fn shop() -> World {
    let mut world = World::new()
        .file(
            "src/shop/__init__.py",
            &["from .cart import total", "from . import text", "def start"],
        )
        .file("src/shop/cart.py", &["def total"])
        .files(&[
            "src/shop/text.py",
            "src/shop/deep/__init__.py",
            "src/shop/deep/end.py",
        ])
        .files(&["src/shop/plain/part.py", "tools/run.py", "tools/helper.py"])
        .package("shop", "", "", "requests google.cloud");
    world.settings.source_folders.push(PathBuf::from("src"));
    world
}

fn found(world: World, path: &str, lines: &[&str]) -> Vec<String> {
    world.file(path, lines).found(path)
}

#[test]
fn absolute_imports_start_at_a_source_folder() {
    let lines = [
        "import shop.cart",
        "import shop",
        "from shop.deep import end",
        "from shop.deep import Thing",
        "from shop.plain import part",
        "from shop.plain import nothing",
        "from shop.plain.part import x",
        "import shop.nothing",
        "import shop.cart.total",
    ];
    let wanted = [
        "src/shop/cart.py",
        "src/shop/__init__.py",
        "src/shop/deep/end.py",
        "src/shop/deep/__init__.py",
        "src/shop/plain/part.py",
        "?",
        "src/shop/plain/part.py",
        "?",
        "?",
    ];
    assert_eq!(found(shop(), "src/shop/text.py", &lines), wanted);
}

#[test]
fn dots_go_up_from_the_package() {
    let lines = [
        "from . import end",
        "from .. import cart",
        "from ..cart import total",
        "from .end import *",
        "from ...... import x",
        "from . import end, Other",
    ];
    let wanted = [
        "src/shop/deep/end.py",
        "src/shop/cart.py",
        "src/shop/cart.py",
        "src/shop/deep/end.py",
        "?",
        "src/shop/deep/__init__.py, src/shop/deep/end.py",
    ];
    assert_eq!(found(shop(), "src/shop/deep/other.py", &lines), wanted);
    assert_eq!(
        found(shop(), "src/shop/deep/__init__.py", &lines[..3]),
        wanted[..3]
    );
}

#[test]
fn an_attribute_of_the_package_comes_before_a_module() {
    // `total` is also a file here, and `text` is bound to the module itself.
    let world = shop().files(&["src/shop/total.py", "src/shop/start.py"]);
    let lines = [
        "from shop import total",
        "from shop import text",
        "from shop import start",
    ];
    let init = "src/shop/__init__.py";
    assert_eq!(
        found(world, "tools/run.py", &lines),
        [init, "src/shop/text.py", init]
    );
}

#[test]
fn packages_and_standard_modules_are_outside() {
    let lines = [
        "import os.path",
        "import requests.adapters",
        "import google.cloud.storage",
        "import undeclared",
        "import helper",
        "from __future__ import annotations",
    ];
    let wanted = [
        "out: os.path",
        "out: requests.adapters",
        "out: google.cloud.storage",
        "out: undeclared",
        "tools/helper.py",
        "out: __future__",
    ];
    assert_eq!(found(shop(), "tools/run.py", &lines), wanted);
    let open = found(shop().gap(), "tools/run.py", &lines);
    assert_eq!(open[3], "?", "an unread manifest could name it");
    assert_eq!((&*open[1], &*open[4]), (wanted[1], wanted[4]));
}

#[test]
fn a_file_with_a_standard_name_is_a_doubt() {
    let world = shop().files(&["tools/types.py", "tools/sys.py", "http/readme.py"]);
    let lines = ["import types", "import sys", "import http"];
    assert_eq!(
        found(world, "tools/run.py", &lines),
        ["?", "out: sys", "out: http"]
    );
}

#[test]
fn a_name_in_two_source_folders_is_a_doubt() {
    let mut world = shop().files(&["one/app/__init__.py", "two/app/__init__.py", "two/only.py"]);
    let folders = ["one", "two"].map(PathBuf::from);
    world.settings.source_folders.extend(folders);
    assert_eq!(
        found(world.clone(), "x/a.py", &["import app", "import only"]),
        ["?", "two/only.py"]
    );
    let near = found(world, "two/app/b.py", &["import app"]);
    assert_eq!(near, ["two/app/__init__.py"], "its own folder comes first");
}

#[test]
fn a_module_elsewhere_is_never_taken_for_a_package() {
    let world = shop().files(&["far/away/mystery.py", "data/x.csv"]);
    assert_eq!(
        found(world, "tools/run.py", &["import mystery", "import data"]),
        ["?", "?"]
    );
}

#[test]
fn a_stub_counts_only_without_code() {
    let world = shop().files(&[
        "tools/a.py",
        "tools/a.pyi",
        "tools/b.pyi",
        "tools/c.py",
        "tools/c/__init__.py",
    ]);
    let wanted = ["tools/a.py", "tools/b.pyi", "tools/c/__init__.py"];
    assert_eq!(
        found(world, "tools/run.py", &["import a", "import b", "import c"]),
        wanted
    );
}
