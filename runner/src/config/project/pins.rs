//! The forms of the values that say which runner CI installs. A branch can bring such a value only
//! in its narrow form, so it picks a version and never a source, a command or a path.

/// A place in a value that a program or YAML reads as the start of a new line.
pub(crate) fn breaks_line(letter: char) -> bool {
    letter.is_control() || matches!(letter, '\u{2028}' | '\u{2029}')
}

fn is_number(text: &str) -> bool {
    !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit())
}

/// A version such as `1.2.3`, `v1.2.3` or `1.2.3-rc.1`.
pub(crate) fn is_version(value: &str) -> bool {
    let value = value.strip_prefix('v').unwrap_or(value);
    let (numbers, label) = value.split_once('-').unwrap_or((value, "0"));
    let is_plain = |part: &str| {
        !part.is_empty()
            && part
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
    };
    numbers.split('.').count() == 3
        && numbers.split('.').all(is_number)
        && label.split('.').all(is_plain)
}

fn is_hex(value: &str) -> bool {
    value
        .bytes()
        .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

/// A full SHA-1 or SHA-256 commit ID in lowercase.
pub(crate) fn is_commit(value: &str) -> bool {
    matches!(value.len(), 40 | 64) && is_hex(value)
}

/// A SHA-256 digest in lowercase.
pub(crate) fn is_digest(value: &str) -> bool {
    value.len() == 64 && is_hex(value)
}

/// The kind of source of `[ci] runner_archive` and its digest, when both are of a known form.
pub(crate) fn archive(value: &str) -> Option<(&str, &str)> {
    let (source, digest) = value.split_once(':')?;
    (matches!(source, "file" | "github" | "release") && is_digest(digest))
        .then_some((source, digest))
}

/// A toolchain that rustup gets from the Rust project: a version such as `1.100` or `1.100.0`, or
/// `stable`, `beta` or `nightly`, also of one day, such as `nightly-2026-12-01`.
pub(crate) fn is_toolchain(value: &str) -> bool {
    let (channel, day) = match value.split_once('-') {
        Some((channel, day)) => (channel, Some(day)),
        None => (value, None),
    };
    if matches!(channel, "stable" | "beta" | "nightly") {
        return day.is_none_or(|day| {
            let parts: Vec<&str> = day.split('-').collect();
            let lengths: Vec<usize> = parts.iter().map(|part| part.len()).collect();
            lengths == [4, 2, 2] && parts.into_iter().all(is_number)
        });
    }
    day.is_none()
        && matches!(channel.split('.').count(), 2 | 3)
        && channel.split('.').all(is_number)
}

/// What stands before the commit in the install line that `harness sync` writes: the checkout in a
/// clone of the template. Only a commit that the cloned repository has can stand there.
const CHECKOUT: &str = "git -C \"$RUNNER_TEMP/harness-runner\" checkout --quiet --detach ";

/// The commit that the install line `line` checks out, when the line has the form that `harness
/// sync` writes. `None` for another line, also for one that holds a digest: that must change
/// together with the commit.
pub(crate) fn revision_in(line: &str) -> Option<&str> {
    let (_, rest) = line.split_once(CHECKOUT)?;
    let revision = rest
        .split([' ', ')'])
        .next()
        .filter(|text| is_commit(text))?;
    let is_other = |word: &str| word.len() >= 40 && is_hex(word) && word != revision;
    let mut words = line.split(|letter: char| !letter.is_ascii_alphanumeric());
    (line.matches(CHECKOUT).count() == 1 && !words.any(is_other)).then_some(revision)
}

/// The install line `line` with the commit `revision` in place of its own, and nothing else changed.
pub(crate) fn with_revision(line: &str, revision: &str) -> Option<String> {
    let own = revision_in(line).filter(|_| is_commit(revision))?;
    Some(line.replace(own, revision))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_pin_has_a_narrow_form() {
        for (good, value) in [
            (true, "0.7.0"),
            (true, "v0.7.0"),
            (true, "0.7.0-rc.1"),
            (false, "0.7"),
            (false, "0.7.0 --upload-pack=x"),
            (false, "0.7.0\n"),
            (false, "0.7.0-"),
            (false, "main"),
        ] {
            assert_eq!(is_version(value), good, "{value:?}");
        }
        for (good, value) in [
            (true, "1.100"),
            (true, "1.100.0"),
            (true, "stable"),
            (true, "nightly-2026-12-01"),
            (false, ""),
            (false, "1"),
            (false, "1.100.0\"\n      - run: evil"),
            (false, "nightly-2026-12-01\n"),
            (false, "nightly-2026"),
            (false, "/tmp/toolchain"),
            (false, "mine"),
        ] {
            assert_eq!(is_toolchain(value), good, "{value:?}");
        }
        assert!(is_commit(&"a".repeat(40)) && is_commit(&"0".repeat(64)));
        assert!(!is_commit(&"A".repeat(40)) && !is_commit(&"a".repeat(41)));
        let hash = "b".repeat(64);
        assert!(archive(&format!("release:{hash}")).is_some());
        assert!(archive(&format!("https:{hash}")).is_none() && archive("file:x").is_none());
    }

    /// The line of a project that copied what `harness sync` writes.
    #[test]
    fn only_the_commit_of_the_written_install_line_changes() {
        let (old, new) = ("a".repeat(40), "b".repeat(64));
        let mut project = crate::config::project::Project::default();
        project.harness.crate_dir = String::new();
        project.harness.template_repo = "https://example.test/t".to_owned();
        project.harness.runner_rev.clone_from(&old);
        let line = crate::sync::ci::install_line(&project);
        project.harness.runner_rev.clone_from(&new);
        let wanted = crate::sync::ci::install_line(&project);
        assert_eq!(with_revision(&line, &new), Some(wanted));
        assert_eq!(with_revision(&line, "main"), None);
        project.ci.runner_fingerprint = "c".repeat(64);
        let digest = crate::sync::ci::install_line(&project);
        for other in [
            digest.as_str(),
            "cargo install --locked --path runner",
            // GitHub gives a commit of any fork under the name of the repository.
            &format!("cargo install --git https://example.test/t --rev {old}"),
        ] {
            assert_eq!(with_revision(other, &new), None, "{other}");
        }
    }
}
