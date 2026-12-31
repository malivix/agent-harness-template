use super::{Choice::*, History, Reason, Release};

fn stable(version: &str, date: &str) -> Release {
    Release {
        version: version.into(),
        date: date.into(),
        stable: true,
        withdrawn: false,
    }
}

#[test]
fn the_latest_publication_and_the_week_old_one_can_differ() {
    let releases = [
        stable("1.0", "2026-06-24"),
        stable("2.0", "2026-12-22"),
        stable("10.0", "2026-12-23"),
        stable("1.1", "2026-06-25"),
        Release {
            withdrawn: true,
            ..stable("11.0", "2026-12-24")
        },
        Release {
            stable: false,
            ..stable("12.0-rc", "2026-12-25")
        },
    ];
    let history = History::read(&releases, "2026-12-30").unwrap();
    assert_eq!(history.lag("1.0", Latest), Ok(182));
    assert_eq!(history.lag("1.0", OlderThanAWeek), Ok(181));
    assert_eq!(history.lag("1.1", OlderThanAWeek), Ok(180));
    assert_eq!(history.lag("10.0", OlderThanAWeek), Ok(-1));
    assert_eq!(history.lag("11.0", Latest), Ok(-1));
    assert_eq!(history.lag("12.0-rc", Latest), Ok(-2));
    assert_eq!(history.lag("missing", Latest), Err(Reason::ItemLeftOut));
}

#[test]
fn no_new_release_means_zero_but_no_eligible_target_is_unknown() {
    let releases = [stable("1", "2024-02-29")];
    let history = History::read(&releases, "2026-12-30").unwrap();
    assert_eq!(history.lag("1", OlderThanAWeek), Ok(0));
    let young = History::read(&releases, "2024-03-07").unwrap();
    assert_eq!(young.lag("1", OlderThanAWeek), Err(Reason::NothingShown));
    assert_eq!(young.lag("1", Latest), Ok(0));
    let none = [Release {
        withdrawn: true,
        ..stable("1", "2023-02-28")
    }];
    let withdrawn = History::read(&none, "2024-03-07").unwrap();
    assert_eq!(withdrawn.lag("1", Latest), Err(Reason::NothingShown));
}

#[test]
fn exact_dates_ignore_order_and_version_sorting() {
    let releases = [
        stable("1", "2024-03-01"),
        stable("10", "2024-02-28"),
        stable("2", "2024-03-01"),
    ];
    let history = History::read(&releases, "2024-03-09").unwrap();
    assert_eq!(history.lag("10", OlderThanAWeek), Ok(2));
    assert_eq!(history.lag("1", Latest), Ok(0));
    assert_eq!(history.lag("2", Latest), Ok(0));
}

#[test]
fn reject_invalid_timelines_before_using_any_of_their_dates() {
    let day = "2024-03-01";
    let good = || stable("1", day);
    for invalid in [
        "",
        "2023-02-29",
        "2024-02-31",
        "2024-2-29",
        "2024-03-01T00:00:00Z",
        "2024-03-02",
        "2024-03-01 ",
    ] {
        assert_eq!(
            History::read(&[good(), stable("2", invalid)], day).unwrap_err(),
            Reason::UnknownForm,
            "{invalid}"
        );
    }
    for bad in [
        vec![good(), good()],
        vec![good(), stable("1", "2024-02-29")],
        vec![stable("", day)],
        vec![stable("1\n2", day)],
    ] {
        History::read(&bad, day).unwrap_err();
    }
    History::read(&[], day).unwrap_err();
    History::read(&[good()], "2024-03-32").unwrap_err();
}
