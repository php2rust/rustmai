//! `Service/WorkingTimeCalculator.php`: the working times of a year.

use std::collections::HashMap;

use kimai_rs::date_time_factory::utc_date;
use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::value::{Key, PhpArray, Thrown, Value, php_array};

use crate::contract::Contract;
use crate::model::{Absence, DAY, Holiday, Kind, range_of, today};
use crate::records::{Generated, Records};
use crate::settings::{Mode, Settings};
use crate::store::Store;

/// What the year has.
struct Data {
    absences: Vec<Absence>,
    holidays: HashMap<String, Holiday>,
    worked: HashMap<String, i64>,
    generated: Generated,
    today: String,
}

/// The expected and the actual seconds.
#[derive(Debug, Clone, Copy, Default)]
struct Time {
    expected: i64,
    actual: i64,
}

impl Time {
    const fn add(&mut self, other: Self) {
        self.expected += other.expected;
        self.actual += other.actual;
    }

    fn write(self, values: &mut PhpArray) {
        values.insert("expected", self.expected.into());
        values.insert("actual", self.actual.into());
        values.insert("delta", (self.actual - self.expected).into());
    }
}

/// Calculates the days of one user.
pub(crate) struct Calculator<'a> {
    pub(crate) store: Store<'a>,
    pub(crate) settings: &'a Settings,
    pub(crate) contract: &'a Contract<'a>,
    pub(crate) user: i64,
}

impl Calculator<'_> {
    fn data(&self, year: i64) -> Result<Data, Thrown> {
        let [start, end] = range_of(year);
        let holidays = match &self.contract.group {
            Some(group) => self.store.holidays_of_year(group.id, year)?,
            None => Vec::new(),
        };
        let records = Records {
            database: self.store.0,
            settings: self.settings,
        };
        Ok(Data {
            absences: self.store.approved(self.user, &start, &end)?,
            holidays: holidays
                .into_iter()
                .map(|holiday| (holiday.date.clone(), holiday))
                .collect(),
            worked: self.store.worked(self.user, &start, &end)?,
            generated: records.generated(self.user, &start, &end)?,
            today: today(),
        })
    }

    /// One month of `calculateYear($user, $year)`.
    pub(crate) fn month(&self, year: i64, month: i64) -> Result<PhpArray, Thrown> {
        let times = self.data(year)?;
        let first = utc_date(&format!("{year:04}-{month:02}-01"))?;
        let length: i64 = first.format("t").parse().unwrap_or_default();
        let mut days = PhpArray::new();
        let mut sum = Time::default();
        for day in 1..=length {
            let current = utc_date(&format!("{year:04}-{month:02}-{day:02}"))?;
            let (values, time) = self.day(&times, &current)?;
            sum.add(time);
            days.insert(Key::from(current.format(DAY)), values.into());
        }
        let mut values = php_array!["month" => month, "days" => days];
        sum.write(&mut values);
        Ok(values)
    }

    /// `calculateDay()`. A day after today has no times.
    fn day(&self, times: &Data, date: &DateTimeImmutable) -> Result<(PhpArray, Time), Thrown> {
        let key = date.format(DAY);
        let target = self.contract.expected(date);
        let worked = times.worked.get(&key).copied().unwrap_or_default();
        let mut time = Time {
            expected: target,
            actual: 0,
        };
        let credit = |time: &mut Time, mode: Mode, seconds: i64| match mode {
            Mode::Compensate => time.actual += seconds,
            Mode::Reduce => time.expected = (time.expected - seconds).max(0),
        };
        let mut absences = Vec::new();
        for absence in &times.absences {
            if !absence.covers(&key) || !self.contract.is_workday(date)? {
                continue;
            }
            absences.push(php_array![
                "type" => absence.kind.name(),
                "halfDay" => absence.is_half_day,
            ]);
            let generated = absence.id.and_then(|id| times.generated.get(&id));
            let has_record = generated.is_some_and(|days| days.contains_key(&key));
            if !has_record && absence.kind != Kind::TimeOff {
                let seconds = self.contract.absence_seconds(absence, date, worked)?;
                credit(&mut time, self.settings.mode(absence.kind), seconds);
            }
        }
        let holiday = times.holidays.get(&key);
        if holiday.is_some() && target > 0 {
            let seconds = self.contract.holiday_seconds(date)?;
            credit(&mut time, self.settings.public_holiday_mode(), seconds);
        }
        time = if key > times.today {
            Time::default()
        } else {
            Time {
                actual: time.actual + worked,
                ..time
            }
        };
        let mut values = php_array![
            "date" => key.as_str(),
            "publicHoliday" => holiday.is_some(),
            "publicHolidayName" => holiday.map_or(Value::Null, |holiday| holiday.name.as_str().into()),
            "publicHolidayHalf" => holiday.is_some_and(|holiday| holiday.is_half_day),
            "absences" => PhpArray::list(absences.into_iter().map(Value::from)),
        ];
        time.write(&mut values);
        Ok((values, time))
    }
}
