//! The `RowText` type.

use serde::Deserialize;

use super::{Counted, Level, Limit, RunWhen, Scope};
use crate::engine::answer::{Claim, LooksAt};
use crate::engine::facts::FactGroup;

/// A row as its catalog file writes it.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RowText {
    /// Its name for people.
    pub name: String,
    /// The part of the profile where it stands.
    pub area: String,
    /// What it says when it speaks.
    pub claim: Claim,
    /// Where its findings can be seen. A presence or an absence row that uses the base says it.
    pub looks_at: Option<LooksAt>,
    /// Which files it is about.
    pub scope: Scope,
    /// The highest level that it may reach.
    pub level: Level,
    /// The level of the older check that this row replaces: it keeps that one without a proof. Only
    /// for what that check really did. A new language or a new source of facts is a row of its own.
    pub starts: Option<Level>,
    /// Its limit.
    pub limit: Limit,
    /// The run in which it is due.
    pub run: RunWhen,
    /// The languages that it can read. `any` when it does not depend on one.
    pub languages: Vec<String>,
    /// The facts that it may use.
    pub facts: Vec<FactGroup>,
    /// How far its word can be trusted. It is printed beside the value.
    pub trust: String,
    /// What it computes.
    pub computes: String,
    /// The limit in words, with its source.
    pub threshold: String,
    /// When it has no answer.
    pub unknown_when: String,
    /// The planted fault that it must find.
    pub fault: String,
    /// The harmless look-alike on which it must be silent.
    pub lookalike: String,
    /// How it can earn a higher level: `smoke`, `planted`, `judged` or `rig`.
    pub proof: String,
    /// The made input that shows both sides of its limit.
    pub limit_test: Option<String>,
    /// Whether a finding beyond the limit is only counted, or from which value on it is not. For weak
    /// rows on whose findings nobody acted when people judged them. The limit stays as it is.
    pub counted: Option<Counted>,
    /// The project set the limit itself, so it wants to hear of what is beyond.
    #[serde(skip)]
    pub has_own_limit: bool,
    /// It never runs unless a project turns it on.
    #[serde(default)]
    pub off: bool,
    /// The findings of this repository where a form of it was tried and did not help.
    pub tried: Option<String>,
    /// Anything else that a reader must know.
    pub note: Option<String>,
}
