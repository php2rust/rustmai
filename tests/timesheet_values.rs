//! Durations, amounts and rounded times of a record, with answers that Kimai
//! gave (`tests/recorded/record_timesheet.php`).

use std::sync::LazyLock;

use kimai_rs::configuration::SystemConfiguration;
use kimai_rs::doctrine::Database;
use kimai_rs::doctrine::mapping::USER;
use kimai_rs::timesheet::duration;
use kimai_rs::timesheet::money::RateCalculator;
use kimai_rs::timesheet::record::Timesheet;
use kimai_rs::timesheet::rounding::Rounding;
use php2rs_compatibility_tools::date::{DateTimeImmutable, DateTimeZone};
use php2rs_compatibility_tools::value::{PhpArray, Value};
use php2rs_doctrine_orm::object::construct;
use rstest::rstest;
use serde_json::{Value as Json, json};

use crate::DATABASE_URL;

static TIMESHEET: LazyLock<Json> =
    LazyLock::new(|| serde_json::from_str(include_str!("recorded/timesheet.json")).unwrap());

/// Gives each recorded entry to `answer`, which makes the same entry again.
#[track_caller]
fn assert_recorded(name: &str, answer: impl Fn(&Json) -> Json) {
    let recorded = TIMESHEET[name].as_array().unwrap();
    let actual: Vec<Json> = recorded.iter().map(answer).collect();
    assert_eq!(*recorded, actual);
}

#[test]
fn durations_that_a_user_enters() {
    assert_recorded("parsed", |entry| {
        json!([entry[0], duration::parse(entry[0].as_str().unwrap())])
    });
}

#[test]
fn durations_as_text() {
    assert_recorded("formatted", |entry| {
        json!([entry[0], duration::format(entry[0].as_i64().unwrap())])
    });
}

#[rstest]
#[case::classic(RateCalculator::Classic, 3)]
#[case::decimal(RateCalculator::Decimal, 4)]
fn amounts_for_some_time(#[case] calculator: RateCalculator, #[case] index: usize) {
    let entries = TIMESHEET["rates"].as_array().unwrap().iter();
    let (recorded, actual): (Vec<_>, Vec<_>) = entries
        .map(|entry| {
            let (rate, seconds) = (entry[0].as_f64().unwrap(), entry[1].as_i64().unwrap());
            let amount = calculator.rate(rate, seconds, entry[2].as_str());
            (entry[index].as_f64().unwrap(), amount.unwrap())
        })
        .unzip();
    assert_eq!(recorded, actual);
}

/// The begin, the end and the duration after `applyRoundings()`.
fn rounded(settings: &Json, times: &Json) -> Json {
    let settings = settings.as_object().unwrap().iter();
    let settings: PhpArray = settings
        .map(|(name, value)| (name.as_str(), Value::from(value.as_str().unwrap())))
        .collect();
    let rounding = Rounding::new(&SystemConfiguration::new(&settings).unwrap());
    let zone = DateTimeZone::new("Asia/Kathmandu").unwrap();
    let time = |index: usize| {
        let text = times[index].as_str().unwrap();
        DateTimeImmutable::new(text, Some(&zone)).unwrap()
    };
    let record = Timesheet::new(&construct(USER, &[]).unwrap()).unwrap();
    record.set_begin(&time(0)).unwrap();
    record.set_end(Some(&time(1))).unwrap();
    rounding.apply(&record).unwrap();
    json!([
        record.begin().unwrap().unwrap().format("c"),
        record.end().unwrap().unwrap().format("c"),
        record.duration().unwrap(),
    ])
}

/// The entry with another result.
fn with_result(entry: &Json, result: Json) -> Json {
    let mut entry = entry.clone();
    entry["result"] = result;
    entry
}

#[rstest]
fn times_of_a_record(#[values("default", "ceil", "floor", "closest")] mode: &str) {
    // The connection declares the entities.
    let _database = Database::new(DATABASE_URL).unwrap();
    let entries = TIMESHEET["rounded"].as_array().unwrap().iter();
    let (recorded, actual): (Vec<_>, Vec<_>) = entries
        .filter(|entry| entry["settings"]["timesheet.rounding.default.mode"] == mode)
        .map(|entry| {
            (
                entry,
                with_result(entry, rounded(&entry["settings"], &entry["times"])),
            )
        })
        .unzip();
    assert_eq!(recorded, actual.iter().collect::<Vec<_>>());
}
