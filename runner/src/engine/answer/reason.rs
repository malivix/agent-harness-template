//! The `Reason` type.

use std::fmt;

/// Why something is not known. It is one byte, so a `Result<(), Reason>` in a hot loop is cheap.
/// It carries no text: the place and the detail stand in the [`Gap`](super::Gap).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[repr(u8)]
pub enum Reason {
    /// Above 8 MiB or 2 million tokens.
    TooLarge,
    /// Nested deeper than 256.
    TooDeep,
    /// A reader used more steps than the size of the text allows.
    OutOfFuel,
    /// Bytes that are no text in the encoding of the language, or a pointer to other content.
    NotText,
    /// The system refused to read it, or reading it failed.
    Unreadable,
    /// It changed while it was read.
    ChangedMeanwhile,
    /// A part of the scope was not read.
    PartUnread,
    /// A form that the reader does not know.
    UnknownForm,
    /// The clone does not hold the commits that are needed.
    ShallowHistory,
    /// The clone does not hold the old files that are needed.
    PartialClone,
    /// There is no common commit with the target, or no Git.
    NoMergeBase,
    /// Too few values for a percentile or a trend.
    TooFewValues,
    /// `harness/declared.toml` has no entry for it.
    NothingDeclared,
    /// Nobody gave the text of the task.
    NoTaskText,
    /// The tool is not installed.
    ToolAbsent,
    /// The tool ended with an error.
    ToolFailed,
    /// The adapter missed the planted fault or reported the look-alike.
    ProbeFailed,
    /// The report ends too early.
    ReportCut,
    /// The report is about another state of the files.
    OtherTree,
    /// The outside list is older than allowed.
    ListTooOld,
    /// The time of the report step is used up.
    Deadline,
    /// The unit asked for a fact that its rows do not declare.
    UndeclaredFact,
    /// The unit did not say that it looked.
    NotReported,
    /// This part of the runner is not built.
    NotBuilt,
    /// Git was told to hide edits of this file.
    HiddenByGit,
    /// More than four best merge bases, or more than an adapter can compare with.
    TooManyBases,
    /// The change moved the file to another class, such as generated.
    ClassChanged,
    /// A join or a unit used more steps than the size of the project allows.
    WorkLimit,
    /// The adapter left out an item.
    ItemLeftOut,
    /// The adapter was asked without a probe.
    NoProbe,
    /// No test has crossed the limit of the row and just missed it.
    LimitNotProven,
    /// A link that matters has several possible targets or none.
    UnclearLink,
    /// A share of nothing, or a number that is not finite.
    Undefined,
    /// The report was there before the run. Nobody knows which files it is about.
    OldReport,
    /// There is no report of the merge base.
    NoBaseReport,
    /// The report does not show that the tool read a file.
    NothingShown,
    /// A complete release history has no usable comparison date.
    NoEligibleRelease,
    /// Nobody has recorded a review.
    NoReview,
    /// No report says how many random trials a test made.
    NoTrials,
    /// All commits come from one address, so they do not tell people apart.
    OneAuthor,
    /// No step only builds.
    NoBuildStep,
    /// The records of the runs do not have it.
    NotRecorded,
    /// Training and evaluation samples have not been compared for duplicate rows.
    NoSamples,
    /// The prover stopped before the loop finished.
    IncompleteLoop,
    /// A valid control or the cause of the rejection could not be established.
    InconclusiveConstraint,
    /// A literal query could not be checked against a migrated database.
    QueryNotChecked,
    /// There is no usable test observation for an edit of this query.
    NoQueryEdit,
    /// All planned edits were equivalent.
    EquivalentEdits,
    /// There was no usable edit and at least one failed to compile.
    InvalidEdit,
    /// A stream still has an outstanding event.
    PendingEvent,
    /// A timing bucket includes values on both sides of the limit.
    SplitBucket,
    /// A shared host cannot supply the dedicated reading.
    SharedHost,
    /// A benchmark needs repeatable work at each size.
    VariableWork,
    /// Which revision ran first changed the timing decision.
    OrderBias,
}

impl Reason {
    /// True when the project has nothing for the row yet. That is no doubt about the change.
    #[must_use]
    pub fn is_not_set_up(self) -> bool {
        matches!(
            self,
            Self::NothingDeclared
                | Self::NoTaskText
                | Self::ToolAbsent
                | Self::TooFewValues
                | Self::NotBuilt
                | Self::LimitNotProven
                | Self::NoReview
                | Self::NoTrials
                | Self::OneAuthor
                | Self::NoBuildStep
                | Self::NotRecorded
                | Self::NoSamples
        )
    }

    /// The reason in plain words, for people.
    #[must_use]
    pub fn text(self) -> &'static str {
        match self {
            Self::TooLarge => "too large",
            Self::TooDeep => "nested too deep",
            Self::OutOfFuel => "takes too many steps to read",
            Self::NotText => "not readable as text",
            Self::Unreadable => "could not be read",
            Self::ChangedMeanwhile => "changed during the run",
            Self::PartUnread => "a part was not read",
            Self::UnknownForm => "a form that the reader does not know",
            Self::ShallowHistory => "the clone holds too few commits",
            Self::PartialClone => "the clone does not hold the old files",
            Self::NoMergeBase => "no merge base",
            Self::TooFewValues => "too few values",
            Self::NothingDeclared => "nothing declared",
            Self::NoTaskText => "no task text",
            Self::ToolAbsent => "the tool is missing",
            Self::ToolFailed => "the tool failed",
            Self::ProbeFailed => "the tool did not pass its probe",
            Self::ReportCut => "the report is cut",
            Self::OtherTree => "the report is about other files",
            Self::ListTooOld => "the list is too old",
            Self::Deadline => "out of time",
            Self::UndeclaredFact => "the row does not declare a fact that it uses",
            Self::NotReported => "nothing was reported about it",
            Self::NotBuilt => "not built yet",
            Self::HiddenByGit => "Git hides edits of this file",
            Self::TooManyBases => "too many merge bases",
            Self::ClassChanged => "the change moved the file to another class",
            Self::WorkLimit => "takes too many steps to compute",
            Self::ItemLeftOut => "the adapter left it out",
            Self::NoProbe => "no probe",
            Self::LimitNotProven => "the limit is not tested",
            Self::UnclearLink => "it is not clear what a name refers to",
            Self::Undefined => "has no value",
            Self::OldReport => "no step of this run wrote the report",
            Self::NoBaseReport => "no report of the merge base",
            Self::NoEligibleRelease => "no stable release qualifies under the date rule",
            Self::NothingShown => "the report does not show that the tool read a file",
            Self::NoReview => "no review on record",
            Self::NoTrials => "no independent trials",
            Self::OneAuthor => "one author only",
            Self::NoBuildStep => "no step only builds",
            Self::NotRecorded => "no run on record says it",
            Self::NoSamples => "the training and test rows have not been checked for duplicates",
            Self::EquivalentEdits => "every edit had the same effect as the original",
            Self::OrderBias => "the timing decision depends on which revision ran first",
            Self::VariableWork => "work counts varied between repetitions",
            Self::SharedHost => "the comparison needs a dedicated machine",
            Self::SplitBucket => "a duration bucket crosses the declared limit",
            Self::PendingEvent => "a stream did not reach its closing event",
            Self::InvalidEdit => "no usable edit remained after a build failure",
            Self::IncompleteLoop => "the loop did not finish within the checked bound",
            Self::InconclusiveConstraint => "the examples did not isolate the constraint",
            Self::QueryNotChecked => "the query could not be checked against the migrated database",
            Self::NoQueryEdit => "no usable query change reached a test",
        }
    }
}

impl fmt::Display for Reason {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.text())
    }
}
