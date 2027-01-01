//! Operational assumptions for a fixed membership or a recovery estimate.
use serde::Deserialize;

/// Rates in items per second. Supply a backlog or the length of the outage.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Queue {
    /// Declaration format.
    pub version: u32,
    /// Queue identity across changes.
    pub name: String,
    /// Public source of the assumptions.
    pub source: String,
    /// Concurrent consumers.
    pub workers: u32,
    /// Capacity of one active consumer.
    pub per_worker_per_second: u32,
    /// Share of time spent processing, from zero to one.
    pub active_fraction: f64,
    /// Incoming items per second during the outage and recovery.
    pub arrivals_per_second: u32,
    /// Time with no processing.
    pub outage_seconds: Option<u32>,
    /// Items waiting when processing resumes.
    pub backlog: Option<u32>,
    /// Maximum acceptable time to clear the queue.
    pub recovery_seconds: u32,
}

/// A named set of replicas used by both operations.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Quorum {
    /// Declaration format.
    pub version: u32,
    /// Store identity across changes.
    pub name: String,
    /// Public source of the assumptions.
    pub source: String,
    /// Total number of replicas.
    pub replicas: u32,
    /// Required responses for a read.
    pub read: u32,
    /// Required responses for a write.
    pub write: u32,
    /// Current configuration identifier.
    pub membership: String,
    /// Configuration used for reads.
    pub read_membership: String,
    /// Configuration used for writes.
    pub write_membership: String,
    /// Whether the design promises fresh reads.
    pub fresh_reads: bool,
}

pub(crate) trait Promise: Clone + PartialEq {
    fn header(&self) -> (&str, &str, u32);
    fn name(&self) -> &str {
        self.header().0
    }
    fn keep(&mut self, earlier: &Self);
}
impl Promise for Queue {
    fn header(&self) -> (&str, &str, u32) {
        (&self.name, &self.source, self.version)
    }
    fn keep(&mut self, earlier: &Self) {
        self.recovery_seconds = self.recovery_seconds.min(earlier.recovery_seconds);
    }
}
impl Promise for Quorum {
    fn header(&self) -> (&str, &str, u32) {
        (&self.name, &self.source, self.version)
    }
    fn keep(&mut self, earlier: &Self) {
        self.fresh_reads |= earlier.fresh_reads;
    }
}
