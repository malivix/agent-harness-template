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

/// A folder with code needs no `__init__.py` to be a package: <https://peps.python.org/pep-0420/>.
#[test]
fn own_code_without_a_manifest_is_never_outside() {
    let world = World::new().files(&[
        "services/api/app/models.py",
        "services/api/src2/util.py",
        "services/web/app/other.py",
        "shared/helpers/db.py",
        "docker/run/start.py",
    ]);
    let found = |path: &str, line: &str| found(world.clone(), path, &[line]).concat();
    let main = "services/api/app/main.py";
    let models = "services/api/app/models.py";
    assert_eq!(found(main, "from app.models import M"), models);
    let test = "services/api/tests/test_main.py";
    assert_eq!(found(test, "from app.models import M"), models);
    let util = "services/api/src2/util.py";
    assert_eq!(found(models, "from src2.util import x"), util);
    // No folder above the file holds it, so only the program knows the way.
    assert_eq!(found("jobs/run.py", "from helpers.db import connect"), "?");
    assert_eq!(found("jobs/run.py", "from app.models import M"), "?");
    // The folder of that name holds no such module.
    assert_eq!(found("run.py", "import docker.client"), "?");
    assert_eq!(found("run.py", "import requests"), "out: requests");
    // Two folders above hold the name.
    let both = world.files(&["services/app/more.py"]);
    let lines = ["from app.models import M"];
    assert_eq!(both.file(test, &lines).found(test), ["?"]);
}

/// `cache/redis.py` asks for the package `redis`, and not for itself.
#[test]
fn a_module_beside_a_module_of_a_package_is_not_meant() {
    let world = World::new().files(&["app/__init__.py", "app/cache/__init__.py"]);
    let found = found(world, "app/cache/redis.py", &["import redis"]);
    assert_eq!(found, ["?"]);
}

/// Folders and installed packages of one name are one package for Python.
#[test]
fn a_folder_does_not_hide_the_package_of_its_name() {
    let world = World::new()
        .files(&["pyproject.toml", "docs/telemetry/two.py", "other.py"])
        .package("shop", "", "", "telemetry_api");
    let lines = [
        "from telemetry import trace",
        "from telemetry.sdk import x",
        "import telemetry",
    ];
    let wanted = ["out: telemetry", "out: telemetry.sdk", "out: telemetry"];
    let one = "docs/telemetry/one.py";
    assert_eq!(found(world.clone(), one, &lines), wanted);
    assert_eq!(
        found(world, "docs/a.py", &["from telemetry import two"]),
        ["docs/telemetry/two.py"]
    );
    let without = World::new().files(&["docs/telemetry/two.py"]);
    assert_eq!(found(without, one, &lines), ["?", "?", "?"]);
}

#[test]
fn the_own_name_of_a_project_is_never_outside() {
    let world = World::new()
        .files(&["code/foo_impl/b.py"])
        .package("foo", "", "", "");
    let lines = ["import foo", "import foo.b", "import bar"];
    let found = found(world, "code/foo_impl/a.py", &lines);
    assert_eq!(found, ["?", "?", "out: bar"]);
}
