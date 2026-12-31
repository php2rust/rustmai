//! `src/Timesheet/RoundingService.php` and `src/Timesheet/Rounding/*.php`:
//! the times of a record as whole numbers of some minutes.

use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::value::Thrown;
use php2rs_compatibility_tools::value::ops::to_int;

use super::record::Timesheet;
use crate::configuration::SystemConfiguration;
use crate::doctrine::entity::text;
use crate::settings;

/// The direction in which a time changes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Direction {
    Down,
    Up,
    Closest,
}

impl Direction {
    /// The time that is a multiple of `step`.
    const fn round(self, time: i64, step: i64) -> i64 {
        let rest = if step > 0 { time % step } else { 0 };
        let goes_up = match self {
            _ if rest == 0 => false,
            Self::Down => false,
            Self::Up => true,
            Self::Closest => rest * 2 > step,
        };
        time - rest + if goes_up { step } else { 0 }
    }
}

/// `RoundingInterface`: the directions for the begin, the end and the
/// duration.
#[derive(Debug, Clone, Copy)]
struct Mode {
    begin: Direction,
    end: Direction,
    duration: Direction,
}

impl Mode {
    /// `getRoundingMode($id)`.
    fn new(id: &str) -> Result<Self, Thrown> {
        let same = |direction| Self {
            begin: direction,
            end: direction,
            duration: direction,
        };
        match id {
            "default" => Ok(Self {
                begin: Direction::Down,
                ..same(Direction::Up)
            }),
            "ceil" => Ok(same(Direction::Up)),
            "floor" => Ok(same(Direction::Down)),
            "closest" => Ok(same(Direction::Closest)),
            _ => {
                let message = format!("Unknown rounding mode: {id}");
                Err(Thrown::new("InvalidArgumentException", message, 0))
            }
        }
    }
}

/// A rule for some days of the week.
#[derive(Debug, Clone)]
struct Rule {
    mode: String,
    days: Vec<String>,
    begin: i64,
    end: i64,
    duration: i64,
}

/// `RoundingService`: the rules of the settings.
#[derive(Debug, Clone)]
pub struct Rounding(Vec<Rule>);

/// The rule that the system settings can change.
const DEFAULT_RULE: &str = "default";

/// The date with another time.
fn at(date: &DateTimeImmutable, timestamp: i64) -> DateTimeImmutable {
    date.set_timestamp(timestamp)
}

impl Rule {
    /// The rule with this name.
    fn new(configuration: &SystemConfiguration, rule: &str) -> Self {
        let setting = |name: &str| configuration.find(&format!("timesheet.rounding.{rule}.{name}"));
        let seconds = |name| to_int(&setting(name)) * 60;
        let days = text(&setting("days")).unwrap_or_default();
        Self {
            mode: text(&setting("mode")).unwrap_or_default(),
            days: days
                .split(',')
                .map(|day| day.trim().to_lowercase())
                .collect(),
            begin: seconds("begin"),
            end: seconds("end"),
            duration: seconds("duration"),
        }
    }

    /// The mode, if the rule is for the day of this date.
    fn mode_on(&self, date: &DateTimeImmutable) -> Result<Option<Mode>, Thrown> {
        if !self.days.contains(&date.format("l").to_lowercase()) {
            return Ok(None);
        }
        Mode::new(&self.mode).map(Some)
    }

    fn change_begin(&self, record: &Timesheet, mode: Mode) -> Result<(), Thrown> {
        let Some(begin) = record.begin()? else {
            return Ok(());
        };
        let time = begin.get_timestamp();
        let rounded = mode.begin.round(time, self.begin);
        if rounded == time {
            return Ok(());
        }
        record.set_begin(&at(&begin, rounded))
    }

    fn change_end(&self, record: &Timesheet, mode: Mode) -> Result<(), Thrown> {
        let Some(end) = record.end()? else {
            return Ok(());
        };
        let time = end.get_timestamp();
        let rounded = mode.end.round(time, self.end);
        if rounded == time {
            return Ok(());
        }
        record.set_end(Some(&at(&end, rounded)))
    }

    fn change_duration(&self, record: &Timesheet, mode: Mode) -> Result<(), Thrown> {
        let duration = record.duration()?.unwrap_or(0);
        let rounded = mode.duration.round(duration, self.duration);
        if rounded == duration {
            return Ok(());
        }
        record.set_duration(Some(rounded))
    }
}

impl Rounding {
    /// The rules of the settings, in their order.
    pub fn new(configuration: &SystemConfiguration) -> Self {
        let settings = settings::current().ok();
        let names = settings.map_or_default(|settings| settings.rounding.clone());
        let has_default = names.iter().any(|name| name == DEFAULT_RULE);
        let missing = (!has_default).then(|| DEFAULT_RULE.to_owned());
        let names = names.into_iter().chain(missing);
        Self(names.map(|name| Rule::new(configuration, &name)).collect())
    }

    /// The rules for the day of this date, with their modes.
    fn rules_on(&self, date: Option<&DateTimeImmutable>) -> Result<Vec<(&Rule, Mode)>, Thrown> {
        let Some(date) = date else {
            return Ok(Vec::new());
        };
        let mut rules = Vec::new();
        for rule in &self.0 {
            rules.extend(rule.mode_on(date)?.map(|mode| (rule, mode)));
        }
        Ok(rules)
    }

    /// `roundBegin($record)`.
    pub fn round_begin(&self, record: &Timesheet) -> Result<(), Thrown> {
        for (rule, mode) in self.rules_on(record.begin()?.as_ref())? {
            rule.change_begin(record, mode)?;
        }
        Ok(())
    }

    /// `roundEnd($record)`.
    pub fn round_end(&self, record: &Timesheet) -> Result<(), Thrown> {
        for (rule, mode) in self.rules_on(record.end()?.as_ref())? {
            rule.change_end(record, mode)?;
        }
        Ok(())
    }

    /// `roundDuration($record)`.
    pub fn round_duration(&self, record: &Timesheet) -> Result<(), Thrown> {
        for (rule, mode) in self.rules_on(record.end()?.as_ref())? {
            rule.change_duration(record, mode)?;
        }
        Ok(())
    }

    /// `applyRoundings($record)`: all times, for a record that has ended. The
    /// day of the end selects the rules.
    pub fn apply(&self, record: &Timesheet) -> Result<(), Thrown> {
        for (rule, mode) in self.rules_on(record.end()?.as_ref())? {
            rule.change_begin(record, mode)?;
            rule.change_end(record, mode)?;
            if record.begin()?.is_some() {
                record.set_duration(record.calculated_duration()?)?;
                rule.change_duration(record, mode)?;
            }
        }
        Ok(())
    }
}
