//! Folders and names of Python and Go.

use std::path::Path;

use super::world::world;
use crate::engine::answer::Reason;

#[test]
fn src_counts_when_no_folder_is_named() {
    let (_, settings) = world(&[
        ("a/pyproject.toml", "[project]\nname = \"Shop-A\"\n"),
        ("a/src/shop/__init__.py", ""),
        (
            "b/pyproject.toml",
            "[tool.setuptools.package-dir]\n\"\" = \"lib\"\n",
        ),
        ("b/src/x.py", ""),
        ("c/pyproject.toml", ""),
        ("c/src/__init__.py", ""),
        (
            "d/pyproject.toml",
            "[tool.pytest.ini_options]\npythonpath = [\"../out\", \"../../far\"]\n",
        ),
    ]);
    let expected = ["a/src", "b/lib", "out"].map(Path::new);
    assert_eq!(settings.source_folders, expected);
    assert_eq!(settings.packages[0].name, "shop_a");
    assert_eq!(settings.gaps, []);
}

#[test]
fn a_module_of_go_may_import_what_others_need() {
    let text = "module example.com/a\nrequire example.com/b v1.0.0\nrequire example.com/c v1.0.0 // indirect\n";
    let (_, settings) = world(&[("go.mod", text)]);
    let needs = settings.packages[0].dependencies.iter();
    let needs: Vec<&str> = needs.map(|own| own.name.as_str()).collect();
    assert_eq!(needs, ["example.com/b", "example.com/c"]);
}

#[test]
fn lists_for_pip_belong_to_the_package_of_their_folder() {
    let (_, settings) = world(&[
        (
            "a/pyproject.toml",
            "[project]\nname = \"shop\"\ndependencies = [\"one\"]\n",
        ),
        ("a/requirements-dev.txt", "two\n"),
        ("a/requirements/more.txt", "three\n"),
        ("b/requirements.txt", "four\n"),
        ("b/src/x.py", ""),
        ("b/setup.py", "import setuptools"),
    ]);
    let packages = settings.packages.iter().map(|own| {
        let needs = own.dependencies.iter().map(|need| need.name.as_str());
        (
            own.folder.to_str().unwrap(),
            own.name.as_str(),
            needs.collect(),
        )
    });
    let packages: Vec<(&str, &str, Vec<&str>)> = packages.collect();
    let expected = [
        ("a", "shop", vec!["one", "two", "three"]),
        ("b", "", vec!["four"]),
    ];
    assert_eq!(packages, expected);
    assert_eq!(settings.source_folders, [Path::new("b/src")]);
    // The names of its modules are the usual ones, so no import depends on that file.
    assert_eq!(settings.gaps, []);
}

#[test]
fn a_folder_with_another_name_than_its_package_is_a_gap() {
    let folders = |entry: &str| {
        let text = format!("[tool.setuptools.package-dir]\n{entry}\n");
        world(&[("pyproject.toml", &text), ("code/foo/a.py", "")]).1
    };
    let same = folders("\"foo\" = \"code/foo\"");
    assert_eq!(
        (same.source_folders, same.gaps.len()),
        (vec!["code".into()], 0)
    );
    let other = folders("\"foo\" = \"code/foo_impl\"");
    assert_eq!(other.gaps[0].reason, Reason::PartUnread);
    let named = world(&[(
        "setup.py",
        "from setuptools import setup\nsetup(package_dir={'foo': 'code/foo'})",
    )])
    .1;
    assert_eq!(named.gaps[0].reason, Reason::NotBuilt);
    let needs = world(&[
        ("Pipfile", "[packages]\n"),
        ("environment.yml", "dependencies: [numpy]"),
    ]);
    assert_eq!(needs.1.gaps, [], "they say nothing about modules");
}
