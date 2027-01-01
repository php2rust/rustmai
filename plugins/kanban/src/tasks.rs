//! `Controller/TaskController.php`: the changes of the tasks.

use std::sync::Arc;

use kimai_rs::controller::{Body, action, signed_in, url};
use kimai_rs::date_time_factory::modify;
use kimai_rs::doctrine::RequestDatabase;
use kimai_rs::error::throwable;
use kimai_rs::services::Services;
use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::date::object::thrown;
use php2rs_compatibility_tools::value::ops::to_int;
use php2rs_compatibility_tools::value::{PhpArray, Thrown, Value, php_array};
use symfony_http_foundation::binary_file_response::{self, FileArgument};
use symfony_http_foundation::file_bag::uploaded_file;
use symfony_http_foundation::header_utils::DISPOSITION_INLINE;
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::response::Response;
use symfony_http_foundation::uploaded_file::UploadedFile;
use symfony_http_kernel::controller::Parameter;
use symfony_http_kernel::controller_resolver::Class;
use symfony_http_kernel::exception::{HttpArgs, HttpException, Throwable};

use crate::boards::{invalid, json, position, refuse, resolve, sent, sent_words, success};
use crate::files::{MAX_SIZE, MIME_TYPES, Storage};
use crate::store::{Attachment, Item, List, Task, insert, next_position, or_null, reorder};
use crate::tracking::Tracking;
use crate::{CREATE, DELETE, EDIT, VIEW};

const CLASS: &str = "KimaiPlugin\\KanbanBundle\\Controller\\TaskController";
const NOT_FOUND: i64 = 404;
const SERVER_ERROR: i64 = 500;
const NO_TITLE: &str = "kanban.task.title_required";
const NO_TEXT: &str = "kanban.checklist.text_required";
const INVALID_FILE: &str = "kanban.attachment.invalid_file";
/// The fields and the columns of the days.
const DATES: [(&str, &str); 3] = [
    ("startDate", "start_date"),
    ("dueDate", "due_date"),
    ("endDate", "end_date"),
];

pub(crate) fn class(services: &Arc<Services>) -> Class {
    let one = |name| Parameter::new(name).typed("string");
    let of =
        |parameter, name, body: Body| action(services, CLASS, name, vec![one(parameter)], body);
    let task = |name, body: Body| of("task", name, body);
    let item = |name, body: Body| of("item", name, body);
    let log = vec![one("task"), one("timesheet")];
    Class::new(CLASS)
        .with_method(of("list", "create", create))
        .with_method(task("show", show))
        .with_method(task("update", update))
        .with_method(task("move", move_task))
        .with_method(task("start", start))
        .with_method(task("pause", pause))
        .with_method(task("logTime", log_time))
        .with_method(action(services, CLASS, "deleteLog", log, delete_log))
        .with_method(task("delete", delete))
        .with_method(task("createChecklistItem", create_item))
        .with_method(item("createChecklistChildItem", create_child))
        .with_method(item("toggleChecklistItem", toggle_item))
        .with_method(item("deleteChecklistItem", delete_item))
        .with_method(task("uploadAttachment", upload))
        .with_method(of("attachment", "attachmentFile", attachment_file))
        .with_method(of("attachment", "deleteAttachment", delete_attachment))
}

fn execute(services: &Services, sql: &str, values: &PhpArray) -> Result<(), Throwable> {
    let changed = services.database.execute(sql, values);
    changed.map(|_| ()).map_err(throwable)
}

/// The task of the route, for a user who can change it.
fn task_of(services: &Services, arguments: &[Value]) -> Result<Task, Throwable> {
    resolve(services, arguments.get(1), Task::with_id, &[VIEW, EDIT])
}

/// The line of a checklist that the route names, for a user who can change it.
fn item_of(services: &Services, arguments: &[Value]) -> Result<Item, Throwable> {
    resolve(services, arguments.get(1), Item::with_id, &[VIEW, EDIT])
}

/// `serializeAttachment($attachment)`.
fn attachment_value(services: &Services, attachment: &Attachment) -> Result<Value, Throwable> {
    let parameters = php_array!["attachment" => attachment.id];
    let value = php_array![
        "id" => attachment.id,
        "url" => url(services, "kanban_attachment_file", parameters)?,
        "originalName" => attachment.name.as_str(),
        "mimeType" => attachment.mime_type.as_str(),
        "size" => attachment.size,
    ];
    Ok(value.into())
}

/// `serializeTask($task)`.
fn task_value(task: &Task) -> PhpArray {
    let [start, due, end] = &task.dates;
    php_array![
        "id" => task.id,
        "title" => task.title.as_str(),
        "description" => or_null(task.description.as_deref()),
        "listId" => task.list,
        "position" => task.position,
        "startDate" => or_null(start.as_deref()),
        "dueDate" => or_null(due.as_deref()),
        "endDate" => or_null(end.as_deref()),
        "isDone" => task.is_done,
        "isRunning" => task.running.is_some(),
        "totalWorkedSeconds" => task.worked,
        "checklistProgress" => task.progress_value(),
    ]
}

/// The lines of the checklist, each with the lines below it.
fn checklist(database: &RequestDatabase, task: i64) -> Result<PhpArray, Thrown> {
    let items = Item::all(database, task)?;
    let below = |parent: Option<i64>| items.iter().filter(move |item| item.parent == parent);
    let lines = below(None).map(|item| {
        let children = below(Some(item.id)).map(|child| Value::from(child.value()));
        let mut line = item.value();
        line.insert("children", PhpArray::list(children).into());
        Value::from(line)
    });
    Ok(PhpArray::list(lines))
}

fn reload(services: &Services, id: i64) -> Result<Task, Throwable> {
    let task = Task::with_id(&services.database, id).map_err(throwable)?;
    let gone = || HttpException::not_found(HttpArgs::message("The task is gone.")).throwable();
    task.ok_or_else(gone)
}

/// `serializeTask($task, true)` of the task as it is stored.
fn answer(services: &Services, id: i64) -> Result<Response, Throwable> {
    let database = &services.database;
    let task = reload(services, id)?;
    let tracking = Tracking {
        database,
        task: &task,
    };
    let attachments = Attachment::all(database, id).map_err(throwable)?;
    let attachments: Result<Vec<_>, _> = attachments
        .iter()
        .map(|attachment| attachment_value(services, attachment))
        .collect();
    let mut value = task_value(&task);
    let lines = checklist(database, id).map_err(throwable)?;
    value.insert("checklist", lines.into());
    value.insert("timeLog", tracking.value().map_err(throwable)?.into());
    value.insert("attachments", PhpArray::list(attachments?).into());
    json(value, 200)
}

/// `create($list, $request)`.
fn create(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let list = resolve(services, arguments.get(1), List::with_id, &[VIEW, CREATE])?;
    let title = sent_words(request, "title")?;
    if title.is_empty() {
        return invalid(NO_TITLE);
    }
    let user = signed_in(services)?;
    let database = &services.database;
    let sql = "SELECT MAX(position) AS position FROM kimai_kanban_tasks WHERE list_id = ?";
    let position = next_position(database, sql, list.id).map_err(throwable)?;
    let sql = "INSERT INTO kimai_kanban_tasks \
               (list_id, created_by_id, title, position, is_done, created_at) \
               VALUES (?, ?, ?, ?, 0, UTC_TIMESTAMP())";
    let id = insert(
        database,
        sql,
        &php_array![list.id, user.id(), title, position],
    );
    let task = reload(services, id.map_err(throwable)?)?;
    json(task_value(&task), 200)
}

/// `show($task)`.
fn show(
    services: &Arc<Services>,
    _: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let task = resolve(services, arguments.get(1), Task::with_id, &[VIEW])?;
    answer(services, task.id)
}

/// The text of a field, if the request has the field.
fn sent_field(request: &RequestHandle, name: &str) -> Result<Option<String>, Throwable> {
    if request.with(|request| request.request().has(name)) {
        sent(request, name).map(Some)
    } else {
        Ok(None)
    }
}

/// If PHP takes this text for `true`.
fn is_true(text: &str) -> bool {
    !matches!(text, "" | "0")
}

/// `update($task, $request)`.
fn update(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let task = task_of(services, arguments)?;
    let mut changes: Vec<(&str, Value)> = Vec::new();
    if sent_field(request, "title")?.is_some() {
        let title = sent_words(request, "title")?;
        if title.is_empty() {
            return invalid(NO_TITLE);
        }
        changes.push(("title", title.into()));
    }
    if let Some(description) = sent_field(request, "description")? {
        let description = Some(description).filter(|text| is_true(text));
        changes.push(("description", or_null(description)));
    }
    for (field, column) in DATES {
        if let Some(date) = sent_field(request, field)? {
            let date = if is_true(&date) {
                let date = DateTimeImmutable::new(&date, None);
                date.map_err(throwable)?.format("Y-m-d").into()
            } else {
                Value::Null
            };
            changes.push((column, date));
        }
    }
    if let Some(is_done) = sent_field(request, "isDone")? {
        changes.push(("is_done", i64::from(is_true(&is_done)).into()));
    }
    if !changes.is_empty() {
        let columns: Vec<_> = changes
            .iter()
            .map(|(column, _)| format!("{column} = ?"))
            .collect();
        let sql = format!(
            "UPDATE kimai_kanban_tasks SET {} WHERE id = ?",
            columns.join(", ")
        );
        let values = changes.into_iter().map(|(_, value)| value);
        execute(
            services,
            &sql,
            &PhpArray::list(values.chain([task.id.into()])),
        )?;
    }
    answer(services, task.id)
}

/// `move($task, $request)`: to another place, or to another list.
fn move_task(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let task = task_of(services, arguments)?;
    let list = sent_field(request, "listId")?;
    let position = position(request)?;
    let database = &services.database;
    let target = if let Some(id) = list {
        let list = List::with_id(database, to_int(&id.into())).map_err(throwable)?;
        let Some(list) = list.filter(|list| list.board == task.board) else {
            return refuse("kanban.list.not_found", NOT_FOUND);
        };
        list.id
    } else {
        task.list
    };
    let tasks = Task::of_board(database, task.board).map_err(throwable)?;
    let others = tasks.iter().filter(|other| other.list == target);
    let others = others.map(|other| other.id).filter(|id| *id != task.id);
    let sql = "UPDATE kimai_kanban_tasks SET position = ? WHERE id = ?";
    reorder(database, sql, others.collect(), (task.id, position)).map_err(throwable)?;
    let sql = "UPDATE kimai_kanban_tasks SET list_id = ? WHERE id = ?";
    execute(services, sql, &php_array![target, task.id])?;
    success()
}

/// Changes the records of the task of the route, and gives the task.
fn track(
    services: &Services,
    arguments: &[Value],
    change: impl FnOnce(&Tracking<'_>) -> Result<Result<(), &'static str>, Thrown>,
) -> Result<Response, Throwable> {
    let task = task_of(services, arguments)?;
    let tracking = Tracking {
        database: &services.database,
        task: &task,
    };
    match change(&tracking).map_err(throwable)? {
        Ok(()) => answer(services, task.id),
        Err(reason) => invalid(reason),
    }
}

/// `start($task)`.
fn start(
    services: &Arc<Services>,
    _: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let user = signed_in(services)?;
    track(services, arguments, |tracking| tracking.start(&user))
}

/// `pause($task)`.
#[expect(
    clippy::redundant_closure_for_method_calls,
    reason = "the method itself does not have the lifetimes that `track` asks for"
)]
fn pause(
    services: &Arc<Services>,
    _: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    track(services, arguments, |tracking| tracking.pause())
}

/// The begin and the end on a day. An end that is not after the begin is on
/// the next day.
fn period([date, begin, end]: &[String; 3]) -> Result<[DateTimeImmutable; 2], Thrown> {
    let at = |time: &str| {
        let text = format!("{date} {time}");
        DateTimeImmutable::new(&text, None).map_err(|error| thrown(&error))
    };
    let (begin, mut end) = (at(begin)?, at(end)?);
    if end <= begin {
        end = modify(&end, "+1 day")?;
    }
    Ok([begin, end])
}

/// `logTime($task, $request)`.
fn log_time(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    task_of(services, arguments)?;
    let fields = [
        sent(request, "date")?,
        sent(request, "startTime")?,
        sent(request, "endTime")?,
    ];
    if fields.iter().any(String::is_empty) {
        return invalid("kanban.task.log.fields_required");
    }
    let Ok([begin, end]) = period(&fields) else {
        return invalid("kanban.task.log.invalid_time");
    };
    let user = signed_in(services)?;
    track(services, arguments, |tracking| {
        tracking.log(&user, &begin, &end)
    })
}

/// `deleteLog($task, $timesheet)`.
fn delete_log(
    services: &Arc<Services>,
    _: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let task = resolve(services, arguments.get(1), Task::with_id, &[])?;
    let database = &services.database;
    let tracking = Tracking {
        database,
        task: &task,
    };
    let find = |_: &RequestDatabase, id| tracking.record(id);
    let record = resolve(services, arguments.get(2), find, &[VIEW, EDIT])?;
    let id = record.id().map_err(throwable)?;
    let known = tracking.records().map_err(throwable)?;
    let is_known = known.iter().any(|known| known.id().ok() == Some(id));
    if !is_known {
        return refuse("kanban.task.log.not_found", NOT_FOUND);
    }
    if let Err(reason) = tracking.delete(&record).map_err(throwable)? {
        return invalid(reason);
    }
    answer(services, task.id)
}

/// `delete($task)`: the database deletes what belongs to it, but not its
/// records.
fn delete(
    services: &Arc<Services>,
    _: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let task = resolve(services, arguments.get(1), Task::with_id, &[VIEW, DELETE])?;
    let sql = "DELETE FROM kimai_kanban_tasks WHERE id = ?";
    execute(services, sql, &php_array![task.id])?;
    success()
}

/// Adds a line to the checklist of a task, below another line if there is a
/// parent.
fn add_item(
    services: &Services,
    request: &RequestHandle,
    task: i64,
    parent: Option<i64>,
) -> Result<Response, Throwable> {
    let text = sent_words(request, "text")?;
    if text.is_empty() {
        return invalid(NO_TEXT);
    }
    let database = &services.database;
    let position = if let Some(parent) = parent {
        let sql = "SELECT MAX(position) AS position FROM kimai_kanban_checklist_items \
                   WHERE parent_id = ?";
        next_position(database, sql, parent)
    } else {
        let sql = "SELECT MAX(position) AS position FROM kimai_kanban_checklist_items \
                   WHERE task_id = ? AND parent_id IS NULL";
        next_position(database, sql, task)
    };
    let position = position.map_err(throwable)?;
    let sql = "INSERT INTO kimai_kanban_checklist_items \
               (task_id, parent_id, text, is_checked, position) VALUES (?, ?, ?, 0, ?)";
    let values = php_array![task, or_null(parent), text.as_str(), position];
    let id = insert(database, sql, &values).map_err(throwable)?;
    let mut value = php_array!["id" => id, "text" => text, "checked" => false];
    if let Some(parent) = parent {
        value.insert("parentId", parent.into());
    }
    let progress = reload(services, task)?.progress_value();
    value.insert("progress", progress.into());
    json(value, 200)
}

/// `createChecklistItem($task, $request)`.
fn create_item(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let task = task_of(services, arguments)?;
    add_item(services, request, task.id, None)
}

/// `createChecklistChildItem($item, $request)`.
fn create_child(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let item = item_of(services, arguments)?;
    add_item(services, request, item.task, Some(item.id))
}

/// `toggleChecklistItem($item)`.
fn toggle_item(
    services: &Arc<Services>,
    _: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let item = item_of(services, arguments)?;
    let sql = "UPDATE kimai_kanban_checklist_items SET is_checked = ? WHERE id = ?";
    let values = php_array![i64::from(!item.is_checked), item.id];
    execute(services, sql, &values)?;
    let value = php_array![
        "id" => item.id,
        "checked" => !item.is_checked,
        "progress" => reload(services, item.task)?.progress_value(),
    ];
    json(value, 200)
}

/// `deleteChecklistItem($item)`.
fn delete_item(
    services: &Arc<Services>,
    _: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let item = item_of(services, arguments)?;
    let sql = "DELETE FROM kimai_kanban_checklist_items WHERE id = ?";
    execute(services, sql, &php_array![item.id])?;
    let progress = reload(services, item.task)?.progress_value();
    json(php_array!["success" => true, "progress" => progress], 200)
}

/// `uploadAttachment($task, $request)`.
fn upload(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let task = task_of(services, arguments)?;
    let file = request.with(|request| request.files().get("file", Value::Null));
    let file = uploaded_file(&file).filter(|file| file.is_valid());
    let Some(file) = file else {
        return invalid(INVALID_FILE);
    };
    store_file(services, &task, file)
}

fn store_file(
    services: &Services,
    task: &Task,
    file: &UploadedFile,
) -> Result<Response, Throwable> {
    let mime_type = file.file().get_mime_type().map_err(throwable)?;
    let mime_type = mime_type.filter(|name| MIME_TYPES.contains(&name.as_str()));
    let Some(mime_type) = mime_type else {
        return invalid("kanban.attachment.unsupported_type");
    };
    let size = file.file().get_size().map_err(throwable)?;
    let size = size.unwrap_or_default();
    if size > MAX_SIZE {
        return invalid("kanban.attachment.too_large");
    }
    let name = file.get_client_original_name().clone();
    let stored = match Storage::new(&services.config().data_dir).save(file)? {
        Ok(stored) => stored,
        Err(reason) => return refuse(&reason, SERVER_ERROR),
    };
    let user = signed_in(services)?;
    let sql = "INSERT INTO kimai_kanban_task_attachments \
               (task_id, uploaded_by_id, filename, original_name, mime_type, size, created_at) \
               VALUES (?, ?, ?, ?, ?, ?, UTC_TIMESTAMP())";
    let values = php_array![
        task.id,
        user.id(),
        stored,
        Value::String(name),
        mime_type,
        size
    ];
    let id = insert(&services.database, sql, &values).map_err(throwable)?;
    let attachment = Attachment::with_id(&services.database, id).map_err(throwable)?;
    let attachment = attachment.ok_or_else(missing)?;
    let value = attachment_value(services, &attachment)?;
    json(value.as_array().cloned().unwrap_or_default(), 200)
}

fn missing() -> Throwable {
    HttpException::not_found(HttpArgs::message("Not Found")).throwable()
}

/// `attachmentFile($attachment)`: the picture.
fn attachment_file(
    services: &Arc<Services>,
    _: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let attachment = resolve(services, arguments.get(1), Attachment::with_id, &[VIEW])?;
    let path = Storage::new(&services.config().data_dir).path(&attachment.file);
    if !path.is_file() {
        return Err(missing());
    }
    let file = FileArgument::Path(path.into_os_string().into_encoded_bytes());
    let headers = [("Content-Type", attachment.mime_type.as_str())];
    let response = binary_file_response::new(file, 200, headers, true, None, false, true);
    let mut response = response.map_err(throwable)?;
    response
        .set_content_disposition(
            DISPOSITION_INLINE.as_bytes(),
            attachment.name.as_bytes(),
            b"",
        )
        .map_err(throwable)?;
    Ok(response)
}

/// `deleteAttachment($attachment)`.
fn delete_attachment(
    services: &Arc<Services>,
    _: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let find = Attachment::with_id;
    let attachment = resolve(services, arguments.get(1), find, &[VIEW, EDIT])?;
    Storage::new(&services.config().data_dir).delete(&attachment.file);
    let sql = "DELETE FROM kimai_kanban_task_attachments WHERE id = ?";
    execute(services, sql, &php_array![attachment.id])?;
    success()
}
