use super::{
    Scratch,
    service::{configured_for, results},
};
use serde_json::{Value, json};
mod performance;
mod screens;
const SIZE: &str = "target-size";
const AXE: &str = "new-accessibility-findings";
const KEYS: &str = "keyboard-tasks";

fn reports(file: &str, head: Value, base: Value) -> (Scratch, Value) {
    let (root, now, old) = configured_for("browser", file, "");
    let snapshot = |revision: String, observation: Value| {
        json!({"revision":revision,"complete":true,
    "browser":"chromium_159","viewport":[640,480],"scale":1,"states":[{"state":"home","settled":true,"observation":observation}]})
    };
    (
        root,
        json!({"format":1,"producer":"example","version":"1","complete":true,"head":snapshot(now,head),"bases":[snapshot(old,base)]}),
    )
}
fn read(root: &std::path::Path, file: &str, d: &Value) -> Value {
    results(
        root,
        file,
        d,
        &["measures", "lint", "lint-report", "--rerun"],
    )
}
fn hit<'a>(row: &'a Value, name: &str) -> &'a Value {
    row["found"]
        .as_array()
        .unwrap_or_else(|| panic!("{row}"))
        .iter()
        .find(|f| f["item"] == name)
        .unwrap_or_else(|| panic!("{row}"))
}
#[test]
fn spacing_is_strict_and_exceptions_do_not_hide_neighbours() {
    let file = "run.targets.json";
    let buttons = |dx: u32| json!({"count":2,"targets":[["save",0,0,16,16,"none"],["link",dx,0,16,16,"inline"]]});
    let (root, mut d) = reports(file, buttons(23), buttons(24));
    let r = read(&root, file, &d);
    let issue = hit(&r[SIZE], "home / save");
    assert_eq!(issue["value"]["number"], 1.0);
    assert_eq!(issue["before"][0]["value"]["number"], 0.0);
    assert_eq!(hit(&r[SIZE], "home / link")["value"]["number"], 0.0);
    d["head"]["states"][0]["observation"]["targets"][1] = json!(["large", 20, 0, 24, 24, "none"]);
    assert_eq!(
        hit(&read(&root, file, &d)[SIZE], "home / save")["value"]["number"],
        0.0
    );
}
#[test]
fn identity_includes_the_element_and_the_rule() {
    let file = "run.accessibility.json";
    let current =
        json!({"engine":"axe_4","count":2,"issues":[["image-alt","old"],["image-alt","new"]]});
    let previous = json!({"engine":"axe_4","count":1,"issues":[["image-alt","old"]]});
    let (root, mut d) = reports(file, current, previous);
    let r = read(&root, file, &d);
    assert_eq!(
        r[AXE]["found"].as_array().map(Vec::len),
        Some(1),
        "{}",
        r[AXE]
    );
    hit(&r[AXE], "home / image-alt / new");
    d["head"]["states"][0]["observation"]["engine"] = json!("axe_5");
    assert_eq!(read(&root, file, &d)[AXE]["outcome"], "unknown");
}
#[test]
fn require_the_goal_visible_focus_and_a_way_out() {
    let file = "run.keys.json";
    let keys = json!({"task":"save","goal":true,"exit":"next","count":3,"steps":[["Tab","go",true],["Enter","go",true],["Tab","next",true]]});
    let (root, mut d) = reports(file, keys.clone(), keys.clone());
    let clear = read(&root, file, &d);
    assert_eq!(clear[KEYS]["outcome"], "clear", "{}", clear[KEYS]);
    for (ptr, bad) in [
        ("/goal", json!(false)),
        ("/steps/0/2", json!(false)),
        ("/steps/2/1", json!("go")),
    ] {
        let obs = &mut d["head"]["states"][0]["observation"];
        *obs = keys.clone();
        *obs.pointer_mut(ptr).unwrap() = bad;
        hit(&read(&root, file, &d)[KEYS], "home / save");
    }
}
#[test]
fn subpixel_tangency_respects_the_exact_spacing() {
    let file = "run.targets.json";
    let buttons = |dx: f64| json!({"count":2,"targets":[["save",0.3,0,16,16,"none"],["link",dx,0,16,16,"none"]]});
    let (root, d) = reports(file, buttons(24.3), buttons(24.299));
    let rows = read(&root, file, &d);
    let save = hit(&rows[SIZE], "home / save");
    assert_eq!(save["value"]["number"], 0.0);
    assert_eq!(save["before"][0]["value"]["number"], 1.0);
}
#[test]
fn the_exit_key_must_move_focus() {
    let file = "run.keys.json";
    let keys = json!({"task":"save","goal":true,"exit":"next","count":3,"steps":[["Tab","go",true],["Enter","next",true],["Tab","next",true]]});
    let (root, d) = reports(file, keys.clone(), keys);
    hit(&read(&root, file, &d)[KEYS], "home / save");
}
#[test]
fn a_click_is_not_a_key_event() {
    let file = "run.keys.json";
    let keys = json!({"task":"save","goal":true,"exit":"next","count":3,"steps":[["Tab","go",true],["Click","go",true],["Tab","next",true]]});
    let (root, d) = reports(file, keys.clone(), keys);
    assert_eq!(read(&root, file, &d)[KEYS]["outcome"], "unknown");
}
#[test]
fn page_records_require_the_same_complete_states() {
    let file = "run.targets.json";
    let targets = json!({"count":1,"targets":[["ok",10,10,24,24,"none"]]});
    let (root, d) = reports(file, targets.clone(), targets);
    for (ptr, bad) in [
        ("/format", json!(2)),
        ("/complete", json!(false)),
        ("/head/revision", json!("other")),
        ("/bases/0/viewport/0", json!(900)),
        ("/head/scale", json!(2)),
        ("/head/states/0/settled", json!(false)),
        ("/head/states/0/state", json!("other")),
        ("/head/states/0/observation/count", json!(2)),
        ("/head/states", json!([])),
        ("/head/complete", json!(false)),
    ] {
        let mut copy = d.clone();
        *copy.pointer_mut(ptr).unwrap() = bad;
        assert_eq!(
            read(&root, file, &copy)[SIZE]["outcome"],
            "unknown",
            "{ptr}"
        );
    }
}
