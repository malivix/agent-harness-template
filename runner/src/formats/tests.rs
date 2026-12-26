//! Which reader gets which file.

use std::path::Path;
use std::sync::Arc;

use super::{FormatFile, FormatKind, Formats, SettingText};
use crate::engine::Work;
use crate::engine::answer::{Gap, Reason};
use crate::engine::facts::FactSet;

#[test]
fn the_name_decides_the_reader() {
    for (path, kind) in [
        ("a/Cargo.toml", Some(FormatKind::Manifest)),
        ("package.json", Some(FormatKind::Manifest)),
        ("Cargo.lock", Some(FormatKind::Lock)),
        ("web/pnpm-lock.yaml", Some(FormatKind::Lock)),
        ("tsconfig.json", Some(FormatKind::Setting)),
        (".env.example", Some(FormatKind::Setting)),
        ("docs/guide.md", Some(FormatKind::Document)),
        ("notes.txt", Some(FormatKind::Document)),
        ("requirements.txt", Some(FormatKind::Manifest)),
        ("api/requirements-dev.in", Some(FormatKind::Manifest)),
        ("requirements/base.txt", Some(FormatKind::Manifest)),
        ("setup.py", Some(FormatKind::Manifest)),
        ("CMakeLists.txt", None),
        (".github/workflows/ci.yml", Some(FormatKind::Yaml)),
        ("db/001.sql", Some(FormatKind::Sql)),
        ("api/openapi.yaml", Some(FormatKind::Contract)),
        ("api/shop.proto", Some(FormatKind::Contract)),
        ("api/swagger.json", Some(FormatKind::Contract)),
        ("events/order.schema.json", Some(FormatKind::Contract)),
        ("events/order.avsc", Some(FormatKind::Contract)),
        ("infra/main.tf", Some(FormatKind::Hcl)),
        ("web/app.css", Some(FormatKind::Style)),
        ("src/main.rs", None),
        ("logo.png", None),
    ] {
        assert_eq!(FormatKind::of(Path::new(path)), kind, "{path}");
    }
}

#[test]
fn a_file_without_a_reader_is_a_gap() {
    let path: Arc<Path> = Arc::from(Path::new("yarn.lock"));
    let work = Work::new(1_000, None, FactSet::ALL);
    let mut formats = Formats::default();
    formats.read(
        &FormatFile {
            path: &path,
            text: "# yarn lockfile v1",
        },
        &work,
    );
    assert_eq!(formats.gaps, [Gap::file(&path, Reason::NotBuilt)]);
    assert_eq!(formats.manifests, []);
}

#[test]
fn the_text_of_a_setting_is_never_printed() {
    let text = SettingText::new("hunter2");
    assert!(!format!("{text:?}").contains("hunter2"));
    assert_eq!(text.reveal(), "hunter2");
}
