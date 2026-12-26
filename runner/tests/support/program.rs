//! Programs that a test puts into its project.

use std::path::Path;

/// Copies the program `from` to `to` and starts it once. macOS looks into a new program before its
/// first start. On a busy machine that takes longer than the short time limit of a test.
pub(crate) fn ready_copy(from: &Path, to: &Path) {
    std::fs::copy(from, to).unwrap();
    // On Linux a program is busy while another thread, which starts one, still has it open.
    let done = (0..100).find_map(
        |_| match std::process::Command::new(to).arg("empty").status() {
            Err(error) if error.kind() == std::io::ErrorKind::ExecutableFileBusy => {
                std::thread::sleep(std::time::Duration::from_millis(10));
                None
            }
            done => Some(done.unwrap()),
        },
    );
    assert!(
        done.is_some_and(|status| status.success()),
        "{}",
        to.display()
    );
}
