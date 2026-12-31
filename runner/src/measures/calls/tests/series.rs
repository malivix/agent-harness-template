//! Potential time series by label domain.
use crate::engine::answer::{Amount, Bound, Outcome};
use crate::measures::Crossing;
use crate::measures::shape::tests::judged;

const ROW: &str = "metric-label-series";

fn value(path: &str, text: &str, line: u32, bound: Bound, count: u64) {
    let report = judged(ROW, &[(path, text)], Some(&[]));
    let Outcome::Found { rows, open, .. } = report.outcome else {
        panic!("{report:?}")
    };
    assert!(open.is_empty(), "{open:?}");
    assert_eq!(rows.len(), 1, "{rows:?}");
    let hit = &rows[0].0;
    assert_eq!(hit.place.lines.unwrap().first, line);
    assert_eq!(hit.sides.head.amount, Amount::Count(count), "{hit:?}");
    assert_eq!(hit.sides.head.bound, bound);
    if bound == Bound::AtLeast {
        assert!(hit.text.contains("unbounded"), "{hit:?}");
    }
    assert_eq!(
        report.crossings,
        [if count > 100 {
            Crossing::Beyond
        } else {
            Crossing::Within
        }]
    );
}

#[test]
fn a_python_id_can_generate_an_unlimited_number_of_series() {
    value(
        "app.py",
        "from prometheus_client import Counter as C\nrequests=C('n','n',['user_id'])\nrequests.labels(user_id=user.id).inc()\n",
        3,
        Bound::AtLeast,
        101,
    );
}
#[test]
fn the_label_origin_matters_more_than_its_name() {
    value(
        "app.py",
        "import prometheus_client as pc\nhits=pc.Counter('hits','hits',['user_id'])\nhits.labels(user_id='guest').inc()",
        3,
        Bound::Exact,
        1,
    );
}
#[test]
fn a_simple_assignment_preserves_the_request_path() {
    value(
        "app.py",
        "from prometheus_client import Counter\nhits=Counter('h','h',['key'])\ndef record(request):\n    p=request.path\n    hits.labels(key=p).inc()",
        5,
        Bound::AtLeast,
        101,
    );
}
#[test]
fn an_http_method_has_a_small_conventional_domain() {
    value(
        "app.py",
        "from prometheus_client import Counter\nhits=Counter('h','h',['method'])\nhits.labels(method=request.method).inc()",
        3,
        Bound::AtMost,
        9,
    );
}
#[test]
fn go_uses_the_values_of_a_label_map() {
    value(
        "app.go",
        "package app\nimport p \"github.com/prometheus/client_golang/prometheus\"\nvar hits=p.NewCounterVec(p.CounterOpts{Name:\"hits\"},[]string{\"page\"})\nfunc record(r *Request){ hits.With(p.Labels{\"page\":r.URL.Path}).Inc() }",
        4,
        Bound::AtLeast,
        101,
    );
}
#[test]
fn go_counts_the_values_of_a_vector() {
    value(
        "app.go",
        "package app\nimport \"github.com/prometheus/client_golang/prometheus\"\nvar hits=prometheus.NewCounterVec(prometheus.CounterOpts{Name:\"hits\"},[]string{\"page\"})\nfunc record(){ hits.WithLabelValues(\"/post/{id}\").Inc() }",
        4,
        Bound::Exact,
        1,
    );
}
#[test]
fn a_counter_macro_has_a_metric_name_before_the_labels() {
    value(
        "app.rs",
        "fn update(user: User) {\n metrics::counter!(\"users\", \"key\" => user.id).increment(1);\n}",
        2,
        Bound::AtLeast,
        101,
    );
}
#[test]
fn a_typed_parameter_bounds_the_number_of_variants() {
    value(
        "app.rs",
        "use metrics::counter;\nenum Mode { Up, Down, Wait }\nfn update(mode:Mode,active:bool) {\n counter!(\"hits\", \"mode\" => mode.to_string(), \"active\" => active.to_string()).increment(1);\n}",
        4,
        Bound::Exact,
        6,
    );
}
#[test]
fn a_prometheus_label_vector_can_take_a_slice() {
    value(
        "app.rs",
        "use prometheus::IntCounterVec;\nfn count(hits: &IntCounterVec, request: &Request) {\n hits.with_label_values(&[request.path()]).inc();\n}",
        3,
        Bound::AtLeast,
        101,
    );
}
#[test]
fn a_typescript_metric_can_take_a_label_object() {
    value(
        "app.ts",
        "import {Counter} from 'prom-client';\nconst hits=new Counter({name:'hits',help:'hits',labelNames:['route']});\nhits.inc({route: '/item/:id'});",
        3,
        Bound::Exact,
        1,
    );
}
#[test]
fn a_typescript_counter_can_take_a_positional_label() {
    value(
        "app.ts",
        "import { Counter as Total } from 'prom-client';\nconst hits=new Total({name:'hits',help:'hits',labelNames:['id']});\nhits.labels(user.id).inc();",
        3,
        Bound::AtLeast,
        101,
    );
}
#[test]
fn a_receiver_with_the_same_spelling_does_not_make_a_metric() {
    for source in [
        "class List:\n    def labels(self, **kw): pass\nview=List()\nview.labels(user_id=user.id)",
        "from prometheus_client import Counter\nview=Display()\nview.labels(user_id=user.id)",
    ] {
        let report = judged(ROW, &[("app.py", source)], Some(&[]));
        assert!(
            matches!(report.outcome, Outcome::Clear { .. } | Outcome::NotHere),
            "{report:?}"
        );
    }
}
#[test]
fn an_unknown_value_is_neither_a_constant_nor_unbounded() {
    let report = judged(
        ROW,
        &[(
            "app.py",
            "from prometheus_client import Counter\nhits=Counter('h','h',['key'])\nhits.labels(key=find()).inc()",
        )],
        Some(&[]),
    );
    let Outcome::Unknown { open, .. } = report.outcome else {
        panic!("{report:?}")
    };
    assert_eq!(open.len(), 1);
    assert_eq!(open[0].lines.unwrap().first, 3);
}

#[test]
fn the_fixed_limit_is_strictly_over_a_hundred() {
    for count in [100, 101] {
        let names = (0..count)
            .map(|i| format!("V{i}"))
            .collect::<Vec<_>>()
            .join(",");
        let text = format!(
            "enum Kind {{ {names} }}\nfn update(k:Kind) {{ metrics::counter!(\"hits\", \"kind\" => k.to_string()).increment(1); }}"
        );
        value("app.rs", &text, 2, Bound::Exact, count);
    }
}

#[test]
fn the_same_source_under_two_labels_does_not_vary_independently() {
    value(
        "app.rs",
        "fn update(ok:bool) { metrics::counter!(\"hits\", \"a\" => ok.to_string(), \"b\" => ok.to_string()).increment(1); }",
        1,
        Bound::Exact,
        2,
    );
}

#[test]
fn a_new_variant_also_affects_an_unchanged_counter() {
    let calls = "use crate::mode::Mode;\nfn send(m: Mode) { metrics::counter!(\"hits\", \"mode\" => m.to_string()).increment(1); }";
    let make = |modes| [("src/mode.rs", modes), ("src/lib.rs", calls)];
    let report = judged(
        ROW,
        &make("pub enum Mode { A,B,C }"),
        Some(&make("pub enum Mode { A,B }")),
    );
    let Outcome::Found { rows, open, .. } = report.outcome else {
        panic!("{report:?}")
    };
    assert!(open.is_empty(), "{open:?}");
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].0.sides.head.amount, Amount::Count(3));
    assert_eq!(rows[0].0.place.lines.unwrap().first, 2);
}

#[test]
fn a_keyword_argument_does_not_assign_a_variable() {
    value(
        "app.py",
        "from prometheus_client import Counter\nhits=Counter('h','h',['key'])\ndef record(request):\n    p=request.path\n    lookup(p='static')\n    hits.labels(key=p).inc()",
        6,
        Bound::AtLeast,
        101,
    );
}
#[test]
fn a_named_map_without_a_visible_domain_is_unknown() {
    let report = judged(
        ROW,
        &[(
            "app.go",
            "package app\nimport p \"github.com/prometheus/client_golang/prometheus\"\nvar hits=p.NewCounterVec(p.CounterOpts{Name:\"hits\"},[]string{\"page\"})\nfunc record(data p.Labels){ hits.With(data).Inc() }",
        )],
        Some(&[]),
    );
    let Outcome::Unknown { open, .. } = report.outcome else {
        panic!("{report:?}")
    };
    assert_eq!(open.len(), 1);
    assert_eq!(open[0].lines.unwrap().first, 4);
}

#[test]
fn too_many_finite_combinations_remain_distinct_from_an_unlimited_source() {
    let params = (0..65)
        .map(|i| format!("ok{i}: bool"))
        .collect::<Vec<_>>()
        .join(",");
    let labels = (0..65)
        .map(|i| format!("\"flag{i}\" => ok{i}.to_string()"))
        .collect::<Vec<_>>()
        .join(",");
    let source =
        format!("fn record({params}) {{ metrics::counter!(\"hits\", {labels}).increment(1); }}");
    let report = judged(ROW, &[("app.rs", &source)], Some(&[]));
    let Outcome::Found { rows, open, .. } = report.outcome else {
        panic!("{report:?}")
    };
    assert!(open.is_empty(), "{open:?}");
    assert_eq!(rows.len(), 1);
    let hit = &rows[0].0;
    assert_eq!(hit.sides.head.bound, Bound::AtLeast);
    assert_eq!(hit.sides.head.amount, Amount::Count(u64::MAX));
    assert!(!hit.text.contains("unbounded"));
    assert_eq!(report.crossings, [Crossing::Beyond]);
}

#[test]
fn rust_formats_each_enum_independently() {
    value(
        "app.rs",
        r#"enum Shape { Box, Sphere }
enum Hue { Red, Blue, Gold }
fn record(shape: Shape,hue:Hue) {
    metrics::counter!("items", "shape" => format!("{:?}", shape), "hue" => format!("{:?}", hue)).increment(1);
}"#,
        4,
        Bound::Exact,
        6,
    );
}
#[test]
fn go_casts_keep_their_source() {
    value(
        "app.go",
        "package app\nimport p \"github.com/prometheus/client_golang/prometheus\"\ntype Side string\nconst ( Left Side = \"left\"; Right Side = \"right\" )\nvar counts=p.NewCounterVec(p.CounterOpts{Name:\"hits\"},[]string{\"side\"})\nfunc record(s Side){ counts.WithLabelValues(string(s)).Inc() }",
        6,
        Bound::Exact,
        2,
    );
}
#[test]
fn identifiers_survive_an_alias() {
    value(
        "app.py",
        "from prometheus_client import Counter\nhits=Counter('h','h',['key'])\ndef record(event_id:str):\n    value=event_id\n    hits.labels(key=value).inc()",
        5,
        Bound::AtLeast,
        101,
    );
}
#[test]
fn no_labels_means_a_single_combination() {
    value(
        "app.rs",
        r#"fn record() { metrics::counter!("calls").increment(1); }"#,
        1,
        Bound::Exact,
        1,
    );
    value(
        "app.go",
        "package app\nimport p \"github.com/prometheus/client_golang/prometheus\"\nvar count=p.NewCounter(p.CounterOpts{Name:\"hits\"})\nfunc record(){count.Inc()}",
        4,
        Bound::Exact,
        1,
    );
    value(
        "app.py",
        "from prometheus_client import Counter\ncount=Counter('c','c')\ncount.inc()",
        3,
        Bound::Exact,
        1,
    );
    value(
        "app.ts",
        "import {Counter} from 'prom-client';\nconst count = new Counter({name:'c',help:'c'});\ncount.inc();",
        3,
        Bound::Exact,
        1,
    );
}
#[test]
fn returning_on_all_other_routes_bounds_the_remaining_labels() {
    value(
        "app.py",
        "from prometheus_client import Counter\ncounts=Counter('h','h',['route'])\ndef record(r):\n    if r.path != '/news' and r.path != '/shop': return\n    page = r.path\n    counts.labels(route=page).inc()",
        6,
        Bound::AtMost,
        2,
    );
}
#[test]
fn conditional_or_expired_checks_do_not_bound_a_path() {
    for guard in [
        "if debug:\n        if r.path != '/home': return",
        "if r.path != '/home': warn()",
        "if r.path != '/home': return\n    r.path = other.path",
    ] {
        value(
            "app.py",
            &format!(
                "from prometheus_client import Counter\ncounts=Counter('h','h',['route'])\ndef record(r):\n    {guard}\n    counts.labels(route=r.path).inc()"
            ),
            4 + u32::try_from(guard.lines().count()).unwrap(),
            Bound::AtLeast,
            101,
        );
    }
}

#[test]
fn label_objects_keep_their_contents() {
    value(
        "app.py",
        "from prometheus_client import Counter\nhits=Counter('h','h',['key'])\ndef record(record):\n    fields={'key':record.id}\n    hits.labels(**fields).inc()",
        5,
        Bound::AtLeast,
        101,
    );
    value(
        "app.ts",
        "import {Counter} from 'prom-client';\nconst hits=new Counter({name:'h', help:'h',labelNames:['kind']});\nfunction record(b:boolean){ const fields={kind:b}; hits.inc(fields, 1); }",
        3,
        Bound::Exact,
        2,
    );
    value(
        "app.go",
        "package app\nimport p \"github.com/prometheus/client_golang/prometheus\"\nvar hits=p.NewCounterVec(p.CounterOpts{Name:\"hits\"},[]string{\"page\"})\nfunc record(r *Request){ fields:=p.Labels{\"page\":r.URL.Path}; hits.With(fields).Inc() }",
        4,
        Bound::AtLeast,
        101,
    );
}
#[test]
fn literal_dictionary_expansion_checks_the_values() {
    value(
        "app.py",
        "from prometheus_client import Counter\nhits=Counter('h','h',['key'])\nhits.labels(**{'key':'guest'}).inc()",
        3,
        Bound::Exact,
        1,
    );
}
#[test]
fn rust_label_pairs_keep_fixed_and_changing_values_apart() {
    value(
        "app.rs",
        r#"fn record(user:User) {
        metrics::counter!("items", &[("key",user.id),("route","/item/{key}".to_owned())]).increment(1);
    }"#,
        2,
        Bound::AtLeast,
        101,
    );
    value(
        "app.rs",
        r#"enum Kind {New,Old}
    fn record(k: Kind) {
        let fields=[("kind",format!("{:?}",k)),("route","/item/{key}".to_owned())];
        metrics::counter!("items", &fields).increment(1);
    }"#,
        4,
        Bound::Exact,
        2,
    );
}
#[test]
fn a_converted_value_keeps_its_domain_when_copied() {
    value(
        "app.rs",
        r#"enum Hue {Red,Blue}
fn record(h: Hue) {
    let name = format!("{:?}",h);
    metrics::counter!("items", "shade" => name).increment(1);
}"#,
        4,
        Bound::Exact,
        2,
    );
}
#[test]
fn a_changed_map_does_not_keep_its_old_value() {
    let report = judged(
        ROW,
        &[(
            "app.py",
            "from prometheus_client import Counter\nhits=Counter('h','h',['key'])\nfields={'key':'fixed'}\nfields['key']=lookup()\nhits.labels(**fields).inc()",
        )],
        Some(&[]),
    );
    assert!(
        matches!(report.outcome, Outcome::Unknown { .. }),
        "{report:?}"
    );
}

#[test]
fn python_converts_literal_pairs_into_labels() {
    value(
        "app.py",
        "from prometheus_client import Counter\nhits=Counter('h','h',['key'])\nhits.labels(**dict([('key',account.id)])).inc()",
        3,
        Bound::AtLeast,
        101,
    );
}
#[test]
fn typescript_entries_preserve_a_product() {
    value(
        "app.ts",
        "import {Counter} from 'prom-client';\nconst hits=new Counter({name:'h', help:'h',labelNames:['dirty','valid']});\nfunction record(d:boolean,v:boolean){hits.inc(Object.fromEntries([['dirty',d],['valid',v]]),2);}",
        3,
        Bound::Exact,
        4,
    );
}
#[test]
fn a_computed_entries_list_remains_open() {
    let report = judged(
        ROW,
        &[(
            "app.ts",
            "import {Counter} from 'prom-client';\nconst hits=new Counter({name:'h', help:'h',labelNames:['key']});\nhits.inc(Object.fromEntries(rows),2);",
        )],
        Some(&[]),
    );
    assert!(
        matches!(report.outcome, Outcome::Unknown { .. }),
        "{report:?}"
    );
}
