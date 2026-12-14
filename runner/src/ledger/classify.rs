//! The closed failure taxonomy (docs/improve.md) and the rules that pick a class.
//!
//! Rules come first, in this order, and the first that matches wins. A row no rule matches is
//! [`Class::Unknown`]; no model guesses a class here.

use serde::{Deserialize, Serialize};

/// The class of a ledger record. The failure classes come first; the last four mark events that
/// are not failures.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Class {
    /// A formatter found unformatted code.
    Fmt,
    /// A linter or static check found a problem.
    Lint,
    /// A test failed.
    TestFail,
    /// A test was weakened or a fix had no failing test first.
    TestIntegrity,
    /// The same step failed and then passed on the same commit with no change.
    Flaky,
    /// A step ran past its time limit.
    Timeout,
    /// A step's program could not start.
    ToolMissing,
    /// A harness config file is wrong, or a finding has no quality row.
    ConfigError,
    /// A policy rule denied an act, or the protected-path check fired.
    PolicyDeny,
    /// The agent stopped with `harness blocked`.
    Blocked,
    /// No rule matched, or the step examined nothing.
    Unknown,
    /// Not a failure: one gate run, with its steps.
    Run,
    /// Not a failure: a T3 item put on the owner queue.
    OwnerItem,
    /// Not a failure: the one consolidated question to the owner.
    Question,
}

impl Class {
    /// Every class, in order.
    pub const ALL: &[Self] = &[
        Self::Fmt,
        Self::Lint,
        Self::TestFail,
        Self::TestIntegrity,
        Self::Flaky,
        Self::Timeout,
        Self::ToolMissing,
        Self::ConfigError,
        Self::PolicyDeny,
        Self::Blocked,
        Self::Unknown,
        Self::Run,
        Self::OwnerItem,
        Self::Question,
    ];

    /// The class name as written in the ledger.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Fmt => "fmt",
            Self::Lint => "lint",
            Self::TestFail => "test-fail",
            Self::TestIntegrity => "test-integrity",
            Self::Flaky => "flaky",
            Self::Timeout => "timeout",
            Self::ToolMissing => "tool-missing",
            Self::ConfigError => "config-error",
            Self::PolicyDeny => "policy-deny",
            Self::Blocked => "blocked",
            Self::Unknown => "unknown",
            Self::Run => "run",
            Self::OwnerItem => "owner-item",
            Self::Question => "question",
        }
    }

    /// The class named `name`.
    #[must_use]
    pub fn parse(name: &str) -> Option<Self> {
        Self::ALL.iter().copied().find(|class| class.name() == name)
    }

    /// True for a failure class.
    #[must_use]
    pub fn is_failure(self) -> bool {
        !matches!(self, Self::Run | Self::OwnerItem | Self::Question)
    }

    /// True when a tool can find every case of the class with no judgement, so a rule for it
    /// can become a gate (promotion ladder: mechanical becomes a gate).
    #[must_use]
    pub fn is_mechanical(self) -> bool {
        matches!(
            self,
            Self::Fmt | Self::Lint | Self::ConfigError | Self::ToolMissing
        )
    }
}

/// What a verify row tells the classifier.
#[derive(Clone, Copy, Debug)]
pub struct RowFacts<'a> {
    /// The step ID.
    pub step: &'a str,
    /// The parser name of a program step, or `check` for an in-process check.
    pub parser: &'a str,
    /// True when the row is `UNKNOWN`, not `FAIL`.
    pub unknown: bool,
    /// The first line of the row.
    pub summary: &'a str,
}

/// Words in a step ID that mark a formatter.
const FMT_WORDS: &[&str] = &["fmt", "format", "prettier", "black", "gofmt"];
/// Words in a step ID that mark a linter.
const LINT_WORDS: &[&str] = &[
    "lint",
    "clippy",
    "ruff",
    "eslint",
    "vet",
    "mypy",
    "typecheck",
    "deny",
];
/// Words in a step ID that mark tests.
const TEST_WORDS: &[&str] = &["test", "unit", "doctest", "spec", "pytest", "nextest"];

/// The class of a verify row, by rule.
#[must_use]
pub fn classify(facts: &RowFacts<'_>) -> Class {
    let summary = facts.summary;
    let has = |words: &[&str]| {
        facts
            .step
            .split('@')
            .next()
            .unwrap_or(facts.step)
            .split(['-', '_'])
            .any(|word| words.contains(&word))
    };
    if summary.starts_with("timeout after") {
        Class::Timeout
    } else if summary.contains("could not start") {
        Class::ToolMissing
    } else if summary.contains("which has no QM row") {
        Class::ConfigError
    } else if facts.unknown {
        Class::Unknown
    } else if matches!(facts.step, "test-integrity" | "fails-first") {
        Class::TestIntegrity
    } else if matches!(facts.step, "protected-diff") {
        Class::PolicyDeny
    } else if has(FMT_WORDS) {
        Class::Fmt
    } else if has(LINT_WORDS)
        || matches!(facts.parser, "lines" | "sarif" | "clippy" | "svelte-check")
    {
        Class::Lint
    } else if has(TEST_WORDS) || matches!(facts.parser, "junit" | "test" | "nextest") {
        Class::TestFail
    } else {
        Class::Unknown
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn class(step: &str, parser: &str, summary: &str) -> Class {
        classify(&RowFacts {
            step,
            parser,
            unknown: false,
            summary,
        })
    }

    #[test]
    fn rules_pick_the_class_in_order() {
        assert_eq!(
            class("unit", "exit-code", "timeout after 60 s"),
            Class::Timeout
        );
        assert_eq!(
            class("unit", "exit-code", "could not start python9: not found"),
            Class::ToolMissing
        );
        assert_eq!(
            class(
                "lint",
                "lines",
                "finding on QM-9, which has no QM row for step lint"
            ),
            Class::ConfigError
        );
        assert_eq!(class("fmt", "fmt", "2 failing findings"), Class::Fmt);
        assert_eq!(class("py-format", "exit-code", "exit 1"), Class::Fmt);
        assert_eq!(class("clippy", "clippy", "1 failing findings"), Class::Lint);
        assert_eq!(
            class("ts-svelte-web", "svelte-check", "1 failing findings"),
            Class::Lint
        );
        assert_eq!(class("style", "lines", "1 failing findings"), Class::Lint);
        assert_eq!(class("unit", "exit-code", "exit 1"), Class::TestFail);
        assert_eq!(class("test@web", "exit-code", "exit 1"), Class::TestFail);
        assert_eq!(class("compile", "junit", "exit 1"), Class::TestFail);
        assert_eq!(class("fails-first", "check", "1"), Class::TestIntegrity);
        assert_eq!(class("protected-diff", "check", "1"), Class::PolicyDeny);
        assert_eq!(class("compile", "exit-code", "exit 1"), Class::Unknown);
        let unknown = RowFacts {
            step: "unit",
            parser: "exit-code",
            unknown: true,
            summary: "examined nothing",
        };
        assert_eq!(classify(&unknown), Class::Unknown);
    }

    #[test]
    fn names_round_trip_and_split_failures_from_events() {
        for class in Class::ALL {
            assert_eq!(Class::parse(class.name()), Some(*class));
        }
        assert_eq!(
            Class::ALL.iter().filter(|class| class.is_failure()).count(),
            11
        );
        assert!(Class::Fmt.is_mechanical());
        assert!(!Class::TestFail.is_mechanical());
    }
}
