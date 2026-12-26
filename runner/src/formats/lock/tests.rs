//! The packages of each lock file and what they need.

use std::path::Path;
use std::sync::Arc;

use super::super::{FormatFile, Formats, LockedPackage, SettingText, YamlNode, YamlTree};
use super::pnpm;
use crate::engine::Work;
use crate::engine::answer::Reason;
use crate::engine::facts::FactSet;

fn read(path: &str, text: &str) -> Result<Vec<LockedPackage>, Reason> {
    let path: Arc<Path> = Arc::from(Path::new(path));
    let mut formats = Formats::default();
    let work = Work::new(u64::MAX, None, FactSet::ALL);
    formats.read(&FormatFile { path: &path, text }, &work);
    match formats.gaps.first() {
        Some(gap) => Err(gap.reason),
        None => Ok(formats.locks.swap_remove(0).packages),
    }
}

/// Name, version, source and needs of each package.
type Short<'a> = (&'a str, &'a str, Option<&'a str>, &'a [u32]);

fn short(packages: &[LockedPackage]) -> Vec<Short<'_>> {
    let rows = packages.iter().map(|own| {
        let source = own.source.as_deref();
        (
            own.name.as_str(),
            own.version.as_str(),
            source,
            own.needs.as_deref().unwrap_or_default(),
        )
    });
    rows.collect()
}

#[test]
fn a_crate_of_the_project_can_have_the_version_of_one_outside() {
    let text = r#"
version = 4
[[package]]
name = "a"
version = "1.0.0"
dependencies = ["b 1.0.0", "b 2.0.0", "c"]
[[package]]
name = "b"
version = "1.0.0"
[[package]]
name = "b"
version = "1.0.0"
source = "registry+https://example.com"
checksum = "ff"
dependencies = ["c"]
[[package]]
name = "b"
version = "2.0.0"
source = "registry+https://example.com"
dependencies = ["b 1.0.0 (registry+https://example.com)"]
[[package]]
name = "c"
version = "0.1.0"
source = "git+https://example.com/c#0a"
"#;
    let packages = read("Cargo.lock", text).unwrap();
    let registry = Some("registry+https://example.com");
    let expected: [Short<'_>; 5] = [
        ("a", "1.0.0", None, &[1, 3, 4]),
        ("b", "1.0.0", None, &[]),
        ("b", "1.0.0", registry, &[4]),
        ("b", "2.0.0", registry, &[2]),
        ("c", "0.1.0", Some("git+https://example.com/c#0a"), &[]),
    ];
    assert_eq!(short(&packages), expected);
    assert_eq!(packages[2].line, 10);
}

#[test]
fn a_need_without_a_package_is_not_known() {
    let cargo = "[[package]]\nname = \"a\"\nversion = \"1\"\ndependencies = [\"b\"]\n";
    assert_eq!(read("Cargo.lock", cargo), Err(Reason::UnknownForm));
    let old = "[[package]]\nname = \"a\"\nversion = \"1\"\n[metadata]\n";
    assert_eq!(read("Cargo.lock", old), Err(Reason::UnknownForm));
    let npm = r#"{"packages": {"": {"dependencies": {"a": "1"}}}}"#;
    assert_eq!(read("package-lock.json", npm), Err(Reason::UnknownForm));
    let old_npm = r#"{"lockfileVersion": 1, "dependencies": {}}"#;
    assert_eq!(read("package-lock.json", old_npm), Err(Reason::UnknownForm));
    let uv = "version = 1\n[[package]]\nname = \"a\"\nversion = \"1\"\nsource = { virtual = \".\" }\ndependencies = [{ name = \"b\" }]\n";
    assert_eq!(read("uv.lock", uv), Err(Reason::UnknownForm));
    assert_eq!(read("uv.lock", "version = 2"), Err(Reason::UnknownForm));
    assert_eq!(read("go.sum", "a v1"), Err(Reason::UnknownForm));
    assert_eq!(read("yarn.lock", ""), Err(Reason::NotBuilt));
}

#[test]
fn go_names_hashes_of_whole_modules() {
    let text = "example.com/a v1.0.0 h1:aa=\nexample.com/a v1.0.0/go.mod h1:bb=\nexample.com/b v1.0.0/go.mod h1:cc=\n";
    let packages = read("go.sum", text).unwrap();
    assert_eq!(
        short(&packages),
        [("example.com/a", "v1.0.0", Some("registry"), &[][..])]
    );
    assert_eq!(packages[0].needs, None, "no link is not the same as nobody");
}

#[test]
fn npm_takes_the_nearest_package_of_a_name() {
    let text = r#"{"lockfileVersion": 3, "packages": {
"": {"name": "shop", "version": "1.0.0", "dependencies": {"a": "1", "core": "*"}, "optionalDependencies": {"gone": "1"}},
"node_modules/a": {"version": "1.0.0", "resolved": "https://example.com/a", "integrity": "sha512-a", "dependencies": {"@x/b": "2"}},
"node_modules/a/node_modules/@x/b": {"version": "2.0.0", "peerDependencies": {"none": "1"}},
"node_modules/@x/b": {"version": "1.0.0", "dependencies": {"a": "1"}},
"node_modules/core": {"resolved": "packages/core", "link": true},
"packages/core": {"version": "0.1.0", "devDependencies": {"@x/b": "1"}}}}"#;
    let packages = read("package-lock.json", text).unwrap();
    let expected: [Short<'_>; 5] = [
        ("shop", "1.0.0", None, &[1, 4]),
        ("a", "1.0.0", Some("https://example.com/a"), &[2]),
        ("@x/b", "2.0.0", Some("registry"), &[]),
        ("@x/b", "1.0.0", Some("registry"), &[1]),
        ("packages/core", "0.1.0", None, &[3]),
    ];
    assert_eq!(short(&packages), expected);
}

#[test]
fn uv_names_the_version_when_there_are_several() {
    let text = r#"
version = 1
[[package]]
name = "shop"
source = { editable = "." }
dependencies = [{ name = "a", version = "1.0", source = { registry = "https://example.com" } }]
[package.optional-dependencies]
fast = [{ name = "b", marker = "sys_platform == 'linux'" }]
[package.dev-dependencies]
test = [{ name = "a", version = "2.0" }, { name = "b" }]
[[package]]
name = "a"
version = "1.0"
source = { registry = "https://example.com" }
sdist = { url = "https://example.com/a", hash = "sha256:aa" }
[[package]]
name = "a"
version = "2.0"
source = { registry = "https://example.com" }
wheels = [{ url = "https://example.com/b", hash = "sha256:bb" }]
[[package]]
name = "b"
version = "1.0"
source = { git = "https://example.com/b" }
"#;
    let packages = read("uv.lock", text).unwrap();
    let registry = Some("https://example.com");
    let expected: [Short<'_>; 4] = [
        ("shop", "", None, &[1, 2, 3]),
        ("a", "1.0", registry, &[]),
        ("a", "2.0", registry, &[]),
        ("b", "1.0", Some("https://example.com/b"), &[]),
    ];
    assert_eq!(short(&packages), expected);
}

/// Each node as its depth, its key and its value.
fn tree(rows: &[(usize, &str, Option<&str>)]) -> YamlTree {
    let mut around: Vec<u32> = Vec::new();
    let nodes = (0_u32..).zip(rows).map(|(at, (depth, key, value))| {
        around.truncate(*depth);
        let parent = around.last().copied();
        around.push(at);
        YamlNode {
            parent,
            key: parent.map(|_| (*key).to_owned()),
            value: value.map(SettingText::new),
            tag: None,
            line: at + 1,
        }
    });
    YamlTree {
        path: Arc::from(Path::new("pnpm-lock.yaml")),
        nodes: nodes.collect(),
    }
}

#[test]
fn pnpm_joins_the_choices_of_peers() {
    let tree = tree(&[
        (0, "", None),
        (1, "lockfileVersion", Some("9.0")),
        (1, "importers", None),
        (2, "packages/web", None),
        (3, "dependencies", None),
        (4, "@x/a", None),
        (5, "version", Some("1.0.0(b@1.0.0)")),
        (4, "core", None),
        (5, "version", Some("link:../core")),
        (4, "old", None),
        (5, "version", Some("b@2.0.0")),
        (2, "packages/core", None),
        (1, "packages", None),
        (2, "@x/a@1.0.0", None),
        (3, "resolution", None),
        (4, "integrity", Some("sha512-a")),
        (2, "b@1.0.0", None),
        (2, "b@2.0.0", None),
        (1, "snapshots", None),
        (2, "@x/a@1.0.0(b@1.0.0)", None),
        (3, "dependencies", None),
        (4, "b", Some("1.0.0")),
        (2, "@x/a@1.0.0(b@2.0.0)", None),
        (3, "optionalDependencies", None),
        (4, "b", Some("2.0.0")),
        (2, "b@1.0.0", None),
    ]);
    let packages = pnpm::read(&tree).unwrap();
    let registry = Some("registry");
    let expected: [Short<'_>; 5] = [
        ("packages/web", "", None, &[1, 2, 4]),
        ("packages/core", "", None, &[]),
        ("@x/a", "1.0.0", registry, &[3, 4]),
        ("b", "1.0.0", registry, &[]),
        ("b", "2.0.0", registry, &[]),
    ];
    assert_eq!(short(&packages), expected);
    assert_eq!(packages[2].line, 14);
}

/// The links of a project stand from its own folder, and those of a package from the root.
#[test]
fn pnpm_can_link_a_folder_that_it_does_not_list() {
    let tree = tree(&[
        (0, "", None),
        (1, "lockfileVersion", Some("9.0")),
        (1, "importers", None),
        (2, "web/app", None),
        (3, "dependencies", None),
        (4, "a", None),
        (5, "version", Some("1.0.0(core@core)")),
        (4, "core", None),
        (5, "version", Some("link:../../core")),
        (4, "far", None),
        (5, "version", Some("link:../../../far")),
        (1, "packages", None),
        (2, "a@1.0.0", None),
        (1, "snapshots", None),
        (2, "a@1.0.0(core@core)", None),
        (3, "dependencies", None),
        (4, "core", Some("link:core")),
    ]);
    let packages = pnpm::read(&tree).unwrap();
    let expected: [Short<'_>; 4] = [
        ("web/app", "", None, &[1, 2, 3]),
        ("a", "1.0.0", Some("registry"), &[2]),
        ("core", "", None, &[]),
        ("../far", "", None, &[]),
    ];
    assert_eq!(short(&packages), expected);
    assert_eq!(packages[2].line, 8);
}

#[test]
fn another_version_of_pnpm_is_not_known() {
    let tree = tree(&[(0, "", None), (1, "lockfileVersion", Some("6.0"))]);
    assert_eq!(pnpm::read(&tree), Err(Reason::UnknownForm));
}
