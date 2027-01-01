//! Dates, amounts, links to pages and locked periods, with answers that Kimai
//! gave (`tests/recorded/record_formats.php`).

use std::convert::Infallible;
use std::sync::LazyLock;

use kimai_rs::configuration::SystemConfiguration;
use kimai_rs::date_time_factory::DateTimeFactory;
use kimai_rs::export::format::hours;
use kimai_rs::lockdown::Lockdown;
use kimai_rs::pagination::Pagination;
use kimai_rs::timesheet::seconds_of;
use kimai_rs::{format, number_generator};
use php2rs_compatibility_tools::date::{DateTimeImmutable, DateTimeZone};
use php2rs_compatibility_tools::value::{PhpArray, Value};
use rstest::rstest;
use serde_json::{Map, Value as Json, json};

static FORMATS: LazyLock<Json> =
    LazyLock::new(|| serde_json::from_str(include_str!("recorded/formats.json")).unwrap());

/// The locales whose numbers changed between ICU 76.1, which the recording has,
/// and ICU 78.3, whose data the port has.
const CHANGED_AMOUNTS: [&str; 26] = [
    "de_CH", "de_LI", "en_CH", "en_CZ", "en_EE", "en_ES", "en_FR", "en_GE", "en_GS", "en_HU",
    "en_ID", "en_IT", "en_LT", "en_LV", "en_NO", "en_PK", "en_PL", "en_PT", "en_RO", "en_SK",
    "en_UA", "eo", "es_CO", "fr_CH", "hu_HU", "it_CH",
];

/// The locales whose short names of the days changed between these versions.
const CHANGED_DAYS: [&str; 2] = ["vi", "vi_VN"];

fn date(text: &str, zone: &str) -> DateTimeImmutable {
    let zone = DateTimeZone::new(zone).unwrap();
    DateTimeImmutable::new(text, Some(&zone)).unwrap()
}

/// Compares what Kimai gave for all locales but the `changed` ones.
#[track_caller]
fn assert_locales(name: &str, changed: &[&str], actual: impl Fn(&str) -> Json) {
    let mut recorded = FORMATS[name].as_object().unwrap().clone();
    recorded.retain(|locale, _| !changed.contains(&locale.as_str()));
    let actual: Map<String, Json> = recorded
        .keys()
        .map(|locale| (locale.clone(), actual(locale)))
        .collect();
    assert_eq!(recorded, actual);
}

#[test]
fn dates() {
    let date = date("2026-03-05 17:04:09", "UTC");
    assert_locales("dates", &CHANGED_DAYS, |locale| {
        json!([
            format::date_short(locale, "UTC", &date).unwrap(),
            format::month(locale, &date).unwrap(),
            format::month_and_year(locale, &date).unwrap(),
            format::short_day(locale, &date).unwrap(),
        ])
    });
}

#[test]
fn decimal_durations() {
    assert_locales("decimal_durations", &CHANGED_AMOUNTS, |locale| {
        json!(
            [5000, 123_456_789, 0].map(|seconds| format::decimal(locale, hours(seconds)).unwrap())
        )
    });
}

#[test]
fn amounts() {
    let amounts = [
        (1_234_567.895, Some("EUR")),
        (-0.5, Some("JPY")),
        (12.0, None),
    ];
    assert_locales("money", &CHANGED_AMOUNTS, |locale| {
        let texts = amounts.map(|(amount, currency)| {
            [true, false]
                .map(|with_symbol| format::money(locale, amount, currency, with_symbol).unwrap())
        });
        json!(texts)
    });
}

#[rstest]
fn weeks(
    #[values("monday", "sunday")] first_day: &str,
    #[values(
        "2025-12-28",
        "2025-12-31",
        "2026-01-01",
        "2026-03-28",
        "2026-03-29",
        "2026-03-30"
    )]
    day: &str,
) {
    let moment = date(&format!("{day} 13:14:15"), "Europe/Berlin");
    let factory = DateTimeFactory::new(moment.clone(), first_day == "sunday");
    let week = [
        factory.start_of_week(&moment).unwrap().format("c"),
        factory.end_of_week(&moment).unwrap().format("c"),
    ];
    assert_eq!(FORMATS["weeks"][first_day][day], json!(week));
}

/// The answers of `createDateTime($text)->format('T')` of Kimai.
#[rstest]
#[case::military("x", "X")]
#[case::military_after_time("10:00 a", "A")]
#[case::abbreviation("now EST", "EST")]
#[case::none("10:00", "CET")]
#[case::date("2026-01-01", "CET")]
fn zone_of_a_text(#[case] text: &str, #[case] zone: &str) {
    let now = date("2026-03-05 13:14:15", "Europe/Berlin");
    let moment = DateTimeFactory::new(now, false).date(text).unwrap();
    assert_eq!(moment.format("T"), zone);
}

#[rstest]
#[case::empty(0, 50, 1)]
#[case::one_full_page(50, 50, 1)]
#[case::last_with_one_record(51, 50, 2)]
#[case::after_the_last(51, 50, 9)]
#[case::first_of_many(100, 10, 1)]
#[case::middle(100, 10, 5)]
#[case::last_of_many(100, 10, 10)]
#[case::dots_on_both_sides(200, 10, 6)]
#[case::one_page_before_the_last_two(200, 10, 16)]
#[case::dots_at_the_end(200, 10, 15)]
fn page_links(#[case] total: i64, #[case] size: i64, #[case] page: i64) {
    let pages = Pagination::new(total, size, page);
    let html = pages.render("pagination m-0", |page| {
        Ok::<_, Infallible>(format!("/list?page={page}&x"))
    });
    let actual = json!({
        "html": html.unwrap(),
        "first": pages.first_record(),
        "last": pages.last_record(),
    });
    assert_eq!(FORMATS["pages"][format!("{total}/{size}/{page}")], actual);
}

#[rstest]
fn locked_period(
    #[values(
        "none",
        "no_end",
        "month",
        "grace",
        "zone",
        "list",
        "reversed",
        "invalid",
        "invalid_grace"
    )]
    name: &str,
) {
    let periods = FORMATS["lockdown"].as_array().unwrap();
    let period = periods.iter().find(|period| period["name"] == name);
    let period = period.unwrap();
    let settings = period["settings"].as_object().unwrap().iter();
    let settings: PhpArray = settings
        .map(|(name, value)| (name.as_str(), Value::from(value.as_str().unwrap())))
        .collect();
    let lockdown = Lockdown::new(&SystemConfiguration::new(&settings).unwrap());

    let recorded = &period["answers"];
    let answers = recorded.as_array().unwrap().iter().map(|answer| {
        let [begin, now] = [0, 1].map(|index| date(answer[index].as_str().unwrap(), "Asia/Tokyo"));
        let [regular, ignores_grace] = [false, true].map(|ignores_grace| {
            !lockdown.is_active() || lockdown.is_editable(&begin, &now, ignores_grace)
        });
        json!([answer[0], answer[1], regular, ignores_grace])
    });
    assert_eq!(*recorded, answers.collect::<Json>());
}

/// The first line of a comment, in full and cut to a short text.
#[test]
fn first_line_of_a_comment() {
    let recorded = &FORMATS["comments"];
    let actual = recorded.as_array().unwrap().iter().map(|row| {
        let text = row[0].as_str().unwrap();
        let line = |is_full| {
            let line = format::first_line(text.as_bytes(), is_full);
            String::from_utf8(line).unwrap()
        };
        json!([text, line(true), line(false)])
    });
    assert_eq!(*recorded, actual.collect::<Json>());
}

/// A comment as HTML, in full and cut to a short text.
#[test]
fn html_of_a_comment() {
    let recorded = &FORMATS["html_comments"];
    let actual = recorded.as_array().unwrap().iter().map(|row| {
        let text = row[0].as_str().unwrap();
        let html = |is_full| {
            let html = format::comment(text.as_bytes(), is_full);
            String::from_utf8(html).unwrap()
        };
        json!([text, html(true), html(false)])
    });
    assert_eq!(*recorded, actual.collect::<Json>());
}

/// The number of a format, or the message of the error.
#[test]
fn numbers_with_a_format() {
    let recorded = &FORMATS["numbers"];
    let actual = recorded.as_array().unwrap().iter().map(|row| {
        let format = row[0].as_str().unwrap();
        let number = number_generator::generate(format, 0, |name, increase| {
            Ok((name != "unknown").then(|| format!("{name}:{increase}")))
        });
        match number {
            Ok(number) => json!([format, number, null]),
            Err(error) => json!([format, null, error.message.to_string_lossy()]),
        }
    });
    assert_eq!(*recorded, actual.collect::<Json>());
}

/// The names and the values of the colors in a setting.
#[test]
fn colors_of_the_theme() {
    let recorded = &FORMATS["colors"];
    let actual = recorded.as_array().unwrap().iter().map(|row| {
        let setting = row[0].as_str().unwrap();
        let settings = [("theme.color_choices", Value::from(setting))];
        let settings: PhpArray = settings.into_iter().collect();
        let configuration = SystemConfiguration::new(&settings).unwrap();
        json!([setting, configuration.theme_colors()])
    });
    assert_eq!(*recorded, actual.collect::<Json>());
}

/// `new DateTime($text, new DateTimeZone('Europe/Berlin'))`: a date without a
/// time is its begin, and the zone of the text counts.
#[rstest]
#[case::date("2026-03-05", "2026-03-05 00:00:00 Europe/Berlin")]
#[case::date_and_time("2026-03-05 08:30", "2026-03-05 08:30:00 Europe/Berlin")]
#[case::zone("2026-03-05T08:30:00+09:00", "2026-03-05 08:30:00 +09:00")]
#[case::words("5 march 2026", "2026-03-05 00:00:00 Europe/Berlin")]
#[case::next_day("2026-03-05 +1 day", "2026-03-06 00:00:00 Europe/Berlin")]
#[case::from_now("+1 day", "2026-07-02 15:11:04 Europe/Berlin")]
fn dates_of_texts(#[case] text: &str, #[case] expected: &str) {
    let now = date("2026-07-01 15:11:04", "Europe/Berlin");
    let date = DateTimeFactory::new(now, false).date(text).unwrap();
    assert_eq!(date.format("Y-m-d H:i:s e"), expected);
}

/// A parameter of the type `int|string|null` without strict types.
#[rstest]
#[case::whole_number(Value::Float(3600.0), 3600)]
#[case::fraction(Value::Float(-3600.5), -3600)]
#[case::bool(Value::Bool(true), 1)]
#[case::text(Value::from("90.7"), 90)]
fn seconds_of_values(#[case] value: Value, #[case] expected: i64) {
    assert_eq!(seconds_of(&value).unwrap(), expected);
}

/// `Extensions::multilineIndent()` gave these texts.
#[rstest]
#[case::empty("", "")]
#[case::one_line("a", "> a")]
#[case::lines("a\nb\r\nc", "> a\n> b\n> c")]
#[case::empty_lines("a\n\nb\n", "> a\n> \n> b\n> ")]
#[case::old_line_end("a\rb\r", "> a\rb\r")]
fn indents_lines(#[case] text: &str, #[case] expected: &str) {
    assert_eq!(kimai_rs::twig::formats::indented(text, "> "), expected);
}
