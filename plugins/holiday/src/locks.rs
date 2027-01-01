//! `Twig/MonthLockExtension.php`.

use kimai_rs::doctrine::entity;
use kimai_rs::twig::functions::services;
use kimai_rs::user::User;
use php2rs_compatibility_tools::value::ops::to_int;
use php2rs_compatibility_tools::value::{Key, PhpArray, Thrown, Value};
use twig::Error;
use twig::runtime::Call;

use crate::store::Store;

/// The id of a user, who can be an entity or a plain value.
pub(crate) fn id_of(user: &Value) -> Result<i64, Thrown> {
    let Some(user) = user.as_object() else {
        return Ok(0);
    };
    if let Some(user) = user.downcast_ref::<User>() {
        return Ok(user.id());
    }
    Ok(entity::id_of(user)?.unwrap_or_default())
}

/// `holiday_month_locks($user, $year)`: if the absences of each month are
/// locked.
#[expect(
    clippy::needless_pass_by_value,
    reason = "Twig calls each function like this"
)]
pub(crate) fn months(call: &Call<'_>, arguments: Vec<Value>) -> Result<Value, Error> {
    let [user, year] = arguments.as_slice() else {
        return Err(Error::logic("The function needs a user and a year."));
    };
    let services = services(call)?;
    let locks = Store(&services.database).locks(id_of(user)?, to_int(year))?;
    let locks = locks
        .into_iter()
        .map(|(month, is_locked)| (Key::Int(month), is_locked.into()));
    Ok(locks.collect::<PhpArray>().into())
}
