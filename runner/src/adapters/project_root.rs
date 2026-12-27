//! Where the project is that a request asks about.

use std::path::Path;

use super::Request;

/// The root of the project. In a run the folder of the request is `.artifacts/adapters/<name>`
/// below it. A made project has no such folder: there the request names the project itself.
pub(super) fn project_root(request: &Request) -> &Path {
    let folder = Path::new(&request.folder);
    let mut above = folder.ancestors().skip(1);
    let is_room = above
        .next()
        .is_some_and(|own| own.ends_with(".artifacts/adapters"));
    let root = if is_room {
        folder.ancestors().nth(3)
    } else {
        None
    };
    root.unwrap_or(folder)
}
