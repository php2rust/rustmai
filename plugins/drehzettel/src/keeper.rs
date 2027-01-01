//! `Service/AmountKeeper.php`: a new description of a record must not change
//! its times and its amounts, whatever Kimai and other plugins calculate.

use std::cell::RefCell;

use kimai_rs::timesheet::calculators::{Calculation, RecordCalculator};
use kimai_rs::timesheet::record::Timesheet;
use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::value::{PhpArray, Thrown};

/// The record that is stored now, with its values before.
struct Kept {
    id: Option<i64>,
    begin: Option<i64>,
    end: Option<i64>,
    duration: Option<i64>,
    rate: f64,
    internal_rate: Option<f64>,
    hourly_rate: Option<f64>,
    fixed_rate: Option<f64>,
    timezone: String,
}

thread_local! {
    /// A request stores its records in its own thread.
    static KEPT: RefCell<Option<Kept>> = const { RefCell::new(None) };
}

fn moment(date: Option<DateTimeImmutable>) -> Option<i64> {
    date.map(|date| date.get_timestamp())
}

impl Kept {
    fn of(record: &Timesheet) -> Result<Self, Thrown> {
        Ok(Self {
            id: record.id()?,
            begin: moment(record.begin()?),
            end: moment(record.end()?),
            duration: record.stored_duration()?,
            rate: record.rate()?,
            internal_rate: record.internal_rate()?,
            hourly_rate: record.hourly_rate()?,
            fixed_rate: record.fixed_rate()?,
            timezone: record.timezone()?,
        })
    }

    fn restore(&self, record: &Timesheet) -> Result<(), Thrown> {
        if let (Some(begin), Some(kept)) = (record.begin()?, self.begin)
            && begin.get_timestamp() != kept
        {
            record.set_begin(&begin.set_timestamp(kept))?;
        }
        if let (Some(end), Some(kept)) = (record.end()?, self.end)
            && end.get_timestamp() != kept
        {
            record.set_end(Some(&end.set_timestamp(kept)))?;
        }
        record.set_duration(self.duration)?;
        record.set_rate(self.rate)?;
        record.set_internal_rate(self.internal_rate)?;
        record.set_hourly_rate(self.hourly_rate)?;
        record.set_fixed_rate(self.fixed_rate)?;
        record.set_timezone(&self.timezone)
    }
}

/// Forgets the record, also after an error.
struct Guard;

impl Drop for Guard {
    fn drop(&mut self) {
        KEPT.set(None);
    }
}

/// `during($timesheet, $save)`: only a save of this record in `save` keeps its
/// values.
pub(crate) fn during<T, E: From<Thrown>>(
    record: &Timesheet,
    save: impl FnOnce() -> Result<T, E>,
) -> Result<T, E> {
    KEPT.set(Some(Kept::of(record)?));
    let _guard = Guard;
    save()
}

/// `AmountKeeper`.
pub(crate) struct AmountKeeper;

impl RecordCalculator for AmountKeeper {
    fn calculate(
        &self,
        _: &Calculation<'_>,
        record: &Timesheet,
        _: &PhpArray,
    ) -> Result<(), Thrown> {
        let id = record.id()?;
        KEPT.with_borrow(|kept| {
            let kept = kept.as_ref().filter(|kept| kept.id == id);
            kept.map_or(Ok(()), |kept| kept.restore(record))
        })
    }

    /// After all calculators of Kimai and of other plugins.
    fn priority(&self) -> i64 {
        10_000
    }
}
