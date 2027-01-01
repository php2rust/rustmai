//! `Service/HolidayImporter.php`, `Service/IcsHolidayParser.php` and
//! `Service/HolidayIcsCatalog.php`: reads public holidays from a calendar.

use std::collections::HashSet;

use encoding_rs::WINDOWS_1252;
use kimai_rs::date_time_factory::utc_date;
use kimai_rs::http_client;
use php2rs_compatibility_tools::value::{PhpArray, Thrown, Value, php_array};
use serde::Deserialize;
use symfony_http_client::contracts::HttpClientInterface as _;
use symfony_http_client::exception::Exception;
use symfony_http_client::no_private_network_http_client::NoPrivateNetworkHttpClient;

use crate::error::Problem;
use crate::model::{DAY, Group, Holiday, current_year, year_of};
use crate::store::Store;

/// The source that is not in the catalog.
pub(crate) const CUSTOM: &str = "custom";
/// The seconds that the server has for an answer.
const TIMEOUT: i64 = 30;
const MAX_REDIRECTS: i64 = 5;
const MAX_NAME_LENGTH: usize = 255;

/// A calendar of the catalog.
#[derive(Debug, Deserialize)]
pub(crate) struct Feed {
    pub(crate) id: String,
    pub(crate) label: String,
    country: String,
    region: Option<String>,
    url: String,
}

/// `all()`: the known calendars. `catalog.json` has the answer of the original.
pub(crate) fn catalog() -> Result<Vec<Feed>, Thrown> {
    serde_json::from_str(include_str!("catalog.json"))
        .map_err(|error| Thrown::new("JsonException", error.to_string(), 0))
}

/// Where the holidays come from.
pub(crate) enum Source<'a> {
    /// The id of a calendar in the catalog.
    Catalog(&'a str),
    Address(&'a str),
}

/// The result of `syncAll()`.
#[derive(Default)]
pub(crate) struct Synced {
    pub(crate) groups: usize,
    pub(crate) holidays: usize,
    /// The names of the groups with their errors.
    pub(crate) errors: Vec<(String, &'static str)>,
}

/// A day and the name of its holiday.
type Found = (String, String);

/// Reads the calendars.
pub(crate) struct Importer<'a>(pub(crate) Store<'a>);

impl Importer<'_> {
    /// `import($group, $fromYear, $catalogId, $customUrl)`.
    pub(crate) fn import(
        &self,
        group: &Group,
        from_year: i64,
        source: &Source<'_>,
    ) -> Result<usize, Problem> {
        let mut group = group.clone();
        let url = match source {
            Source::Address("") => {
                return Err(Problem::Refused("holiday.error.ics_source_required"));
            }
            Source::Address(url) if !is_web_address(url) => {
                return Err(Problem::Refused("holiday.error.ics_invalid_url"));
            }
            Source::Address(url) => (*url).to_owned(),
            Source::Catalog(id) => {
                let feed = catalog()?.into_iter().find(|feed| feed.id == *id);
                let Some(feed) = feed else {
                    return Err(Problem::Refused("holiday.error.ics_unknown_catalog"));
                };
                group.country = Some(feed.country);
                group.region = feed.region;
                feed.url
            }
        };
        if let Some(country) = group.country.as_mut().filter(|country| !country.is_empty()) {
            country.make_ascii_uppercase();
        }
        let holidays = load(&url, from_year)?;
        group.ics_url = Some(url);
        group.ics_from_year = Some(from_year);
        let count = self.add(&group, holidays)?;
        self.0.save_group(&mut group)?;
        Ok(count)
    }

    /// `sync($group)`.
    pub(crate) fn sync(&self, group: &Group) -> Result<usize, Problem> {
        let Some(url) = group.subscription() else {
            return Err(Problem::Refused("holiday.error.ics_no_subscription"));
        };
        let from_year = group.ics_from_year.unwrap_or_else(current_year);
        Ok(self.add(group, load(url, from_year)?)?)
    }

    /// `syncAll()`.
    pub(crate) fn sync_all(&self) -> Result<Synced, Thrown> {
        let mut result = Synced::default();
        for group in self.0.groups()? {
            if group.subscription().is_none() {
                continue;
            }
            match self.sync(&group) {
                Ok(count) => {
                    result.groups += 1;
                    result.holidays += count;
                }
                Err(Problem::Refused(error)) => result.errors.push((group.name, error)),
                Err(Problem::Failed(error)) => return Err(error),
            }
        }
        Ok(result)
    }

    /// `applyHolidays($group, $holidays)`: a day that the group has stays as
    /// it is.
    fn add(&self, group: &Group, holidays: Vec<Found>) -> Result<usize, Thrown> {
        let known = self.0.holidays(group.id, "0001-01-01", "9999-12-31")?;
        let known: HashSet<String> = known.into_iter().map(|holiday| holiday.date).collect();
        let mut count = 0;
        for (date, name) in holidays {
            if known.contains(&date) {
                continue;
            }
            self.0.save_holiday(&Holiday {
                id: 0,
                group: group.id,
                date,
                name,
                is_half_day: false,
            })?;
            count += 1;
        }
        Ok(count)
    }
}

fn is_web_address(url: &str) -> bool {
    ["http://", "https://"].iter().any(|scheme| {
        url.get(..scheme.len())
            .is_some_and(|start| start.eq_ignore_ascii_case(scheme))
    })
}

/// `loadHolidays($url, $fromYear)`.
fn load(url: &str, from_year: i64) -> Result<Vec<Found>, Problem> {
    match fetch(url) {
        Ok(calendar) => Ok(parse(&calendar, from_year)),
        Err(reason) => {
            tracing::warn!("HolidayBundle: ICS import failed: {reason}");
            Err(Problem::Refused("holiday.error.ics_fetch_failed"))
        }
    }
}

/// `fetchIcs($url)`: the calendar, or why there is none.
fn fetch(url: &str) -> Result<Vec<u8>, String> {
    let message = |error: Exception| error.to_string();
    let options = php_array![
        "timeout" => TIMEOUT,
        "max_redirects" => MAX_REDIRECTS,
        "headers" => php_array![
            "Accept" => "text/calendar, text/plain, */*",
            "User-Agent" => "KimaiHolidayBundle/1.0",
        ],
    ];
    let client = http_client::create().map_err(message)?;
    let client = NoPrivateNetworkHttpClient::new(client, None, &[]);
    let response = client.request("GET", url.as_bytes(), options);
    let response = response.map_err(message)?;
    let status = response.get_status_code().map_err(message)?;
    if !(200..300).contains(&status) {
        return Err(format!("ICS HTTP {status}"));
    }
    let body = response.get_content(true).map_err(message)?;
    let body = body.as_bytes().to_vec();
    let has = |part: &[u8]| body.windows(part.len()).any(|window| window == part);
    if !has(b"BEGIN:VCALENDAR") && !has(b"BEGIN:VEVENT") {
        return Err("Response is not a valid ICS calendar".to_owned());
    }
    Ok(body)
}

/// Writes each long line of a calendar as one line.
fn unfold(calendar: &[u8]) -> Vec<u8> {
    let mut text = Vec::with_capacity(calendar.len());
    let mut bytes = calendar.iter().copied().peekable();
    while let Some(byte) = bytes.next() {
        let is_end = byte == b'\n' || byte == b'\r';
        if byte == b'\r' {
            bytes.next_if_eq(&b'\n');
        }
        if !is_end {
            text.push(byte);
        } else if bytes.next_if(|next| matches!(next, b' ' | b'\t')).is_none() {
            text.push(b'\n');
        }
    }
    text
}

/// `parse($ics, $fromYear)`: the days in their order.
fn parse(calendar: &[u8], from_year: i64) -> Vec<Found> {
    // The names of the fields and the dates have only ASCII characters, so
    // each byte can be one character here.
    let calendar: String = unfold(calendar).into_iter().map(char::from).collect();
    let mut events: Vec<Found> = Vec::new();
    for block in calendar.split("BEGIN:VEVENT").skip(1) {
        let Some((block, _)) = block.split_once("END:VEVENT") else {
            continue;
        };
        let (Some(date), Some(name)) = (date_of(block), name_of(block)) else {
            continue;
        };
        let event = (date, name);
        if !event.1.is_empty() && year_of(&event.0) >= from_year && !events.contains(&event) {
            events.push(event);
        }
    }
    events.sort_by(|a, b| a.0.cmp(&b.0));
    events
}

/// The values of a field, which are the texts after the first colon.
fn values<'a>(block: &'a str, field: &'a str) -> impl Iterator<Item = &'a str> {
    let starts = std::iter::once(0).chain(block.match_indices('\n').map(|(end, _)| end + 1));
    starts.filter_map(move |start| {
        let line = &block[start..];
        let name = line.get(..field.len())?;
        name.eq_ignore_ascii_case(field)
            .then(|| line.split_once(':'))
            .flatten()
            .map(|(_, value)| value)
    })
}

/// `extractDate($block)`.
fn date_of(block: &str) -> Option<String> {
    let date = values(block, "DTSTART")
        .filter_map(|value| value.get(..8))
        .find(|date| date.bytes().all(|byte| byte.is_ascii_digit()))?;
    let date = format!("{}-{}-{}", &date[..4], &date[4..6], &date[6..]);
    // A date that does not exist, such as 2026-02-30, becomes another one.
    let is_valid = utc_date(&date).is_ok_and(|day| day.format(DAY) == date);
    (is_valid && !date.starts_with("0000")).then_some(date)
}

/// `extractSummary($block)`.
fn name_of(block: &str) -> Option<String> {
    const SPACES: [char; 6] = [' ', '\t', '\n', '\r', '\0', '\x0b'];
    let line = values(block, "SUMMARY").next()?.split('\n').next()?;
    let mut name = line.trim_matches(SPACES).to_owned();
    for (escaped, text) in [
        ("\\\\", "\\"),
        ("\\;", ";"),
        ("\\,", ","),
        ("\\n", "\n"),
        ("\\N", "\n"),
    ] {
        name = name.replace(escaped, text);
    }
    let bytes: Vec<u8> = name
        .chars()
        .filter_map(|byte| u8::try_from(byte).ok())
        .collect();
    let name = String::from_utf8(bytes)
        .unwrap_or_else(|error| WINDOWS_1252.decode(error.as_bytes()).0.into_owned());
    let name = name.trim_matches(SPACES).chars();
    Some(name.take(MAX_NAME_LENGTH).collect())
}

/// `getChoices()`, after the choice for an own address.
pub(crate) fn choices() -> Result<PhpArray, Thrown> {
    let custom = (
        "holiday.public_holiday.ics.custom".to_owned(),
        Value::from(CUSTOM),
    );
    let feeds = catalog()?.into_iter();
    let feeds = feeds.map(|feed| (feed.label, Value::from(feed.id)));
    Ok(std::iter::once(custom).chain(feeds).collect())
}
