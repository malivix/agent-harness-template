use super::{
    Value, item, json,
    records::{read, reports},
};

const SERIES: &str = "run.failures.json";
const LAPLACE: &str = "laplace-trend";
const GO: &str = "exponential-growth-models";
const POWER: &str = "log-power-growth-models";
const QUALITY: &str = "forecast-quality";

fn sample(times: &[u32]) -> Value {
    json!({"clock":"execution","grouped":true,"times_s":times,"model":"constant_rate"})
}

#[test]
fn exact_laplace_boundaries_do_not_cross_the_cutoff() {
    let cluster = |mid: u32| sample(&((mid - 13)..=(mid + 13)).collect::<Vec<u32>>());
    let (root, mut d) = reports(SERIES, cluster(52608), cluster(43200));
    for (mid, expected) in [(52608, 1.96), (33792, -1.96)] {
        d["head"]["observation"] = cluster(mid);
        let rows = read(&root, SERIES, &d);
        let z = item(&rows[LAPLACE], "Laplace z / 86400 s");
        assert_eq!(z["value"]["number"], expected);
    }
}
#[test]
fn separate_a_late_cluster_from_a_declining_rate() {
    let times = (1..=10).map(|i| 8640 * i).collect::<Vec<_>>();
    let late = (1..=10).map(|i| 76400 + 1000 * i).collect::<Vec<_>>();
    let (root, mut d) = reports(SERIES, sample(&late), sample(&times));
    let rows = read(&root, SERIES, &d);
    let z = item(&rows[LAPLACE], "Laplace z / 86400 s");
    assert!(z["value"]["number"].as_f64().unwrap() > 1.96);
    assert_eq!(z["worse"], "only counted");
    assert_eq!(rows[GO]["outcome"], "unknown");
    d["head"]["observation"] = sample(&late[..9]);
    assert_eq!(read(&root, SERIES, &d)[LAPLACE]["outcome"], "unknown");
}
#[test]
fn fit_growth_on_observed_execution_time_and_hold_back_nonfinite_estimates() {
    let growing = (1..=40).map(|i| i * (i + 1) * 50).collect::<Vec<_>>();
    let steady = (1..=40).map(|i| 2160 * i).collect::<Vec<_>>();
    let (root, mut d) = reports(SERIES, sample(&growing), sample(&steady));
    let r = read(&root, SERIES, &d);
    let left = item(&r[GO], "GO and basic Musa remaining / 86400 s");
    let estimate = left["value"]["number"].as_f64().unwrap();
    assert!(estimate > 0.0 && estimate < 10.0, "{estimate}");
    assert!(left["before"][0]["value"].is_null());
    let jm = item(&r[GO], "JM remaining / 86400 s");
    assert!(jm["value"]["number"].as_f64().unwrap() >= 0.0);
    let shape = item(&r[POWER], "Crow beta / 86400 s");
    assert!(shape["value"]["number"].as_f64().unwrap() < 1.0);
    assert!((1.0..1.1).contains(&shape["before"][0]["value"]["number"].as_f64().unwrap()));
    let log = item(&r[POWER], "MO per hour / 86400 s");
    assert!(log["value"]["number"].as_f64().unwrap() > 0.0);
    d["head"]["observation"] = sample(&steady);
    let constant = read(&root, SERIES, &d);
    assert_eq!(constant[GO]["outcome"], "unknown");
}
#[test]
fn forecasts_fit_the_past_only_and_check_both_sides_of_each_step() {
    let times = (1..=30).map(|i| i * 10).collect::<Vec<_>>();
    let (root, mut d) = reports(SERIES, sample(&times), sample(&times));
    let r = read(&root, SERIES, &d);
    let distance = item(&r[QUALITY], "constant rate D / 86400 s");
    let observed = distance["value"]["number"].as_f64().unwrap();
    assert!((observed - (1.0 - (-1.0_f64).exp())).abs() < 1e-12);
    assert_eq!(r[QUALITY]["test_runs"]["tasks"]["forecasts"], 29);
    d["head"]["observation"]["times_s"][29] = json!(80_000);
    let revised = read(&root, SERIES, &d);
    let later = item(&revised[QUALITY], "constant rate D / 86400 s");
    assert!((later["value"]["number"].as_f64().unwrap() - observed).abs() < 1e-12);
    d["head"]["observation"] = sample(&[20]);
    assert_eq!(read(&root, SERIES, &d)[QUALITY]["outcome"], "unknown");
}
#[test]
fn incomplete_or_repeated_failure_times_do_not_imply_a_trend() {
    let data = sample(&[10, 20, 30, 40, 50, 60, 70, 80, 90, 100]);
    let (root, d) = reports(SERIES, data.clone(), data);
    for (ptr, bad) in [
        ("/times_s/1", json!(10)),
        ("/times_s/1", json!(5)),
        ("/times_s/0", json!(0)),
        ("/times_s/9", json!(86_401)),
        ("/grouped", json!(false)),
        ("/clock", json!("unknown")),
    ] {
        let mut copy = d.clone();
        *copy["head"]["observation"].pointer_mut(ptr).unwrap() = bad;
        let r = read(&root, SERIES, &copy);
        for id in [LAPLACE, GO, POWER, QUALITY] {
            assert_eq!(r[id]["outcome"], "unknown", "{id} {ptr}");
        }
    }
}
