//! `Holiday/*.php`: the public holidays that a user has off.
//!
//! PHP asks the library Yasumi for them. This port has the holidays of Yasumi
//! as data (`holidays.json`, which `scripts/holidays.py` writes). Yasumi has
//! the MIT licence, Copyright (c) 2015 - 2026 `AzuyaLabs`.

use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fmt::{self, Formatter};
use std::marker::PhantomData;
use std::sync::{Arc, LazyLock};

use kimai_rs::configuration::SystemConfiguration;
use kimai_rs::date_time_factory::{modify, utc_date};
use kimai_rs::doctrine::entity::text;
use kimai_rs::user::User;
use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::value::string::strnatcasecmp;
use php2rs_compatibility_tools::value::{PhpArray, PhpObject, Thrown, Value};
use serde::de::{MapAccess, Visitor};
use serde::{Deserialize, Deserializer};
use symfony_intl::countries::Countries;

use crate::entity::{DAY, trim};

/// `HolidayCalendars::SETTING_CALENDAR`.
pub(crate) const SETTING_CALENDAR: &str = "planner.holiday_calendar";
/// `HolidayCalendars::SETTING_OBSERVANCES`.
pub(crate) const SETTING_OBSERVANCES: &str = "planner.holiday_observances";
/// `HolidayCalendars::PREFERENCE`.
pub(crate) const PREFERENCE: &str = "planner_holiday_calendar";
/// `HolidayCalendars::NONE`: the user has no public holidays.
pub(crate) const NONE: &str = "none";

/// `Holiday::TYPE_OBSERVANCE`.
const OBSERVANCE: &str = "observance";
/// `HolidayCalendars::DAY_OFF_TYPES`.
const DAY_OFF_TYPES: [&str; 2] = ["official", "bank"];
/// `Holiday::DEFAULT_LOCALE`.
const DEFAULT_LOCALE: &str = "en_US";

/// Reads the members of a JSON object in their order.
fn ordered<'de, D: Deserializer<'de>, T: Deserialize<'de>>(
    deserializer: D,
) -> Result<Vec<(String, T)>, D::Error> {
    struct Members<T>(PhantomData<T>);

    impl<'de, T: Deserialize<'de>> Visitor<'de> for Members<T> {
        type Value = Vec<(String, T)>;

        fn expecting(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
            formatter.write_str("an object")
        }

        fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
            let mut members = Vec::new();
            while let Some(member) = map.next_entry()? {
                members.push(member);
            }
            Ok(members)
        }
    }

    deserializer.deserialize_map(Members(PhantomData))
}

/// The names of a holiday by the locale, in the order of Yasumi.
#[derive(Default, Deserialize)]
#[serde(transparent)]
struct Names(#[serde(deserialize_with = "ordered")] Vec<(String, String)>);

/// A holiday of a calendar in all its years.
#[derive(Deserialize)]
struct Entry {
    key: String,
    name: usize,
    kind: String,
    /// The name of the holiday that this one replaces.
    substituted: Option<usize>,
    /// The years of each rule.
    #[serde(deserialize_with = "ordered")]
    rules: Vec<(String, String)>,
}

#[derive(Deserialize)]
struct Calendar {
    /// The name of the class, such as `Austria/Vienna`.
    provider: String,
    holidays: Vec<Entry>,
}

/// The content of `holidays.json`.
#[derive(Deserialize)]
struct Data {
    first_year: i64,
    last_year: i64,
    locales: BTreeSet<String>,
    /// The pattern for the name of a holiday that replaces another one.
    substitutes: HashMap<String, String>,
    names: Vec<Names>,
    #[serde(deserialize_with = "ordered")]
    calendars: Vec<(String, Calendar)>,
}

static DATA: LazyLock<Result<Data, String>> = LazyLock::new(|| {
    serde_json::from_str(include_str!("holidays.json")).map_err(|error| error.to_string())
});

/// An error in the data of this plugin.
fn exception(message: &str) -> Thrown {
    Thrown::new("RuntimeException", message, 0)
}

fn data() -> Result<&'static Data, Thrown> {
    DATA.as_ref().map_err(|message| exception(message))
}

fn calendar(code: &str) -> Result<Option<&'static Calendar>, Thrown> {
    let mut calendars = data()?.calendars.iter();
    let found = calendars.find(|(known, _)| known == code);
    Ok(found.map(|(_, calendar)| calendar))
}

/// A holiday in one year.
struct Holiday {
    key: &'static str,
    name: String,
    kind: &'static str,
    /// The day as `Y-m-d`.
    date: String,
}

/// If the year is in a text such as `1970-1980,1985`.
fn has_year(years: &str, year: i64) -> bool {
    years.split(',').any(|part| {
        let (first, last) = part.split_once('-').unwrap_or((part, part));
        let number = |text: &str| text.parse::<i64>().ok();
        number(first).is_some_and(|first| first <= year)
            && number(last).is_some_and(|last| year <= last)
    })
}

/// The Sunday of Easter in the calendar of the West.
fn easter(year: i64) -> String {
    let (golden, century, rest) = (year % 19, year / 100, year % 100);
    let moon = (19 * golden + century - century / 4 - (8 * century + 13) / 25 + 15) % 30;
    let sunday = (32 + 2 * (century % 4) + 2 * (rest / 4) - moon - rest % 4) % 7;
    let correction = (golden + 11 * moon + 22 * sunday) / 451;
    let sum = moon + sunday - 7 * correction + 114;
    format!("{year}-{:02}-{:02}", sum / 31, sum % 31 + 1)
}

/// The day that a rule gives in a year. A rule is a day (`12-25`), the days
/// after Easter (`e-47`), the day of a week in a month (`9.3.2` is the third
/// Tuesday of September, `5.l.1` the last Monday of May) or a whole date.
fn day(rule: &str, year: i64) -> Result<String, Thrown> {
    let moved = |date: &str, by: &str| -> Result<String, Thrown> {
        Ok(modify(&utc_date(date)?, by)?.format(DAY))
    };
    if let Some(days) = rule.strip_prefix('e') {
        return moved(&easter(year), &format!("{days} days"));
    }
    let parts: Vec<_> = rule.split('.').collect();
    let [month, place, weekday] = *parts else {
        let is_whole = rule.len() > "12-25".len();
        return Ok(if is_whole {
            rule.to_owned()
        } else {
            format!("{year}-{rule}")
        });
    };
    let number = |text: &str| {
        let number = text.parse::<i64>();
        number.map_err(|_| exception(&format!("the rule {rule} is not known")))
    };
    let (month, weekday) = (number(month)?, number(weekday)?);
    let first = utc_date(&format!("{year}-{month:02}-01"))?;
    let (from, step) = if place == "l" {
        (modify(&first, "last day of this month")?, 0)
    } else {
        (first, 7 * (number(place)? - 1))
    };
    let known = number(&from.format("N"))?;
    let days = if place == "l" {
        -(known - weekday).rem_euclid(7)
    } else {
        (weekday - known).rem_euclid(7) + step
    };
    Ok(modify(&from, &format!("{days} days"))?.format(DAY))
}

/// `getLocales(null)`: the locale, the ones above it and the default ones.
fn locales_of(locale: &str) -> Vec<&str> {
    let mut locales = vec![locale];
    while let Some((parent, _)) = locales.last().and_then(|known| known.rsplit_once('_')) {
        locales.push(parent);
    }
    locales.extend([DEFAULT_LOCALE, "en"]);
    locales
}

/// The name in the first of these locales that has one.
fn name_in<'a>(names: &'a Names, locales: &[&str]) -> Option<&'a str> {
    locales.iter().find_map(|locale| {
        let found = names.0.iter().find(|(known, _)| known == locale);
        found.map(|(_, name)| name.as_str())
    })
}

/// `HolidayCalendars::getHolidayName($holiday)`.
fn name_of(data: &Data, entry: &Entry, locale: &str) -> String {
    let empty = Names::default();
    let names_at = |index: usize| data.names.get(index).unwrap_or(&empty);
    let locales = locales_of(locale);
    let names = names_at(entry.name);
    if let Some(name) = name_in(names, &locales) {
        return name.to_owned();
    }
    if let Some(replaced) = entry.substituted {
        let pattern = locales
            .iter()
            .find_map(|locale| data.substitutes.get(*locale));
        if let Some(pattern) = pattern {
            let key = entry.key.split_once(':').map_or("", |(_, key)| key);
            let name = name_in(names_at(replaced), &locales).unwrap_or(key);
            return pattern.replace("{0}", name);
        }
    }
    let first = names.0.first().map(|(_, name)| name.clone());
    first.unwrap_or_else(|| entry.key.clone())
}

/// `getYasumiLocale($code, $locale)`: the language of the user in the country
/// of the calendar, if Yasumi knows it.
fn closest_locale(data: &Data, code: &str, locale: &str) -> String {
    let language = locale.split(['_', '-']).next().unwrap_or_default();
    let language = language.to_lowercase();
    let country = format!("{language}_{}", country_of(code));
    let own = locale.contains('_').then(|| locale.to_owned());
    let candidates = [Some(country), own, Some(language)];
    let mut candidates = candidates.into_iter().flatten();
    let known = candidates.find(|candidate| data.locales.contains(candidate));
    known.unwrap_or_else(|| DEFAULT_LOCALE.to_owned())
}

/// The country in the code of a calendar.
fn country_of(code: &str) -> String {
    code.split('-').next().unwrap_or_default().to_uppercase()
}

/// `createProvider($code, $year, $locale)->getHolidays()`, in the order of
/// the days.
fn holidays_of(code: &str, year: i64, locale: &str) -> Result<Vec<Holiday>, Thrown> {
    let data = data()?;
    let Some(calendar) = calendar(code)? else {
        return Ok(Vec::new());
    };
    if year < data.first_year || year > data.last_year {
        return Ok(Vec::new());
    }
    let locale = closest_locale(data, code, locale);
    let mut holidays = Vec::new();
    for entry in &calendar.holidays {
        for (rule, years) in &entry.rules {
            if has_year(years, year) {
                holidays.push(Holiday {
                    key: &entry.key,
                    name: name_of(data, entry, &locale),
                    kind: &entry.kind,
                    date: day(rule, year)?,
                });
            }
        }
    }
    holidays.sort_by(|one, other| one.date.cmp(&other.date));
    Ok(holidays)
}

/// `hasCalendar($code)`.
fn has_calendar(code: &str) -> Result<bool, Thrown> {
    Ok(calendar(code)?.is_some())
}

/// `preg_replace('/(?<=[a-z])(?=[A-Z])/', ' ', $name)`.
fn with_spaces(name: &str) -> String {
    let mut result = String::new();
    let mut was_small = false;
    for letter in name.chars() {
        if was_small && letter.is_ascii_uppercase() {
            result.push(' ');
        }
        was_small = letter.is_ascii_lowercase();
        result.push(letter);
    }
    result
}

/// `getCalendarName($code, $locale)`: the country and the region.
pub(crate) fn calendar_name(code: &str, locale: &str) -> Result<String, Thrown> {
    let Some(calendar) = calendar(code)? else {
        return Ok(code.to_owned());
    };
    let mut parts = calendar.provider.split('/');
    let own = parts.next().unwrap_or_default();
    let country = Countries::get_name(&country_of(code), Some(locale));
    let country = country.unwrap_or_else(|_| own.to_owned());
    let mut name = country;
    for part in parts {
        name.push_str(" › ");
        name.push_str(&with_spaces(part));
    }
    Ok(name)
}

/// `asort($labels, \SORT_NATURAL | \SORT_FLAG_CASE)`.
fn by_label(one: &(String, String), other: &(String, String)) -> Ordering {
    strnatcasecmp(one.1.as_bytes(), other.1.as_bytes())
}

/// `getCalendars($locale)`: the codes and the names, in the order of the names.
pub(crate) fn calendars(locale: &str) -> Result<Vec<(String, String)>, Thrown> {
    let mut calendars = Vec::new();
    for (code, _) in &data()?.calendars {
        calendars.push((code.clone(), calendar_name(code, locale)?));
    }
    calendars.sort_by(by_label);
    Ok(calendars)
}

/// `getObservances($locale)`: the keys and the names of the days that an
/// organisation can make days off, with the countries that have them.
pub(crate) fn observances(locale: &str) -> Result<Vec<(String, String)>, Thrown> {
    let today = DateTimeImmutable::now().format("Y");
    let year: i64 = today.parse().unwrap_or_default();
    let mut found: Vec<(&str, String, BTreeSet<String>)> = Vec::new();
    let mut places = HashMap::new();
    for (code, _) in &data()?.calendars {
        for year in [year, year + 1] {
            for holiday in holidays_of(code, year, locale)? {
                if holiday.kind != OBSERVANCE {
                    continue;
                }
                let place = *places.entry(holiday.key).or_insert_with(|| {
                    found.push((holiday.key, holiday.name, BTreeSet::new()));
                    found.len() - 1
                });
                if let Some((.., countries)) = found.get_mut(place) {
                    countries.insert(country_of(code));
                }
            }
        }
    }
    let label = |(key, name, countries): (&str, String, BTreeSet<String>)| {
        let countries: Vec<_> = countries.into_iter().collect();
        (key.to_owned(), format!("{name} ({})", countries.join(", ")))
    };
    let mut labels: Vec<_> = found.into_iter().map(label).collect();
    labels.sort_by(by_label);
    Ok(labels)
}

/// `parseObservances($raw)`.
pub(crate) fn parse_observances(stored: &Value) -> Vec<String> {
    let stored = match stored {
        Value::String(_) => text(stored).unwrap_or_default(),
        _ => String::new(),
    };
    let mut keys: Vec<String> = Vec::new();
    for key in stored.split(',').map(trim) {
        if !key.is_empty() && !keys.iter().any(|known| known == key) {
            keys.push(key.to_owned());
        }
    }
    keys
}

/// `PublicHoliday`.
#[derive(Debug, Clone)]
pub(crate) struct PublicHoliday {
    pub(crate) name: String,
    pub(crate) calendar: String,
    pub(crate) calendar_name: String,
    pub(crate) kind: &'static str,
}

impl PhpObject for PublicHoliday {
    fn class(&self) -> &'static str {
        "KimaiPlugin\\PlannerBundle\\Holiday\\PublicHoliday"
    }

    fn properties(&self) -> PhpArray {
        PhpArray::new()
    }

    fn methods(&self) -> Vec<String> {
        vec!["getName".to_owned(), "getCalendarName".to_owned()]
    }

    fn call_method(&self, name: &str, _: &[Value]) -> Option<Result<Value, Thrown>> {
        match name.to_ascii_lowercase().as_str() {
            "getname" => Some(Ok(self.name.as_str().into())),
            "getcalendarname" => Some(Ok(self.calendar_name.as_str().into())),
            _ => None,
        }
    }
}

/// The holidays by their day.
pub(crate) type Days = BTreeMap<String, Arc<PublicHoliday>>;

/// `YasumiHolidayProvider`: the holidays of the users, in the language of the
/// page. A calendar is read only one time for a year.
pub(crate) struct HolidayProvider<'a> {
    configuration: &'a SystemConfiguration,
    locale: &'a str,
    years: HashMap<(String, i64), Arc<Days>>,
}

/// `normalise($code)`.
fn normalized(code: &str) -> Option<String> {
    let code = trim(code);
    (!code.is_empty()).then(|| code.to_uppercase())
}

impl<'a> HolidayProvider<'a> {
    pub(crate) fn new(configuration: &'a SystemConfiguration, locale: &'a str) -> Self {
        Self {
            configuration,
            locale,
            years: HashMap::new(),
        }
    }

    /// `getCalendar($user)`: the calendar of the user or of the organisation.
    fn calendar(&self, user: &User) -> Result<Option<String>, Thrown> {
        let own = user.preference(PREFERENCE).and_then(normalized);
        if own.as_deref() == Some("NONE") {
            return Ok(None);
        }
        let usual = text(&self.configuration.find(SETTING_CALENDAR));
        let usual = usual.as_deref().and_then(normalized);
        for code in [own, usual].into_iter().flatten() {
            if has_calendar(&code)? {
                return Ok(Some(code));
            }
        }
        Ok(None)
    }

    /// `getYear($calendar, $year)`: the days off of one year.
    fn year(&mut self, calendar: &str, year: i64) -> Result<Arc<Days>, Thrown> {
        let key = (calendar.to_owned(), year);
        if let Some(days) = self.years.get(&key) {
            return Ok(Arc::clone(days));
        }
        let observances = parse_observances(&self.configuration.find(SETTING_OBSERVANCES));
        let calendar_name = calendar_name(calendar, self.locale)?;
        let mut days = Days::new();
        for holiday in holidays_of(calendar, year, self.locale)? {
            let is_chosen =
                holiday.kind == OBSERVANCE && observances.iter().any(|known| known == holiday.key);
            if !is_chosen && !DAY_OFF_TYPES.contains(&holiday.kind) {
                continue;
            }
            // Two holidays can be on the same day.
            let name = match days.get(&holiday.date) {
                Some(other) => format!("{}, {}", other.name, holiday.name),
                None => holiday.name,
            };
            let day = PublicHoliday {
                name,
                calendar: calendar.to_owned(),
                calendar_name: calendar_name.clone(),
                kind: holiday.kind,
            };
            days.insert(holiday.date, Arc::new(day));
        }
        let days = Arc::new(days);
        self.years.insert(key, Arc::clone(&days));
        Ok(days)
    }

    /// `getHolidays($user, $begin, $end)`.
    pub(crate) fn holidays(
        &mut self,
        user: &User,
        [begin, end]: [&DateTimeImmutable; 2],
    ) -> Result<Days, Thrown> {
        let Some(calendar) = self.calendar(user)? else {
            return Ok(Days::new());
        };
        let year = |date: &DateTimeImmutable| date.format("Y").parse::<i64>().unwrap_or_default();
        let (from, until) = (begin.format(DAY), end.format(DAY));
        let mut holidays = Days::new();
        for year in year(begin)..=year(end) {
            let days = self.year(&calendar, year)?;
            let days = days
                .iter()
                .filter(|(day, _)| **day >= from && **day <= until);
            holidays.extend(days.map(|(day, holiday)| (day.clone(), Arc::clone(holiday))));
        }
        Ok(holidays)
    }
}
