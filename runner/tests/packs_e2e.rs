//! Each language pack on a healthy project that knows nothing of the harness: `harness init`,
//! `harness tools install` and `harness verify fast` give green with no hand edit, and a
//! planted fault then gives red and names itself.
//!
//! A fixture is what a person would have; it is never adjusted until it passes. The tests that
//! download tools or need a language's toolchain are `#[ignore]`d, so a plain `cargo test`
//! lists them as ignored, never as passed. Run them with
//! `cargo test --locked --test packs_e2e -- --ignored`.

#[cfg(test)]
mod tests {
    use harness_runner::scaffold::source::own_repo;

    use std::path::{Path, PathBuf};
    use std::process::{Command, Output, Stdio};

    /// A project folder outside every checkout, so no manifest or config above it counts.
    #[derive(Debug)]
    struct Demo {
        root: PathBuf,
    }

    impl Drop for Demo {
        fn drop(&mut self) {
            if !std::thread::panicking() {
                let _gone = std::fs::remove_dir_all(&self.root);
                let _bin = std::fs::remove_dir_all(self.other_bin());
            }
        }
    }

    fn text(output: &Output) -> String {
        format!(
            "{}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        )
    }

    impl Demo {
        fn new(name: &str, files: &[(&str, &str)]) -> Self {
            let root = std::env::temp_dir()
                .canonicalize()
                .unwrap()
                .join(format!("harness-packs-{name}-{}", std::process::id()));
            let _old = std::fs::remove_dir_all(&root);
            std::fs::create_dir_all(&root).unwrap();
            let demo = Self { root };
            for (path, body) in files {
                demo.write(path, body);
            }
            demo
        }

        fn path(&self, path: &str) -> PathBuf {
            self.root.join(path)
        }

        fn read(&self, path: &str) -> String {
            std::fs::read_to_string(self.path(path)).unwrap()
        }

        fn write(&self, path: &str, body: &str) {
            let full = self.path(path);
            std::fs::create_dir_all(full.parent().unwrap()).unwrap();
            std::fs::write(full, body).unwrap();
        }

        fn run(&self, program: impl AsRef<Path>, args: &[&str]) -> Output {
            let mut command = Command::new(program.as_ref());
            for name in [
                "CI",
                "GITHUB_ACTIONS",
                "CARGO_TARGET_DIR",
                "CARGO_BUILD_TARGET_DIR",
                "CARGO_BUILD_BUILD_DIR",
                "VIRTUAL_ENV",
            ] {
                command.env_remove(name);
            }
            // Other copies of the project's tools: a step that runs one of them fails.
            let path = std::env::var_os("PATH").unwrap_or_default();
            let path = std::iter::once(self.other_bin()).chain(std::env::split_paths(&path));
            command.env("PATH", std::env::join_paths(path).unwrap());
            own_repo(&mut command)
                .args(args)
                .current_dir(&self.root)
                .stdin(Stdio::null())
                .output()
                .unwrap()
        }

        /// The folder that comes first on the `PATH` of every command.
        fn other_bin(&self) -> PathBuf {
            self.root.with_extension("bin")
        }

        /// Puts a program on the `PATH` that always fails, as a copy of another project would.
        #[cfg(unix)]
        fn plant_other(&self, program: &str) {
            use std::os::unix::fs::PermissionsExt;
            let path = self.other_bin().join(program);
            std::fs::create_dir_all(self.other_bin()).unwrap();
            std::fs::write(
                &path,
                "#!/bin/sh\necho \"error: not the project's copy\"\nexit 1\n",
            )
            .unwrap();
            std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
        }

        fn ok(&self, program: &str, args: &[&str]) {
            let output = self.run(program, args);
            assert!(
                output.status.success(),
                "{program} {args:?}: {}",
                text(&output)
            );
        }

        fn commit(&self, message: &str) {
            self.ok("git", &["add", "--all"]);
            self.ok(
                "git",
                &[
                    "-c",
                    "user.name=t",
                    "-c",
                    "user.email=t@example.test",
                    "-c",
                    "commit.gpgsign=false",
                    "-c",
                    "core.hooksPath=/dev/null",
                    "commit",
                    "--quiet",
                    "--message",
                    message,
                ],
            );
        }

        fn harness(&self, args: &[&str]) -> Output {
            self.run(env!("CARGO_BIN_EXE_harness"), args)
        }

        /// The project's first commit, then `harness init`.
        fn init(&self) {
            self.ok("git", &["init", "--quiet", "--initial-branch", "main"]);
            self.commit("feat: start the project");
            let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
            let from = source.to_string_lossy();
            let init = self.harness(&["init", "--from", &from, "--owner", "someone"]);
            assert!(init.status.success(), "{}", text(&init));
        }

        /// [`Self::init`] and the pinned tools.
        fn set_up(&self) {
            self.init();
            self.install_tools();
        }

        fn install_tools(&self) -> String {
            let tools = self.harness(&["tools", "install", "--skip-scheduled"]);
            assert!(tools.status.success(), "{}", text(&tools));
            String::from_utf8_lossy(&tools.stdout).into_owned()
        }

        /// A requested image trial must prove reuse. Keep the source trial as the default.
        fn set_up_pack(&self, pack: &str) {
            use std::env::{VarError::NotPresent, var};

            let prefix = format!("HARNESS_TEST_{}", pack.to_ascii_uppercase());
            let image = var(format!("{prefix}_IMAGE"));
            let digest = var(format!("{prefix}_SHA256"));
            let (folder, pin) = match (image, digest) {
                (Err(NotPresent), Err(NotPresent)) => return self.set_up(),
                (Ok(path), Ok(hash)) if Path::new(&path).is_absolute() => (path, hash),
                _ => panic!("set both `{prefix}_IMAGE` (absolute path) and `{prefix}_SHA256`"),
            };
            self.init();
            let helper = concat!(env!("CARGO_MANIFEST_DIR"), "/../tools/ci_tools.py");
            let args = [
                "-I",
                "-B",
                helper,
                "--pack",
                pack,
                &folder,
                "--require",
                &pin,
            ];
            let restored = self.run("python3", &args);
            assert!(restored.status.success(), "{}", text(&restored));
            let names = match pack {
                "rust" => ["cargo-deny", "cargo-llvm-cov", "cargo-nextest"],
                "go" => ["golangci-lint", "gotestsum", "govulncheck"],
                _ => panic!("no image trial for `{pack}`"),
            };
            for name in names {
                for kind in ["bin", "sha256"] {
                    let file = format!(".harness/tools/{kind}/{name}");
                    assert!(self.path(&file).is_file(), "missing restored file `{file}`");
                }
            }
            let report = self.install_tools();
            let hits: Vec<_> = report
                .lines()
                .filter_map(|line| {
                    let (name, status) = line.split_once(' ')?;
                    status.ends_with(": already installed").then_some(name)
                })
                .collect();
            assert_eq!(hits, names, "{report}");
            eprintln!("{pack} image verified\n{report}");
        }

        fn green(&self) {
            let output = self.harness(&["verify", "fast"]);
            assert!(output.status.success(), "{}", text(&output));
        }

        /// `verify full` on a branch with a commit, where `test-lists` compares the tests.
        fn full_is_green_on_a_branch(&self) {
            self.commit("build: add the harness");
            self.ok("git", &["switch", "--quiet", "--create", "feat/x"]);
            self.write("NOTES.md", "# Notes\n");
            self.commit("docs: add notes");
            let output = self.harness(&["verify", "full"]);
            assert!(output.status.success(), "{}", text(&output));
        }

        /// With `body` planted at `path`, `verify fast` fails and its text holds each of
        /// `says`. The file is then put back.
        fn red(&self, path: &str, body: &str, says: &[&str]) {
            let before = std::fs::read_to_string(self.path(path)).ok();
            self.write(path, body);
            let output = self.harness(&["verify", "fast"]);
            let printed = text(&output);
            assert_eq!(output.status.code(), Some(1), "{path}: {printed}");
            for want in says {
                assert!(printed.contains(want), "`{want}` in {printed}");
            }
            match before {
                Some(before) => self.write(path, &before),
                None => std::fs::remove_file(self.path(path)).unwrap(),
            }
        }
    }

    /// `cargo init --lib`: no `Cargo.lock`, no doc example.
    #[test]
    #[ignore = "packs-e2e: installs the pinned cargo tools; run with --ignored"]
    fn rust() {
        let demo = Demo::new("rust", &[]);
        demo.ok(
            "cargo",
            &[
                "init", "--quiet", "--lib", "--vcs", "none", "--name", "demo", ".",
            ],
        );
        demo.write(".gitignore", "/target\nCargo.lock\n");
        let manifest = demo.read("Cargo.toml");
        demo.set_up_pack("rust");
        assert_eq!(demo.read("Cargo.toml"), manifest);
        demo.green();
        // The person's own command does what it did, also with a warning in the code.
        let lib = demo.read("src/lib.rs");
        demo.write("src/lib.rs", &format!("{lib}\nfn unused() {{}}\n"));
        demo.ok("cargo", &["test", "--quiet"]);
        demo.write("src/lib.rs", &lib);
        demo.red(
            "src/lib.rs",
            &lib.replace("(result, 4)", "(result, 5)"),
            &["error[test]: ", "it_works"],
        );
        demo.red(
            "src/lib.rs",
            &format!("{lib}\nfn unused() {{}}\n"),
            &["error[clippy]: ", "unused"],
        );
        demo.red(
            "src/lib.rs",
            &format!("{lib}\n/// One.\npub fn one() -> u8 {{\n    \"a\"\n}}\n"),
            &["mismatched types"],
        );
        demo.red(
            "src/lib.rs",
            &format!("/// ```\n/// assert_eq!(demo::add(1, 1), 3);\n/// ```\n{lib}"),
            &["error[doctest]: "],
        );
        // `verify full` is not asserted: cargo-deny refuses a crate with no license, and the
        // license policy is the owner's.
    }

    /// A crate in a folder beside a JavaScript app: its own commands work as before, and the
    /// checks run in its folder. The crate has no library.
    #[test]
    #[ignore = "packs-e2e: installs the pinned cargo tools; run with --ignored"]
    fn rust_in_a_subfolder() {
        let main = "fn main() {\n    println!(\"{}\", add(1, 2));\n}\n\n\
                    fn add(left: u8, right: u8) -> u8 {\n    left + right\n}\n\n\
                    #[cfg(test)]\nmod tests {\n    use super::add;\n\n    #[test]\n    \
                    fn it_adds() {\n        assert_eq!(add(2, 2), 4);\n    }\n}\n";
        let demo = Demo::new("rust-sub", &[("README.md", "# Demo\n")]);
        std::fs::create_dir_all(demo.path("backend")).unwrap();
        demo.ok(
            "cargo",
            &[
                "init", "--quiet", "--vcs", "none", "--name", "api", "backend",
            ],
        );
        demo.write(".gitignore", "target\n");
        demo.write("backend/src/main.rs", main);
        let in_backend = || {
            let mut command = Command::new("cargo");
            command
                .env_remove("CARGO_TARGET_DIR")
                .env_remove("CARGO_BUILD_TARGET_DIR")
                .env_remove("CARGO_BUILD_BUILD_DIR");
            own_repo(&mut command)
                .args(["test", "--quiet"])
                .current_dir(demo.path("backend"))
                .output()
                .unwrap()
        };
        assert!(in_backend().status.success());
        demo.set_up_pack("rust");
        let output = in_backend();
        assert!(output.status.success(), "{}", text(&output));
        assert!(!demo.path("Cargo.toml").exists());
        demo.green();
        demo.red(
            "backend/src/main.rs",
            &main.replace("left + right", "left * 3 + right"),
            &["error[test-backend]: ", "it_adds"],
        );
        demo.red(
            "backend/src/main.rs",
            &format!("{main}\nfn unused() {{}}\n"),
            &["error[clippy-backend]: ", "unused"],
        );
        demo.red(
            "backend/src/main.rs",
            &main.replace("    left", "  left"),
            &["error[fmt-backend]: "],
        );
        demo.commit("build: add the harness");
        demo.ok("git", &["switch", "--quiet", "--create", "feat/x"]);
        demo.write(
            "backend/src/main.rs",
            &main.replace("add(1, 2)", "add(1, 3)"),
        );
        demo.commit("feat: change the sum");
        demo.green();
    }

    /// A small JavaScript app with no dependency, no linter and no build.
    #[test]
    #[ignore = "packs-e2e: needs node and npm; run with --ignored"]
    fn javascript() {
        let test = "import test from 'node:test';\nimport assert from 'node:assert';\n\
                    import { add } from './add.mjs';\n\n\
                    test('adds two numbers', () => {\n  assert.equal(add(1, 2), 3);\n});\n";
        let demo = Demo::new(
            "javascript",
            &[
                (
                    "package.json",
                    "{\"name\":\"demo\",\"version\":\"1.0.0\",\"scripts\":{\"test\":\"node --test\"}}\n",
                ),
                ("src/add.mjs", "export const add = (a, b) => a + b;\n"),
                ("src/add.test.mjs", test),
            ],
        );
        demo.set_up();
        demo.green();
        demo.red(
            "src/add.mjs",
            "export const add = (a, b) => a - b;\n",
            &["error[ts-test]: ", "adds two numbers"],
        );
        // A run of no test is not green.
        for none in [
            test.replace("test('adds", "test.skip('adds"),
            "import './add.mjs';\n".to_owned(),
        ] {
            let says = ["error[ts-test]: no result", "ran no test"];
            demo.red("src/add.test.mjs", &none, &says);
        }
        demo.full_is_green_on_a_branch();
        // On the branch, taking the script out is not a way to pass.
        for now in ["{}", "{\"scripts\":{\"test\":\"exit 0\"}}"] {
            demo.red(
                "package.json",
                now,
                &[
                    "error[ts-test]: no result",
                    "package.json#scripts.test",
                    "harness/gates.toml",
                ],
            );
        }
    }

    /// A component edit needs the project's checker, even with no change to a .ts file.
    #[cfg(unix)]
    #[test]
    fn svelte_component() {
        use std::os::unix::fs::PermissionsExt;
        let demo = Demo::new(
            "svelte",
            &[
                (
                    "package.json",
                    r#"{"devDependencies":{"svelte-check":"4"}}"#,
                ),
                ("tsconfig.json", "{}"),
                ("src/Trial view.svelte", "<div/>"),
                (".gitignore", "node_modules/\n"),
            ],
        );
        demo.init();
        demo.commit("build: install the harness");
        demo.ok("git", &["switch", "-qc", "feat/view"]);
        demo.plant_other("svelte-check");
        let checker = "node_modules/.bin/svelte-check";
        demo.write(
            checker,
            r#"#!/bin/sh
test "$*" = "--tsconfig ./tsconfig.json --output machine-verbose" || exit 2
echo '0 START "."'
echo '1 {"type":"ERROR","filename":"src/Trial view.svelte","start":{"line":1},"message":"Type mismatch"}'
echo '2 COMPLETED 1 FILES 1 ERRORS 0 WARNINGS 1 FILES_WITH_PROBLEMS'
exit 1
"#,
        );
        std::fs::set_permissions(demo.path(checker), std::fs::Permissions::from_mode(0o755))
            .unwrap();
        demo.write(
            "src/Trial view.svelte",
            "<script lang='ts'>\nlet x: string = 1;\n</script>",
        );
        let result = demo.harness(&["verify", "fast", "--step", "ts-svelte"]);
        let report = text(&result);
        assert!(
            report.contains("error[ts-svelte]: Type mismatch\n  --> src/Trial view.svelte:2\n"),
            "{report}"
        );
        assert_eq!(result.status.code(), Some(1));
    }

    /// A `tsconfig.json` that only references other projects.
    fn typescript_references(demo: &Demo, cart: &str) {
        // The layout that Vite makes: the root file only names the real ones.
        let settings = demo.read("tsconfig.json");
        demo.write("tsconfig.app.json", &settings);
        demo.write(
            "tsconfig.json",
            "{\n  // The projects.\n  \"files\": [],\n  \
             \"references\": [{ \"path\": \"./tsconfig.app.json\" }]\n}\n",
        );
        demo.green();
        demo.red(
            "src/cart.ts",
            &format!("{cart}\nexport const bad: number = 'a';\n"),
            &["error[ts-types-build]: ", "src/cart.ts:10", "TS2322"],
        );

        // Projects that reference each other, from a clean checkout.
        let project = |name: &str, references: &str| {
            format!(
                "{{\n  \"compilerOptions\": {{ \"composite\": true, \"strict\": true, \
                 \"module\": \"esnext\", \"moduleResolution\": \"bundler\", \
                 \"rootDir\": \".\", \"outDir\": \"../node_modules/.built/{name}\" }},\n  \
                 \"references\": [{references}]\n}}\n"
            )
        };
        demo.write("lib/tsconfig.json", &project("lib", ""));
        demo.write("lib/one.ts", "export const one: number = 1;\n");
        demo.write(
            "app/tsconfig.json",
            &project("app", "{ \"path\": \"../lib\" }"),
        );
        let two = "import { one } from \"../lib/one\";\n\nexport const two: number = one + 1;\n";
        demo.write("app/two.ts", two);
        demo.write(
            "tsconfig.json",
            "{\n  \"files\": [],\n  \"references\": [{ \"path\": \"./app\" }]\n}\n",
        );
        demo.green();
        demo.red(
            "app/two.ts",
            &two.replace("number", "string"),
            &["error[ts-types-build]: ", "app/two.ts", "TS2322"],
        );
    }

    /// TypeScript with its own vitest, eslint and tsc, written with single quotes and no
    /// prettier.
    #[test]
    #[ignore = "packs-e2e: installs npm packages; run with --ignored"]
    fn typescript() {
        let cart = "export interface Item {\n  price: number;\n  qty: number;\n}\n\n\
                    export function total(items: Item[]): number {\n  \
                    return items.reduce((sum, item) => sum + item.price * item.qty, 0);\n}\n";
        let test = "import { expect, test } from 'vitest';\nimport { total } from '../src/cart.js';\n\n\
                    test('totals a cart', () => {\n  \
                    expect(total([{ price: 2, qty: 3 }])).toBe(6);\n});\n";
        let demo = Demo::new(
            "typescript",
            &[
                (
                    "package.json",
                    "{\n  \"name\": \"demo\",\n  \"version\": \"1.0.0\",\n  \"private\": true,\n  \
                     \"type\": \"module\",\n  \"scripts\": { \"test\": \"vitest run\", \"lint\": \"eslint .\" },\n  \
                     \"devDependencies\": { \"typescript\": \"^5.6.0\", \"vitest\": \"^2.1.0\", \
                     \"eslint\": \"^9.0.0\", \"typescript-eslint\": \"^8.0.0\" }\n}\n",
                ),
                (
                    "eslint.config.js",
                    "import tseslint from 'typescript-eslint';\n\
                     export default tseslint.config(...tseslint.configs.recommended);\n",
                ),
                (
                    "tsconfig.json",
                    "{ \"compilerOptions\": { \"target\": \"ES2022\", \"module\": \"NodeNext\", \
                     \"strict\": true, \"skipLibCheck\": true }, \"include\": [\"src\", \"test\"] }\n",
                ),
                (".gitignore", "node_modules\n"),
                ("src/cart.ts", cart),
                ("test/cart.test.ts", test),
            ],
        );
        demo.ok(
            "npm",
            &["install", "--ignore-scripts", "--no-audit", "--no-fund"],
        );
        demo.set_up();
        // The checks run the project's own copies.
        for program in ["tsc", "vitest", "eslint"] {
            demo.plant_other(program);
        }
        demo.green();
        demo.red(
            "test/cart.test.ts",
            &test.replace("toBe(6)", "toBe(7)"),
            &["error[ts-test]: ", "totals a cart"],
        );
        demo.red(
            "test/cart.test.ts",
            &test.replace("test('", "test.skip('"),
            &["error[ts-test]: no result", "ran no test"],
        );
        demo.red(
            "src/cart.ts",
            &format!("{cart}\nexport const bad: number = 'a';\n"),
            &["error[ts-types]: ", "src/cart.ts:10", "TS2322"],
        );
        demo.red(
            "src/cart.ts",
            &format!("{cart}\nexport function any(x: any) {{\n  return x;\n}}\n"),
            &["error[ts-lint]: ", "Unexpected any"],
        );
        demo.full_is_green_on_a_branch();

        typescript_references(&demo, cart);

        std::fs::remove_file(demo.path("tsconfig.json")).unwrap();
        let output = text(&demo.harness(&["verify", "fast"]));
        assert!(output.contains("error[ts-types]: no result"), "{output}");
    }

    const PY_SOURCE: &str = "import click\n\n\ndef ok() -> bool:\n    return bool(click.Command)\n";
    const PY_TEST: &str = "from demo import ok\n\n\ndef test_ok() -> None:\n    assert ok()\n";

    fn python_project(settings: &str) -> String {
        format!(
            "[project]\nname = \"demo\"\nversion = \"0.1.0\"\nrequires-python = \">=3.11\"\n\
             dependencies = [\"click\"]\n\n[build-system]\nrequires = [\"hatchling\"]\n\
             build-backend = \"hatchling.build\"\n\n[dependency-groups]\n\
             dev = [\"pytest\", \"mypy\"]\n{settings}"
        )
    }

    /// A `src` layout with a dependency, in an environment that uv made.
    #[test]
    #[ignore = "packs-e2e: needs uv and installs Python packages; run with --ignored"]
    fn python_with_dependencies() {
        let demo = Demo::new(
            "python",
            &[
                (
                    "pyproject.toml",
                    &python_project("\n[tool.mypy]\nstrict = true\n"),
                ),
                (".gitignore", ".venv\n__pycache__\n"),
                ("src/demo/__init__.py", PY_SOURCE),
                ("src/demo/py.typed", ""),
                ("tests/test_ok.py", PY_TEST),
            ],
        );
        demo.ok("uv", &["sync", "--quiet"]);
        demo.set_up();
        demo.green();
        demo.red(
            "src/demo/__init__.py",
            &PY_SOURCE.replace("bool(click.Command)", "not click.Command"),
            &["error[py-test]: ", "test_ok"],
        );
        demo.red(
            "src/demo/__init__.py",
            &format!("{PY_SOURCE}\n\nbad = nope\n"),
            &["error[py-lint]: ", "nope"],
        );
        demo.red(
            "src/demo/__init__.py",
            &format!("{PY_SOURCE}\n\nbad: int = \"a\"\n"),
            &["error[py-types]: ", "src/demo/__init__.py:8"],
        );
        demo.full_is_green_on_a_branch();
        demo.red(
            "pyproject.toml",
            &python_project(""),
            &["error[py-types]: no result", "pyproject.toml#tool.mypy"],
        );

        // With no environment, the failing row says what ran instead and what to do.
        std::fs::remove_dir_all(demo.path(".venv")).unwrap();
        let output = demo.harness(&["verify", "fast", "--step", "py-test"]);
        let printed = text(&output);
        assert_eq!(output.status.code(), Some(1), "{printed}");
        assert!(printed.contains("uv sync"), "{printed}");
    }

    /// One module and its test: no environment, no dependency, unformatted, no types.
    #[test]
    #[ignore = "packs-e2e: installs the pinned Python tools; run with --ignored"]
    fn python_with_nothing_set_up() {
        let module = "cache = {}\ndef greet( name ): return 'hello ' + name\n";
        let demo = Demo::new(
            "python-plain",
            &[
                ("requirements.txt", ""),
                ("pkg/__init__.py", "from .core import one\n"),
                ("pkg/core.py", "one = 1\n"),
                ("greet.py", module),
                (
                    "test_greet.py",
                    "from greet import greet\n\n\ndef test_greet():\n    assert greet('a') == 'hello a'\n",
                ),
            ],
        );
        demo.set_up();
        demo.green();
        demo.red(
            "greet.py",
            &module.replace("hello", "bye"),
            &["error[py-test]: ", "test_greet"],
        );
        demo.red(
            "greet.py",
            &format!("{module}nope(1)\n"),
            &["error[py-lint]: ", "nope"],
        );
    }

    #[test]
    #[ignore = "packs-e2e: needs go and installs the pinned Go tools; run with --ignored"]
    fn go() {
        let calc = "package calc\n\nimport \"errors\"\n\n// ErrDiv is returned on division by zero.\n\
                    var ErrDiv = errors.New(\"division by zero\")\n\n// Div divides a by b.\n\
                    func Div(a, b int) (int, error) {\n\tif b == 0 {\n\t\treturn 0, ErrDiv\n\t}\n\
                    \treturn a / b, nil\n}\n";
        let test = "package calc\n\nimport (\n\t\"os\"\n\t\"testing\"\n)\n\nfunc TestDiv(t *testing.T) {\n\
                    \tfile, err := os.Open(\"calc.go\")\n\tif err != nil {\n\t\tt.Fatal(err)\n\t}\n\
                    \tdefer file.Close()\n\tif got, _ := Div(6, 3); got != 2 {\n\
                    \t\tt.Fatalf(\"got %d\", got)\n\t}\n}\n";
        let demo = Demo::new(
            "go",
            &[
                ("go.mod", "module example.com/calc\n\ngo 1.22\n"),
                ("calc.go", calc),
                ("calc_test.go", test),
            ],
        );
        demo.set_up_pack("go");
        demo.green();
        demo.red(
            "calc.go",
            &calc.replace("a / b", "a * b"),
            &["error[go-test]: ", "TestDiv"],
        );
        demo.red(
            "calc_test.go",
            &test.replace("got %d", "got %s"),
            &["error[go-vet]: ", "calc_test.go:15"],
        );
        demo.red(
            "calc.go",
            &calc.replace("a / b, nil", "\"a\", nil"),
            &["error[go-vet]: ", "calc.go:13"],
        );
        check_go_race(&demo);
        demo.full_is_green_on_a_branch();
    }

    fn one_step_passes(demo: &Demo, tier: &str, step: &str) {
        let output = demo.harness(&["verify", tier, "--step", step]);
        let printed = text(&output);
        assert!(output.status.success(), "{printed}");
        assert!(
            printed.contains("verify passed: 1 check in ") && !printed.contains("did not run"),
            "{printed}"
        );
    }

    // Both writes produce the same value. Only the race detector can tell them apart.
    fn check_go_race(demo: &Demo) {
        let path = "race_test.go";
        demo.write(
            path,
            r#"package calc

import "testing"

func TestSharedCounter(t *testing.T) {
	done := make(chan struct{})
	var counter int
	go func() {
		counter = 1
		close(done)
	}()
	counter = 1
	<-done
	if counter != 1 {
		t.Fatal(counter)
	}
}
"#,
        );
        one_step_passes(demo, "fast", "go-test");
        let output = demo.harness(&["verify", "full", "--step", "go-race"]);
        let printed = text(&output);
        assert_eq!(output.status.code(), Some(1), "{printed}");
        assert!(
            printed.contains("error[go-race]: ") && printed.contains("TestSharedCounter"),
            "{printed}"
        );
        let path_to_log = printed
            .lines()
            .find_map(|line| line.strip_prefix("  = note: full log: "))
            .expect("go-race failure log");
        let log = std::fs::read_to_string(demo.path(path_to_log)).unwrap();
        assert!(log.contains("WARNING: DATA RACE"), "{log}");
        let fixed = demo
            .read(path)
            .replace("\tcounter = 1\n\t<-done", "\t<-done\n\tcounter = 1");
        demo.write(path, &fixed);
        one_step_passes(demo, "full", "go-race");
        std::fs::remove_file(demo.path(path)).unwrap();
    }

    /// A project that starts empty is green. Once it holds code that no step checks, it is
    /// not, and the row names the command that adds the steps.
    #[test]
    fn a_pack_is_added_after_init() {
        let demo = Demo::new("later", &[("README.md", "# Later\n")]);
        demo.init();
        demo.green();
        demo.write("docs/conf.py", "project = 'x'\n");
        demo.green();
        demo.write("app/main.py", "print('hi')\n");
        let output = demo.harness(&["verify", "fast"]);
        let printed = text(&output);
        assert_eq!(output.status.code(), Some(1), "{printed}");
        assert!(
            printed.contains("error[code]: no result: no check checks the code"),
            "{printed}"
        );
        assert!(
            printed.contains("harness upgrade --packs python"),
            "{printed}"
        );

        let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let from = source.to_string_lossy();
        let added = demo.harness(&["upgrade", "--from", &from, "--packs", "python"]);
        assert!(added.status.success(), "{}", text(&added));
        assert!(text(&added).contains("py-test"), "{}", text(&added));
        for (path, want) in [
            ("harness/gates.toml", "id = \"py-test\""),
            ("harness/gates.toml", "id = \"test-lists\""),
            ("harness/quality.toml", "step = \"py-test\""),
            ("harness/tools.toml", "[tool.ruff]"),
            ("harness/project.toml", "packs = [\"python\", \"core\"]"),
            ("harness/project.toml", "[[test_list]]"),
            ("harness/harness.lock", "python"),
            ("docs/standards/python/python.md", "py-test"),
        ] {
            assert!(demo.read(path).contains(want), "{want} in {path}");
        }
        // The new steps are planned: the run now wants their pinned tools.
        let planned = text(&demo.harness(&["verify", "fast"]));
        assert!(planned.contains("did not run: ruff "), "{planned}");

        // A second run adds nothing, and there is nothing left to settle.
        let gates = demo.read("harness/gates.toml");
        let again = demo.harness(&["upgrade", "--from", &from, "--packs", "python"]);
        assert!(text(&again).contains("new steps: none"), "{}", text(&again));
        assert_eq!(demo.read("harness/gates.toml"), gates);
        assert!(!demo.path("harness/gates.toml.harness-new").exists());
        let check = demo.harness(&["upgrade", "--from", &from, "--check"]);
        assert!(check.status.success(), "{}", text(&check));
    }

    /// Each language pack, with none, one or both of the opt-in standards and docs packs,
    /// installs docs whose links and agent maps pass: no file of the default install links to
    /// a file that only an opt-in pack installs, and neither opt-in pack links to a file that
    /// only the other installs (rulings R-342, R-343). The steps need no toolchain.
    #[test]
    fn each_pack_installs_docs_with_working_links() {
        let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let from = source.to_string_lossy();
        let check = |language: &str| {
            for (standards, docs) in [(false, false), (true, false), (false, true), (true, true)] {
                let packs: Vec<&str> = [
                    language,
                    if standards { "standards" } else { "" },
                    if docs { "docs" } else { "" },
                ]
                .into_iter()
                .filter(|name| !name.is_empty())
                .collect();
                let name = format!("links-{}", packs.join("-"));
                let demo = Demo::new(&name, &[("README.md", "# Demo\n")]);
                demo.ok("git", &["init", "--quiet", "--initial-branch", "main"]);
                demo.commit("feat: start the project");
                let joined = packs.join(",");
                let mut args = vec!["init", "--from", &from, "--owner", "someone"];
                if !packs.is_empty() {
                    args.extend(["--packs", joined.as_str()]);
                }
                let init = demo.harness(&args);
                assert!(init.status.success(), "{name}: {}", text(&init));
                let found = std::fs::read_dir(demo.path("docs/standards"))
                    .unwrap()
                    .filter(|entry| entry.as_ref().unwrap().path().is_file())
                    .count();
                assert_eq!(found, if standards { 19 } else { 1 }, "{name}");
                for path in [
                    "docs/README.md",
                    "ARCHITECTURE.md",
                    "docs/plans/_template.md",
                ] {
                    assert_eq!(demo.path(path).is_file(), docs, "{name}: {path}");
                }
                let output =
                    demo.harness(&["verify", "fast", "--step", "links", "--step", "agents-md"]);
                assert!(output.status.success(), "{name}: {}", text(&output));
            }
        };
        std::thread::scope(|scope| {
            for language in ["", "python", "rust", "go", "typescript"] {
                scope.spawn(move || check(language));
            }
        });
    }
}
