//! Crates, with the answers of `cargo metadata`.

use super::world::{gaps, world, world_with_old};
use crate::engine::answer::Reason;
use crate::engine::{DependencyKind, EntryKind, ProjectSettings};

fn entries<'a>(settings: &'a ProjectSettings, name: &str) -> Vec<(&'a str, EntryKind)> {
    let package = settings.packages.iter().find(|own| own.name == name);
    let entries = package.unwrap().entries.iter();
    let mut entries: Vec<_> = entries
        .map(|own| (own.path.to_str().unwrap(), own.kind))
        .collect();
    entries.sort_by_key(|(path, _)| *path);
    entries
}

fn needs<'a>(settings: &'a ProjectSettings, name: &str) -> Vec<(&'a str, &'a str)> {
    let package = settings.packages.iter().find(|own| own.name == name);
    let needs = package.unwrap().dependencies.iter();
    needs
        .map(|own| (own.name.as_str(), own.package.as_deref().unwrap_or("-")))
        .collect()
}

#[test]
fn targets_stand_at_their_places() {
    let (_, settings) = world(&[
        (
            "a/Cargo.toml",
            "[package]\nname = \"my-a\"\nedition = \"2021\"\n[[bin]]\nname = \"named\"\n[[test]]\nname = \"own\"\npath = \"tests/deep/own.rs\"\n",
        ),
        ("a/build.rs", ""),
        ("a/src/lib.rs", ""),
        ("a/src/main.rs", ""),
        ("a/src/bin/named/main.rs", ""),
        ("a/src/bin/named/other.rs", ""),
        ("a/src/bin/two.rs", ""),
        ("a/tests/one.rs", ""),
        ("a/tests/deep/own.rs", ""),
        ("a/tests/deep/main.txt", ""),
        ("a/tests/.hidden.rs", ""),
        ("a/examples/e/main.rs", ""),
        ("a/benches/b.rs", ""),
    ]);
    let program = EntryKind::Program;
    let expected = [
        ("a/benches/b.rs", program),
        ("a/build.rs", EntryKind::Build),
        ("a/examples/e/main.rs", program),
        ("a/src/bin/named/main.rs", program),
        ("a/src/bin/two.rs", program),
        ("a/src/lib.rs", EntryKind::Library),
        ("a/src/main.rs", program),
        ("a/tests/deep/own.rs", program),
        ("a/tests/one.rs", program),
    ];
    assert_eq!(entries(&settings, "my_a"), expected);
    assert_eq!(gaps(&settings), []);
}

#[test]
fn a_manifest_can_turn_the_search_off() {
    let (_, settings) = world(&[
        (
            "Cargo.toml",
            "[package]\nname = \"a\"\nedition = \"2021\"\nautotests = false\nautobins = false\nbuild = false\n[lib]\nname = \"b\"\npath = \"src/main.rs\"\n",
        ),
        ("build.rs", ""),
        ("src/lib.rs", ""),
        ("src/main.rs", ""),
        ("tests/one.rs", ""),
    ]);
    assert_eq!(
        entries(&settings, "b"),
        [("src/main.rs", EntryKind::Library)]
    );
}

#[test]
fn a_program_without_a_file_is_a_gap() {
    let manifest = "[package]\nname = \"a\"\nedition = \"2021\"\n[[bin]]\nname = \"b\"\n";
    let (_, settings) = world(&[("Cargo.toml", manifest), ("src/lib.rs", "")]);
    assert_eq!(
        gaps(&settings),
        [("Cargo.toml".to_owned(), Reason::UnknownForm)]
    );
}

#[test]
fn a_member_takes_values_from_its_workspace() {
    let root = "[workspace]\nmembers = [\"a\"]\n[workspace.package]\nversion = \"2.0.0\"\nlicense = \"MIT\"\n[workspace.dependencies]\njson = { package = \"serde_json\", version = \"1\" }\nmy-b = { path = \"b\", version = \"3\" }\n[patch.crates-io]\npatched = { path = \"patched\" }\n";
    let member = "[package]\nname = \"a\"\nversion.workspace = true\nlicense = { workspace = true }\n[dependencies]\npatched = \"1\"\nshared = \"0.2\"\njson.workspace = true\n[build-dependencies]\nmy-b.workspace = true\n";
    let (formats, settings) = world(&[
        ("Cargo.toml", root),
        ("a/Cargo.toml", member),
        ("b/src/lib.rs", ""),
        (
            "b/Cargo.toml",
            "[package]\nname = \"my-b\"\n[lib]\nname = \"short_b\"\n",
        ),
        ("patched/Cargo.toml", "[package]\nname = \"patched\"\n"),
        ("shared/Cargo.toml", "[package]\nname = \"shared\"\n"),
    ]);
    let manifest = &formats.manifests[1];
    assert_eq!(manifest.version.as_deref(), Some("2.0.0"));
    assert_eq!(manifest.licence.as_deref(), Some("MIT"));
    let wanted: Vec<&str> = manifest
        .dependencies
        .iter()
        .map(|own| own.wanted.as_str())
        .collect();
    assert_eq!(wanted, ["1", "0.2", "1", "3"]);
    // `shared` comes from a registry: it is another version than the crate here.
    let expected = [
        ("patched", "patched"),
        ("shared", "-"),
        ("json", "serde_json"),
        ("short_b", "short_b"),
    ];
    assert_eq!(needs(&settings, "a"), expected);
    let mut kinds = settings.packages[0].dependencies.iter().map(|own| own.kind);
    assert_eq!(kinds.next_back(), Some(DependencyKind::Build));
    assert_eq!(gaps(&settings), []);
}

#[test]
fn a_member_without_its_workspace_is_a_gap() {
    let member =
        "[package]\nname = \"a\"\nversion.workspace = true\n[dependencies]\nb.workspace = true\n";
    for root in ["[workspace]\n", "[workspace"] {
        let (formats, settings) = world(&[("Cargo.toml", root), ("a/Cargo.toml", member)]);
        let gaps = gaps(&settings);
        assert!(
            gaps.contains(&("a/Cargo.toml".to_owned(), Reason::PartUnread)),
            "{gaps:?}"
        );
        let manifest = formats.manifests.last().unwrap();
        assert_eq!(manifest.version, None);
    }
}

/// A crate that lost its library in the change has none any more.
#[test]
fn a_file_of_the_other_side_is_no_file_here() {
    let manifest = [("Cargo.toml", "[package]\nname = \"a\"\n")];
    let gone = world_with_old(&manifest, &["src/lib.rs"]).1;
    assert_eq!(gone.packages[0].entries, []);
    let there = world(&[manifest[0], ("src/lib.rs", "")]).1;
    assert_eq!(there.packages[0].entries.len(), 1);
}

/// One crate can use the crate here and another version of it from a registry.
#[test]
fn a_registry_version_beside_the_own_crate_is_outside() {
    let app = "[package]\nname = \"app\"\n[dependencies]\nown = { package = \"util\", version = \"1\", path = \"../util\" }\nreg = { package = \"util\", version = \"0.3\" }\n";
    let (_, settings) = world(&[
        ("app/Cargo.toml", app),
        ("util/Cargo.toml", "[package]\nname = \"util\"\n"),
    ]);
    assert_eq!(needs(&settings, "app"), [("own", "util"), ("reg", "-")]);
}

#[test]
fn a_member_can_name_the_workspace_above_it() {
    let root = "[workspace]\n[workspace.dependencies]\nx = \"1\"\n";
    for (name, count) in [("..", 0), ("../", 0), ("../../other", 1)] {
        let member = format!(
            "[package]\nname = \"a\"\nworkspace = \"{name}\"\n[dependencies]\nx.workspace = true\n"
        );
        let (_, settings) = world(&[("Cargo.toml", root), ("a/Cargo.toml", &member)]);
        assert_eq!(gaps(&settings).len(), count, "{name}");
    }
}
