//! `Twig/MonthLockExtension.php`.

use kimai_rs::twig::functions::services;
use php2rs_compatibility_tools::value::ops::to_int;
use php2rs_compatibility_tools::value::{Key, PhpArray, Value};
use twig::Error;
use twig::runtime::Call;

use crate::store::Store;

/// The id of a user, who can be an entity or the signed-in user.
fn id_of(user: &Value) -> Result<i64, Error> {
    let id = user
        .as_object()
        .and_then(|user| user.call_method("getId", &[]));
    Ok(id.transpose()?.as_ref().map_or(0, to_int))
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
