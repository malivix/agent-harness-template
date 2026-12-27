//! What each kind of manifest says.

use std::path::Path;
use std::sync::Arc;

use super::super::{DependencyKind, FormatFile, Formats, Manifest};
use super::TargetKind;
use crate::engine::Work;
use crate::engine::answer::{Gap, Reason};
use crate::engine::facts::FactSet;

use DependencyKind::{Build, Development, Normal, Optional};

fn formats(path: &str, text: &str) -> Formats {
    let path: Arc<Path> = Arc::from(Path::new(path));
    let mut formats = Formats::default();
    let work = Work::new(u64::MAX, None, FactSet::ALL);
    formats.read(&FormatFile { path: &path, text }, &work);
    formats
}

fn read(path: &str, text: &str) -> Manifest {
    let mut formats = formats(path, text);
    assert_eq!(formats.gaps, []);
    formats.manifests.swap_remove(0)
}

fn refuse(path: &str, text: &str) {
    let formats = formats(path, text);
    let gap = Gap::file(&Arc::from(Path::new(path)), Reason::UnknownForm);
    assert_eq!(
        (formats.gaps, formats.manifests),
        (vec![gap], vec![]),
        "{text}"
    );
}

/// The name in an import, the package, the version and the kind of each dependency.
fn needs(manifest: &Manifest) -> Vec<(&str, &str, &str, DependencyKind)> {
    let needs = manifest.imported();
    let needs =
        needs.map(|(name, need)| (name, need.name.as_str(), need.wanted.as_str(), need.kind));
    needs.collect()
}

/// The names of what comes from a folder.
fn local(manifest: &Manifest) -> Vec<&str> {
    let needs = manifest.imported().filter(|(_, need)| need.is_local);
    needs.map(|(name, _)| name).collect()
}

#[test]
fn a_crate_names_what_it_needs_and_where_it_starts() {
    let text = r#"
[package]
name = "shop-core"
version = "1.2.0"
license = "MIT"
edition = "2021"
autotests = false
build = "make.rs"
[lib]
name = "shop"
path = "code/lib.rs"
[[bin]]
name = "sell"
[dependencies]
serde = "1"
json = { package = "serde_json", version = "1.0", optional = true }
near = { path = "../near" }
[target.'cfg(unix)'.dependencies]
libc = { git = "https://example.com/libc" }
[dev-dependencies]
tempfile = "3"
[build-dependencies]
cc = "1"
"#;
    let manifest = read("core/Cargo.toml", text);
    assert_eq!(manifest.name.as_deref(), Some("shop-core"));
    assert_eq!(manifest.version.as_deref(), Some("1.2.0"));
    assert_eq!(manifest.licence.as_deref(), Some("MIT"));
    let expected = [
        ("serde", "serde", "1", Normal),
        ("json", "serde_json", "1.0", Optional),
        ("near", "near", "../near", Normal),
        ("tempfile", "tempfile", "3", Development),
        ("cc", "cc", "1", Build),
        ("libc", "libc", "https://example.com/libc", Normal),
    ];
    assert_eq!(needs(&manifest), expected);
    assert_eq!(manifest.dependencies[0].line, 15);
    assert_eq!(local(&manifest), ["near"]);
    let entries = manifest.entries.iter();
    let entries: Vec<_> = entries
        .map(|own| (own.kind, own.name.as_deref(), own.path.as_deref()))
        .collect();
    let starts = [
        (TargetKind::Library, Some("shop"), Some("code/lib.rs")),
        (TargetKind::Program, Some("sell"), None),
        (TargetKind::Build, None, Some("make.rs")),
    ];
    assert_eq!(entries, starts);
    let searched = [
        TargetKind::Program,
        TargetKind::Example,
        TargetKind::Benchmark,
    ];
    assert_eq!(manifest.searched, searched);
}

#[test]
fn an_old_crate_with_a_list_of_programs_has_no_others() {
    let text = "[package]\nname = \"a\"\n[[bin]]\nname = \"b\"\n";
    let searched = read("Cargo.toml", text).searched;
    assert!(!searched.contains(&TargetKind::Program));
    assert!(searched.contains(&TargetKind::Test));
}

#[test]
fn a_text_that_is_no_manifest_is_not_known() {
    for text in [
        "[package]",
        "a = 1",
        "[package]\nname = \"a\"\nversion = 1",
        "[package]\nname = \"a\"\n[dependencies]\nb = 1",
        "[package]\nname = \"a\"\nworkspace = \"../other\"\nversion.workspace = true",
        "[package",
    ] {
        refuse("Cargo.toml", text);
    }
    for text in [
        "",
        "go 1.20",
        "module a\nrequire (",
        "module a\nrequire b",
        "module a\nother b",
    ] {
        refuse("go.mod", text);
    }
    for text in ["[]", "", "{\"dependencies\": {\"a\": 1}}"] {
        refuse("package.json", text);
    }
    refuse("pyproject.toml", "[project]\ndependencies = [\"==1\"]");
}

#[test]
fn a_module_of_go_keeps_what_only_others_need_apart() {
    let text = "module \"example.com/shop\" // note\n\ngo 1.25\n\nrequire example.com/a v1.0.0\nrequire(\n\texample.com/b v2.0.0+incompatible // indirect\n\n\t// note\n\texample.com/c v0.1.0 // a note\n)\nreplace (\n\texample.com/a => ./a\n)\n";
    let manifest = read("go.mod", text);
    assert_eq!(manifest.name.as_deref(), Some("example.com/shop"));
    let expected = [
        ("example.com/a", "example.com/a", "v1.0.0", Normal),
        ("example.com/c", "example.com/c", "v0.1.0", Normal),
    ];
    assert_eq!(needs(&manifest), expected);
    let indirect = &manifest.indirect[0];
    assert_eq!(
        (indirect.name.as_str(), indirect.line),
        ("example.com/b", 7)
    );
}

#[test]
fn a_package_of_npm_has_conditions_and_other_names() {
    let text = r##"{
  "name": "@shop/core", "version": "1.0.0", "license": {"type": "MIT"},
  "main": "./dist/index.js", "bin": {"shop": "./bin.js"},
  "exports": {
    ".": {"types": "./index.d.ts", "default": ["./index.js", null]},
    "./client": "./client.js"
  },
  "imports": {"#own/*": {"node": "./src/*.js"}},
  "dependencies": {"near": "workspace:*", "old": "npm:@big/new@^2.0.0", "al": "npm:lodash", "w": "workspace:^"},
  "peerDependencies": {"react": ">=18"},
  "optionalDependencies": {"fast": "1"},
  "devDependencies": {"test": "file:../test"}
}"##;
    let manifest = read("package.json", text);
    assert_eq!(manifest.licence.as_deref(), Some("MIT"));
    let expected = [
        ("near", "near", "workspace:*", Normal),
        ("old", "@big/new", "npm:@big/new@^2.0.0", Normal),
        ("al", "lodash", "npm:lodash", Normal),
        ("w", "w", "workspace:^", Normal),
        ("react", "react", ">=18", Normal),
        ("fast", "fast", "1", Optional),
        ("test", "test", "file:../test", Development),
    ];
    assert_eq!(needs(&manifest), expected);
    assert_eq!(local(&manifest), ["near", "w", "test"]);
    let entries = manifest.entries.iter();
    let entries: Vec<_> = entries
        .map(|own| (own.kind, own.path.as_deref().unwrap()))
        .collect();
    let starts = [
        (TargetKind::Library, "./index.d.ts"),
        (TargetKind::Library, "./index.js"),
        (TargetKind::Library, "./dist/index.js"),
        (TargetKind::Program, "./bin.js"),
    ];
    assert_eq!(entries, starts);
    let names = manifest.path_names.iter();
    let names: Vec<_> = names
        .map(|own| (own.name.as_str(), own.targets[0].as_str()))
        .collect();
    assert_eq!(
        names,
        [("./client", "./client.js"), ("#own/*", "./src/*.js")]
    );
}

#[test]
fn exports_can_be_one_file() {
    let manifest = read("package.json", r#"{"exports": {"import": "./a.js"}}"#);
    assert_eq!(manifest.entries[0].path.as_deref(), Some("./a.js"));
    assert_eq!((manifest.name, manifest.path_names), (None, vec![]));
}

#[test]
fn a_package_of_python_can_have_extras_and_groups() {
    let text = r#"
[build-system]
requires = ["hatchling >= 1"]
[project]
name = "shop"
license = "MIT"
dependencies = [
  "requests[socks]>=2.8 ; python_version < '3.9'",
  "own @ https://example.com/own.zip",
]
[project.optional-dependencies]
fast = ["uvloop"]
[dependency-groups]
test = ["pytest~=8.0", {include-group = "lint"}]
[tool.poetry.dependencies]
python = "^3.9"
flask = { version = "^3", optional = true }
[tool.setuptools.packages.find]
where = ["lib"]
[tool.hatch.build.targets.wheel]
packages = ["code/shop"]
[tool.pytest.ini_options]
pythonpath = "tests/helpers"
"#;
    let manifest = read("pyproject.toml", text);
    let expected = [
        ("hatchling", "hatchling", ">= 1", Build),
        ("requests", "requests", ">=2.8", Normal),
        ("own", "own", "@ https://example.com/own.zip", Normal),
        ("uvloop", "uvloop", "", Optional),
        ("pytest", "pytest", "~=8.0", Development),
        ("flask", "flask", "^3", Optional),
    ];
    assert_eq!(needs(&manifest), expected);
    assert_eq!(manifest.dependencies[1].line, 8);
    assert_eq!(manifest.source_folders, ["lib", "code", "tests/helpers"]);
}

#[test]
fn needs_that_a_program_makes_are_a_gap() {
    let text = "[project]\nname = \"shop\"\ndynamic = [\"version\", \"dependencies\"]\n";
    let formats = formats("pyproject.toml", text);
    let path = Arc::from(Path::new("pyproject.toml"));
    assert_eq!(formats.gaps, [Gap::file(&path, Reason::PartUnread)]);
    assert_eq!(formats.manifests[0].name.as_deref(), Some("shop"));
}

/// The form is that of <https://pip.pypa.io/en/stable/reference/requirements-file-format/>.
#[test]
fn a_list_for_pip_is_a_manifest() {
    let text = "\u{feff}# all\n-i https://example.com/simple\n-r base.txt\n-c constraints.txt\nrequests[socks]==2.0 ; python_version < '3.9'  # why\n\nnumpy>=1, \\\n  <3 --hash=sha256:aa \\\n  --hash=sha256:bb\n-e .[all]\n-e git+https://example.com/own.git#egg=own\nzip @ https://example.com/zip.whl\nhttps://example.com/a.whl#sha256=1\n./libs/near\n";
    let formats = formats("requirements-dev.txt", text);
    let manifest = &formats.manifests[0];
    let expected = [
        ("requests", "requests", "==2.0", Development),
        ("numpy", "numpy", ">=1,   <3", Development),
        (
            "own",
            "own",
            "git+https://example.com/own.git#egg=own",
            Development,
        ),
        ("zip", "zip", "@ https://example.com/zip.whl", Development),
    ];
    assert_eq!(needs(manifest), expected);
    assert_eq!(manifest.dependencies[1].line, 7);
    assert_eq!(formats.documents, []);
    // No file here says how the packages behind these lines are called.
    let lines = formats.gaps.iter().map(|gap| gap.lines.unwrap().first);
    assert_eq!(lines.collect::<Vec<_>>(), [3, 13, 14]);
    let others = read("requirements/base.txt", "-r more.txt\na\n");
    assert_eq!(needs(&others), [("a", "a", "", Normal)]);
    refuse("requirements.txt", "This text is for people.\n");
}

/// Such a list also names what only others need.
#[test]
fn a_list_that_a_tool_wrote_does_not_tell_who_needs_a_package() {
    let text = "#\n# This file is autogenerated by pip-compile with Python 3.12\n#\na==1\n    # via b\nb==2\n";
    let manifest = read("requirements.txt", text);
    assert_eq!(
        (manifest.dependencies.len(), manifest.indirect.len()),
        (0, 2)
    );
}

#[test]
fn a_setup_file_of_python_is_named() {
    for (path, text, reason) in [
        (
            "setup.py",
            "from setuptools import setup\nsetup(install_requires=['a'])",
            Some(Reason::PartUnread),
        ),
        (
            "setup.py",
            "import setuptools\nsetuptools.setup(package_dir={'a': 'b'})",
            Some(Reason::NotBuilt),
        ),
        (
            "setup.cfg",
            "[options]\ninstall_requires =\n  a\n",
            Some(Reason::PartUnread),
        ),
        ("setup.py", "async def async_setup(home): ...", None),
        ("setup.cfg", "[flake8]\nmax-line-length = 100\n", None),
    ] {
        let formats = formats(path, text);
        let reasons: Vec<Reason> = formats.gaps.iter().map(|gap| gap.reason).collect();
        assert_eq!(reasons, reason.into_iter().collect::<Vec<_>>(), "{text}");
        assert_eq!(formats.settings.len(), usize::from(path == "setup.cfg"));
    }
}

/// Their needs are not read, and nobody may take the project for one without needs.
#[test]
fn a_list_of_needs_without_a_reader_is_a_gap() {
    let conda = "name: shop\ndependencies:\n  - numpy=1.26\n  - pip:\n    - httpx\n";
    let unread = Some(Reason::NotBuilt);
    for (path, text, reason) in [
        ("Pipfile", "[packages]\nhttpx = \"*\"\n", unread),
        ("api/environment.yml", conda, unread),
        (
            "environment.yaml",
            "{\"dependencies\": [\"numpy\"]}",
            unread,
        ),
        ("environment.yml", "stage: test\nport: 80\n", None),
    ] {
        let formats = formats(path, text);
        let reasons: Vec<Reason> = formats.gaps.iter().map(|gap| gap.reason).collect();
        assert_eq!(reasons, reason.into_iter().collect::<Vec<_>>(), "{path}");
        assert_eq!(formats.yaml.len(), usize::from(path != "Pipfile"), "{path}");
    }
}
