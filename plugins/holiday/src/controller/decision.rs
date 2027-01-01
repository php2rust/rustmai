//! The decisions of `Controller/AbsenceController.php`: a user approves or
//! rejects absences, and can take that back.

use std::collections::HashSet;
use std::sync::Arc;

use kimai_rs::controller::access_denied;
use kimai_rs::doctrine::entity::text;
use kimai_rs::error::throwable;
use kimai_rs::services::Services;
use php2rs_compatibility_tools::value::ops::to_int;
use php2rs_compatibility_tools::value::{PhpArray, Value, php_array};
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::exception::Throwable;

use super::absence::{PERMISSION, list};
use super::absence_form::find;
use super::id;
use crate::access::{not_found, require};
use crate::approval::Approval;
use crate::error::Problem;
use crate::model::{Absence, Status, current_year, year_of};
use crate::page::{Page, Target};
use crate::settings::Settings;
use crate::undo::Undo;

/// The name of the token for the decisions.
pub(crate) const TOKEN: &str = "holiday_absence_action";
const MAX_ABSENCES: usize = 500;
const CONFLICT: i64 = 409;
const UNPROCESSABLE: i64 = 422;

/// What the user decides.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Decision {
    Approve,
    Reject,
}

/// `listParameters($absence)`.
fn target(page: &Page<'_>, absence: Option<&Absence>) -> Target {
    match absence {
        Some(absence) => list(page, year_of(&absence.start), absence.user),
        None => list(page, current_year(), page.access.user.id()),
    }
}

/// The ids that the user sent.
fn sent(page: &Page<'_>) -> Result<Vec<i64>, Throwable> {
    let ids = page.request.with(|request| request.request().all_of("ids"));
    let ids = ids.map_err(throwable)?;
    let mut known = HashSet::new();
    let ids = ids.values().map(to_int);
    Ok(ids.filter(|id| known.insert(*id)).collect())
}

/// `loadSelected($request)`.
fn load(page: &Page<'_>, ids: &[i64]) -> Result<Vec<Absence>, Throwable> {
    if ids.is_empty() || ids.len() > MAX_ABSENCES {
        return Err(not_found("No absences selected"));
    }
    let absences = page.store().absences_with(ids).map_err(throwable)?;
    if absences.len() != ids.len() {
        return Err(not_found("Absence not found"));
    }
    Ok(absences)
}

/// `assertCanApproveAll($absences)`.
fn check(page: &Page<'_>, absences: &[Absence]) -> Result<(), Throwable> {
    for absence in absences {
        require(page.access.can_approve(absence.user)?)?;
    }
    Ok(())
}

/// The result of a step that the service can refuse.
fn is_done(result: Result<(), Problem>) -> Result<bool, Throwable> {
    match result {
        Ok(()) => Ok(true),
        Err(problem) => problem.key().map(|_| false),
    }
}

fn count(number: usize) -> PhpArray {
    php_array!["%count%" => i64::try_from(number).unwrap_or(i64::MAX)]
}

/// `bulkDecision($request, $approve)`. The user sent the ids, if there are
/// none here.
fn decide(
    services: &Arc<Services>,
    request: &RequestHandle,
    decision: Decision,
    ids: Option<&[i64]>,
) -> Result<Response, Throwable> {
    let page = Page::new(services, request, PERMISSION)?;
    page.check_token(TOKEN)?;
    let absences = match ids {
        Some(ids) => load(&page, ids)?,
        None => {
            let mut ids = sent(&page)?;
            ids.retain(|id| *id > 0);
            load(&page, &ids)?
        }
    };
    check(&page, &absences)?;
    let settings = Settings::load(&services.database).map_err(throwable)?;
    let approval = Approval {
        services,
        settings: &settings,
    };
    let user = page.access.user.id();
    let target = target(&page, absences.first());
    let all = absences.len();
    let mut done = Vec::new();
    for mut absence in absences {
        if absence.status != Status::Requested {
            continue;
        }
        let result = match decision {
            Decision::Approve => approval.approve(&mut absence, user),
            Decision::Reject => approval.reject(&mut absence, user),
        };
        if is_done(result)? {
            done.push(absence);
        }
    }
    if done.is_empty() {
        let message = page.text("holiday.absence.bulk.none")?;
        return page.answer(&message, None, target, UNPROCESSABLE);
    }
    let key = match decision {
        Decision::Approve => "holiday.absence.bulk.approved",
        Decision::Reject => "holiday.absence.bulk.rejected",
    };
    let mut message = page.trans(key, &count(done.len()))?;
    let skipped = all - done.len();
    if skipped > 0 {
        message.push(' ');
        message += &page.trans("holiday.absence.bulk.skipped", &count(skipped))?;
    }
    let name = Undo(request).store(&done, user)?;
    let ids = done.iter().filter_map(|absence| absence.id);
    let token = services.csrf_tokens.get_token(TOKEN).map_err(throwable)?;
    let undo = php_array![
        "url" => page.url("holiday_absence_reopen", php_array!["action" => name])?,
        "token" => token.get_value(),
        "ids" => PhpArray::list(ids.map(Value::from)),
    ];
    page.success(&message, Some(undo), target)
}

/// `bulkApprove()`.
pub(super) fn approve_all(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    decide(services, request, Decision::Approve, None)
}

/// `bulkReject()`.
pub(super) fn reject_all(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    decide(services, request, Decision::Reject, None)
}

/// `approve($absence)`.
pub(super) fn approve(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let id = id(arguments);
    find(services, id)?;
    decide(services, request, Decision::Approve, Some(&[id]))
}

/// `reject($absence)`.
pub(super) fn reject(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let id = id(arguments);
    find(services, id)?;
    decide(services, request, Decision::Reject, Some(&[id]))
}

/// `reopen($action)`: takes a decision back, if the absence is still as it was
/// after the decision.
pub(super) fn reopen(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let page = Page::new(services, request, PERMISSION)?;
    page.check_token(TOKEN)?;
    let name = arguments.get(1).and_then(text).unwrap_or_default();
    let user = page.access.user.id();
    let Some(states) = Undo(request).take(&name, user)? else {
        let message = page.text("holiday.absence.undo.expired")?;
        return page.answer(&message, None, target(&page, None), CONFLICT);
    };
    let ids: Vec<_> = states.iter().map(|state| state.id).collect();
    if sent(&page)?.iter().any(|id| !ids.contains(id)) {
        return Err(access_denied(
            "Undo is limited to the absences of the action",
        ));
    }
    let absences = page.store().absences_with(&ids).map_err(throwable)?;
    check(&page, &absences)?;
    let settings = Settings::load(&services.database).map_err(throwable)?;
    let approval = Approval {
        services,
        settings: &settings,
    };
    let target = target(&page, absences.first());
    let mut done = 0;
    for mut absence in absences {
        let state = states.iter().find(|state| Some(state.id) == absence.id);
        let is_same = state.is_some_and(|state| state.is_that_of(&absence, user));
        if is_same && is_done(approval.request(&mut absence, false))? {
            done += 1;
        }
    }
    if done == 0 {
        let message = page.text("holiday.absence.undo.changed")?;
        return page.answer(&message, None, target, CONFLICT);
    }
    let mut message = page.trans("holiday.absence.bulk.reopened", &count(done))?;
    let changed = states.len() - done;
    if changed > 0 {
        message.push(' ');
        message += &page.trans("holiday.absence.undo.skipped", &count(changed))?;
    }
    page.success(&message, None, target)
}
