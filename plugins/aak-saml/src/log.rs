//! `Service/SamlClaimsLogger.php` and `Repository/AakSamlClaimsLogRepository.php`.

use kimai_rs::date_time_factory::utc_date;
use kimai_rs::doctrine::RequestDatabase;
use kimai_rs::doctrine::entity::{read_text, write};
use php2rs_compatibility_tools::value::{Object, PhpArray, Thrown, Value, php_array};
use php2rs_doctrine_orm::query::context::HYDRATE_OBJECT;
use php2rs_doctrine_orm::run_now::run_now;

use crate::entity::{CLAIMS_LOG, new_log};

/// `getLatestUserLog($user, $success)`, for the name of the user.
pub(crate) fn latest(
    database: &RequestDatabase,
    username: &str,
    is_success: bool,
) -> Result<Option<Object>, Thrown> {
    let logs = database.manager()?.get_repository(CLAIMS_LOG)?;
    let criteria = php_array!["samlUserEmail" => username, "loginSuccess" => is_success];
    let order = php_array!["loggedAt" => "DESC"];
    run_now(logs.find_one_by(&criteria, Some(&order)))
}

/// `getAakSamlClaimsLogs()`: the last log of each user.
pub(crate) fn latest_of_all(database: &RequestDatabase) -> Result<Vec<Object>, Thrown> {
    let query = database
        .manager()?
        .create_query(include_str!("latest_logs.dql"));
    let Value::Array(logs) = run_now(query.get_result(HYDRATE_OBJECT))? else {
        return Ok(Vec::new());
    };
    Ok(logs
        .values()
        .filter_map(Value::as_object)
        .cloned()
        .collect())
}

/// `logClaims($user, $success, $claims, $exception)`. Claims that did not
/// change only get the time of the sign-in.
pub(crate) fn log_claims(
    database: &RequestDatabase,
    username: &str,
    claims: PhpArray,
    error: Option<&Thrown>,
) -> Result<(), Thrown> {
    let log = new_log(username, claims, error)?;
    let latest = latest(database, username, error.is_none())?;
    let hash = read_text(&log, "claimsHash")?;
    let log = match latest {
        Some(latest) if error.is_none() && read_text(&latest, "claimsHash")? == hash => {
            write(
                &latest,
                "lastSamlLoginAt",
                Value::new_object(utc_date("now")?),
            )?;
            latest
        }
        _ => log,
    };
    let manager = database.manager()?;
    manager.persist(&log)?;
    run_now(manager.flush())
}
