//! A made project with a change, for a probe or a case.
//!
//! It holds the same change once for each language: `base/<language>` and `head/<language>`. One is
//! enough, and that is one whose tools the project needs anyway.

use std::path::Path;

use crate::adapters::Room;
use crate::engine::Limits;
use crate::engine::answer::Reason;
use crate::engine::facts::{SourceLanguage, SourceSet};
use crate::git::partial;

/// The folder of a language.
fn name_of(language: SourceLanguage) -> Result<&'static str, Reason> {
    match language {
        SourceLanguage::Go => Ok("go"),
        SourceLanguage::Python => Ok("python"),
        SourceLanguage::Rust => Ok("rust"),
        SourceLanguage::TypeScript | SourceLanguage::Script | SourceLanguage::JavaScript => {
            Err(Reason::ToolAbsent)
        }
    }
}

/// Makes a repository in `room` from the made project at `from`, with the change not committed.
pub(super) fn change(
    from: &Path,
    language: SourceLanguage,
    room: &Room,
) -> Result<SourceSet, Reason> {
    let failed = |_error: std::io::Error| Reason::ToolFailed;
    let project = room.folder().join("project");
    let name = name_of(language)?;
    let [base, head] = ["base", "head"].map(|side| from.join(side).join(name));
    copy(&base, &project).map_err(failed)?;
    let commit = room
        .repository(&project)
        .map_err(|_error| Reason::ToolFailed)?;
    let git = |words: &[&str]| {
        let output = crate::launch::output(partial::offline(&project).args(words));
        let is_done = output.map_err(failed)?.status.success();
        is_done.then_some(()).ok_or(Reason::ToolFailed)
    };
    git(&["update-ref", "HEAD", &commit])?;
    copy(&head, &project).map_err(failed)?;
    // An edit of the same length within one second looks like no edit. This drops the times that
    // Git has kept, so it compares the text.
    git(&["read-tree", &commit])?;
    let set = crate::engine::sources(&project, Some(&commit), &Limits::gate());
    set.map_err(|_error| Reason::ToolFailed)
}

fn copy(from: &Path, to: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(to)?;
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        let place = to.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy(&entry.path(), &place)?;
        } else {
            std::fs::copy(entry.path(), place)?;
        }
    }
    Ok(())
}
