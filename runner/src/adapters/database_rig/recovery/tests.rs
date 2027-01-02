use super::*;
use serde_json::json;

#[test]
fn every_poll_window_must_end_at_the_first_positive_observation() {
    assert_eq!(window(&[(3, 6, false), (7, 10, true)]), Ok((3, 10)));
    assert_eq!(window(&[(0, 1, true)]), Ok((0, 1)));
    assert_eq!(window(&[(0, 1, false)]), Err(Reason::ReportCut));
    for polls in [
        [(3, 2, false), (4, 5, true)],
        [(2, 3, false), (1, 4, true)],
        [(1, 2, true), (3, 4, true)],
    ] {
        assert_eq!(window(&polls), Err(Reason::UnclearLink));
    }
}

#[test]
fn the_percentile_needs_enough_distinct_markers_and_excludes_the_slowest_tail() {
    let mut run = Lag {
        replicas: vec!["one".into()],
        limit_ms: 290,
        count: 298,
        samples: (1..=298)
            .rev()
            .map(|id| Sample {
                marker: id,
                polls: vec![("one".into(), vec![(0, id, true)])],
            })
            .collect(),
    };
    assert_eq!(run.readings().unwrap().len(), 1);
    run.count += 1;
    run.samples.push(Sample {
        marker: 299,
        polls: vec![("one".into(), vec![(0, 299, true)])],
    });
    let results = run.readings().unwrap();
    assert_eq!((results[0].high, results[1].high), (299, 297));
    run.samples[0].marker = 299;
    assert!(matches!(run.readings(), Err(Reason::UnclearLink)));
}

#[test]
fn a_missing_empty_table_is_damage_even_without_any_timestamp() {
    let table = json!({"name":"inventory","rows":0,"digest":"a".repeat(64),"newest_ms":null});
    let source = json!({"incident_ms":90,"backups_ms":[61],"selected_ms":61,"empty":true,
        "duration_ms":7,"time_limit_ms":6,"age_limit_ms":10,"expected":[table],"restored":[]});
    let mut run: Restore = serde_json::from_value(source).unwrap();
    let result = run.readings().unwrap();
    assert_eq!(result.len(), 1);
    assert_eq!((result[0].unit, result[0].high), ("mismatched tables", 1));
    run.restored = serde_json::from_value(json!([table])).unwrap();
    let clean = run.readings().unwrap();
    assert_eq!(clean.len(), 1);
    assert_eq!((clean[0].unit, clean[0].high), ("restore ms", 7));
}

#[test]
fn a_manifest_must_match_by_name_count_content_and_timestamp() {
    let table = json!({"name":"sales","rows":4,"digest":"a".repeat(64),"newest_ms":55});
    let source = json!({"incident_ms":90,"backups_ms":[61,60,99],"selected_ms":61,"empty":true,
        "duration_ms":7,"time_limit_ms":6,"age_limit_ms":10,"expected":[table],"restored":[table]});
    let read = |data| serde_json::from_value::<Restore>(data).unwrap().readings();
    assert_eq!(read(source.clone()).unwrap()[1].high, 35);
    for (field, change) in [
        ("rows", json!(5)),
        ("digest", json!("b".repeat(64))),
        ("newest_ms", json!(54)),
    ] {
        let mut data = source.clone();
        data["restored"][0][field] = change;
        let result = read(data).unwrap();
        assert_eq!(result.len(), 1);
        assert_eq!(result[0].unit, "mismatched tables");
        assert_eq!(result[0].high, 1);
    }
    let mut bad = source;
    bad["expected"][0]["newest_ms"] = json!(65);
    assert!(matches!(read(bad), Err(Reason::UnclearLink)));
}
