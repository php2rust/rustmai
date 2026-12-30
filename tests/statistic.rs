//! The months and the days of a statistic (`src/reporting/statistic.rs`),
//! with answers that Kimai gave (`tests/recorded/record_statistic.php`).

use std::sync::LazyLock;

use kimai_rs::reporting::statistic::{Statistic, Unit};
use php2rs_compatibility_tools::date::{DateTimeImmutable, DateTimeZone};
use php2rs_compatibility_tools::value::Value;
use rstest::rstest;
use serde_json::Value as Json;

static PERIODS: LazyLock<Json> =
    LazyLock::new(|| serde_json::from_str(include_str!("recorded/statistic.json")).unwrap());

fn date(text: &Json, zone: &Json) -> DateTimeImmutable {
    let zone = DateTimeZone::new(zone.as_str().unwrap()).unwrap();
    DateTimeImmutable::new(text.as_str().unwrap(), Some(&zone)).unwrap()
}

/// The dates of a recorded period.
fn dates(name: &str, unit: Unit) -> Vec<String> {
    let period = &PERIODS[name]["period"];
    let (begin, end) = (date(&period[0], &period[1]), date(&period[2], &period[3]));
    let statistic = Statistic::new(unit, &begin, &end, Value::Null).unwrap();
    let dates = statistic.dates.iter();
    dates
        .map(|date| date.date.format("Y-m-d\\TH:i:sP"))
        .collect()
}

#[rstest]
#[case::one_year("one_year")]
#[case::from_a_day_in_a_month("from_a_day_in_a_month")]
#[case::begin_in_the_east("begin_in_the_east")]
#[case::begin_in_the_west("begin_in_the_west")]
#[case::end_before_begin("end_before_begin")]
fn months(#[case] name: &str) {
    assert_eq!(
        PERIODS[name]["months"],
        Json::from(dates(name, Unit::Month))
    );
}

#[rstest]
#[case::one_year("one_year")]
#[case::from_a_day_in_a_month("from_a_day_in_a_month")]
#[case::begin_in_the_east("begin_in_the_east")]
#[case::begin_in_the_west("begin_in_the_west")]
#[case::end_before_begin("end_before_begin")]
fn last_day(#[case] name: &str) {
    let days = dates(name, Unit::Day);
    let last = days.last().cloned().map_or_else(Vec::new, |day| vec![day]);
    assert_eq!(PERIODS[name]["last_day"], Json::from(last));
}
