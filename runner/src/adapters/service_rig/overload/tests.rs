use super::{Reason, read};
use serde_json::{Value, json};

fn report() -> Value {
    let single = |rev: &str| {
        json!({"revision":rev,"ready":true,"complete":true,"restarts":0,
       "load":{"operation":"call","host":"test","build":"dev","count":1,"seed":2,"period_us":10,
       "deadline_us":8,"dispatch_limit_us":1,"resources":["worker"]},
       "events":(0..5).map(|id|json!([id,0,0,4,true])).collect::<Vec<_>>(),
       "meters":[{"name":"worker","slots":1,"samples":[[4,0,0],[8,0,0],[4,0,0],[4,0,0]]}]})
    };
    json!({"format":1,"producer":"example","version":"1","complete":true,"head":single("now"),
        "bases":[single("old"),single("also")]})
}

#[test]
fn the_meter_needs_complete_arrivals_at_both_bases() {
    let mut data = report();
    let collect = |v: &Value| {
        read(
            "resource-saturation",
            &v.to_string(),
            "file",
            "now",
            &["also".into(), "old".into()],
        )
    };
    assert_eq!(collect(&data).unwrap().len(), 1);
    data["bases"][1]["events"] = json!([]);
    assert_eq!(collect(&data), Err(Reason::ReportCut));
}

#[test]
fn no_capacity_or_an_impossible_queue_cannot_be_a_clean_meter() {
    let mut data = report();
    for bad in [json!([11, 0, 0]), json!([1, 1, 2]), json!([0, 44, 2])] {
        data["head"]["meters"][0]["samples"][3] = bad;
        assert_eq!(
            read(
                "resource-saturation",
                &data.to_string(),
                "file",
                "now",
                &["old".into(), "also".into()]
            ),
            Err(Reason::UnknownForm)
        );
    }
}
