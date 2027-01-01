//! `Controller/OverviewController.php`.

use std::sync::Arc;

use kimai_rs::error::throwable;
use kimai_rs::plugin::Plugin as _;
use kimai_rs::services::Services;
use php2rs_compatibility_tools::value::{Key, PhpArray, Thrown, Value, php_array};
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::controller_resolver::Class;
use symfony_http_kernel::exception::Throwable;

use super::numbers;
use crate::domain::units::{amount, seconds};
use crate::film::Film;
use crate::model::{Engagement, local_date};
use crate::page::{OWN, Page, can_manage};
use crate::{Drehzettel, UPDATE_CHECK};

const CLASS: &str = "KimaiPlugin\\DrehzettelBundle\\Controller\\OverviewController";

pub(crate) fn class(services: &Arc<Services>) -> Class {
    Class::new(CLASS).with_method(numbers(services, CLASS, "index", &[], index))
}

/// `totalsByEngagement()` for one engagement. The page shows no sums if they
/// cannot be calculated.
fn total(film: &Film<'_>, engagement: &Engagement) -> Value {
    let total = match film.total(engagement) {
        Ok(total) => total,
        Err(error) => {
            let (id, error) = (engagement.id, error.message.to_string_lossy());
            tracing::error!("Drehzettel: totals of engagement {id} failed: {error}");
            return Value::Null;
        }
    };
    let or_null = |cents: Option<i64>| cents.map_or(Value::Null, |cents| amount(cents).into());
    let account = total.account.map_or(Value::Null, |account| {
        php_array![
            "seconds" => seconds(account.minutes),
            "value" => or_null(account.cents),
        ]
        .into()
    });
    php_array![
        "work" => seconds(total.sums.work),
        "surcharges" => seconds(total.sums.surcharges()),
        "pay" => or_null(engagement.has_pay().then_some(total.sums.cents)),
        "account" => account,
    ]
    .into()
}

/// `azvByEngagement()` for one engagement.
fn azv(film: &Film<'_>, engagement: &Engagement) -> Result<Option<Value>, Thrown> {
    let balance = film.current_azv(engagement)?;
    let value = php_array![
        "remaining" => balance.remaining(),
        "remainingDays" => balance.remaining_days(),
    ];
    Ok(balance.is_eligible.then(|| value.into()))
}

/// `index()`.
fn index(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    let page = Page::new(services, request, OWN)?;
    let (store, film) = (page.store(), page.film());
    let manages = can_manage(services)?;
    let engagements = if manages {
        store.all_engagements()
    } else {
        store.engagements_of(page.user.id())
    };
    let engagements = engagements.map_err(throwable)?;
    let (mut balances, mut totals) = (PhpArray::new(), PhpArray::new());
    let mut rows = Vec::new();
    for engagement in &engagements {
        if let Some(balance) = azv(&film, engagement).map_err(throwable)? {
            balances.insert(Key::Int(engagement.id), balance);
        }
        totals.insert(Key::Int(engagement.id), total(&film, engagement));
        rows.push(engagement.value().map_err(throwable)?);
    }
    let today = local_date("today").map_err(throwable)?;
    let is_checked = services.configuration.find(UPDATE_CHECK);
    let parameters = php_array![
        "page_setup" => page.setup("drehzettel_overview", None, PhpArray::new())?,
        "engagements" => PhpArray::list(rows),
        "manages" => manages,
        "today" => Value::new_object(today),
        "azv" => balances,
        "totals" => totals,
        "version" => Drehzettel.metadata().version,
        "update_check" => is_checked.is_truthy(),
    ];
    page.render("overview", parameters)
}
