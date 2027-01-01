//! Curated package names, matched only after the import resolver has ruled out local files.
use crate::config::declared::Library;
use crate::engine::facts::SourceLanguage;
use std::collections::HashMap;
use std::sync::LazyLock;

pub(super) fn language(lang: SourceLanguage) -> &'static str {
    match lang {
        SourceLanguage::Rust => "rust",
        SourceLanguage::Go => "go",
        SourceLanguage::Python => "python",
        SourceLanguage::TypeScript | SourceLanguage::Script | SourceLanguage::JavaScript => {
            "typescript"
        }
    }
}

// Order is HTTP, JSON, time, logging, errors, tests and settings.
const JOBS: [&str; 7] = ["http", "json", "time", "log", "errors", "tests", "settings"];
const PACKAGES: [(&str, [&str; 7]); 4] = [
    (
        "python",
        [
            "requests httpx aiohttp urllib3",
            "json orjson ujson simplejson",
            "datetime arrow pendulum",
            "logging structlog loguru",
            "traceback better_exceptions",
            "unittest pytest nose",
            "dotenv dynaconf pydantic_settings",
        ],
    ),
    (
        "rust",
        [
            "reqwest ureq isahc",
            "serde_json simd_json json",
            "chrono time jiff",
            "log tracing slog",
            "anyhow thiserror eyre",
            "rstest test_case proptest",
            "config figment dotenvy",
        ],
    ),
    (
        "go",
        [
            "net/http github.com/go-resty/resty/v2 resty.dev/v3",
            "encoding/json github.com/json-iterator/go github.com/goccy/go-json",
            "time github.com/jinzhu/now",
            "log log/slog go.uber.org/zap github.com/sirupsen/logrus",
            "errors github.com/pkg/errors",
            "testing github.com/stretchr/testify/assert github.com/onsi/gomega",
            "github.com/spf13/viper github.com/joho/godotenv",
        ],
    ),
    (
        "typescript",
        [
            "axios got ky undici node-fetch",
            "json5 fast-json-stringify json-bigint",
            "date-fns luxon moment dayjs",
            "winston pino loglevel",
            "http-errors serialize-error",
            "vitest jest @jest/globals node:test mocha",
            "dotenv config envalid",
        ],
    ),
];

fn package<'a>(language: &str, path: &'a str) -> Option<&'a str> {
    match language {
        "python" => path.split('.').next(),
        "rust" => path.trim_start_matches("::").split("::").next(),
        "go" => Some(path),
        "typescript" => {
            let mut separators = path.match_indices('/');
            if path.starts_with('@') {
                separators.next()?;
            }
            Some(separators.next().map_or(path, |(end, _)| &path[..end]))
        }
        _ => None,
    }
}

type Map<'a> = HashMap<(&'a str, &'a str), &'a str>;
static KNOWN: LazyLock<Map<'static>> = LazyLock::new(|| {
    let mut known = Map::new();
    for (lang, groups) in PACKAGES {
        for (job, names) in JOBS.into_iter().zip(groups) {
            for name in names.split_ascii_whitespace() {
                known.insert((lang, name), job);
            }
        }
    }
    known
});

pub(super) struct Table<'a>(Map<'a>);
impl<'a> Table<'a> {
    pub(super) fn new(extra: &'a [Library]) -> Option<Self> {
        let mut entries = Map::new();
        for lib in extra {
            let (lang, name, job) = (
                lib.language.as_str(),
                lib.package.as_str(),
                lib.job.as_str(),
            );
            let valid = |c: char| c.is_ascii_alphanumeric() || matches!(c, '_' | '-');
            if job.is_empty()
                || !job.chars().all(valid)
                || package(lang, name) != Some(name)
                || name
                    .split('/')
                    .any(|p| p.is_empty() || matches!(p, "." | ".."))
                || !name
                    .chars()
                    .all(|c| valid(c) || matches!(c, '.' | '/' | '@' | ':'))
                || KNOWN.contains_key(&(lang, name))
                || entries.insert((lang, name), job).is_some()
            {
                return None;
            }
        }
        Some(Self(entries))
    }

    pub(super) fn lookup(&self, lang: &'static str, import: &'a str) -> Option<(&'a str, &'a str)> {
        let name = package(lang, import)?;
        let key = (lang, name);
        let job = KNOWN.get(&key).or_else(|| self.0.get(&key))?;
        Some((*job, name))
    }
}
