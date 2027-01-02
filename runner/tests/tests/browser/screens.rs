use super::{Value, hit, json, read, reports};

const FLASH: &str = "flashing";
const VISUAL: &str = "visual-difference";
const KLM: &str = "keystroke-model";

fn light(pairs: u32, area: u32) -> Value {
    let samples = (0..=20)
        .map(|i| {
            json!([
                50 * i,
                [
                    if i < 2 * pairs && i % 2 == 1 {
                        900
                    } else {
                        100
                    },
                    100
                ]
            ])
        })
        .collect::<Vec<_>>();
    json!({"areas":[area,100-area],"interval_ms":50,"samples":samples})
}
#[test]
fn each_window_starts_with_no_consumed_transitions() {
    let file = "run.flash.json";
    for fields in [1, 2] {
        let mut frames = Vec::new();
        for i in 0..=25 {
            let last = if i >= 18 && i % 2 == 0 { 900 } else { 100 };
            let extra = if (1..19).contains(&i) { 900 } else { 100 };
            let values = if fields == 1 {
                vec![if (1..18).contains(&i) {
                    900
                } else if last == 900 {
                    100
                } else {
                    900
                }]
            } else {
                vec![extra, last]
            };
            frames.push(json!([i * 50, values]));
        }
        if fields == 1 {
            frames[0][1][0] = json!(100);
        }
        let areas = if fields == 1 { vec![100] } else { vec![1, 99] };
        let data = json!({"areas":areas,"interval_ms":50,"samples":frames});
        let (root, d) = reports(file, data.clone(), data);
        assert_eq!(
            hit(&read(&root, file, &d)[FLASH], "home / flashes per second")["value"]["number"],
            4.0
        );
    }
}
#[test]
fn the_order_of_identical_actions_cannot_change_the_model_time() {
    let file = "run.actions.json";
    let mut ops = vec![json!(["P", 16, 32]); 10];
    ops.push(json!(["wait", 5000]));
    let mut old = script(16);
    old["count"] = json!(11);
    old["ops"] = json!(ops);
    ops.rotate_right(1);
    let mut new = old.clone();
    new["ops"] = json!(ops);
    let (root, d) = reports(file, new, old);
    let rows = read(&root, file, &d);
    let time = hit(&rows[KLM], "home / save ms");
    assert_eq!(
        time["value"]["number"],
        time["before"][0]["value"]["number"]
    );
}
#[test]
fn count_only_opposing_pairs_over_the_required_area_in_a_second() {
    let file = "run.flash.json";
    let (root, mut d) = reports(file, light(4, 25), light(3, 25));
    let r = read(&root, file, &d);
    let flashes = hit(&r[FLASH], "home / flashes per second");
    assert_eq!(flashes["value"]["number"], 4.0);
    assert_eq!(flashes["before"][0]["value"]["number"], 3.0);
    assert_eq!(flashes["worse"], "only counted");
    d["head"]["states"][0]["observation"] = light(10, 24);
    assert_eq!(
        hit(&read(&root, file, &d)[FLASH], "home / flashes per second")["value"]["number"],
        0.0
    );
    d["head"]["states"][0]["observation"]["samples"][7][0] = json!(401);
    assert_eq!(read(&root, file, &d)[FLASH]["outcome"], "unknown");
}
fn image(pixels: &[u32]) -> Value {
    json!({"width":pixels.len(),"height":1,"pixels":pixels,"stable":true,"expected":false,"tolerance":2})
}
#[test]
fn a_new_difference_may_cross_a_tile_boundary() {
    let file = "run.pixels.json";
    let mut pixels = [0; 32];
    let old = image(&pixels);
    pixels[15] = 0x0010_0000;
    pixels[16] = 0x0000_0008;
    pixels[17] = 0x0001_0101;
    let (root, mut d) = reports(file, image(&pixels), old);
    let r = read(&root, file, &d);
    let changed = hit(&r[VISUAL], "home / unexpected page");
    assert_eq!(changed["value"]["number"], 1.0);
    assert!(changed["text"].as_str().unwrap().contains("2 of 32"));
    d["bases"][0]["states"][0]["observation"]["expected"] = json!(true);
    assert_eq!(
        hit(&read(&root, file, &d)[VISUAL], "home / unexpected page")["value"]["number"],
        0.0
    );
    d["head"]["states"][0]["observation"]["stable"] = json!(false);
    assert_eq!(read(&root, file, &d)[VISUAL]["outcome"], "unknown");
}
fn script(distance: u32) -> Value {
    json!({"task":"save","frequent":true,"count":4,"a_ms":100,"b_ms":100,"key_ms":200,"ops":[["M"],["K",2],["H"],["P",distance,16]]})
}
#[test]
fn pointing_time_uses_the_declared_width_and_distance() {
    let file = "run.actions.json";
    let (root, mut d) = reports(file, script(48), script(16));
    let r = read(&root, file, &d);
    let time = hit(&r[KLM], "home / save ms");
    assert_eq!(time["value"]["number"], 2450.0);
    assert_eq!(time["before"][0]["value"]["number"], 2350.0);
    assert_eq!(time["worse"], "only counted");
    d["head"]["states"][0]["observation"]["ops"][3][2] = json!(0);
    assert_eq!(read(&root, file, &d)[KLM]["outcome"], "unknown");
}
