//! Names for paths, with the answers of the TypeScript compiler.

use super::world::{gaps, world};
use crate::engine::ProjectSettings;
use crate::engine::answer::Reason;
use crate::formats::tests::assert_linear;

/// Folder, name and targets of each alias.
fn aliases(settings: &ProjectSettings) -> Vec<(&str, &str, Vec<&str>)> {
    let rows = settings.aliases.iter().map(|own| {
        let targets = own.targets.iter().map(String::as_str).collect();
        (own.folder.to_str().unwrap(), own.pattern.as_str(), targets)
    });
    rows.collect()
}

/// A `package.json` with `count` names, each with `sign` in it.
fn many_names(count: u32, sign: &str) -> String {
    let names = (0..count).map(|at| format!(r#""./a{at}{sign}": "./a{at}{sign}.js""#));
    let names: Vec<String> = names.collect();
    format!(r#"{{"name": "a", "exports": {{{}}}}}"#, names.join(","))
}

#[test]
fn many_names_of_a_package_take_time_like_their_number() {
    assert_linear(
        "exports",
        |size| many_names(750 * size, ""),
        |text| assert_eq!(gaps(&world(&[("package.json", text)]).1), []),
    );
}

#[test]
fn too_many_wide_names_end_the_work() {
    let text = many_names(8_000, "*");
    let (_, settings) = world(&[("package.json", &text)]);
    assert_eq!(gaps(&settings), [(String::new(), Reason::WorkLimit)]);
    assert_eq!(aliases(&settings), []);
}

#[test]
fn paths_start_at_the_file_that_has_them() {
    let (formats, settings) = world(&[
        (
            "base.json",
            r#"{"compilerOptions": {"paths": {"@/*": ["./src/*", "gen/*"], "a.b": ["x.ts"], "~*": []}}}"#,
        ),
        (
            "web/tsconfig.json",
            r#"{"extends": "../base", /* own */ "compilerOptions": {}}"#,
        ),
        (
            "app/tsconfig.json",
            r#"{"extends": ["../base.json"], "compilerOptions": {"baseUrl": "./code"}}"#,
        ),
        (
            "lib/jsconfig.json",
            r#"{"compilerOptions": {"baseUrl": ".", "paths": {"*": ["types/*"]}}}"#,
        ),
        ("lib/inner/tsconfig.json", "{}"),
        ("lib/src/a.ts", ""),
    ]);
    let expected = [
        ("app", "@/*", vec!["app/code/src/*", "app/code/gen/*"]),
        ("app", "a.b", vec!["app/code/x.ts"]),
        ("app", "*", vec!["app/code/*"]),
        ("lib", "*", vec!["lib/types/*"]),
        ("lib/inner", "", vec![]),
        ("web", "@/*", vec!["src/*", "gen/*"]),
        ("web", "a.b", vec!["x.ts"]),
    ];
    let found = aliases(&settings);
    let found: Vec<_> = found
        .into_iter()
        .filter(|(_, name, _)| *name != "~*")
        .collect();
    assert_eq!(found, expected);
    assert_eq!(formats.gaps, []);
}

#[test]
fn a_chain_that_is_not_whole_is_a_gap() {
    let gap = |path: &str, reason| (path.to_owned(), reason);
    let (_, settings) = world(&[
        ("a/tsconfig.json", r#"{"extends": "@outside/config"}"#),
        ("b/tsconfig.json", r#"{"extends": "./other.json"}"#),
        ("b/other.json", r#"{"extends": "./tsconfig.json"}"#),
        ("c/tsconfig.json", "{"),
        ("d/tsconfig.json", r#"{"extends": "@shop/config/web"}"#),
        ("config/package.json", r#"{"name": "@shop/config"}"#),
        (
            "config/web.json",
            r#"{"compilerOptions": {"paths": {"x": ["${configDir}/x.ts"]}}}"#,
        ),
    ]);
    let expected = [
        gap("c/tsconfig.json", Reason::UnknownForm),
        gap("a/tsconfig.json", Reason::PartUnread),
        gap("b/tsconfig.json", Reason::UnknownForm),
    ];
    assert_eq!(gaps(&settings), expected);
    assert!(aliases(&settings).contains(&("d", "x", vec!["d/x.ts"])));
}

#[test]
fn a_config_can_leave_its_folder_to_others() {
    let names =
        |to: &str| format!("{{\"compilerOptions\": {{\"paths\": {{\"@/*\": [\"./{to}/*\"]}}}}}}");
    let root = r#"{"files": [], "references": [{"path": "./tsconfig.app.json"}, {"path": "./tsconfig.node.json"}]}"#;
    let (app, other) = (names("src"), names("other"));
    let (_, settings) = world(&[
        ("tsconfig.json", root),
        ("tsconfig.app.json", &app),
        ("tsconfig.node.json", "{}"),
    ]);
    assert_eq!(aliases(&settings), [("", "@/*", vec!["src/*"])]);
    let (_, unclear) = world(&[
        ("tsconfig.json", root),
        ("tsconfig.app.json", &app),
        ("tsconfig.node.json", &other),
    ]);
    assert_eq!(aliases(&unclear), []);
    assert_eq!(
        gaps(&unclear),
        [("tsconfig.json".to_owned(), Reason::UnclearLink)]
    );
}

#[test]
fn packages_name_paths_for_others_and_for_themselves() {
    let core = r##"{"name": "@shop/core", "exports": {
        "./client": {"source": "./src/client.ts", "types": "./src/client.d.ts", "default": "./dist/client.js"},
        "./parts/*": "./src/parts/*.ts", "./built": "./dist/built.js", "./own": "./src/client.ts"
    }, "imports": {"#mode": {"development": "./src/client.ts", "default": "./src/mode.ts"}, "#dep": "react"}}"##;
    let (_, settings) = world(&[
        ("core/package.json", core),
        ("core/src/client.ts", ""),
        ("core/src/client.d.ts", ""),
        ("core/src/mode.ts", ""),
        ("core/src/parts/a.ts", ""),
        (
            "web/tsconfig.json",
            r#"{"compilerOptions": {"paths": {"@shop/core/o*": ["./o*"]}}}"#,
        ),
    ]);
    let client = (
        "@shop/core/client",
        vec!["core/src/client.ts", "core/src/client.d.ts"],
    );
    let parts = ("@shop/core/parts/*", vec!["core/src/parts/*.ts"]);
    let own = ("@shop/core/own", vec!["core/src/client.ts"]);
    let row = |folder: &'static str, (name, targets): &(&'static str, Vec<&'static str>)| {
        (folder, *name, targets.clone())
    };
    let expected = [
        row("", &client),
        row("", &parts),
        row("", &own),
        // Two files for two conditions are a doubt, so the name leads to none.
        ("core", "#mode", vec![]),
        row("core", &client),
        row("core", &parts),
        row("core", &own),
        ("web", "@shop/core/o*", vec!["web/o*"]),
        row("web", &client),
        row("web", &parts),
    ];
    assert_eq!(aliases(&settings), expected);
}

#[test]
fn a_test_package_does_not_take_the_name_of_an_outside_one() {
    let (_, settings) = world(&[
        (
            "package.json",
            r#"{"dependencies": {"yaml": "^2.8.0", "near": "^1.0.0", "fits": "^1.2.0", "any": ">=3"}}"#,
        ),
        ("any/package.json", r#"{"name": "any", "version": "1.0.0"}"#),
        (
            "fits/package.json",
            r#"{"name": "fits", "version": "1.9.0"}"#,
        ),
        (
            "near/package.json",
            r#"{"name": "near", "version": "0.0.0-dev"}"#,
        ),
        (
            "web/package.json",
            r#"{"name": "web", "dependencies": {"near": "workspace:*"}}"#,
        ),
        (
            "yaml/package.json",
            r#"{"name": "yaml", "version": "10.0.0", "main": "a.js"}"#,
        ),
    ]);
    let names: Vec<&str> = settings
        .packages
        .iter()
        .map(|own| own.name.as_str())
        .collect();
    assert_eq!(names, ["", "any", "fits", "near", "web", ""]);
    assert_eq!(settings.packages[5].entries.len(), 1);
}

/// A package that is not installed hides only what the file itself does not say.
#[test]
fn own_paths_stay_when_the_extended_package_is_missing() {
    let paths = r#""paths": {"@/*": ["./src/*"]}"#;
    let file = |other: &str, options: &str| {
        let text = format!("{{\"extends\": \"{other}\", \"compilerOptions\": {{{options}}}}}");
        world(&[("tsconfig.json", &text)]).1
    };
    let own = ("", "@/*", vec!["src/*"]);
    let with_base = format!("\"baseUrl\": \".\", {paths}");
    for (other, options, is_known) in [
        ("astro/tsconfigs/strict", with_base.as_str(), true),
        ("@vue/tsconfig/tsconfig.dom.json", paths, true),
        ("./made/tsconfig.json", with_base.as_str(), true),
        // That file can have a folder for the paths.
        ("./made/tsconfig.json", paths, false),
        ("astro/tsconfigs/strict", "\"baseUrl\": \".\"", false),
    ] {
        let settings = file(other, options);
        assert_eq!(
            aliases(&settings).contains(&own),
            is_known,
            "{other} {options}"
        );
        let gap = ("tsconfig.json".to_owned(), Reason::PartUnread);
        assert_eq!(gaps(&settings), [gap], "{other} {options}");
    }
    let (_, settings) = world(&[
        (
            "tsconfig.json",
            r#"{"files": [], "references": [{"path": "./tsconfig.app.json"}]}"#,
        ),
        (
            "tsconfig.app.json",
            &format!(
                "{{\"extends\": \"@vue/tsconfig/tsconfig.dom.json\", \"compilerOptions\": {{{paths}}}}}"
            ),
        ),
    ]);
    assert!(aliases(&settings).contains(&own));
    assert_eq!(
        gaps(&settings),
        [("tsconfig.json".to_owned(), Reason::PartUnread)]
    );
}

/// The answers of TypeScript 6.0.3.
#[test]
fn a_name_that_is_taken_away_leads_nowhere() {
    let exports = r#"{"name": "@acme/u", "exports": {
        "./feature/*": "./src/*.ts", "./feature/internal/*": null, "./feature/built": "./dist/a.js"
    }}"#;
    let (_, settings) = world(&[
        ("package.json", r##"{"imports": {"#int/*": "./src/*.ts"}}"##),
        ("src/i.ts", ""),
        ("none/package.json", r#"{"type": "module"}"#),
        ("u/package.json", exports),
        ("u/src/z.ts", ""),
    ]);
    let found = aliases(&settings);
    for name in ["@acme/u/feature/internal/*", "@acme/u/feature/built"] {
        assert!(found.contains(&("", name, vec![])), "{name}");
    }
    assert!(found.contains(&("", "#int/*", vec!["src/*.ts"])));
    let mut inner = found.iter().filter(|(folder, ..)| *folder == "none");
    assert!(inner.next().is_some());
    assert!(inner.all(|(_, name, _)| !name.starts_with('#')));
}
