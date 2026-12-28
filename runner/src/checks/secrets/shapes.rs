//! The forms of private keys and provider tokens, and the scan for them.
//!
//! Each form has a fixed text that its provider chose, so that a scanner can tell it from other
//! text. There is no rule for `password = "..."`: it found 42 test values in 7,370 files of
//! public Python and npm code, and no secret.

use std::collections::BTreeSet;

use regex::bytes::Regex;

use crate::exit::HarnessError;

/// How a form ends.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Length {
    /// The provider gives each value this length, so a longer word is something else.
    Fixed,
    /// The length varies. The pattern has the shortest one.
    Open,
}
use Length::{Fixed, Open};

/// What can stand between the lines of a key that a program or a data file holds as text.
macro_rules! gap {
    () => {
        r#"(?:\\[nrt]|<br ?/?>|PHP_EOL|--? |[\s\\"'+,.|>#*;/])"#
    };
}

/// The name of the form whose lines [`hide_marked_lines`] looks for.
const PRIVATE_KEY: &str = "private key";

/// The name, the length and the pattern of each form. A pattern has no capture group and starts
/// with fixed text, which keeps the scan fast. `\b` stands before a start that other words can
/// contain. "Checksum" marks a form whose last characters prove it; nothing here computes one,
/// because a wrong guess about it would hide a real token.
pub(super) const SHAPES: &[(&str, Length, &str)] = &[
    // PEM, OpenSSH and PGP. The base64 line keeps out text that only names the header. The
    // value goes to the end of the key, because many keys start with the same line.
    (
        PRIVATE_KEY,
        Open,
        concat!(
            r"-----BEGIN (?:[A-Z0-9]+ )*PRIVATE KEY(?: BLOCK)?-----",
            r"(?:",
            gap!(),
            r"|[A-Z][A-Za-z-]*: [^\n\\]*)*[A-Za-z0-9+/=]{40,}(?:",
            gap!(),
            r"*[A-Za-z0-9+/=]+)*",
        ),
    ),
    // The Base64 of such a file, as a Kubernetes secret holds it: `-----BEGIN `, the kind of key,
    // then `PRIVATE KEY` at each of the three places where Base64 can start to encode it.
    (
        "private key in Base64",
        Open,
        concat!(
            r"LS0tLS1CRUdJTi[A-Za-z0-9+/]{0,24}",
            r"(?:UFJJVkFURSBLRV|BSSVZBVEUgS0VZ|QUklWQVRFIEtFW)",
            r"[A-Za-z0-9+/]{20,}(?:\s+[A-Za-z0-9+/]{60,})*",
        ),
    ),
    (
        "PuTTY private key",
        Open,
        r"Private-Lines: [0-9]+\s+[A-Za-z0-9+/=]{40,}",
    ),
    // Checksum (Bech32).
    (
        "age secret key",
        Open,
        r"AGE-SECRET-KEY-(?:PQ-)?1[QPZRY9X8GF2TVDW0S3JN54KHCE6MUA7L]{58,}",
    ),
    // Cloud. The ID is no secret by itself, but it stands beside one.
    (
        "AWS access key ID",
        Fixed,
        r"\b(?:AKIA|ASIA|ABIA|ACCA)[A-Z2-7]{16}",
    ),
    (
        "AWS secret access key",
        Open,
        r#"(?:aws_secret_access_key|AWS_SECRET_ACCESS_KEY|[Ss]ecretAccessKey)["']?\s*[:=]\s*["']?[A-Za-z0-9/+]{40}"#,
    ),
    // The Base64 of `BedrockAPIKey`, and of `bedrock` in a key that expires.
    (
        "AWS Bedrock API key",
        Open,
        r"\bABSKQmVkcm9ja0FQSUtleS[A-Za-z0-9+/]{40,}|bedrock-api-key-YmVkcm9jay[A-Za-z0-9+/]{60,}",
    ),
    ("Google API key", Fixed, r"\bAIza[A-Za-z0-9_-]{35}"),
    (
        "Google OAuth client secret",
        Fixed,
        r"GOCSPX-[A-Za-z0-9_-]{28}",
    ),
    (
        "Google OAuth token",
        Open,
        r"\b(?:ya29\.|1//0)[A-Za-z0-9_-]{40,}",
    ),
    (
        "Azure account key",
        Open,
        r"AccountKey=[A-Za-z0-9+/]{86}==|SharedAccessKey=[A-Za-z0-9+/]{43}=",
    ),
    (
        "Azure client secret",
        Open,
        r"[0-9]Q~[A-Za-z0-9_~.-]{31,34}",
    ),
    ("DigitalOcean token", Fixed, r"\bdo[opr]_v1_[a-f0-9]{64}"),
    ("Databricks token", Fixed, r"\bdapi[a-f0-9]{32}"),
    (
        "Alibaba Cloud access key ID",
        Fixed,
        r"\bLTAI[A-Za-z0-9]{20}",
    ),
    ("Heroku API key", Fixed, r"HRKU-AA[A-Za-z0-9_-]{58}"),
    (
        "HashiCorp Vault token",
        Open,
        r"\bhv[sb]\.[A-Za-z0-9_-]{24,}",
    ),
    (
        "Terraform Cloud token",
        Open,
        r"\.atlasv1\.[A-Za-z0-9_=-]{60,}",
    ),
    ("Pulumi token", Fixed, r"\bpul-[a-f0-9]{40}"),
    (
        "Doppler token",
        Open,
        r"\bdp\.(?:pt|st|ct|sa|scim|audit)\.[A-Za-z0-9_.-]{40,}",
    ),
    ("Fly.io token", Open, r"\bfm2_[A-Za-z0-9+/]{100,}"),
    (
        "Supabase key",
        Open,
        r"\bsbp_[a-f0-9]{40}|\bsb_secret_[A-Za-z0-9_-]{31}",
    ),
    (
        "PlanetScale token",
        Open,
        r"pscale_(?:tkn|pw|oauth)_[A-Za-z0-9_=.-]{32,}",
    ),
    (
        "Tailscale key",
        Open,
        r"tskey-[a-z]+-[A-Za-z0-9]+-[A-Za-z0-9]{20,}",
    ),
    (
        "1Password service token",
        Open,
        r"\bops_eyJ[A-Za-z0-9+/=_-]{200,}",
    ),
    // Forges. GitHub: checksum (CRC-32) in the first two; the third holds a JWT.
    (
        "GitHub token",
        Fixed,
        r"gh[pousr]_[A-Za-z0-9]{36}|github_pat_[A-Za-z0-9]{22}_[A-Za-z0-9]{59}|ghs_[0-9]+_eyJ[A-Za-z0-9_.-]{100,}",
    ),
    (
        "GitLab token",
        Open,
        r"\bgl(?:pat|dt|rt|rtr|cbt|ptt|ft|imt|agent|soat|oas)-[A-Za-z0-9_.-]{20,}",
    ),
    ("Bitbucket app password", Fixed, r"\bATBB[A-Za-z0-9]{32}"),
    (
        "Atlassian API token",
        Open,
        r"\bAT[AC]TT3[A-Za-z0-9_=-]{180,}",
    ),
    // Package registries. The new npm form has a checksum (CRC-32).
    (
        "npm token",
        Fixed,
        r"npm_[A-Za-z0-9]{36}|_authToken=[A-Za-z0-9_-]{32,}",
    ),
    ("PyPI token", Open, r"pypi-AgE[A-Za-z0-9_-]{80,}"),
    ("RubyGems key", Fixed, r"rubygems_[a-f0-9]{48}"),
    ("crates.io token", Fixed, r"\bcio[A-Za-z0-9]{32}"),
    ("NuGet API key", Fixed, r"\boy2[a-z0-9]{43}"),
    (
        "Docker Hub token",
        Open,
        r"dckr_(?:pat|oat)_[A-Za-z0-9_-]{27,}",
    ),
    ("JFrog API key", Fixed, r"\bAKCp[A-Za-z0-9]{69}"),
    ("Clojars token", Fixed, r"CLOJARS_[a-z0-9]{60}"),
    // Payment. A Stripe `sk_test_` key moves no money, and its documents print some.
    ("Stripe live key", Open, r"\b[sr]k_live_[A-Za-z0-9]{24,}"),
    ("Stripe webhook secret", Open, r"\bwhsec_[A-Za-z0-9+/]{32,}"),
    (
        "Square token",
        Fixed,
        r"\bsq0(?:atp-[A-Za-z0-9_-]{22}|csp-[A-Za-z0-9_-]{43})",
    ),
    (
        "Braintree token",
        Fixed,
        r"access_token\$production\$[a-z0-9]{16}\$[a-f0-9]{32}",
    ),
    (
        "Shopify token",
        Fixed,
        r"\bshp(?:at|ca|pa|ss)_[a-fA-F0-9]{32}",
    ),
    // Chat and mail.
    (
        "Slack token",
        Open,
        r"\bxox[abeoprs]-[A-Za-z0-9-]{24,}|\bxapp-[0-9]-[A-Z0-9]+-[0-9]+-[a-f0-9]{64}",
    ),
    (
        "Slack webhook",
        Open,
        r"hooks\.slack\.com/services/T[A-Z0-9]+/B[A-Z0-9]+/[A-Za-z0-9]{24}",
    ),
    (
        "Discord webhook",
        Open,
        r"\bdiscord(?:app)?\.com/api/webhooks/[0-9]{17,20}/[A-Za-z0-9_-]{60,}",
    ),
    ("Telegram bot token", Fixed, r"[0-9]:AA[A-Za-z0-9_-]{33}"),
    (
        "SendGrid key",
        Fixed,
        r"\bSG\.[A-Za-z0-9_-]{22}\.[A-Za-z0-9_-]{43}",
    ),
    // AI providers.
    (
        "Anthropic key",
        Open,
        r"sk-ant-[a-z0-9]+-[A-Za-z0-9_-]{80,}",
    ),
    ("OpenRouter key", Fixed, r"sk-or-v1-[a-f0-9]{64}"),
    (
        "OpenAI key",
        Open,
        r"\bsk-[A-Za-z0-9_-]{16,}T3BlbkFJ[A-Za-z0-9_-]{16,}",
    ),
    ("Hugging Face token", Fixed, r"\bhf_[A-Za-z0-9]{34}"),
    ("Groq key", Fixed, r"\bgsk_[A-Za-z0-9]{52}"),
    ("xAI key", Fixed, r"\bxai-[A-Za-z0-9]{80}"),
    ("Replicate token", Fixed, r"\br8_[A-Za-z0-9]{37}"),
    ("Perplexity key", Fixed, r"\bpplx-[A-Za-z0-9]{48}"),
    ("NVIDIA key", Open, r"\bnvapi-[A-Za-z0-9_-]{60,}"),
    (
        "LangSmith key",
        Fixed,
        r"\blsv2_(?:pt|sk)_[a-f0-9]{32}_[a-f0-9]{10}",
    ),
    // Other services. Grafana: checksum (CRC-32).
    (
        "Grafana token",
        Fixed,
        r"\bglsa_[A-Za-z0-9]{32}_[A-Fa-f0-9]{8}",
    ),
    (
        "Sentry token",
        Open,
        r"\bsntryu_[a-f0-9]{64}|\bsntrys_eyJ[A-Za-z0-9+/=_]{80,}",
    ),
    ("New Relic key", Fixed, r"\bNRAK-[A-Z0-9]{27}"),
    (
        "Dynatrace token",
        Fixed,
        r"\bdt0[a-z][0-9]{2}\.[A-Z0-9]{24}\.[A-Z0-9]{64}",
    ),
    ("Linear key", Fixed, r"\blin_api_[A-Za-z0-9]{40}"),
    ("Notion token", Fixed, r"\bntn_[0-9]{11}[A-Za-z0-9]{35}"),
    ("Figma token", Open, r"\bfigd_[A-Za-z0-9_-]{40}"),
    ("Postman key", Fixed, r"\bPMAK-[a-f0-9]{24}-[a-f0-9]{34}"),
    (
        "Airtable token",
        Fixed,
        r"\bpat[A-Za-z0-9]{14}\.[a-f0-9]{64}",
    ),
];

/// One value that has a form of [`SHAPES`]. It holds a secret, so it has no `Debug`.
pub(super) struct Hit {
    /// The name of the form.
    pub(super) shape: &'static str,
    /// The 1-based line where the value starts.
    pub(super) line: u32,
    /// The value. Compare it only. Never print it.
    pub(super) value: String,
}

/// All forms as one pattern, so that a file is read once.
pub(super) struct Scanner {
    pattern: Regex,
}

impl Scanner {
    /// Builds the pattern: group `n` belongs to row `n` of [`SHAPES`].
    pub(super) fn new() -> Result<Self, HarnessError> {
        let groups: Vec<String> = SHAPES
            .iter()
            .map(|(_, length, pattern)| {
                // In `"[default]\nAKIA..."` the letter of the escape stands before the value.
                let pattern = pattern.replace(r"\b", r"(?:\b|\\[nrt])");
                match length {
                    Fixed => format!(r"((?:{pattern})\b{{end-half}})"),
                    Open => format!("({pattern})"),
                }
            })
            .collect();
        let pattern = Regex::new(&format!("(?-u){}", groups.join("|"))).map_err(|error| {
            HarnessError::Environment {
                what: format!("the secret patterns do not build: {error}"),
                install: "report this fault of the runner".to_owned(),
            }
        })?;
        Ok(Self { pattern })
    }

    /// Each value in `text` that has a known form and is no placeholder, in order.
    pub(super) fn scan(&self, text: &[u8]) -> Vec<Hit> {
        let mut hits = Vec::new();
        let (mut line, mut counted) = (1, 0);
        for groups in self.pattern.captures_iter(text) {
            let mut rows = groups.iter().skip(1).zip(SHAPES);
            let Some((found, shape)) = rows.find_map(|(group, row)| Some((group?, row.0))) else {
                continue;
            };
            let breaks = text[counted..found.start()].iter().filter(|b| **b == b'\n');
            line += u32::try_from(breaks.count()).unwrap_or(u32::MAX);
            counted = found.start();
            if !is_placeholder(found.as_bytes()) {
                hits.push(Hit {
                    shape,
                    line,
                    value: String::from_utf8_lossy(found.as_bytes()).into_owned(),
                });
            }
        }
        hits
    }

    /// `text` with the name of its form in place of each value that [`Scanner::scan`] finds.
    pub(super) fn hide(&self, text: &str) -> String {
        let mut out = text.to_owned();
        for hit in self.scan(text.as_bytes()) {
            // A path or a commit ID can stand right behind the name of a header.
            let mut words = hit.value.split(|char| !is_in_word(char));
            if hit.shape == PRIVATE_KEY && !words.any(|word| is_key_text(word, Place::First)) {
                continue;
            }
            let name = format!("[hidden: {}]", hit.shape);
            out = out.replace(secret_part(&hit.value), &name);
        }
        hide_marked_lines(out)
    }
}

/// Where a line stands in a private key.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Place {
    /// No line of the key was seen before it, so the line alone has to look like one.
    First,
    /// Right behind another line of the key.
    Later,
}

impl Place {
    /// How many characters the line has at least. The last line of a key can be short, and a
    /// shorter rest than this one tells nothing.
    fn length(self) -> usize {
        match self {
            Self::First => 40,
            Self::Later => 16,
        }
    }
}

/// True for a character of Base64.
fn is_in_word(char: char) -> bool {
    char.is_ascii_alphanumeric() || "+/=".contains(char)
}

/// True when `word` can be a line of a private key: Base64 that is no ID in hex digits, no path
/// and no long name. In a path or a name most small letters stand behind another small letter, in
/// random Base64 one pair of six does. A random first line of 64 characters is taken for a name
/// once in 4,000 times, and then its next line starts the key. A full later line never was in
/// 400,000 tries.
fn is_key_text(word: &str, place: Place) -> bool {
    let has = |is_kind: fn(&u8) -> bool| word.as_bytes().iter().any(is_kind);
    let is_mixed = has(u8::is_ascii_uppercase) && has(u8::is_ascii_lowercase);
    let small = |byte: &u8| byte.is_ascii_lowercase();
    let pairs = word.as_bytes().windows(2);
    let count = pairs.len();
    let small_pairs = pairs.filter(|pair| pair.iter().all(small)).count();
    let is_random = match place {
        Place::First => is_mixed && has(u8::is_ascii_digit) && small_pairs * 5 < count * 2,
        Place::Later => small_pairs * 5 < count * 3,
    };
    is_random
        && word.len() >= place.length()
        && !word.bytes().all(|byte| byte.is_ascii_hexdigit())
        && !is_placeholder(word.as_bytes())
}

/// `text` without the lines of a private key that have other text before them, such as the name of
/// a container or a time. The form of a private key does not find those.
fn hide_marked_lines(text: String) -> String {
    /// So many other lines can stand between two lines of a key, as its headers do.
    const OTHERS: u32 = 10;
    if !text.contains("PRIVATE KEY") {
        return text;
    }
    let mut out = String::with_capacity(text.len());
    let (mut others, mut place) = (OTHERS, Place::First);
    for line in text.split_inclusive('\n') {
        let names_key = line.contains("PRIVATE KEY");
        if names_key && line.contains("-----BEGIN ") {
            (others, place) = (0, Place::First);
        } else if names_key && line.contains("-----END ") {
            others = OTHERS;
        } else if others < OTHERS {
            let mut words = line.split(|char| !is_in_word(char));
            let word = words.rfind(|word| is_key_text(word, place));
            if let Some(word) = word {
                out.push_str(&line.replace(word, "[hidden: private key]"));
                (others, place) = (0, Place::Later);
                continue;
            }
            (others, place) = (others + 1, Place::First);
        }
        out.push_str(line);
    }
    out
}

/// The part of a value that is secret. The form of a private key also takes the plain words behind
/// it, so what follows its last long word is not a part of it.
fn secret_part(value: &str) -> &str {
    const LONG: usize = 16;
    if !value.contains('\n') {
        return value;
    }
    let mut words = value.split(|char| !is_in_word(char));
    let last = words.rfind(|word| word.len() >= LONG);
    let end = last.and_then(|word| Some(value.rfind(word)? + word.len()));
    &value[..end.unwrap_or(value.len())]
}

/// True for a value that a person wrote to stand for a secret: its longest word contains
/// `EXAMPLE`, counts up (`12345678`, `abcdefgh`), or has at most 5 different characters in its
/// second half (`xxxx`). A random value does each of these less than once in 10,000 times. The
/// other words are fixed text, or a header of a key such as `Comment: me@example.com`.
fn is_placeholder(value: &[u8]) -> bool {
    let in_word = |byte: &u8| byte.is_ascii_alphanumeric() || b"+/=_-".contains(byte);
    let words = value.split(|byte| !in_word(byte));
    let word = words.max_by_key(|word| word.len()).unwrap_or_default();
    let example = b"EXAMPLE";
    let counts_up =
        |part: &[u8]| (part.windows(2)).all(|pair| pair[0].checked_add(1) == Some(pair[1]));
    let half = word.len() - word.len().min(16.max(word.len() / 2));
    word.windows(example.len())
        .any(|part| part.eq_ignore_ascii_case(example))
        || word.windows(8).any(counts_up)
        || word[half..].iter().collect::<BTreeSet<_>>().len() <= 5
}
