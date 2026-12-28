//! Every secret here is built at run time, so no scanner stops a commit of this file.

use std::path::{Path, PathBuf};

use super::shapes::{SHAPES, Scanner};
use super::*;
use crate::checks::CheckContext;
use crate::config::project::DEFAULTS;
use crate::fixture::Fixture;
use crate::git::{self, Changes};
use crate::verify::plan::Place;

const HEX: &str = "0123456789abcdef";
const UPPER: &str = "ABCDEFGHIJKLMNOPQRSTUVWXYZ234567";
const LOWER: &str = "abcdefghijklmnopqrstuvwxyz0123456789";
const MIXED: &str = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789";
const BECH32: &str = "QPZRY9X8GF2TVDW0S3JN54KHCE6MUA7L";

/// `count` characters of `alphabet` in a fixed order that looks random.
fn body(alphabet: &str, count: usize) -> String {
    let mut state = 7_u32;
    let letters = alphabet.as_bytes();
    (0..count)
        .map(|_| {
            state = state.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            char::from(letters[(state >> 16) as usize % letters.len()])
        })
        .collect()
}

fn mixed(count: usize) -> String {
    body(MIXED, count)
}

fn hex(count: usize) -> String {
    body(HEX, count)
}

fn aws() -> String {
    format!("AKIA{}", body(UPPER, 16))
}

/// A private key file with `kind` in its header and `seed` as its last line.
fn key(kind: &str, seed: &str) -> String {
    let line = mixed(64);
    format!("-----BEGIN {kind}-----\n{line}\n{line}\n{seed}{line}\n-----END {kind}-----\n")
}

/// A value for each row of [`SHAPES`], by its name.
fn samples() -> Vec<(&'static str, String)> {
    [keys_and_clouds(), forges_and_registries(), services()].concat()
}

fn keys_and_clouds() -> Vec<(&'static str, String)> {
    vec![
        ("private key", key("OPENSSH PRIVATE KEY", "")),
        ("private key", key("ENCRYPTED PRIVATE KEY", "")),
        (
            "private key",
            key("PGP PRIVATE KEY BLOCK", "").replacen('\n', "\nVersion: GnuPG v2\n\n", 1),
        ),
        ("private key", key("PRIVATE KEY", "").replace('\n', "\\n")),
        ("private key in Base64", base64(&key("PRIVATE KEY", ""))),
        (
            "PuTTY private key",
            format!("Private-Lines: 1\n{}", mixed(64)),
        ),
        (
            "age secret key",
            format!("AGE-SECRET-KEY-1{}", body(BECH32, 58)),
        ),
        ("AWS access key ID", aws()),
        (
            "AWS secret access key",
            format!("aws_secret_access_key = {}", mixed(40)),
        ),
        (
            "AWS secret access key",
            format!("\"SecretAccessKey\": \"{}\"", mixed(40)),
        ),
        (
            "AWS Bedrock API key",
            format!("ABSKQmVkcm9ja0FQSUtleS{}", mixed(80)),
        ),
        (
            "AWS Bedrock API key",
            format!("bedrock-api-key-YmVkcm9jay{}", mixed(90)),
        ),
        ("Google API key", format!("AIza{}", mixed(35))),
        (
            "Google OAuth client secret",
            format!("GOCSPX-{}", mixed(28)),
        ),
        ("Google OAuth token", format!("ya29.{}", mixed(80))),
        ("Azure account key", format!("AccountKey={}==", mixed(86))),
        (
            "Azure account key",
            format!("SharedAccessKey={}=", mixed(43)),
        ),
        ("Azure client secret", format!("abC8Q~{}", mixed(34))),
        ("DigitalOcean token", format!("dop_v1_{}", hex(64))),
        ("Databricks token", format!("dapi{}", hex(32))),
        ("Alibaba Cloud access key ID", format!("LTAI{}", mixed(20))),
        ("Heroku API key", format!("HRKU-AA{}", mixed(58))),
        ("HashiCorp Vault token", format!("hvs.{}", mixed(95))),
        (
            "Terraform Cloud token",
            format!("{}.atlasv1.{}", mixed(14), mixed(67)),
        ),
        ("Pulumi token", format!("pul-{}", hex(40))),
        ("Doppler token", format!("dp.st.{}", mixed(43))),
        ("Fly.io token", format!("fm2_{}", mixed(120))),
        ("Supabase key", format!("sbp_{}", hex(40))),
        ("Supabase key", format!("sb_secret_{}", mixed(31))),
        ("PlanetScale token", format!("pscale_tkn_{}", mixed(43))),
        (
            "Tailscale key",
            format!("tskey-auth-{}-{}", mixed(12), mixed(32)),
        ),
        ("1Password service token", format!("ops_eyJ{}", mixed(260))),
    ]
}

fn forges_and_registries() -> Vec<(&'static str, String)> {
    vec![
        ("GitHub token", format!("ghp_{}", mixed(36))),
        ("GitHub token", format!("ghs_{}", mixed(36))),
        (
            "GitHub token",
            format!("github_pat_{}_{}", mixed(22), mixed(59)),
        ),
        ("GitLab token", format!("glpat-{}", mixed(20))),
        ("Bitbucket app password", format!("ATBB{}", mixed(32))),
        ("Atlassian API token", format!("ATATT3{}", mixed(186))),
        ("npm token", format!("npm_{}", mixed(36))),
        ("npm token", format!("_authToken={}", mixed(36))),
        ("PyPI token", format!("pypi-AgEIcHlwaS5vcmc{}", mixed(150))),
        ("RubyGems key", format!("rubygems_{}", hex(48))),
        ("crates.io token", format!("cio{}", mixed(32))),
        ("NuGet API key", format!("oy2{}", body(LOWER, 43))),
        ("Docker Hub token", format!("dckr_pat_{}", mixed(27))),
        ("JFrog API key", format!("AKCp{}", mixed(69))),
        ("Clojars token", format!("CLOJARS_{}", body(LOWER, 60))),
    ]
}

fn services() -> Vec<(&'static str, String)> {
    vec![
        ("Stripe live key", format!("sk_live_{}", mixed(24))),
        ("Stripe live key", format!("rk_live_{}", mixed(99))),
        ("Stripe webhook secret", format!("whsec_{}", mixed(32))),
        ("Square token", format!("sq0csp-{}", mixed(43))),
        (
            "Braintree token",
            format!("access_token$production${}${}", body(LOWER, 16), hex(32)),
        ),
        ("Shopify token", format!("shpat_{}", hex(32))),
        (
            "Slack token",
            format!("xoxb-{}-{}", "1234512345-1234512345", mixed(24)),
        ),
        (
            "Slack token",
            format!("xapp-1-A0{}-123451234512-{}", body(UPPER, 9), hex(64)),
        ),
        (
            "Slack webhook",
            format!(
                "hooks.slack.com/services/T{}/B{}/{}",
                body(UPPER, 9),
                body(UPPER, 9),
                mixed(24)
            ),
        ),
        (
            "Discord webhook",
            format!("discord.com/api/webhooks/123451234512345123/{}", mixed(68)),
        ),
        ("Telegram bot token", format!("1234512345:AA{}", mixed(33))),
        ("SendGrid key", format!("SG.{}.{}", mixed(22), mixed(43))),
        ("Anthropic key", format!("sk-ant-api03-{}AA", mixed(93))),
        (
            "OpenAI key",
            format!("sk-proj-{}T3BlbkFJ{}", mixed(74), mixed(74)),
        ),
        (
            "OpenAI key",
            format!("sk-{}T3BlbkFJ{}", mixed(20), mixed(20)),
        ),
        ("OpenRouter key", format!("sk-or-v1-{}", hex(64))),
        ("Hugging Face token", format!("hf_{}", mixed(34))),
        ("Groq key", format!("gsk_{}", mixed(52))),
        ("xAI key", format!("xai-{}", mixed(80))),
        ("Replicate token", format!("r8_{}", mixed(37))),
        ("Perplexity key", format!("pplx-{}", mixed(48))),
        ("NVIDIA key", format!("nvapi-{}", mixed(64))),
        ("LangSmith key", format!("lsv2_pt_{}_{}", hex(32), hex(10))),
        ("Grafana token", format!("glsa_{}_{}", mixed(32), hex(8))),
        ("Sentry token", format!("sntryu_{}", hex(64))),
        ("New Relic key", format!("NRAK-{}", body(UPPER, 27))),
        (
            "Dynatrace token",
            format!("dt0c01.{}.{}", body(UPPER, 24), body(UPPER, 64)),
        ),
        ("Linear key", format!("lin_api_{}", mixed(40))),
        ("Notion token", format!("ntn_12345123451{}", mixed(35))),
        ("Figma token", format!("figd_{}", mixed(40))),
        ("Postman key", format!("PMAK-{}-{}", hex(24), hex(34))),
        ("Airtable token", format!("pat{}.{}", mixed(14), hex(64))),
    ]
}

/// A repository with `files` on `main` and the branch `feat/x`. Returns its merge base.
fn branch(test: &str, files: &[(&str, &str)]) -> (Fixture, String) {
    let fixture = Fixture::new(test);
    fixture.git_init();
    fixture.write("README.md", "# demo\n");
    for (path, text) in files {
        fixture.write(path, text);
    }
    let base = fixture.commit("chore: start");
    fixture.git(&["checkout", "--quiet", "-b", "feat/x"]);
    (fixture, base)
}

fn check(fixture: &Fixture, base: Option<&str>) -> CheckOutput {
    let root = fixture.root();
    let changed = if root.join(".git").exists() {
        git::changed_files(root, base, Changes::WorkingTree).unwrap()
    } else {
        Vec::new()
    };
    check_files(fixture, base, &changed)
}

fn check_files(fixture: &Fixture, base: Option<&str>, changed: &[PathBuf]) -> CheckOutput {
    run(&CheckContext {
        reading: None,
        project: &DEFAULTS,
        policy: &DEFAULTS,
        root: fixture.root(),
        merge_base: base,
        staged: false,
        ci: false,
        changed_files: changed,
        packages: &[],
        approval: None,
        place: Place::Local,
    })
    .unwrap()
}

/// The path, line and measure of each finding.
fn places(output: &CheckOutput) -> Vec<(String, Option<u32>, &str)> {
    let place = |found: &crate::record::Finding| {
        let path = found.path.as_deref().unwrap_or(Path::new(""));
        path.display().to_string()
    };
    output
        .findings
        .iter()
        .map(|found| (place(found), found.line, found.qm.as_str()))
        .collect()
}

#[test]
fn every_shape_finds_its_sample_by_name() {
    let scanner = Scanner::new().unwrap();
    let samples = samples();
    for (name, value) in &samples {
        let text = format!("one\ntwo\nvalue = \"{value}\"\n");
        let hits = scanner.scan(text.as_bytes());
        let found: Vec<(&str, u32)> = hits.iter().map(|hit| (hit.shape, hit.line)).collect();
        assert_eq!(found, [(*name, 3)], "{name}");
        let escaped = format!("{{\"cfg\":\"[default]\\n{value}\\n\"}}");
        let mut again = scanner.scan(escaped.as_bytes()).into_iter();
        assert!(again.any(|hit| hit.shape == *name), "{escaped}");
    }
    for (name, _, _) in SHAPES {
        assert!(samples.iter().any(|(known, _)| known == name), "{name}");
    }
}

#[test]
fn close_valid_text_is_no_secret() {
    let scanner = Scanner::new().unwrap();
    let certificate = key("CERTIFICATE", "");
    let public = key("PUBLIC KEY", "");
    let (begin, end) = ("-----BEGIN PRIVATE", "-----END PRIVATE");
    let counted = format!("ghp_{LOWER}");
    let in_code = format!("starts_with(\"{begin} KEY-----\")");
    let in_text = format!("between `{begin} KEY-----` and `{end} KEY-----` lines");
    let cut = format!("{begin} KEY-----\nMIIEvQIBADANBg...\n{end} KEY-----");
    for text in [
        "AKIAIOSFODNN7EXAMPLE",
        "aws_secret_access_key = wJalrXUtnFEMI/K7MDENG/bPxRfiCYEXAMPLEKEY",
        "ghp_xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx",
        "github_pat_xxxxxxxxxxxxxxxxxxxxxx_xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx",
        counted.as_str(),
        "ghp_${TOKEN}",
        "_authToken=${NPM_TOKEN}",
        "fn npm_scripts_can_use_tools_from_another_pack() {",
        in_code.as_str(),
        in_text.as_str(),
        cut.as_str(),
        certificate.as_str(),
        public.as_str(),
    ] {
        let hits = scanner.scan(text.as_bytes());
        assert!(hits.is_empty(), "{} in {text}", hits[0].shape);
    }
}

/// The Base64 of `text`, as a Kubernetes secret holds a key file.
fn base64(text: &str) -> String {
    let letters = format!("{MIXED}+/").into_bytes();
    let mut out = String::new();
    for part in text.as_bytes().chunks(3) {
        let bits = (0..3).fold(0, |bits, at| {
            bits << 8 | usize::from(part.get(at).copied().unwrap_or(0))
        });
        for at in 0..4 {
            let letter = letters[bits >> (18 - 6 * at) & 63];
            out.push(if at > part.len() { '=' } else { letter.into() });
        }
    }
    out
}

#[test]
fn a_private_key_inside_other_text_is_found_to_its_end() {
    let scanner = Scanner::new().unwrap();
    let pem = key("RSA PRIVATE KEY", "");
    let each_line = |before: &str, after: &str| {
        let lines = pem.lines().map(|line| format!("{before}{line}{after}"));
        lines.collect::<Vec<_>>().join("\n")
    };
    let mut texts = vec![
        each_line("-- ", ""),
        each_line("- ", ""),
        each_line("    # ", ""),
        each_line("", "<br>"),
        each_line("", "<br />"),
        each_line("'", "' . PHP_EOL ."),
        each_line("\"", "\\n\" +"),
        key("PGP PRIVATE KEY BLOCK", "").replacen('\n', "\nComment: a@example.com\n\n", 1),
    ];
    // The name of the key moves the words `PRIVATE KEY` to another place in the Base64.
    for kind in ["", "EC ", "RSA ", "OPENSSH ", "ENCRYPTED "] {
        texts.push(base64(&key(&format!("{kind}PRIVATE KEY"), "")));
    }
    for text in texts {
        let hits = scanner.scan(text.as_bytes());
        assert_eq!(hits.len(), 1, "{text}");
        assert!(hits[0].shape.starts_with("private key"), "{text}");
        // The value holds the last line, which tells two keys with the same start apart.
        assert!(hits[0].value.len() > 200, "{text}");
    }
    let public = base64(&key("PUBLIC KEY", ""));
    assert!(scanner.scan(public.as_bytes()).is_empty());
}

#[test]
fn planted_secret_in_an_added_line() {
    let (fixture, base) = branch("planted_secret_added_line", &[("a.txt", "one\n")]);
    let value = aws();
    fixture.write("a.txt", &format!("one\ntwo\nid = \"{value}\"\n"));
    let output = check(&fixture, Some(&base));
    assert_eq!(places(&output), [("a.txt".to_owned(), Some(3), QM)]);
    let found = &output.findings[0];
    assert!(found.message.contains("AWS access key ID"), "{found:?}");
    assert!(found.fix.contains(TRAILER), "{found:?}");
    let shown = format!("{output:?}");
    assert!(!shown.contains(&value[4..12]), "a part of the value shows");
    // A commit does not hide it.
    fixture.commit("feat: add a");
    assert_eq!(places(&check(&fixture, Some(&base))).len(), 1);
}

#[test]
fn a_new_file_counts_before_git_tracks_it_unless_git_ignores_it() {
    let (fixture, base) = branch("secrets_new_files", &[(".gitignore", "ignored.txt\n")]);
    fixture.write("new file.txt", &aws());
    fixture.write("ignored.txt", &aws());
    let output = check(&fixture, Some(&base));
    assert_eq!(places(&output), [("new file.txt".to_owned(), Some(1), QM)]);
    assert_eq!(output.examined, 1);
}

#[test]
fn a_secret_that_the_file_had_before_is_no_finding() {
    let old = key("OPENSSH PRIVATE KEY", "old");
    let text = format!("id = {}\n{old}", aws());
    let (fixture, base) = branch("secrets_existing", &[("a.txt", &text), ("b.txt", &text)]);
    fixture.write(
        "a.txt",
        &format!("new line\n{}", text.replace('\n', "\r\n")),
    );
    fixture.git(&["mv", "b.txt", "c.txt"]);
    let output = check(&fixture, Some(&base));
    assert_eq!(places(&output), []);
    assert_eq!(output.examined, 2);
    // The second key of a file starts with the same lines as the first.
    let new = key("OPENSSH PRIVATE KEY", "new");
    fixture.write("a.txt", &format!("{text}{new}"));
    let second = check(&fixture, Some(&base));
    assert_eq!(places(&second), [("a.txt".to_owned(), Some(7), QM)]);
}

/// `git mv .env.example .env`, then a real password: Git calls it a rename, but the old name said
/// that the file held no secret.
#[test]
fn an_example_renamed_to_an_environment_file_is_new() {
    let example = "DB_HOST=localhost\nDB_PORT=5432\nDB_USER=app\nDB_NAME=app\nDB_PASSWORD=\n";
    let old = [("a/.env.example", example), ("notes.txt", example)];
    let (fixture, base) = branch("secrets_example_renamed", &old);
    fixture.git(&["mv", "a/.env.example", "a/.env"]);
    fixture.git(&["mv", "notes.txt", "server.key"]);
    fixture.write("a/.env", &format!("{}hunter2\n", example.trim_end()));
    fixture.git(&["add", "a/.env"]);
    let output = check(&fixture, Some(&base));
    let mut found = places(&output);
    found.sort();
    let new = |path: &str| (path.to_owned(), None, QM);
    assert_eq!(found, [new("a/.env"), new("server.key")]);
}

/// jj records a moved file like `git add --intent-to-add`: the index has the name and no content.
#[test]
fn a_move_that_jj_recorded_is_no_finding() {
    let text = key("OPENSSH PRIVATE KEY", "");
    let old = [("tests/key.txt", text.as_str()), ("tests/tls.key", "x\n")];
    let (fixture, base) = branch("secrets_jj_move", &old);
    let root = fixture.root();
    std::fs::rename(root.join("tests"), root.join("fixtures")).unwrap();
    fixture.git(&["rm", "--quiet", "--cached", "-r", "tests"]);
    fixture.git(&["add", "--intent-to-add", "fixtures"]);
    let output = check(&fixture, Some(&base));
    assert_eq!(places(&output), []);
    assert_eq!(output.examined, 2);
}

#[test]
fn a_folder_or_submodule_that_became_a_file_has_no_old_text() {
    let old = [("conf/x", "x\n"), ("server.key/x", "x\n")];
    let (fixture, base) = branch("secrets_folder_to_file", &old);
    let link = format!("160000,{base},lib");
    fixture.git(&["update-index", "--add", "--cacheinfo", &link]);
    fixture.git(&["commit", "--quiet", "-m", "chore: add a submodule"]);
    for name in ["conf", "server.key"] {
        std::fs::remove_dir_all(fixture.root().join(name)).unwrap();
        fixture.write(name, &aws());
    }
    fixture.write("lib", &aws());
    assert_eq!(
        places(&check(&fixture, Some("HEAD"))),
        [
            ("conf".to_owned(), Some(1), QM),
            ("lib".to_owned(), Some(1), QM),
            ("server.key".to_owned(), None, QM),
        ]
    );
}

/// A project on its default branch examines every file in each run, also its old test keys.
#[test]
fn old_keys_cost_the_same_git_calls_for_one_file_and_for_many() {
    let text = key("PRIVATE KEY", "");
    let calls = |count: usize, folder: &str| {
        let paths = |dir| (0..count).map(move |at| format!("{dir}/{at}.pem"));
        let names: Vec<String> = paths("tests").collect();
        let old: Vec<(&str, &str)> = names.iter().map(|name| (&**name, &*text)).collect();
        let (fixture, base) = branch("secrets_many_old_keys", &old);
        if folder != "tests" {
            fixture.git(&["mv", "tests", folder]);
        }
        let changed: Vec<PathBuf> = paths(folder).map(PathBuf::from).collect();
        git::tests::CALLS.set(0);
        let output = check_files(&fixture, Some(&base), &changed);
        assert_eq!((places(&output), output.examined), (vec![], count as u64));
        git::tests::CALLS.get()
    };
    for folder in ["tests", "moved"] {
        let one = calls(1, folder);
        assert!(one > 0);
        assert_eq!(calls(9, folder), one, "{folder}");
    }
}

#[test]
fn planted_key_and_environment_files() {
    let (fixture, base) = branch("planted_key_files", &[("old/.env", "MODE=a\n")]);
    let named = [
        ".env",
        ".env.production",
        "deploy/id_ed25519",
        "deploy/server.key",
        "deploy/store.P12",
    ];
    for path in named {
        fixture.write(path, "x\n");
    }
    for path in [
        ".env.example",
        ".env.local.sample",
        "id_ed25519.pub",
        "src/id_rsa.rs",
        "android/debug.keystore",
        "environment.env.md",
    ] {
        fixture.write(path, "x\n");
    }
    // A `.pem` file often holds only a certificate, so its content decides.
    fixture.write("deploy/ca.pem", &key("CERTIFICATE", ""));
    fixture.write("deploy/tls.pem", &key("PRIVATE KEY", ""));
    // So does the content of a `.key` file, when it says that it is public.
    fixture.write("talk/slides.key", "PK\u{3}\u{4}\u{14}\0");
    fixture.write("apt/signing.key", &key("PGP PUBLIC KEY BLOCK", ""));
    fixture.write("dns/root.key", ". IN DNSKEY 257 3 8 AwEAAaz/tAm8\n");
    fixture.write(
        "deploy/both.key",
        &(key("CERTIFICATE", "") + &key("PRIVATE KEY", "")),
    );
    // This file is not new.
    fixture.write("old/.env", "MODE=b\n");
    let output = check(&fixture, Some(&base));
    let mut expected: Vec<(String, Option<u32>, &str)> = named
        .iter()
        .map(|path| ((*path).to_owned(), None, QM))
        .collect();
    expected.push(("deploy/tls.pem".to_owned(), Some(1), QM));
    expected.push(("deploy/both.key".to_owned(), Some(6), QM));
    expected.sort();
    let mut found = places(&output);
    found.sort();
    assert_eq!(found, expected);
}

#[test]
fn a_trailer_that_names_the_file_moves_its_findings_to_the_report_row() {
    let (fixture, base) = branch("secrets_trailer", &[]);
    fixture.write("tests/a.txt", &aws());
    fixture.write("tests/b.txt", &aws());
    let why = "a made-up value that the parser test needs to read";
    fixture.commit(&format!(
        "test: add values\n\nWhy.\n\n{TRAILER}: tests/a.txt {why}\n{TRAILER}: tests/b.txt too short\n"
    ));
    let output = check(&fixture, Some(&base));
    assert_eq!(
        places(&output),
        [
            ("tests/a.txt".to_owned(), Some(1), QM_DISCLOSED),
            ("tests/b.txt".to_owned(), Some(1), QM),
        ]
    );
}

/// The message tells the reader to make such a commit first, so it must work before the first
/// commit and on the default branch, also with one commit for each file.
#[test]
fn a_trailer_works_with_no_merge_base() {
    let fixture = Fixture::new("secrets_trailer_no_base");
    fixture.git_init();
    let name = |path: &str| {
        let why = "a made-up value that the parser test needs to read";
        let text = format!("docs: name a false alarm\n\n{TRAILER}: {path} {why}\n");
        fixture.git(&["commit", "--quiet", "--allow-empty", "--only", "-m", &text]);
    };
    let measures = || {
        let output = check(&fixture, None);
        let found = output.findings.into_iter();
        found.map(|finding| finding.qm).collect::<Vec<_>>()
    };
    fixture.write("a.txt", &aws());
    fixture.write("b.txt", &aws());
    assert_eq!(measures(), [QM, QM]);
    name("a.txt");
    assert_eq!(measures(), [QM_DISCLOSED, QM]);
    name("b.txt");
    assert_eq!(measures(), [QM_DISCLOSED, QM_DISCLOSED]);
    fixture.commit("chore: start");
    fixture.write("c.txt", &aws());
    assert_eq!(measures(), [QM]);
    name("c.txt");
    assert_eq!(measures(), [QM_DISCLOSED]);
}

#[test]
fn with_no_merge_base_the_change_starts_at_head() {
    let fixture = Fixture::new("secrets_no_merge_base");
    fixture.write("a.txt", &aws());
    let no_vcs = check(&fixture, None);
    assert_eq!(no_vcs.skipped.as_deref(), Some(crate::vcs::NO_VCS));
    // Before the first commit every file is new.
    fixture.git_init();
    assert_eq!(places(&check(&fixture, None)).len(), 1);
    fixture.commit("chore: start");
    let output = check(&fixture, None);
    assert!(output.skipped.is_some(), "{output:?}");
    fixture.write("a.txt", &format!("{}\nmore\n", aws()));
    assert_eq!(places(&check(&fixture, None)), []);
}

#[test]
fn an_old_file_that_is_not_utf_8_does_not_stop_the_run() {
    let (fixture, _) = branch("secrets_not_utf_8", &[]);
    let root = fixture.root();
    let latin = |text: &str| [b"caf\xe9\n", text.as_bytes()].concat();
    std::fs::write(root.join("store.p12"), b"\x30\x82\0\xff").unwrap();
    std::fs::write(root.join("a.txt"), latin(&aws())).unwrap();
    let base = fixture.commit("chore: old files");
    std::fs::write(root.join("store.p12"), b"\x30\x83\0\xff").unwrap();
    std::fs::write(root.join("a.txt"), latin(&format!("{}\nmore\n", aws()))).unwrap();
    let output = check(&fixture, Some(&base));
    assert_eq!(places(&output), []);
    assert_eq!(output.examined, 2);
}

#[cfg(unix)]
#[test]
fn a_file_that_cannot_be_read_is_a_finding() {
    use std::os::unix::fs::PermissionsExt;
    let (fixture, base) = branch("secrets_unreadable", &[]);
    fixture.write("a.txt", "x\n");
    let path = fixture.root().join("a.txt");
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o000)).unwrap();
    let output = check(&fixture, Some(&base));
    let why = "a made-up value that the parser test needs to read";
    let text = format!("docs: name a false alarm\n\n{TRAILER}: a.txt {why}\n");
    fixture.git(&["commit", "--quiet", "--allow-empty", "--only", "-m", &text]);
    let named = check(&fixture, Some(&base));
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o644)).unwrap();
    assert_eq!(places(&output), [("a.txt".to_owned(), None, QM)]);
    assert_eq!(places(&named), [("a.txt".to_owned(), None, QM_DISCLOSED)]);
}

/// `docker compose` and CI logs put a name or a time before each line.
#[test]
fn a_key_with_text_before_each_line_is_hidden() {
    let body: Vec<String> = (0..20).map(|_| mixed(64)).chain([mixed(30)]).collect();
    let kind = "PRIVATE";
    for before in [
        "web-1  | ",
        "2026-12-27T19:24:58.920Z ",
        "[build 12] INFO: ",
    ] {
        let text = format!(
            "-----BEGIN RSA {kind} KEY-----\n{}\n-----END RSA {kind} KEY-----\nsee src/checks/secrets/tests/more\n",
            body.join("\n")
        );
        let lines: Vec<String> = text.lines().map(|line| format!("{before}{line}")).collect();
        let shown = hidden(&lines.join("\n"));
        let seen = body.iter().find(|part| shown.contains(&part[..12]));
        assert_eq!(seen, None, "{shown}");
        assert!(shown.contains("[hidden: private key]"), "{shown}");
        assert!(
            shown.contains("see src/checks/secrets/tests/more"),
            "{shown}"
        );
    }
    let only_named = format!("no -----BEGIN {kind} KEY----- in\nsrc/checks/secrets/tests/more\n");
    assert_eq!(hidden(&only_named), only_named);
}

/// A source line or a message can name the header of a key. What stands near it is no key.
#[test]
fn paths_and_commit_ids_near_the_name_of_a_header_are_shown() {
    let named = format!("  --> no `-----BEGIN {} KEY-----` in this text", "PRIVATE");
    for near in [
        "at /srv/build/project/runner/checks/secrets/tests/more",
        "at src/main/java/com/shop2/Order/ItemServiceFactoryProvider",
        "at Sources/App2/Features/Checkout/PaymentMethodViewController",
        "commit 03b00fd0993a50a3f7edec46d761fd109f6d09ec",
        "sha256 03b00fd0993a50a3f7edec46d761fd109f6d09ec5d0a998bb0876ed88a0118d7",
        "SHA1 03B00FD0993A50A3F7EDEC46D761FD109F6D09EC",
        "test a_very_long_name aTestNameThatSaysWhatIsWrongInOneWholeSentence",
    ] {
        for text in [
            format!("{named}\n{near}\n"),
            format!("{named}\n1 | a\n2 | b\n{near}\n{near}\n"),
            format!(
                "-----BEGIN {} KEY-----\n{}\n",
                "PRIVATE",
                near.rsplit(' ').next().unwrap()
            ),
        ] {
            assert_eq!(hidden(&text), text);
        }
    }
}

/// Text that is no key does not become one because it stands behind the last line of a key.
#[test]
fn what_follows_a_key_without_its_end_is_shown() {
    let lines: Vec<String> = (0..3).map(|_| format!("web-1  | {}", mixed(64))).collect();
    let after = "web-1  | at runner/checks/secrets/tests/more\n\
                 web-1  | 03b00fd0993a50a3f7edec46d761fd109f6d09ec\n";
    let begin = format!("web-1  | -----BEGIN {} KEY-----", "PRIVATE");
    let shown = hidden(&format!("{begin}\n{}\n{after}", lines.join("\n")));
    assert!(shown.ends_with(after), "{shown}");
    assert_eq!(shown.matches("[hidden: private key]").count(), 3, "{shown}");
}
