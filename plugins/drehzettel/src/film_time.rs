//! `Service/FilmTime.php`: the switch of a record that is no film time.

use kimai_rs::doctrine::entity::{text, write};
use kimai_rs::doctrine::mapping::TIMESHEET_META;
use kimai_rs::own_field::{field, set_field, set_value, value};
use kimai_rs::timesheet::record::Timesheet;
use php2rs_compatibility_tools::value::{Object, Thrown};
use php2rs_doctrine_orm::object::construct;

/// The field of a record with the switch.
pub(crate) const FIELD: &str = "drehzettel_film_day";
pub(crate) const OFF: &str = "0";
const ON: &str = "1";

/// `stored($entry)`.
pub(crate) fn stored(record: &Timesheet) -> Result<Option<Object>, Thrown> {
    field(record.object(), FIELD)
}

/// `leaveOut()` and `include()`: only a record that had the switch keeps it
/// when it counts.
pub(crate) fn switch(
    record: &Timesheet,
    stored: Option<Object>,
    counts: bool,
) -> Result<(), Thrown> {
    let field = match stored {
        Some(field) => field,
        None if counts => return Ok(()),
        None => construct(TIMESHEET_META, &[])?,
    };
    write(&field, "name", FIELD.into())?;
    set_value(&field, if counts { ON } else { OFF }.into())?;
    write(&field, "visible", false.into())?;
    set_field(record.object(), &field)
}

/// `isLeftOut($entry)`.
pub(crate) fn is_left_out(record: &Timesheet) -> Result<bool, Thrown> {
    let Some(field) = stored(record)? else {
        return Ok(false);
    };
    Ok(text(&value(&field)?).as_deref() == Some(OFF))
}
