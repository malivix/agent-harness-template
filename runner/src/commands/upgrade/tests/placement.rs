//! Pack additions must keep the same package selection as a joint installation.

use super::*;
use crate::config::project::{Packages, Project};
use crate::scaffold::toml_text::set_key;
use crate::verify::packages::{changed_packages, workspace_packages};

fn project_setting(root: &Path, table: &str, key: &str, value: &str) {
    let path = root.join("harness/project.toml");
    let text = std::fs::read_to_string(&path).unwrap();
    std::fs::write(path, set_key(&text, table, key, value)).unwrap();
}

fn mixed_project(name: &str, packs: [&str; 2], provider: Option<&str>) -> (Fixture, Project) {
    let fixture = Fixture::new(name);
    let source = core_project(&fixture);
    let root = fixture.root();
    project_setting(root, "workspace", "layout", "\"repo\"");
    if let Some(provider) = provider {
        project_setting(root, "repo", "packages", provider);
    }
    // This temporary project lives under the runner workspace. Give it its own root.
    fixture.write(
        "Cargo.toml",
        "[workspace]\n[package]\nname = \"app\"\nversion = \"0.1.0\"\n",
    );
    fixture.write("src/lib.rs", "pub fn example() {}\n");
    fixture.write("tools/pyproject.toml", "[project]\nname = \"tools\"\n");
    for pack in packs {
        run_with(root, &source, Mode::Apply, &[pack.to_owned()]).unwrap();
    }
    let project = Project::load(root).unwrap();
    (fixture, project)
}

#[test]
fn root_rust_checks_survive_either_order_of_pack_additions() {
    for order in [["rust", "python"], ["python", "rust"]] {
        let (fixture, project) = mixed_project(order[0], order, None);
        let root = fixture.root();
        assert_eq!(project.packages(root), Packages::Cargo, "{order:?}");
        let workspace = workspace_packages(root, &project).unwrap();
        let touched = changed_packages(root, &project, &workspace, &["src/lib.rs".into()]);
        assert_eq!(touched, ["app"], "{order:?}");
    }
}

#[test]
fn an_explicit_provider_survives_a_pack_addition() {
    let (fixture, project) =
        mixed_project("explicit_provider", ["rust", "python"], Some("\"globs\""));
    assert_eq!(project.packages(fixture.root()), Packages::Globs);
}

#[test]
fn a_new_unit_cannot_take_an_existing_package_name() {
    let fixture = Fixture::new("matching_leaf");
    let source = core_project(&fixture);
    let root = fixture.root();
    project_setting(root, "workspace", "layout", "\"repo\"");
    fixture.write("apps/api/go.mod", "module x\n");
    fixture.write("jobs/api/pyproject.toml", "[project]\nname = \"api\"\n");
    for pack in ["go", "python", "python"] {
        run_with(root, &source, Mode::Apply, &[pack.to_owned()]).unwrap();
    }
    let project = Project::load(root).unwrap();
    let packages = workspace_packages(root, &project).unwrap();
    let names: Vec<_> = packages.iter().map(|p| p.name.as_str()).collect();
    assert_eq!(names, ["api", "jobs-api"]);
}
