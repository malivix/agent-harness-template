//! Where the text of a task comes from.

use super::*;
use crate::fixture::Fixture;

#[test]
fn the_file_comes_before_the_pull_request_and_nothing_is_none() {
    let fixture = Fixture::new("task_text");
    let event = fixture.root().join("event.json");
    let read = |name: &'static str| {
        let event = event.to_str().unwrap().to_owned();
        task_with(fixture.root(), &move |wanted| match wanted {
            "GITHUB_EVENT_NAME" => Some(name.to_owned()),
            "GITHUB_EVENT_PATH" => Some(event.clone()),
            _ => None,
        })
    };
    assert_eq!(task_with(fixture.root(), &|_| None).unwrap(), None);
    assert_eq!(read("push").unwrap(), None);
    // The run says that there is one.
    read("pull_request").unwrap_err();
    fixture.write(
        "event.json",
        "{\"pull_request\": {\"title\": \"\", \"body\": null}}",
    );
    assert_eq!(read("pull_request").unwrap(), None);
    fixture.write(
        "event.json",
        "{\"pull_request\": {\"title\": \"A\", \"body\": \"b\\n\"}}",
    );
    let task = read("pull_request").unwrap().unwrap();
    assert_eq!((&*task.text, &*task.source), ("A\n\nb", "the pull request"));
    fixture.write(FILE, " \n");
    assert_eq!(read("pull_request").unwrap(), Some(task));
    fixture.write(FILE, "Add a price.\n");
    let own = read("pull_request").unwrap().unwrap();
    assert_eq!((&*own.text, &*own.source), ("Add a price.\n", FILE));
    std::fs::write(fixture.root().join(FILE), [0xff]).unwrap();
    read("push").unwrap_err();
}
