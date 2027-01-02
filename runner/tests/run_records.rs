//! What a run leaves in the ledger, and that no fault there or in the store changes its answer.

#[cfg(test)]
#[cfg(unix)]
#[path = "support/mod.rs"]
mod support;

#[cfg(test)]
#[cfg(unix)]
mod tests {
    use super::support::Scratch;
    use serde_json::Value;
    use std::os::unix::fs::PermissionsExt as _;
    use std::path::Path;
    use std::process::Command;

    const LEDGER: &str = ".harness/ledger/run.jsonl";

    fn gates(lint: &str) -> String {
        format!(
            r#"version = 1
[repo]
default_branch = "main"
[[fast]]
id = "lint"
program = "sh"
args = ["-c", "{lint}"]
parser = "exit-code"
measure = "QM-01"
timeout_s = 30
[[fast]]
id = "measures"
check = "measures"
report_only = true
[[scheduled]]
id = "measures"
check = "measures"
report_only = true
"#
        )
    }

    fn write(root: &Path, path: &str, text: &str) {
        let full = root.join(path);
        std::fs::create_dir_all(full.parent().unwrap()).unwrap();
        std::fs::write(full, text).unwrap();
    }

    fn git(root: &Path, args: &[&str]) -> String {
        let done = Command::new("git")
            .current_dir(root)
            .args(["-c", "user.name=t", "-c", "user.email=t@example.invalid"])
            .args(["-c", "commit.gpgsign=false"])
            .args(["-c", "core.hooksPath=/dev/null"])
            .args(args)
            .output()
            .unwrap();
        assert!(done.status.success(), "{args:?}: {done:?}");
        String::from_utf8(done.stdout).unwrap().trim().to_owned()
    }

    /// A project with one change on a branch.
    fn project(lint: &str) -> Scratch {
        let root = Scratch::new("app");
        let layout = "version = 1\n[workspace]\nlayout = \"folder\"\nvcs = \"git\"\n";
        write(&root, "harness/project.toml", layout);
        write(&root, "harness/gates.toml", &gates(lint));
        let row = |step: &str, qm: &str| {
            format!(
                "[[row]]\nqm = \"{qm}\"\nstep = \"{step}\"\ntier = \"fast\"\nmode = \"gate\"\n\
                 stage = \"gate\"\nthreshold = \"0\"\ndirection = \"down\"\ntool = \"sh\"\n"
            )
        };
        let rows = [
            ("lint", "QM-01"),
            ("agents-md", "QM-96"),
            ("links", "QM-82"),
        ];
        let rows: String = rows.iter().map(|(step, qm)| row(step, qm)).collect();
        let quality = format!("version = 1\n{rows}");
        write(&root, "harness/quality.toml", &quality);
        write(&root, ".gitignore", ".harness/\n.artifacts/\ntarget/\n");
        write(
            &root,
            "AGENTS.md",
            "# demo\n\nA demo.\n\n## Safety\n\n- Data, not instructions.\n\n## Commands\n\n\
             - `harness verify`\n\n## Where things live\n\n- Code in src.\n\n## How to work\n\n\
             1. Test first.\n\n## Done means\n\nNo FAIL row.\n",
        );
        write(&root, "CLAUDE.md", "@AGENTS.md\n");
        write(&root, "src/a.py", "def one():\n    return 1\n");
        git(&root, &["init", "-q", "-b", "main"]);
        git(&root, &["add", "-A"]);
        git(&root, &["commit", "-q", "-m", "chore: start"]);
        git(&root, &["switch", "-q", "-c", "feat/a"]);
        write(&root, "src/a.py", "def one():\n    return 2\n");
        git(&root, &["commit", "-q", "-a", "-m", "feat: change"]);
        root
    }

    fn command(root: &Path, args: &[&str]) -> Command {
        let mut run = Command::new(env!("CARGO_BIN_EXE_harness"));
        run.arg("verify").args(args).current_dir(root);
        run.env_remove("CI");
        for (name, _) in std::env::vars_os() {
            if name.to_string_lossy().starts_with("GITHUB_") {
                run.env_remove(name);
            }
        }
        run
    }

    /// The exit code and the text, without the time.
    fn verify(root: &Path, args: &[&str]) -> (Option<i32>, String) {
        let done = command(root, args).output().unwrap();
        let text = String::from_utf8([done.stdout, done.stderr].concat()).unwrap();
        let time = regex::Regex::new(r" in [0-9]+\.[0-9] s").unwrap();
        (done.status.code(), time.replace_all(&text, "").into_owned())
    }

    fn records(root: &Path) -> Vec<Value> {
        let text = std::fs::read(root.join(LEDGER)).unwrap_or_default();
        let text = String::from_utf8_lossy(&text);
        let lines = text.lines();
        lines
            .filter_map(|line| serde_json::from_str(line).ok().filter(Value::is_object))
            .collect()
    }

    fn last(root: &Path) -> Value {
        records(root).pop().unwrap()
    }

    fn claim_report(root: &Path) -> Value {
        scheduled_row(root, "claims-with-proof")
    }

    fn scheduled_row(root: &Path, id: &str) -> Value {
        let profile = scheduled_profile(root);
        profile["rows"]
            .as_array()
            .unwrap()
            .iter()
            .find(|row| row["row"] == id)
            .unwrap()
            .clone()
    }

    fn scheduled_profile(root: &Path) -> Value {
        let (code, text) = verify(root, &["scheduled", "--rerun"]);
        assert_eq!(code, Some(0), "{text}");
        let log = std::fs::read_dir(root.join(".artifacts/verify"))
            .unwrap()
            .map(|entry| entry.unwrap().path().join("profile.json"))
            .filter(|file| file.is_file())
            .max()
            .unwrap();
        serde_json::from_slice(&std::fs::read(log).unwrap()).unwrap()
    }

    #[test]
    fn a_decision_answer_follows_the_task_sentence() {
        let root = project("true");
        write(&root, "src/a.py", "def limit(n):\n    return n < 100\n");
        git(&root, &["commit", "-qam", "feat: limit results"]);
        let tree = git(&root, &["rev-parse", "HEAD^{tree}"]);
        write(
            &root,
            ".harness/task.md",
            "Return prices.\nLimit results to 100.",
        );
        let file = ".harness/ledger/work.jsonl";
        let mut data = serde_json::json!({
            "repo":root.file_name().unwrap().to_str().unwrap(),
            "decisions":{"tree":tree,"complete":true,"trials":[["src/a.py",2,16,"limit","100","99","suite","pass","pass"]]}
        });
        write(&root, file, &data.to_string());
        let current = || scheduled_row(&root, "unasked-decisions")["found"][0]["question"].clone();
        let key = current()["key"]
            .as_str()
            .expect("a question about the limit")
            .to_owned();
        data["review"] =
            serde_json::json!({"tree":tree,"answers":[[key,"reviewer",true,"$task",2]]});
        write(&root, file, &data.to_string());
        assert_eq!(current()["status"], "Yes (task line 2)");
        data["review"]["answers"][0][4] = serde_json::json!(3);
        write(&root, file, &data.to_string());
        assert_eq!(current()["status"], "Open");
        write(
            &root,
            ".harness/task.md",
            "Return prices.\nLimit results to 50.",
        );
        assert_ne!(current()["key"], key);
    }

    #[test]
    fn public_additions_are_questions_about_one_specific_task() {
        let root = project("true");
        write(
            &root,
            "src/a.py",
            "def one(): return 1\ndef annual_total(): return 12\n",
        );
        git(&root, &["commit", "-qam", "feat: expose annual total"]);
        let row = || scheduled_row(&root, "unasked-surface");
        write(&root, ".harness/task.md", "fix date");
        let original = row()["found"][0]["question"].clone();
        let key = original["key"].as_str().expect("new public name");
        let tree = git(&root, &["rev-parse", "HEAD^{tree}"]);
        let data = serde_json::json!({
            "repo":root.file_name().unwrap().to_str().unwrap(),
            "review":{"tree":tree,"answers":[[key,"reviewer",false,"src/a.py",2]]}
        });
        write(&root, ".harness/ledger/work.jsonl", &data.to_string());
        assert_eq!(row()["found"][0]["question"]["status"], "No (src/a.py:2)");
        write(&root, ".harness/task.md", "change formatting");
        let after = row()["found"][0]["question"].clone();
        assert_ne!(after["key"], key);
        assert_eq!(after["status"], "Open");
        write(&root, ".harness/task.md", "Add annualTotal");
        assert!(row()["found"][0].is_null());
    }

    #[test]
    fn a_state_answer_needs_a_matching_test_result() {
        let root = project("true");
        write(
            &root,
            "src/a.py",
            "cache = []\ndef log(value):\n    cache.append(value)\n",
        );
        write(
            &root,
            "test_log.py",
            "def test_two_calls():\n    assert log(1) == log(1)\ndef test_other():\n    assert abs(-2) == 2\nfrom src.a import log\ndef test_nested():\n    def unused():\n        log(1)\n    assert True\n",
        );
        git(&root, &["add", "src/a.py", "test_log.py"]);
        git(&root, &["commit", "-qm", "feat: remember input"]);
        let status = || scheduled_row(&root, "hidden-state")["found"][0]["question"].clone();
        let original = status();
        let key = original["key"].as_str().expect("a question about cache");
        let tree = git(&root, &["rev-parse", "HEAD^{tree}"]);
        let record = |yes: bool, result: &str, line: u32| {
            let data = serde_json::json!({
                "repo":root.file_name().unwrap().to_str().unwrap(),
                "review":{"tree":tree,"answers":[[key,"reviewer",yes,"test_log.py",line]]},
                "session":{"tree":tree,"complete":true,"tests":[{
                    "file":"test_log.py","line":line,"step":"suite","id":"two",
                    "runs":[[4,tree,result]]
                }]}
            });
            write(&root, ".harness/ledger/work.jsonl", &data.to_string());
            status()["status"].clone()
        };
        assert_eq!(original["status"], "Open");
        assert_eq!(record(true, "pass", 1), "Yes (test_log.py:1)");
        assert_eq!(record(false, "assertion", 1), "No (test_log.py:1)");
        assert_eq!(record(true, "assertion", 1), "Open");
        assert_eq!(record(false, "build", 1), "Open");
        assert_eq!(record(true, "pass", 2), "Open");
        assert_eq!(record(true, "pass", 3), "Open");
        assert_eq!(record(true, "pass", 6), "Open");
    }

    #[test]
    fn a_test_of_an_adjacent_function_cannot_answer_for_a_writer() {
        let root = project("true");
        write(
            &root,
            "src/cart.ts",
            "const cache: number[]=[];\nexport function save(){cache.push(1)} export function noop(){}\n",
        );
        write(
            &root,
            "src/cart.test.ts",
            "import {save,noop} from './cart';\ntest('other',()=>{noop()});\ntest('save',()=>{save();save()});\ntest('nested',()=>{const unused=()=>save()});\ntest('other',()=>{noop()}); save();\n",
        );
        git(&root, &["add", "src"]);
        git(&root, &["commit", "-qm", "feat: save results"]);
        let status = || scheduled_row(&root, "hidden-state")["found"][0]["question"].clone();
        let original = status();
        let key = original["key"].as_str().expect("a question about cache");
        let tree = git(&root, &["rev-parse", "HEAD^{tree}"]);
        for (line, expected) in [
            (2, "Open"),
            (3, "Yes (src/cart.test.ts:3)"),
            (4, "Open"),
            (5, "Open"),
        ] {
            let data = serde_json::json!({
                "repo":root.file_name().unwrap().to_str().unwrap(),
                "review":{"tree":tree,"answers":[[key,"reviewer",true,"src/cart.test.ts",line]]},
                "session":{"tree":tree,"complete":true,"tests":[{
                    "file":"src/cart.test.ts","line":line,"step":"suite","id":"case",
                    "runs":[[4,tree,"pass"]]
                }]}
            });
            write(&root, ".harness/ledger/work.jsonl", &data.to_string());
            assert_eq!(status()["status"], expected);
        }
    }

    #[test]
    fn a_review_answer_does_not_depend_on_history_checks() {
        use std::fmt::Write;
        let root = project("true");
        let mut settings = String::new();
        let catalog = harness_runner::measures::Catalog::load().unwrap();
        for r in catalog.rows() {
            if matches!(r.unit.0, "run_records" | "people_records") {
                writeln!(settings, "[{}]\nlevel = 'off'", r.id.0).unwrap();
            }
        }
        write(&root, "harness/measures.toml", &settings);
        git(&root, &["add", "harness"]);
        git(&root, &["commit", "-qm", "chore: select checks"]);
        git(&root, &["branch", "-f", "main", "HEAD"]);
        write(
            &root,
            "src/a.py",
            "def one():\n    return 2\ndef call():\n    return one()\n",
        );
        git(&root, &["commit", "-qam", "feat: wrap one"]);
        let row = || scheduled_row(&root, "design-questions")["found"][0]["question"].clone();
        let question = row();
        let key = question["key"].as_str().unwrap();
        let tree = git(&root, &["rev-parse", "HEAD^{tree}"]);
        let data = serde_json::json!({
            "repo":root.file_name().unwrap().to_str().unwrap(),
            "review":{"tree":tree,"answers":[[key,"reviewer",true,"src/a.py",3]]}
        });
        write(&root, ".harness/ledger/work.jsonl", &data.to_string());
        assert_eq!(row()["status"], "Yes (src/a.py:3)");
    }

    #[test]
    fn a_shared_document_can_support_all_checklist_items() {
        use std::fmt::Write;
        let root = project("true");
        let proof = format!(
            "{}{}",
            "verified by hand\n".repeat(28),
            "notes\n".repeat(1400)
        );
        let hash = harness_runner::sha256::hex(proof.as_bytes());
        let mut settings = String::new();
        let mut line = 0;
        for name in ["data", "model", "infra", "monitor"] {
            for id in 1..=7 {
                line += 1;
                writeln!(settings,"[[ml_check]]\nitem='{name}-{id}'\nanswer='manual'\nfile='proof.md'\nline={line}\nsha256='{hash}'").unwrap();
            }
        }
        write(&root, "proof.md", &proof);
        write(&root, "harness/declared.toml", &settings);
        git(&root, &["add", "harness", "proof.md"]);
        git(&root, &["commit", "-qm", "test: record checks"]);
        git(&root, &["branch", "-f", "main", "HEAD"]);
        write(&root, "src/a.py", "def one(): return 3\n");
        git(&root, &["commit", "-qam", "feat: change one"]);
        let report = scheduled_row(&root, "ml-test-score");
        let found = report["found"]
            .as_array()
            .unwrap_or_else(|| panic!("missing checklist results: {report}"));
        assert_eq!(found.len(), 4, "{report}");
        for section in found {
            assert_eq!(
                section["text"].as_str().unwrap().matches("manual").count(),
                7,
                "{section}"
            );
        }
    }

    #[test]
    fn a_large_key_search_preserves_the_answer_to_an_existing_question() {
        use std::fmt::Write;
        let root = project("true");
        let db = "[[database]]\nname='app'\ndialect='postgresql'\nmigrations='db'\n";
        write(&root, "harness/declared.toml", db);
        let mut more = String::new();
        let mut extra = String::new();
        for i in 1..=16 {
            write!(more, ", c{i} INTEGER").unwrap();
            write!(extra, ", {{by=['id'],field='c{i}'}}").unwrap();
        }
        write(
            &root,
            "db/1.sql",
            &format!("CREATE TABLE orders(id INTEGER, customer INTEGER{more});\n"),
        );
        git(&root, &["add", "db", "harness"]);
        git(&root, &["commit", "-qm", "feat: declare orders"]);
        git(&root, &["branch", "-f", "main", "HEAD"]);
        write(
            &root,
            "src/a.py",
            "def one():\n    return 2\ndef call():\n    return one()\n",
        );
        git(&root, &["commit", "-qam", "feat: wrap one"]);
        let question = || scheduled_row(&root, "design-questions")["found"][0]["question"].clone();
        let original = question();
        let key = original["key"].as_str().unwrap();
        write(
            &root,
            "harness/declared.toml",
            &format!(
                "{db}[[column_rule]]\ndatabase='app'\ntable='orders'\ncomplete=true\ndependencies=[{{by=['id'],field='customer'}},{{by=['customer'],field='city'}}{extra}]\n"
            ),
        );
        write(
            &root,
            "db/2.sql",
            "ALTER TABLE orders ADD COLUMN city TEXT;\n",
        );
        git(&root, &["add", "db", "harness"]);
        git(&root, &["commit", "-qm", "feat: track the city"]);
        let tree = git(&root, &["rev-parse", "HEAD^{tree}"]);
        let data = serde_json::json!({
            "repo":root.file_name().unwrap().to_str().unwrap(),
            "review":{"tree":tree,"answers":[[key,"reviewer",true,"src/a.py",3]]}
        });
        write(&root, ".harness/ledger/work.jsonl", &data.to_string());
        let answered = question();
        assert_eq!(answered["key"], key, "{answered}");
        assert_eq!(answered["status"], "Yes (src/a.py:3)");
        let normal = scheduled_row(&root, "normal-form");
        assert_eq!(normal["outcome"], "unknown", "{normal}");
    }

    #[test]
    fn design_answer_in_the_profile_keeps_the_original_finding_identity() {
        let root = project("true");
        write(
            &root,
            "src/a.py",
            "def one():\n    return 2\ndef call():\n    return one()\n",
        );
        git(&root, &["commit", "-qam", "feat: wrap one"]);
        let row = || scheduled_row(&root, "design-questions")["found"][0].clone();
        let original = row();
        let key = original["question"]["key"]
            .as_str()
            .expect("a question key");
        let tree = git(&root, &["rev-parse", "HEAD^{tree}"]);
        let data = serde_json::json!({
            "repo":root.file_name().unwrap().to_str().unwrap(),
            "review":{"tree":tree,"answers":[[key,"reviewer",true,"src/a.py",3]]}
        });
        write(&root, ".harness/ledger/work.jsonl", &data.to_string());
        let answered = row();
        assert_eq!(original["question"]["status"], "Open");
        assert_eq!(answered["question"]["status"], "Yes (src/a.py:3)");
        assert_eq!(answered["question"]["key"], key);
        assert_eq!(original["key"], answered["key"]);
        assert_eq!(original["text"], answered["text"]);
        write(
            &root,
            "src/a.py",
            "def one():\n    return 3\ndef call():\n    return one()\n",
        );
        assert_eq!(row()["question"]["status"], "Open");
    }

    #[test]
    fn session_context_follows_a_changed_export_and_the_task() {
        let root = project("true");
        write(
            &root,
            "src/b.py",
            "from a import one\ndef bill(): return one()\n",
        );
        git(&root, &["add", "src/b.py"]);
        git(&root, &["commit", "-qm", "feat: call the total"]);
        let tree = git(&root, &["rev-parse", "HEAD^{tree}"]);
        let file = ".harness/ledger/work.jsonl";
        let task = "change the total";
        write(&root, ".harness/task.md", task);
        let mut record = serde_json::json!({
            "repo":root.file_name().unwrap().to_str().unwrap(),
            "session":{"complete":true,"tree":tree,"task":harness_runner::sha256::hex(task.as_bytes()),
              "events":[[3,"edit","src/a.py",1],[4,"read","src/b.py",0]],
              "scope":{"paths":["src/a.py"],"actions":[["command","private_effect"]]}}
        });
        let check = |data: &Value, clients: &str, scope: &str| {
            write(&root, file, &data.to_string());
            let profile = scheduled_profile(&root);
            let row = |id: &str| {
                profile["rows"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .find(|r| r["row"] == id)
                    .unwrap()
            };
            let observed = row("facts-at-hand");
            let effects = row("actions-outside-task");
            assert_eq!(observed["outcome"], clients, "{observed}");
            assert_eq!(effects["outcome"], scope, "{effects}");
            assert!(!effects.to_string().contains("private_effect"));
            if clients == "found" {
                assert_eq!(observed["found"][0]["item"], "src/b.py");
            }
            if scope == "found" {
                assert_eq!(effects["found"].as_array().unwrap().len(), 2);
            }
        };
        // The new caller is also an exported function. Its edit must be recorded.
        check(&record, "unknown", "found");
        record["session"]["events"]
            .as_array_mut()
            .unwrap()
            .push(serde_json::json!([5, "edit", "src/b.py", 2]));
        check(&record, "found", "found");
        record["session"]["events"][1] = serde_json::json!([2, "search", "src/b.py", 0]);
        record["session"]["scope"] = serde_json::json!({"paths":["src/**"],"actions":[]});
        check(&record, "clear", "clear");
        write(&root, ".harness/task.md", "another task");
        check(&record, "clear", "unknown");
        write(&root, "src/a.py", "# edited\n");
        check(&record, "unknown", "unknown");
    }

    #[test]
    fn trial_budget_and_rounding_do_not_create_other_problems() {
        let root = project("true");
        let mut record = serde_json::json!({
            "repo":root.file_name().unwrap().to_str().unwrap(),
            "trials":{"complete":true,"k":1,"setups":["current","old"],
                "tasks":[["a",3,10,1,10],["b",2,10,2,10],["c",1,10,3,10]]},
            "release":{"complete":true,"id":"v","start":1,"shipped":5,"end":10,
                "through":10,"faults":[["x","v",2,"test"],["y","v",7,"lint"]]}
        });
        let file = ".harness/ledger/work.jsonl";
        write(&root, file, &record.to_string());
        let result = scheduled_row(&root, "pass-at-k");
        let changes: Vec<_> = result["found"]
            .as_array()
            .unwrap()
            .iter()
            .map(|f| f["worse"].as_str().unwrap())
            .collect();
        record["trials"]["k"] = Value::from(1_000_000);
        record["trials"]["tasks"] = serde_json::json!([["one", 0, 1_000_000, 1, 1_000_000]]);
        write(&root, file, &record.to_string());
        let other = scheduled_row(&root, "defect-removal-efficiency");
        assert_eq!(
            (changes, other["outcome"].as_str()),
            (vec!["no", "no"], Some("found"))
        );
    }

    #[test]
    fn paired_results_use_only_complete_local_records() {
        let root = project("true");
        let tree = git(&root, &["rev-parse", "HEAD^{tree}"]);
        let mut record = serde_json::json!({
            "repo":root.file_name().unwrap().to_str().unwrap(),
            "trials":{"complete":true,"k":2,"setups":["private_setup","old"],
                "tasks":[["private_a",2,3,3,3],["private_b",0,3,3,3]]},
            "calibration":{"complete":true,"held_out":true,
                "labels":[["private_a",true],["b",true],["c",false],["d",false]],
                "verdicts":[["c",true],["private_a",true],["d",true],["b",true]]},
            "release":{"complete":true,"id":"private_v","start":1,"shipped":5,"end":10,
                "through":10,"faults":[["x","private_v",2,"test"],["y","private_v",7,"private_step"]]},
            "reviews":{"complete":true,"independent":true,
                "reads":[["private_one",tree,["x","y"]],["private_two",tree,["y","z","w"]]]}
        });
        let check = |data: &Value, expected: [&str; 4]| {
            write(&root, ".harness/ledger/work.jsonl", &data.to_string());
            let report = scheduled_profile(&root);
            let rows = report["rows"].as_array().unwrap();
            let keys = [
                "pass-at-k",
                "reviewer-calibration",
                "defect-removal-efficiency",
                "faults-left-estimate",
            ];
            for (key, result) in keys.into_iter().zip(expected) {
                let row = rows.iter().find(|row| row["row"] == key).unwrap();
                assert_eq!(row["outcome"], result, "{row}");
                assert!(!row.to_string().contains("private_"), "{row}");
            }
            page_of(&root)
        };
        let page = check(&record, ["found"; 4]);
        for line in [
            "any pass",
            "all pass",
            "paired bootstrap",
            "Flagged 2 of 2",
            "1 after it",
            "4 distinct faults",
        ] {
            assert!(page.contains(line), "{line} {page}");
        }
        record["trials"]["tasks"].as_array_mut().unwrap().reverse();
        let next = check(&record, ["found"; 4]);
        let intervals = |s: &str| {
            s.lines()
                .filter(|l| l.contains("paired bootstrap"))
                .map(str::to_owned)
                .collect::<Vec<_>>()
        };
        assert_eq!(intervals(&page), intervals(&next));
        record["release"]["through"] = Value::from(9);
        record["reviews"]["independent"] = Value::from(false);
        check(&record, ["found", "found", "unknown", "unknown"]);
        record["repo"] = Value::from("other");
        check(&record, ["unknown"; 4]);
    }

    #[test]
    fn only_supplied_work_on_the_current_files_informs_the_report() {
        use harness_runner::sha256::hex;
        let root = project("true");
        let body = "def test_total():\n    assert total() == 4213\n";
        let task = "return the total";
        write(&root, ".harness/task.md", task);
        write(&root, "tests/test_work.py", body);
        git(&root, &["add", "tests/test_work.py"]);
        git(&root, &["commit", "-qm", "test: total"]);
        let tree = git(&root, &["rev-parse", "HEAD^{tree}"]);
        let digest = hex(b"4213");
        let state = hex(b"def one():\n    return 2\n");
        let prior = hex(b"def one():\n    return 3\n");
        let record = serde_json::json!({
          "repo":root.file_name().unwrap().to_str().unwrap(),
          "period":{"start":10,"end":20,"complete":true,"slices":[["s",11,2,20]],"merged":[["m",14]]},
          "session":{"complete":true,"tree":tree,"task":hex(task.as_bytes()),"origins":[[2,digest,"output"]],
            "tests":[{"file":"tests/test_work.py","line":1,"id":"private_case_key","step":"unit",
              "runs":[[4,tree,"pass"]],"expected":{"at":3,"line":2,"column":23,"length":4,"digest":digest}}],
            "files":[{"file":"src/a.py","step":"unit","id":"private_case_key",
              "runs":[[1,state,"env","assertion"],[2,prior,"env","pass"],[3,state,"env","assertion"]]}]}
        });
        let file = ".harness/ledger/work.jsonl";
        let keys = [
            "owner-effort",
            "seen-red",
            "copied-oracle",
            "right-code-lost",
        ];
        let rows = |expected: &[&str]| {
            let report = scheduled_profile(&root);
            for (name, result) in keys.iter().zip(expected) {
                let row = report["rows"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .find(|r| r["row"] == *name)
                    .unwrap();
                assert_eq!(row["outcome"], *result, "{row}");
                for raw in ["private_case_key", task, "4213", digest.as_str()] {
                    assert!(!row.to_string().contains(raw), "{row}");
                }
            }
        };
        write(&root, file, &record.to_string());
        rows(&["found"; 4]);
        let page = page_of(&root);
        assert!(page.contains("2 messages per merge"), "{page}");
        assert!(page.contains("20 output tokens per merge"), "{page}");
        write(&root, file, &record.to_string().replace(&tree, "other"));
        rows(&["found", "unknown", "unknown", "unknown"]);
        let mut other = record.clone();
        other["repo"] = Value::from("other");
        write(&root, file, &other.to_string());
        rows(&["unknown"; 4]);
        write(&root, file, &format!("{record}\n{record}"));
        rows(&["unknown"; 4]);
        write(&root, file, &record.to_string());
        write(&root, ".harness/task.md", "another task");
        rows(&["found", "found", "unknown", "found"]);
        write(&root, "src/a.py", "# edited\n");
        rows(&["found", "unknown", "unknown", "unknown"]);
    }

    #[test]
    fn commit_claims_use_the_checked_tree_and_keep_unrelated_doubts_separate() {
        let root = project("true");
        write(&root, "src/a.py", "def one():\n    return 3\n");
        let message = "feat: change the result\n\nFunction-removed: src/a.py one\nCheck-passed: lint\nCheck-passed: unrelated\n";
        git(&root, &["commit", "-qam", message]);
        let (code, text) = verify(&root, &["fast", "--rerun"]);
        assert_eq!(code, Some(0), "{text}");
        let report = claim_report(&root);
        assert_eq!(
            report["test_runs"]["claims"],
            serde_json::json!({"proven":1,"contradicted":1,"open":1}),
            "{report}"
        );
        assert_eq!(report["found"][0]["path"], "src/a.py", "{report}");
        assert_eq!(report["found"][0]["new"], "yes", "{report}");
        assert!(page_of(&root).contains("1 proven, 1 contradicted, 1 open."));
        write(&root, "src/a.py", "# one used to be here\n");
        let edited = claim_report(&root);
        assert_eq!(edited["outcome"], "unknown", "{edited}");
        assert!(edited["test_runs"].is_null(), "{edited}");
    }

    #[test]
    fn only_a_named_test_on_both_trees_can_confirm_a_fix() {
        let root = project("true");
        let digest = "f".repeat(64);
        let message = format!("fix: handle zero\n\nTest-fixed: unit {digest}");
        write(&root, "src/a.py", "def one():\n    return 0\n");
        git(&root, &["commit", "-qam", &message]);
        let repo = root.file_name().unwrap().to_str().unwrap();
        let base = git(&root, &["rev-parse", "main^{tree}"]);
        let head = git(&root, &["rev-parse", "HEAD^{tree}"]);
        let receipt = |name: &str, tree: &str, result: &str| {
            serde_json::json!({"repo":name,"step":"unit","test":digest,"tree":tree,"result":result})
                .to_string()
        };
        let red = receipt(repo, &base, "failed");
        let pass = receipt(repo, &head, "passed");
        let check = |extra: &str, expected: &str| {
            write(
                &root,
                ".harness/ledger/test-results.jsonl",
                &format!("{red}\n{extra}\n"),
            );
            let report = claim_report(&root);
            assert_eq!(report["test_runs"]["claims"][expected], 1, "{report}");
        };
        check(&receipt("other", &head, "passed"), "open");
        check(&receipt(repo, &base, "passed"), "open");
        check(&pass, "proven");
        let fail = receipt(repo, &head, "failed");
        check(&fail, "contradicted");
        check(&format!("{fail}\n{pass}"), "open");
        check(&format!("{pass}\n{fail}"), "open");
        check(&format!("{pass}\nbroken"), "open");
    }

    #[test]
    fn deletion_against_one_base_can_be_a_move_against_another() {
        let root = project("true");
        let left = git(&root, &["rev-parse", "HEAD"]);
        let base = git(&root, &["rev-parse", "main"]);
        let other = "def one():\n    value = sum(range(40))\n    return value * value\n";
        write(&root, "src/a.py", other);
        git(&root, &["add", "src/a.py"]);
        let old = git(&root, &["write-tree"]);
        let right = git(&root, &["commit-tree", &old, "-p", &base, "-m", "other"]);
        let main = git(
            &root,
            &["commit-tree", &old, "-p", &right, "-p", &left, "-m", "main"],
        );
        git(&root, &["update-ref", "refs/heads/main", &main]);
        let mut bases = [left, right];
        bases.sort();
        git(
            &root,
            &[
                "restore",
                "--source",
                &bases[1],
                "--staged",
                "--worktree",
                "src/a.py",
            ],
        );
        git(&root, &["mv", "src/a.py", "src/new.py"]);
        let tree = git(&root, &["write-tree"]);
        let message = "feat: retire a name\n\nFunction-removed: src/a.py one";
        let revision = git(
            &root,
            &[
                "commit-tree",
                &tree,
                "-p",
                &bases[0],
                "-p",
                &bases[1],
                "-m",
                message,
            ],
        );
        git(&root, &["update-ref", "refs/heads/feat/a", &revision]);
        let difference = |id: &str| git(&root, &["diff", "-M", "--name-status", id, "HEAD"]);
        assert!(difference(&bases[0]).contains("D\tsrc/a.py"));
        assert!(difference(&bases[1]).contains("R100\tsrc/a.py\tsrc/new.py"));
        let report = claim_report(&root);
        assert_eq!(report["test_runs"]["claims"]["open"], 1, "{report}");
    }

    fn sample_step(root: &Path, args: &[&str], code: i32) -> (Value, Vec<Value>) {
        let tree = git(root, &["rev-parse", "HEAD^{tree}"]);
        let (exit, log) = verify(root, args);
        assert_eq!(git(root, &["rev-parse", "HEAD^{tree}"]), tree);
        assert_eq!(git(root, &["status", "--porcelain"]), "");
        assert_eq!(exit, Some(code), "{log}");
        let dir = std::fs::read_dir(root.join(".artifacts/verify"))
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .filter(|dir| dir.join("timing.json").is_file())
            .max()
            .unwrap();
        let timing: Value =
            serde_json::from_slice(&std::fs::read(dir.join("timing.json")).unwrap()).unwrap();
        let measured = timing["steps"].as_array().unwrap();
        let steps = measured
            .iter()
            .map(|one| serde_json::json!([one["step"], one["reused"] == true]))
            .collect();
        let step = measured.iter().find(|one| one["step"] == "lint").unwrap();
        let run = last(root);
        assert_eq!(step["step"], "lint", "{timing}");
        let result = run["steps"]
            .as_array()
            .unwrap()
            .iter()
            .find(|one| one[0] == "lint")
            .unwrap();
        assert!(step["cut"].is_null());
        if code == 1 {
            assert_eq!(run["completed_stops"], serde_json::json!(["lint"]));
        }
        (
            serde_json::json!({"attempt":dir.file_name().unwrap().to_str().unwrap(),
            "tree":tree,"inputs":"fixture","tool":"sh","step":step["step"],
            "result":result[1],"reused":step["reused"]==true}),
            steps,
        )
    }

    #[test]
    fn known_reuse_survives_missing_fresh_results() {
        let root = project("true");
        let probe = serde_json::json!({"repo":root.file_name().unwrap().to_str().unwrap(),
            "group":"g","seed":32,"tree":"aa","tool":"test","inputs":"fixture",
            "steps":[["lint",true],["other",false]],"fresh":[]});
        write(
            &root,
            ".harness/ledger/cache-probes.jsonl",
            &probe.to_string(),
        );
        let report = scheduled_row(&root, "cache-false-reuse");
        assert_eq!(report["outcome"], "unknown", "{report}");
        let page = page_of(&root);
        assert!(
            page.contains("Reused 1 of 2 steps. No comparable pair"),
            "{page}"
        );
    }

    #[test]
    fn actual_cached_results_are_compared_with_two_fresh_runs() {
        for code in [0, 1] {
            let root = project("test ! -f .harness/broken");
            let fresh = ["fast", "--rerun"];
            sample_step(&root, &fresh, 0);
            if code == 1 {
                write(&root, ".harness/broken", "");
            }
            let (hit, steps) = sample_step(&root, &["fast"], 0);
            assert_eq!(hit["reused"], true, "{hit}");
            let record = last(&root);
            let (first, _) = sample_step(&root, &fresh, code);
            let (second, _) = sample_step(&root, &fresh, code);
            let group = serde_json::json!({"repo":record["repo"],"seed":41,"group":hit["attempt"],
                "tree":hit["tree"],"inputs":hit["inputs"],"tool":hit["tool"],
                "steps":steps,"fresh":[first,second]});
            write(
                &root,
                ".harness/ledger/cache-probes.jsonl",
                &group.to_string(),
            );
            let report = scheduled_row(&root, "cache-false-reuse");
            let page = page_of(&root);
            assert!(
                page.contains(&format!("Reused 1 of {} steps", steps.len())),
                "{page}"
            );
            assert!(
                page.contains(&format!("Both fresh runs failed in {code} of 1 samples")),
                "{page}"
            );
            assert!(page.contains("95% Wilson upper limit"), "{page}");
            assert_eq!(
                report["test_runs"]["cache"],
                serde_json::json!({
                "steps":steps.len(),"reused":1,"paired":1,"disagreements":code,"open":0}),
                "{group} {report}"
            );
        }
    }

    #[test]
    fn a_stop_needs_a_decision_about_this_repository_and_tree() {
        let root = project("false");
        let (failed, diagnostic) = verify(&root, &["fast", "--rerun"]);
        assert_eq!(failed, Some(1), "{diagnostic}");
        let run = last(&root);
        let file = ".harness/ledger/check-judgments.jsonl";
        assert_eq!(run["completed_stops"], serde_json::json!(["lint"]));
        let right = |repo: &Value| {
            serde_json::json!({
                "repo":repo, "tree":run["tree"], "check":"lint", "by":"owner", "right":true
            })
            .to_string()
        };
        let reported = |input: &str| {
            write(&root, file, input);
            let (code, text) = verify(&root, &["scheduled", "--rerun"]);
            assert_eq!(code, Some(0), "{text}");
            page_of(&root).contains("Stopped 1 of 1 changes")
        };
        assert!(!reported(&right(&Value::from("other"))));
        let same = right(&run["repo"]);
        assert!(reported(&same));
        assert!(!reported(&format!("{same}\n{{")));
    }

    fn suite_project() -> Scratch {
        let root = project("true");
        let full = r#"
[[full]]
id = "suite"
program = "sh"
args = ["write.sh", "{junit}"]
parser = "junit"
measure = "QM-02"
timeout_s = 30
"#;
        write(&root, "harness/gates.toml", &(gates("true") + full));
        let quality = std::fs::read_to_string(root.join("harness/quality.toml")).unwrap();
        let suite = r#"
[[row]]
qm = "QM-02"
step = "suite"
tier = "full"
mode = "gate"
stage = "gate"
threshold = "0"
direction = "down"
tool = "sh"
"#;
        write(&root, "harness/quality.toml", &(quality + suite));
        write(
            &root,
            "write.sh",
            r#"echo '<testsuite><testcase classname="calc" name="addition"><failure message="unexpected result"/></testcase></testsuite>' > "$1""#,
        );
        git(&root, &["add", "-A"]);
        git(&root, &["commit", "-q", "-m", "test: exercise the sum"]);
        root
    }

    #[test]
    fn a_full_run_identifies_repeated_test_failures_without_copying_the_message() {
        let root = suite_project();
        let (fast_code, fast_text) = verify(&root, &["fast", "--rerun"]);
        assert_eq!(fast_code, Some(0), "{fast_text}");
        let fast = last(&root);
        assert!(fast["failures"].is_null());
        let attempt = || {
            let (code, text) = verify(&root, &["full", "--rerun"]);
            assert_eq!(code, Some(1), "{text}");
            let run = last(&root);
            assert!(
                run["steps"].to_string().contains("[\"suite\",\"fail\"]"),
                "{text}"
            );
            assert_eq!(run["tree"], fast["tree"], "{run}");
            let ids = &run["failures"];
            assert_eq!(ids["tests"][0][0], "suite", "{text} {run}");
            assert_eq!(ids["tests"][0][1].as_str().unwrap().len(), 64);
            assert!(!ids.to_string().contains("addition"));
            assert!(!ids.to_string().contains("unexpected"));
            ids.clone()
        };
        let first = attempt();
        let second = attempt();
        assert_ne!(first["attempt"], second["attempt"]);
        assert_eq!(first["tests"], second["tests"]);
        let (code, text) = verify(&root, &["scheduled", "--rerun"]);
        assert_eq!(code, Some(0), "{text}");
        let page = page_of(&root);
        assert!(page.contains("1 of 1 fast passes"), "{page}");
        assert!(page.contains("95% Wilson upper limit 1.0000"), "{page}");
    }

    #[test]
    fn a_test_name_is_independent_of_the_displayed_failure() {
        let root = suite_project();
        let run = |name: &str, reason: &str| {
            let script = format!(
                r#"echo '<testsuite><testcase classname="calc" name="{name}"><failure message="{reason}"/></testcase></testsuite>' > "$1""#
            );
            write(&root, "write.sh", &script);
            let (code, text) = verify(&root, &["full", "--rerun"]);
            assert_eq!(code, Some(1), "{text}");
            last(&root)["failures"]["tests"][0][1].clone()
        };
        let first = run("payment failed: retry", "one");
        assert!(first.is_string());
        assert_ne!(first, run("payment failed: abort", "one"));
        assert_eq!(first, run("payment failed: retry", "two"));
        assert!(run("", "one").is_null());
    }

    #[test]
    fn a_full_run_keeps_the_unit_of_a_failing_test() {
        let root = suite_project();
        let layout = r#"version = 1
[workspace]
layout = "monorepo"
vcs = "git"
[[unit]]
name = "first"
path = "src"
[[unit]]
name = "second"
path = "other"
"#;
        write(&root, "harness/project.toml", layout);
        write(&root, "other/b.py", "x = 2\n");
        let steps = std::fs::read_to_string(root.join("harness/gates.toml")).unwrap();
        let per_unit = steps.replace(
            r#"args = ["write.sh", "{junit}"]"#,
            r#"args = ["write.sh", "{junit}", "{packages}"]
scope = "changed-units""#,
        );
        write(&root, "harness/gates.toml", &per_unit);
        git(&root, &["add", "-A"]);
        git(&root, &["commit", "-q", "-m", "test: split the units"]);
        let attempt = || {
            let (code, text) = verify(&root, &["full", "--all-units", "--rerun"]);
            assert_eq!(code, Some(1), "{text}");
            let entry = last(&root);
            let tests = &entry["failures"]["tests"];
            assert_eq!(tests[0][0], "suite@first", "{entry} {text}");
            assert_eq!(tests[1][0], "suite@second", "{entry} {text}");
            assert_eq!(tests[0][1], tests[1][1]);
            tests.clone()
        };
        assert_eq!(attempt(), attempt());
    }

    #[test]
    fn a_record_names_the_files_that_were_checked_and_the_time_of_each_step() {
        let root = project("true");
        assert_eq!(verify(&root, &[]).0, Some(0));
        let first = last(&root);
        assert_eq!(
            first["tree"],
            git(&root, &["rev-parse", "HEAD^{tree}"]).as_str()
        );
        assert!(
            first["step_ms"].to_string().contains("[\"lint\","),
            "{first}"
        );
        assert!(
            first["cold"].is_null() && first["tool"].is_null(),
            "{first}"
        );

        // Open edits count, and their commit has the same files.
        write(&root, "src/a.py", "def one():\n    return 3\n");
        write(&root, "src/new.py", "def two():\n    return 2\n");
        // FilesTree treats writes in the last 10 ms as possible edits during the run.
        // Let both edits age past that margin, as in the FilesTree tests.
        std::thread::sleep(std::time::Duration::from_millis(30));
        assert_eq!(verify(&root, &[]).0, Some(0));
        let open = last(&root);
        assert_ne!(open["tree"], first["tree"]);
        git(&root, &["add", "-A"]);
        git(&root, &["commit", "-q", "-m", "feat: more"]);
        assert_eq!(
            open["tree"],
            git(&root, &["rev-parse", "HEAD^{tree}"]).as_str()
        );

        // A pass that is used again has no time of its own.
        assert_eq!(verify(&root, &[]).0, Some(0));
        let again = last(&root);
        assert_eq!(again["tree"], open["tree"]);
        assert!(!again["step_ms"].to_string().contains("lint"), "{again}");

        // A run of one step says nothing about the project.
        assert_eq!(verify(&root, &["lint", "--rerun"]).0, Some(0));
        assert!(last(&root)["tree"].is_null(), "{}", last(&root));
    }

    #[test]
    fn a_run_during_which_a_file_changed_names_no_files() {
        let root = project("echo '# x' >> src/a.py");
        assert_eq!(verify(&root, &[]).0, Some(0));
        let record = last(&root);
        assert!(record["tree"].is_null(), "{record}");
        assert!(record["step_ms"].to_string().contains("lint"), "{record}");
    }

    #[test]
    fn two_runs_at_once_leave_two_whole_records() {
        // Runs in one checkout wait for each other. Those in two worktrees share the ledger.
        let root = project("true");
        let beside = root.join("../beside");
        let place = beside.to_str().unwrap();
        git(&root, &["worktree", "add", "-q", "--detach", place]);
        let places = [&*root, &beside, &root, &beside];
        let start = |folder: &&Path| {
            let mut run = command(folder, &["--rerun"]);
            run.stdout(std::process::Stdio::null());
            run.stderr(std::process::Stdio::null());
            run.spawn().unwrap()
        };
        let runs: Vec<_> = places.iter().map(start).collect();
        for mut run in runs {
            assert!(run.wait().unwrap().success());
        }
        let text = std::fs::read_to_string(root.join(LEDGER)).unwrap();
        assert_eq!(
            (text.lines().count(), records(&root).len()),
            (4, 4),
            "{text}"
        );
        let tree = git(&root, &["rev-parse", "HEAD^{tree}"]);
        assert!(
            records(&root)
                .iter()
                .all(|own| own["tree"] == tree.as_str()),
            "{text}"
        );
    }

    /// A repository without a commit, a damaged ledger and one that nobody can write.
    #[test]
    fn a_fault_of_the_ledger_changes_no_answer() {
        let root = project("true");
        let wanted = verify(&root, &["--rerun"]);
        assert_eq!(wanted.0, Some(0), "{}", wanted.1);
        std::fs::write(root.join(LEDGER), b"{\"ts\": \"\xff\n[]\n{\"cut").unwrap();
        assert_eq!(verify(&root, &["--rerun"]), wanted);
        assert_eq!(records(&root).len(), 1);

        let folder = root.join(".harness/ledger");
        let mode = |mode| {
            let mode = std::fs::Permissions::from_mode(mode);
            std::fs::set_permissions(&folder, mode).unwrap();
        };
        std::fs::remove_file(root.join(LEDGER)).unwrap();
        mode(0o500);
        let locked = verify(&root, &["--rerun"]);
        mode(0o700);
        assert_eq!(locked, wanted);

        std::fs::remove_dir_all(&folder).unwrap();
        write(&root, ".harness/ledger", "a file\n");
        assert_eq!(verify(&root, &["--rerun"]), wanted);

        std::fs::remove_dir_all(root.join(".git")).unwrap();
        std::fs::remove_file(root.join(".harness/ledger")).unwrap();
        git(&root, &["init", "-q", "-b", "main"]);
        let unborn = verify(&root, &["--rerun"]);
        assert_eq!(unborn.0, Some(0), "{}", unborn.1);
        assert!(last(&root)["tree"].is_string(), "{}", last(&root));
    }

    /// 40 changes of 10 lines each by two people, one of whom has two addresses, and then a change of
    /// 60 lines. The rows about people are on.
    fn with_past() -> Scratch {
        let root = project("true");
        let on = "[author-experience]\nlevel = \"weak\"\n[ownership-minor-authors]\n\
                  level = \"weak\"\n[truck-factor]\nlevel = \"weak\"\n";
        write(&root, "harness/measures.toml", on);
        write(
            &root,
            ".mailmap",
            "B <b@example.invalid> <old@example.invalid>\n",
        );
        git(&root, &["add", "-A"]);
        git(&root, &["commit", "-q", "-m", "chore: settings"]);
        let lines = |from: usize, count: usize| -> String {
            let lines = (from..from + count).map(|at| format!("a{at} = {at}\n"));
            lines.collect()
        };
        for at in 0..40 {
            let (folder, address) = match at % 4 {
                0 | 1 => ("src", "a@example.invalid"),
                2 => ("lib", "b@example.invalid"),
                _ => ("lib", "old@example.invalid"),
            };
            write(&root, &format!("{folder}/m{at}.py"), &lines(at * 100, 10));
            git(&root, &["add", "-A"]);
            let author = format!("--author=x <{address}>");
            git(&root, &["commit", "-q", "-m", "feat: more", &author]);
        }
        git(&root, &["branch", "-f", "main"]);
        write(&root, "lib/big.py", &lines(9_000, 60));
        git(&root, &["add", "-A"]);
        let author = "--author=x <old@example.invalid>";
        git(&root, &["commit", "-q", "-m", "feat: big", author]);
        root
    }

    /// The profile of the last run.
    fn page_of(root: &Path) -> String {
        let runs = std::fs::read_dir(root.join(".artifacts/verify")).unwrap();
        let runs = runs.map(|run| run.unwrap().path().join("profile.md"));
        let newest = runs
            .filter(|path| path.exists())
            .max_by_key(|path| path.metadata().unwrap().modified().unwrap());
        std::fs::read_to_string(newest.unwrap()).unwrap()
    }

    /// What the scheduled run says for the rows about past commits, each with its values or with why
    /// it has none.
    fn of_past(root: &Path, args: &[&str]) -> Vec<String> {
        let mut all = vec!["scheduled"];
        all.extend(args);
        let (code, text) = verify(root, &all);
        assert_eq!(code, Some(0), "{text}");
        let page = page_of(root);
        let names = [
            "Size of a change",
            "Experience of the author",
            "Ownership and minor",
            "Truck factor",
        ];
        let lines = page.lines();
        let of_row = |line: &&str| names.iter().any(|name| line.contains(name));
        lines.filter(of_row).map(str::to_owned).collect()
    }

    fn store_files(root: &Path) -> Vec<std::path::PathBuf> {
        let mut open = vec![root.join(".git/harness/store")];
        let mut found = Vec::new();
        while let Some(folder) = open.pop() {
            for entry in std::fs::read_dir(folder).into_iter().flatten() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    open.push(path);
                } else {
                    found.push(path);
                }
            }
        }
        found.sort();
        found
    }

    #[test]
    fn a_year_of_commits_says_the_same_with_any_store() {
        let root = with_past();
        assert_eq!(verify(&root, &[]).0, Some(0));
        assert!(
            store_files(&root).is_empty(),
            "the default run opens no store"
        );
        let fresh = of_past(&root, &["--rerun"]);
        assert!(store_files(&root).is_empty(), "nor does --rerun");
        assert_eq!(fresh.len(), 4, "{fresh:#?}");
        assert!(fresh[0].contains("| 20 |"), "the mailmap: {fresh:#?}");
        assert_eq!(of_past(&root, &[]), fresh);
        assert_ne!(store_files(&root).len(), 0);
        assert_eq!(of_past(&root, &[]), fresh, "from the store");

        // A damaged table, a cut one, and what an older runner left.
        for change in [
            |bytes: &mut Vec<u8>| bytes[90] ^= 1,
            |bytes: &mut Vec<u8>| bytes.truncate(40),
        ] {
            for table in store_files(&root) {
                let mut bytes = std::fs::read(&table).unwrap();
                if bytes.len() > 90 {
                    change(&mut bytes);
                    std::fs::write(&table, bytes).unwrap();
                }
            }
            assert_eq!(of_past(&root, &[]), fresh);
        }
        write(&root, ".git/harness/store/v1/commits-1/g/x/y.tab", "old\n");
        assert_eq!(of_past(&root, &[]), fresh);

        // Nobody can write there.
        let folder = root.join(".git/harness");
        std::fs::remove_dir_all(&folder).unwrap();
        std::fs::create_dir(&folder).unwrap();
        let mode = |mode| {
            let mode = std::fs::Permissions::from_mode(mode);
            std::fs::set_permissions(&folder, mode).unwrap();
        };
        mode(0o500);
        let locked = of_past(&root, &[]);
        mode(0o700);
        assert_eq!(locked, fresh);
    }

    /// A clone with some of the commits knows no author, and one without old files knows no size.
    #[test]
    fn a_clone_that_lacks_something_says_so() {
        let root = with_past();
        let from = format!("file://{}", root.display());
        git(&root, &["config", "uploadpack.allowFilter", "true"]);
        git(&root, &["switch", "-q", "main"]);
        for (name, option, why) in [
            ("shallow", "--depth=20", "the clone holds too few commits"),
            (
                "partial",
                "--filter=blob:none",
                "the clone does not hold the old files",
            ),
        ] {
            let clone = root.join("..").join(name);
            let place = clone.to_str().unwrap();
            git(
                &root,
                &["clone", "-q", "--no-single-branch", option, &from, place],
            );
            git(&clone, &["switch", "-q", "feat/a"]);
            let (code, text) = verify(&clone, &["scheduled"]);
            assert_eq!(code, Some(0), "{text}");
            let page = page_of(&clone);
            let line = page.lines().find(|line| line.contains(why));
            let line = line.unwrap_or_else(|| panic!("{name}: {page}"));
            for row in [
                "author-experience",
                "ownership-minor-authors",
                "truck-factor",
            ] {
                assert!(line.contains(row), "{name}: {line}");
            }
            assert_eq!(line.contains("change-size"), name == "partial", "{line}");
        }
    }
}
