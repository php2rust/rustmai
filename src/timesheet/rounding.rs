//! `src/Timesheet/RoundingService.php` and `src/Timesheet/Rounding/*.php`:
//! the times of a record as whole numbers of some minutes.

use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::value::Thrown;
use php2rs_compatibility_tools::value::ops::to_int;

use super::record::Timesheet;
use crate::configuration::SystemConfiguration;
use crate::doctrine::entity::text;
use crate::plugin::plugins;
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

/// What a [`RoundingMode`] changes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    Begin,
    End,
    Duration,
}

/// `RoundingInterface`.
pub trait RoundingMode: Sync {
    /// `getId()`. The settings show it with an upper-case letter.
    fn id(&self) -> &'static str;

    /// `roundBegin()`, `roundEnd()` and `roundDuration()`: the new value of a
    /// time or a duration in seconds. The setting has the seconds of `step`,
    /// which can be 0.
    fn round(&self, part: Part, seconds: i64, step: i64) -> i64;
}

/// A mode of the program: the directions for the begin, and for the end and
/// the duration.
struct Mode(&'static str, Direction, Direction);

impl RoundingMode for Mode {
    fn id(&self) -> &'static str {
        self.0
    }

    fn round(&self, part: Part, seconds: i64, step: i64) -> i64 {
        let direction = match part {
            Part::Begin => self.1,
            Part::End | Part::Duration => self.2,
        };
        direction.round(seconds, step)
    }
}

/// The modes in the order of their names.
const MODES: [&dyn RoundingMode; 4] = [
    &Mode("ceil", Direction::Up, Direction::Up),
    &Mode("closest", Direction::Closest, Direction::Closest),
    &Mode("default", Direction::Down, Direction::Up),
    &Mode("floor", Direction::Down, Direction::Down),
];

/// `getRoundingModes()`, with those of the plugins.
pub fn modes() -> impl Iterator<Item = &'static dyn RoundingMode> {
    let added = plugins().iter().flat_map(|plugin| plugin.rounding_modes());
    MODES.into_iter().chain(added.copied())
}

/// `getRoundingMode($id)`.
fn mode(id: &str) -> Result<&'static dyn RoundingMode, Thrown> {
    modes().find(|mode| mode.id() == id).ok_or_else(|| {
        let message = format!("Unknown rounding mode: {id}");
        Thrown::new("InvalidArgumentException", message, 0)
    })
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
    fn mode_on(
        &self,
        date: &DateTimeImmutable,
    ) -> Result<Option<&'static dyn RoundingMode>, Thrown> {
        if !self.days.contains(&date.format("l").to_lowercase()) {
            return Ok(None);
        }
        mode(&self.mode).map(Some)
    }

    fn change_begin(&self, record: &Timesheet, mode: &dyn RoundingMode) -> Result<(), Thrown> {
        let Some(begin) = record.begin()? else {
            return Ok(());
        };
        let time = begin.get_timestamp();
        let rounded = mode.round(Part::Begin, time, self.begin);
        if rounded == time {
            return Ok(());
        }
        record.set_begin(&at(&begin, rounded))
    }

    fn change_end(&self, record: &Timesheet, mode: &dyn RoundingMode) -> Result<(), Thrown> {
        let Some(end) = record.end()? else {
            return Ok(());
        };
        let time = end.get_timestamp();
        let rounded = mode.round(Part::End, time, self.end);
        if rounded == time {
            return Ok(());
        }
        record.set_end(Some(&at(&end, rounded)))
    }

    fn change_duration(&self, record: &Timesheet, mode: &dyn RoundingMode) -> Result<(), Thrown> {
        let duration = record.duration()?.unwrap_or(0);
        let mut step = self.duration;
        for plugin in plugins() {
            step = plugin
                .duration_step(record)?
                .map_or(step, |minutes| minutes * 60);
        }
        let rounded = mode.round(Part::Duration, duration, step);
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
    fn rules_on(
        &self,
        date: Option<&DateTimeImmutable>,
    ) -> Result<Vec<(&Rule, &'static dyn RoundingMode)>, Thrown> {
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
