//! `Model/TimeRecord.php` and `Model/RecordMergeMode.php`.

use std::cmp::Ordering;

use kimai_rs::doctrine::entity::{read, text};
use kimai_rs::doctrine::getters::local_date;
use kimai_rs::twig::object::view_object;
use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::date::object::DateTime;
use php2rs_compatibility_tools::value::ops::{to_float, to_int};
use php2rs_compatibility_tools::value::{Object, PhpArray, Thrown, Value, php_array};

/// How the records of a user on one day become one line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum MergeMode {
    /// Each record has its own line.
    None,
    /// The line has all descriptions.
    Merge,
    FirstOfDay,
    LastOfDay,
}

impl MergeMode {
    const ALL: [Self; 4] = [Self::None, Self::Merge, Self::FirstOfDay, Self::LastOfDay];

    /// The value in the database.
    pub(crate) const fn value(self) -> &'static str {
        match self {
            Self::None => "NONE",
            Self::Merge => "MERGE",
            Self::FirstOfDay => "MERGE_USE_FIRST_OF_DAY",
            Self::LastOfDay => "MERGE_USE_LAST_OF_DAY",
        }
    }

    /// The key of its name.
    const fn label(self) -> &'static str {
        match self {
            Self::None => "shared_project_timesheets.model.merge_record_mode.none",
            Self::Merge => "shared_project_timesheets.model.merge_record_mode.merge",
            Self::FirstOfDay => {
                "shared_project_timesheets.model.merge_record_mode.merge_use_first_of_day"
            }
            Self::LastOfDay => {
                "shared_project_timesheets.model.merge_record_mode.merge_use_last_of_day"
            }
        }
    }

    /// The mode of a portal.
    pub(crate) fn from_value(value: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|mode| mode.value() == value)
    }

    /// `getModes()`: the names by the values.
    pub(crate) fn names() -> PhpArray {
        let names = Self::ALL.into_iter();
        names
            .map(|mode| (mode.value(), Value::from(mode.label())))
            .collect()
    }

    /// The choices of the form.
    pub(crate) fn choices() -> PhpArray {
        let choices = Self::ALL.into_iter();
        choices
            .map(|mode| (mode.label(), Value::from(mode.value())))
            .collect()
    }
}

/// One line of the list: one record or more.
pub(crate) struct TimeRecord {
    begin: DateTimeImmutable,
    user: Object,
    project: Value,
    mode: MergeMode,
    description: Option<String>,
    /// The time for each hourly rate.
    hourly_rates: Vec<(f64, i64)>,
    pub(crate) rate: f64,
    pub(crate) duration: i64,
}

impl TimeRecord {
    /// `fromTimesheet($timesheet, $mergeMode)`, for a record with a begin and
    /// a user.
    pub(crate) fn new(
        timesheet: &Object,
        begin: DateTimeImmutable,
        user: Object,
        mode: MergeMode,
    ) -> Result<Self, Thrown> {
        let mut record = Self {
            begin,
            user,
            project: read(timesheet, "project")?,
            mode,
            description: None,
            hourly_rates: Vec::new(),
            rate: 0.0,
            duration: 0,
        };
        record.add(timesheet)?;
        Ok(record)
    }

    /// `addTimesheet($timesheet)`.
    pub(crate) fn add(&mut self, timesheet: &Object) -> Result<(), Thrown> {
        let duration = to_int(&read(timesheet, "duration")?);
        let hourly_rate = to_float(&read(timesheet, "hourlyRate")?);
        if hourly_rate > 0.0 && duration > 0 {
            let mut known = self.hourly_rates.iter_mut();
            // PHP compares the numbers in the same way.
            match known.find(|(rate, _)| rate.total_cmp(&hourly_rate) == Ordering::Equal) {
                Some((_, total)) => *total += duration,
                None => self.hourly_rates.push((hourly_rate, duration)),
            }
        }
        self.rate += to_float(&read(timesheet, "rate")?);
        self.duration += duration;
        self.describe(timesheet)
    }

    /// `setDescription($timesheet)`.
    fn describe(&mut self, timesheet: &Object) -> Result<(), Thrown> {
        let description = text(&read(timesheet, "description")?);
        let Some(current) = &mut self.description else {
            self.description = description;
            return Ok(());
        };
        match self.mode {
            MergeMode::Merge => {
                if let Some(more) = description.filter(|more| !more.is_empty()) {
                    current.push('\n');
                    current.push_str(&more);
                }
            }
            MergeMode::LastOfDay => {
                let begin = local_date(timesheet, "begin")?;
                if begin.is_some_and(|begin| self.begin < begin) {
                    self.description = description;
                }
            }
            MergeMode::None | MergeMode::FirstOfDay => {}
        }
        Ok(())
    }

    /// The object for the templates.
    pub(crate) fn value(self) -> Value {
        let has_different_rates = self.hourly_rates.len() > 1;
        let hourly_rates = self.hourly_rates.into_iter().map(|(rate, duration)| {
            php_array!["hourlyRate" => rate, "duration" => duration].into()
        });
        view_object(
            "KimaiPlugin\\CustomerPortalBundle\\Model\\TimeRecord",
            [
                ("getDate", DateTime::object(self.begin)),
                (
                    "getDescription",
                    self.description.map_or(Value::Null, Value::from),
                ),
                ("getHourlyRates", PhpArray::list(hourly_rates).into()),
                ("getRate", self.rate.into()),
                ("getDuration", self.duration.into()),
                ("getUser", Value::Object(self.user)),
                ("getProject", self.project),
                ("hasDifferentHourlyRates", has_different_rates.into()),
            ],
        )
    }
}
