//! What the message of a commit says about it.

use super::super::facts::ObjectId;
use super::CommitKind;

/// The kind by the number of parents and the first line of the message.
pub(super) fn kind(parents: usize, message: &[u8]) -> CommitKind {
    if parents > 1 {
        return CommitKind::Merge;
    }
    // `fix(api): ...`, `Fix the ...`, `Revert "..."`: the first word tells.
    let text = message.trim_ascii_start();
    let end = text.iter().position(|byte| !byte.is_ascii_alphabetic());
    let word = &text[..end.unwrap_or(text.len())];
    let is_one_of = |words: &[&str]| {
        let mut words = words.iter();
        words.any(|known| known.as_bytes().eq_ignore_ascii_case(word))
    };
    if is_one_of(&["revert", "reverts", "reapply"]) {
        CommitKind::Revert
    } else if is_one_of(&["fix", "fixes", "bugfix", "hotfix"]) {
        // The words that `harness stats` counts too.
        CommitKind::Fix
    } else {
        CommitKind::Other
    }
}

/// The commit in the first line `This reverts commit <ID>`, which `git revert` writes. A short ID
/// names no commit for sure, so it is left out.
pub(super) fn reverted(message: &[u8], own: &ObjectId) -> Option<ObjectId> {
    let digits = own.as_bytes().len() * 2;
    let mut lines = message.split(|&byte| byte == b'\n');
    lines.find_map(|line| {
        let rest = line.strip_prefix(b"This reverts commit ")?;
        let (id, after) = rest.split_at_checked(digits)?;
        let is_longer = after.first().is_some_and(u8::is_ascii_alphanumeric);
        let id = std::str::from_utf8(id).ok()?;
        ObjectId::parse(id).filter(|_| !is_longer)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_word_and_the_parents_tell_the_kind() {
        for (title, expected) in [
            ("fix: a", CommitKind::Fix),
            ("Fix(api)!: a", CommitKind::Fix),
            ("Fixes the total", CommitKind::Fix),
            ("hotfix", CommitKind::Fix),
            ("prefix: a", CommitKind::Other),
            ("fixture: a", CommitKind::Other),
            ("feat: fix a", CommitKind::Other),
            ("", CommitKind::Other),
            ("ü", CommitKind::Other),
            ("Revert \"fix: a\"", CommitKind::Revert),
            ("revert: a", CommitKind::Revert),
            ("Reapply \"a\"", CommitKind::Revert),
        ] {
            assert_eq!(kind(1, title.as_bytes()), expected, "{title}");
            assert_eq!(kind(2, title.as_bytes()), CommitKind::Merge);
        }
        assert_eq!(kind(0, b"fix: the first commit"), CommitKind::Fix);
    }

    #[test]
    fn only_a_full_id_names_the_reverted_commit() {
        let own = ObjectId::from_bytes(&[1; 20]).unwrap();
        let other = ObjectId::from_bytes(&[0xab; 20]).unwrap();
        for (message, expected) in [
            (
                format!("Revert \"a\"\n\nThis reverts commit {other}.\n"),
                true,
            ),
            (
                format!("x\n\nThis reverts commit {other}, reversing\nchanges"),
                true,
            ),
            (format!("x\n\nThis reverts commit {other}"), true),
            (format!("x\n\nThis reverts commit {other}ab."), false),
            (format!("x\n\nSee: This reverts commit {other}."), false),
            ("x\n\nThis reverts commit abababa.".to_owned(), false),
            ("x\n\nThis reverts commit ".to_owned(), false),
        ] {
            let found = reverted(message.as_bytes(), &own);
            assert_eq!(found, expected.then_some(other), "{message}");
        }
    }
}
