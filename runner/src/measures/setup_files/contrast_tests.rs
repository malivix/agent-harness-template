//! Every decision uses the unrounded contrast of one opaque pair.
use crate::engine::answer::{Outcome, Reason};
use crate::measures::shape::tests::judged;
use crate::measures::{Crossing, Judged};

const ROW: &str = "contrast-ratio";
const CSS: &str = "ui.css";
const DECL: &str = "harness/declared.toml";
fn css(style: &str) -> Judged {
    judged(ROW, &[(CSS, style)], Some(&[]))
}

fn ratios(j: &Judged) -> Vec<f64> {
    let Outcome::Found { rows, open, .. } = &j.outcome else {
        panic!("{:?}", j.outcome)
    };
    assert!(open.is_empty(), "{open:?}");
    rows.iter()
        .map(|(hit, _)| hit.sides.head.amount.as_number().unwrap())
        .collect()
}

#[test]
fn neither_display_rounding_nor_channel_order_decides_the_limit() {
    for (fg, bg, expected, mark) in [
        ("#777", "#fff", 4.478_089_453_577_214, Crossing::Beyond),
        ("#fff", "#767676", 4.542_224_959_605_253, Crossing::Within),
        ("#468177", "#fff", 4.499_772_238_648_719, Crossing::Beyond),
        ("#000f", "#ffffffff", 21.0, Crossing::Within),
        ("rgb(0, 0, 0)", "white", 21.0, Crossing::Within),
    ] {
        let j = css(&format!("p {{ color: {fg}; background-color: {bg} }}"));
        let values = ratios(&j);
        assert_eq!(values.len(), 1);
        assert!((values[0] - expected).abs() < 1e-10, "{fg} {values:?}");
        assert_eq!(j.crossings, [mark]);
    }
}

#[test]
fn a_large_heading_and_ordinary_text_have_distinct_limits() {
    let j = css(
        "h1 {color:#777; background:white; font-size:24px}\np {color:#777; background:white}\nbutton:disabled {color:white; background:white}",
    );
    assert_eq!(ratios(&j).len(), 2);
    assert_eq!(j.crossings, [Crossing::Within, Crossing::Beyond]);
}

#[test]
fn a_cycle_or_unresolved_background_has_no_contrast() {
    for style in [
        "p {color:#111}",
        "p {color:inherit; background:white}",
        "p {color:#1235; background:white}",
        "p {color:#123; background:white; background-image:url(a.png)}",
        ":root {--a:var(--b);--b:var(--a)} p {color:var(--a);background:white}",
    ] {
        let j = css(style);
        assert!(
            matches!(&j.outcome,Outcome::Unknown{why,..} if why.contains(&Reason::UnknownForm)),
            "{style} {:?}",
            j.outcome
        );
    }
}

#[test]
fn aliases_resolve_separately_in_each_theme() {
    let j = css(
        ":root {--ink:#000; --paper:#fff; --text:var(--ink)}\n@media (prefers-color-scheme: dark) { :root {--ink:#777} }\np {color:var(--text);background:var(--paper)}",
    );
    let mut values = ratios(&j);
    values.sort_by(f64::total_cmp);
    assert_eq!(values.len(), 2);
    assert!((values[0] - 4.478_089_453_577_214).abs() < 1e-10);
    assert!((values[1] - 21.).abs() < 1e-10);
}

#[test]
fn a_json_pair_can_request_enhanced_contrast() {
    let cfg = "[[contrast]]\nname='body'\nfile='theme.json'\nforeground='day.ink'\nbackground='day.paper'\naaa=true\n";
    let json = r##"{"day":{"ink":"#767676","paper":"#fff"}}"##;
    let j = judged(ROW, &[(DECL, cfg), ("theme.json", json)], Some(&[]));
    assert_eq!(ratios(&j).len(), 1);
    assert_eq!(j.crossings, [Crossing::Beyond]);
}

#[test]
fn changing_only_a_declaration_can_select_an_existing_pair() {
    let cfg = "[[contrast]]\nname='heading'\nfile='ui.css'\nforeground='--ink'\nbackground='--paper'\nlarge=true\n";
    let tokens = ":root {--ink:#777; --paper:#fff}";
    let j = judged(ROW, &[(DECL, cfg), (CSS, tokens)], Some(&[(CSS, tokens)]));
    assert_eq!(ratios(&j).len(), 1);
    assert_eq!(j.crossings, [Crossing::Within]);
}

#[test]
fn unchanged_colors_are_outside_the_change() {
    let file = (CSS, "p {color:white; background:white}");
    let j = judged(ROW, &[file, ("notes.md", "text")], Some(&[file]));
    assert!(
        matches!(j.outcome, Outcome::NotHere | Outcome::Unchanged { .. }),
        "{:?}",
        j.outcome
    );
}

#[test]
fn fully_opaque_alpha_is_a_color_but_partial_alpha_needs_the_background() {
    for fg in ["rgba(0,0,0,1.0)", "rgb(0 0 0 / 100%)", "rgba(0 0 0 / 1)"] {
        let j = css(&format!("p {{ color: {fg}; background: #fff }}"));
        assert!((ratios(&j)[0] - 21.).abs() < 1e-10);
    }
    for fg in ["rgba(0,0,0,0.999)", "rgb(0 0 0 / 99%)", "rgb(0,0,0,1,1)"] {
        let j = css(&format!("p {{ color: {fg}; background: #fff }}"));
        assert!(
            matches!(j.outcome, Outcome::Unknown { .. }),
            "{fg} {:?}",
            j.outcome
        );
    }
}

#[test]
fn plain_breaks_have_a_color_ratio_but_no_text_to_read() {
    for selector in ["hr", "br", "wbr", "hr, BR, wbr"] {
        let j = css(&format!("{selector} {{color:#ccc;background:#ccc}}"));
        assert_eq!(ratios(&j), [1.]);
        assert_eq!(j.crossings, [Crossing::NoMark], "{selector}");
        assert!(matches!(
            &j.outcome,
            Outcome::Found { rows, .. }
                if rows[0].0.text == "Contrast 1 to 1 on a separator or line break."
        ));
    }
}

#[test]
fn similar_names_and_selectors_that_can_show_text_still_count() {
    for selector in [".hr", "hr, p", "hr::after", "br span", "wbr-label"] {
        let j = css(&format!("{selector} {{color:#ccc;background:#ccc}}"));
        assert_eq!(j.crossings, [Crossing::Beyond], "{selector}");
    }
}

#[test]
fn an_explicit_project_limit_still_applies() {
    use crate::config::measures::{MeasureSettings, RowSetting};
    use crate::measures::Catalog;
    use crate::parsers::facts::{Beside, Case};
    let catalog = Catalog::load().unwrap();
    let mut limit = catalog.find(ROW).unwrap().text.limit.clone();
    limit.under = Some(7.);
    let mut settings = MeasureSettings::default();
    settings.rows.insert(
        ROW.to_owned(),
        RowSetting {
            limit: Some(limit),
            ..RowSetting::default()
        },
    );
    let own = catalog.of_project(&settings, &[]);
    for selector in ["p", "hr"] {
        let style = format!("{selector} {{color:#767676;background:white}}");
        let case = Case {
            files: [(CSS.to_owned(), style)].into(),
            base: Some(std::collections::BTreeMap::new()),
            ..Case::default()
        };
        let result = case
            .judge(own.find(ROW).unwrap(), &super::UNIT, Beside::NOTHING)
            .unwrap();
        assert_eq!(result.crossings, [Crossing::Beyond], "{selector}");
    }
}

#[test]
fn color_does_not_remove_a_background_image() {
    let j = css("p{color:black;background:url(a.png);background-color:white}");
    assert!(
        matches!(j.outcome, Outcome::Unknown { .. }),
        "{:?}",
        j.outcome
    );
}

#[test]
fn ordinary_text_cannot_replace_an_important_declaration() {
    let j = css("p{color:white!important;color:black;background:white}");
    assert_eq!(j.crossings, [Crossing::Beyond]);
}

#[test]
fn root_pairs_honor_the_active_theme() {
    let j = css(
        ":root{--ink:black;color:var(--ink);background:white}\n@media (prefers-color-scheme: dark) { :root{ --ink:white } }",
    );
    let values = ratios(&j);
    assert_eq!(values.len(), 2);
    assert!(values.iter().any(|v| (*v - 1.).abs() < 1e-10), "{values:?}");
}

#[test]
fn an_unknown_color_cannot_erase_an_independent_pair_on_the_same_line() {
    let j = css("p{color:#777;background:#fff}a{color:inherit;background:white}");
    assert!(
        matches!(&j.outcome,Outcome::Found{open,rows,..} if open.len()==1 && rows.len()==1),
        "{:?}",
        j.outcome
    );
    assert_eq!(j.crossings, [Crossing::Beyond]);
}

#[test]
fn minified_dark_mode_still_counts() {
    let j = css(
        ":root{--ink:black}@media(prefers-color-scheme:dark){:root{--ink:white}}p{color:var(--ink);background:white}",
    );
    assert_eq!(ratios(&j).len(), 2);
    assert!(j.crossings.contains(&Crossing::Beyond));
}

#[test]
fn distinct_criteria_from_merge_bases_can_coexist() {
    use crate::config::declared::{Contrast, Declared};
    let side = |level: &str| {
        toml::from_str::<Declared>(&format!("[[contrast]]\nname='label'\nfile='style.css'\nforeground='--ink'\nbackground='--paper'\naaa={level}")).unwrap()
    };
    let both = Declared::default().beside(&[side("false"), side("true")]);
    assert_eq!(both.contrast.len(), 2);
    assert!(Contrast::valid(&both.contrast));
}

#[test]
fn a_color_prefix_or_variable_cannot_hide_a_background_layer() {
    for bg in ["rgb(0,0,0) url(a.png)", "var(--texture)"] {
        let j = css(&format!(
            "p{{--texture:url(a.png);color:black;background:{bg};background-color:white}}"
        ));
        assert!(
            matches!(j.outcome, Outcome::Unknown { .. }),
            "{bg} {:?}",
            j.outcome
        );
    }
    let j = css("p{color:black;background:rgb(0,0,0);background-color:white}");
    assert_eq!(j.crossings, [Crossing::Within]);
}
