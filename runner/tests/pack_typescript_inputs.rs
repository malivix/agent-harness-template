//! Check the paths that select each TypeScript compiler step after the pack merge.

#[cfg(test)]
mod tests {
    use std::path::Path;

    use harness_runner::config::gates::GatesFile;
    use harness_runner::pack::merge::{Application, merge};
    use harness_runner::pack::render::Unit;
    use harness_runner::{pack, walk};

    #[test]
    fn both_compiler_steps_include_module_and_javascript_inputs() {
        let packs = Path::new(env!("CARGO_MANIFEST_DIR")).join("../packs");
        let pack = pack::load(&packs, "typescript").unwrap();
        for (path, prefix, suffix) in [(".", "", ""), ("apps/web", "apps/web/", "-web")] {
            let app = Application {
                pack: &pack,
                unit: Unit {
                    name: "web".to_owned(),
                    path: path.to_owned(),
                },
                new: false,
            };
            let merged = merge(&[app], "main").unwrap();
            let gates = GatesFile::from_toml(&merged.gates).unwrap();
            for base in ["ts-types", "ts-types-build", "ts-svelte"] {
                let id = format!("{base}{suffix}");
                let step = gates.fast.iter().find(|step| step.id == id).unwrap();
                let matches = |file: &str| {
                    step.when_changed
                        .iter()
                        .any(|glob| walk::glob_matches(glob, file))
                };
                for ext in [
                    "ts", "tsx", "mts", "cts", "js", "jsx", "mjs", "cjs", "svelte",
                ] {
                    let file = format!("{prefix}src/index.{ext}");
                    assert!(matches(&file), "{id} skipped {file}");
                }
                for input in [
                    "lib/tsconfig.json",
                    "lib/options.json",
                    "lib/package.json",
                    "package-lock.json",
                    "pnpm-lock.yaml",
                    "yarn.lock",
                ] {
                    let file = format!("{prefix}{input}");
                    assert!(matches(&file), "{id} skipped {file}");
                }
                assert!(!matches(&format!("{prefix}README.md")));
                if path != "." {
                    assert!(!matches("apps/other/src/index.mts"));
                }
            }
        }
    }
}
