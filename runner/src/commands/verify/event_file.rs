//! The `EventHeads` type: the head facts of the pull request event file, read once per run.

use serde::Deserialize;

/// The part of the event file that names the pull request head.
#[derive(Deserialize)]
struct Event {
    pull_request: EventPull,
}

#[derive(Deserialize)]
struct EventPull {
    title: Option<String>,
    head: EventHead,
}

#[derive(Deserialize)]
struct EventHead {
    sha: Option<String>,
}

/// `pull_request.head.sha` and `pull_request.title` of the event file.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct EventHeads {
    pub(super) sha: Option<String>,
    pub(super) title: Option<String>,
}

impl EventHeads {
    /// The heads of the event file `text`, or `None` when it has no `pull_request.head` object.
    pub(super) fn parse(text: &str) -> Option<Self> {
        let event: Event = serde_json::from_str(text).ok()?;
        Some(Self {
            sha: event.pull_request.head.sha,
            title: event.pull_request.title,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_head_sha() {
        let heads =
            EventHeads::parse("{\"pull_request\": {\"head\": {\"sha\": \"a\", \"ref\": \"b\"}}}");
        assert_eq!(
            heads,
            Some(EventHeads {
                sha: Some("a".to_owned()),
                title: None,
            })
        );
    }

    #[test]
    fn a_missing_head_object_gives_none() {
        assert_eq!(EventHeads::parse("{\"pull_request\": {}}"), None);
        assert_eq!(EventHeads::parse("not json"), None);
    }
}
