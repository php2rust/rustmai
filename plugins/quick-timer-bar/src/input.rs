//! `Service/EntryInputReader.php` and `Model/EntryInput.php`: what the user
//! sent.

use inline_edit::choices::{Choices, fits, tag_names, with_id};
use inline_edit::trim;
use kimai_rs::controller::number_of;
use kimai_rs::doctrine::entity::id_of;
use kimai_rs::error::throwable;
use kimai_rs::repository::tag;
use kimai_rs::timesheet::record::BillableMode;
use php2rs_compatibility_tools::value::ops::to_int;
use php2rs_compatibility_tools::value::{Object, Thrown, Value};
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_kernel::exception::Throwable;

use crate::entry::billable_mode;

/// The values of a record.
pub(crate) struct Input {
    pub(crate) project: Object,
    pub(crate) activity: Object,
    pub(crate) description: String,
    pub(crate) tags: Vec<Object>,
    pub(crate) new_tags: Vec<String>,
    pub(crate) billable: BillableMode,
}

/// `(string) $request->request->get($name)`.
pub(crate) fn sent(request: &RequestHandle, name: &str) -> Result<String, Throwable> {
    let value = request.with(|request| request.request().get(name, Value::Null));
    let value = value.map_err(throwable)?.to_php_string();
    Ok(value.unwrap_or_default().to_string_lossy().into_owned())
}

/// `$request->request->getInt($name)`.
pub(crate) fn sent_number(request: &RequestHandle, name: &str) -> Result<i64, Throwable> {
    request.with(|request| number_of(request.request(), name))
}

/// `getTags($request)`: the known tags with these ids.
fn sent_tags(request: &RequestHandle, choices: &Choices<'_>) -> Result<Vec<Object>, Throwable> {
    let known = choices.database.manager();
    let known = known.and_then(|manager| tag::visible(manager, None));
    let known = known.map_err(throwable)?;
    let sent = request.with(|request| request.request().all_of("tags"));
    let sent = sent.map_err(throwable)?;
    let ids = sent.values().filter(|id| !matches!(id, Value::Array(_)));
    let tags = ids.map(|id| {
        let id = to_int(id);
        for tag in &known {
            if id_of(tag)? == Some(id) {
                return Ok(Some(tag.clone()));
            }
        }
        Ok(None)
    });
    let tags = tags
        .collect::<Result<Vec<_>, Thrown>>()
        .map_err(throwable)?;
    Ok(tags.into_iter().flatten().collect())
}

/// `read($request, $user)`: nothing, if the user cannot select the project
/// with this activity.
pub(crate) fn read(
    request: &RequestHandle,
    choices: &Choices<'_>,
) -> Result<Option<Input>, Throwable> {
    let project = choices.project(sent_number(request, "project")?);
    let project = project.map_err(throwable)?;
    let activities = choices.activities(&[]).map_err(throwable)?;
    let activity = with_id(activities, sent_number(request, "activity")?);
    let (Some(project), Some(activity)) = (project, activity.map_err(throwable)?) else {
        return Ok(None);
    };
    if !fits(&activity, &project).map_err(throwable)? {
        return Ok(None);
    }
    Ok(Some(Input {
        project,
        activity,
        description: trim(&sent(request, "description")?).to_owned(),
        tags: sent_tags(request, choices)?,
        new_tags: tag_names(&sent(request, "new_tags")?),
        billable: billable_mode(&sent(request, "billable")?),
    }))
}
