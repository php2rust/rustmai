//! `src/Timesheet/LockdownService.php`: a period whose records nobody can
//! change after some time.

use php2rs_compatibility_tools::date::{DateTimeImmutable, DateTimeZone};
use php2rs_compatibility_tools::value::Value;

use crate::configuration::SystemConfiguration;

/// The settings of the period. The dates are texts as "first day of last
/// month".
#[derive(Debug, Clone)]
pub struct Lockdown {
    start: Option<String>,
    end: Option<String>,
    grace: Option<String>,
    timezone: Option<String>,
}

/// The setting as text; `None` for an empty one.
fn setting(configuration: &SystemConfiguration, name: &str) -> Option<String> {
    let value = match configuration.find(&format!("timesheet.rules.{name}")) {
        Value::Null => return None,
        value => value.to_php_string()?,
    };
    let text = value.to_string_lossy().into_owned();
    (!text.trim().is_empty()).then_some(text)
}

/// The latest date of a list with commas.
fn latest(list: &str) -> String {
    let dates: Vec<&str> = list.split(',').collect();
    if let [date] = dates[..] {
        return date.to_owned();
    }
    let dates = dates
        .into_iter()
        .filter_map(|text| Some((DateTimeImmutable::new(text, None).ok()?, text)));
    // The first one of two that are the same.
    let latest = dates.reduce(|latest, date| {
        if date.0.get_timestamp() > latest.0.get_timestamp() {
            date
        } else {
            latest
        }
    });
    latest.map_or_default(|(_, text)| text.to_owned())
}

impl Lockdown {
    /// The period of the settings.
    pub fn new(configuration: &SystemConfiguration) -> Self {
        let date = |name| setting(configuration, name).map(|list| latest(&list));
        Self {
            start: date("lockdown_period_start"),
            end: date("lockdown_period_end"),
            grace: setting(configuration, "lockdown_grace_period"),
            timezone: setting(configuration, "lockdown_period_timezone"),
        }
    }

    /// `isLockdownActive()`.
    pub const fn is_active(&self) -> bool {
        self.start.is_some() && self.end.is_some()
    }

    /// `getLockdownStart()`, `getLockdownEnd()` and `getLockdownGrace()` as
    /// texts for the time zone of a user. The first text tells that a setting
    /// is not valid.
    pub fn texts(&self, timezone: &str) -> [Option<String>; 3] {
        const INVALID: &str = "invalid";
        if !self.is_active() {
            return [const { None }; 3];
        }
        let user_zone = DateTimeZone::new(timezone);
        let zone = DateTimeZone::new(self.timezone.as_deref().unwrap_or(timezone));
        let (Ok(user_zone), Ok(zone)) = (user_zone, zone) else {
            return [Some(INVALID.to_owned()), None, None];
        };
        let date = |text: &Option<String>| {
            let date = DateTimeImmutable::new(text.as_ref()?, Some(&zone)).ok()?;
            Some(date.set_timezone(&user_zone))
        };
        let text = |date: DateTimeImmutable| date.format("D, d M Y H:i:s");
        let start = date(&self.start).map(text);
        let Some(end) = date(&self.end).filter(|_| start.is_some()) else {
            return [Some(INVALID.to_owned()), None, None];
        };
        let Some(period) = &self.grace else {
            return [start, Some(text(end)), None];
        };
        match end.modify(period) {
            Ok(grace) => [start, Some(text(end)), Some(text(grace))],
            Err(_) => [Some(INVALID.to_owned()), Some(text(end)), None],
        }
    }

    /// The start, the end and the last moment to change the records. It is
    /// `None` when a setting is not valid.
    fn period(&self, zone: &DateTimeZone) -> Option<[DateTimeImmutable; 3]> {
        let zone = match &self.timezone {
            Some(name) => DateTimeZone::new(name).ok()?,
            None => zone.clone(),
        };
        let date = |text: &str| DateTimeImmutable::new(text, Some(&zone)).ok();
        let (start, end) = (date(self.start.as_ref()?)?, date(self.end.as_ref()?)?);
        let grace = match &self.grace {
            Some(period) => end.modify(period).ok()?,
            None => end.clone(),
        };
        Some([start, end, grace])
    }

    /// `isEditable($timesheet, $now, $allowEditInGracePeriod)` for a record
    /// with this begin. With `ignores_grace`, the user can change the records
    /// of the last period at each time.
    pub fn is_editable(
        &self,
        begin: &DateTimeImmutable,
        now: &DateTimeImmutable,
        ignores_grace: bool,
    ) -> bool {
        // Settings that are not valid lock nothing.
        let Some([start, end, grace]) = self.period(&begin.get_timezone()) else {
            return true;
        };
        let time = DateTimeImmutable::get_timestamp;
        if time(&end) < time(&start) || time(begin) > time(&end) {
            return true;
        }
        time(begin) >= time(&start) && (ignores_grace || time(now) <= time(&grace))
    }
}
