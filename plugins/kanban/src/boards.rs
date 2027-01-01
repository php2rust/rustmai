//! `Controller/BoardController.php`: the pages, and the changes of the lists.

use std::sync::Arc;

use kimai_rs::controller::{Body, action, deny_access_unless_granted, render};
use kimai_rs::doctrine::RequestDatabase;
use kimai_rs::doctrine::entity::{id, read_text, write};
use kimai_rs::doctrine::mapping::{ACTIVITY, PROJECT};
use kimai_rs::error::throwable;
use kimai_rs::services::Services;
use php2rs_compatibility_tools::regex::Pcre;
use php2rs_compatibility_tools::value::ops::to_int;
use php2rs_compatibility_tools::value::{Object, PhpArray, Thrown, Value, php_array};
use php2rs_doctrine_orm::object::construct;
use php2rs_doctrine_orm::run_now::run_now;
use symfony_http_foundation::json_response::JsonResponse;
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::controller::Parameter;
use symfony_http_kernel::controller_resolver::Class;
use symfony_http_kernel::exception::{HttpArgs, HttpException, Throwable};

use crate::store::{Board, List, Task, insert, next_position, or_null, reorder};
use crate::{DELETE, EDIT, VIEW};

const CLASS: &str = "KimaiPlugin\\KanbanBundle\\Controller\\BoardController";
/// The route of the page with all projects.
pub(crate) const PROJECTS: &str = "kanban_projects";
/// The lists of a new board.
const LISTS: [&str; 3] = ["A Fazer", "Em Andamento", "Concluído"];
const UNPROCESSABLE: i64 = 422;
const NO_TITLE: &str = "kanban.list.title_required";
const COLOR: &[u8] = b"/^#[0-9a-fA-F]{6}$/";
/// The brightness of a color that needs a black text.
const BRIGHT: i64 = 150;

pub(crate) fn class(services: &Arc<Services>) -> Class {
    let one = |name| vec![Parameter::new(name).typed("string")];
    let project = |name, body| action(services, CLASS, name, one("project"), body);
    let list = |name, body| action(services, CLASS, name, one("list"), body);
    Class::new(CLASS)
        .with_method(action(services, CLASS, "projects", vec![], projects))
        .with_method(project("projectBoard", project_board as Body))
        .with_method(project("projectList", project_list))
        .with_method(action(
            services,
            CLASS,
            "createList",
            one("board"),
            create_list,
        ))
        .with_method(list("renameList", rename_list as Body))
        .with_method(list("colorList", color_list))
        .with_method(list("reorderList", reorder_list))
        .with_method(list("deleteList", delete_list))
}

/// `$this->json($data, $status)`.
pub(crate) fn json(data: PhpArray, status: i64) -> Result<Response, Throwable> {
    JsonResponse::new(data.into(), status, Vec::<(&str, &str)>::new(), false)
        .map(Response::from)
        .map_err(throwable)
}

/// The answer with the key of a problem.
pub(crate) fn refuse(key: &str, status: i64) -> Result<Response, Throwable> {
    json(php_array!["error" => key], status)
}

/// The answer for a wrong value.
pub(crate) fn invalid(key: &str) -> Result<Response, Throwable> {
    refuse(key, UNPROCESSABLE)
}

pub(crate) fn success() -> Result<Response, Throwable> {
    json(php_array!["success" => true], 200)
}

/// `(string) $request->request->get($name)`.
pub(crate) fn sent(request: &RequestHandle, name: &str) -> Result<String, Throwable> {
    let value = request.with(|request| request.request().get(name, Value::Null));
    let value = value.map_err(throwable)?.to_php_string();
    Ok(value.unwrap_or_default().to_string_lossy().into_owned())
}

/// [`sent`] without the spaces around it.
pub(crate) fn sent_words(request: &RequestHandle, name: &str) -> Result<String, Throwable> {
    let text = sent(request, name)?;
    let text = text.trim_matches([' ', '\t', '\n', '\r', '\0', '\u{b}']);
    Ok(text.to_owned())
}

/// The entity that an argument of the route names, for a user with the rights.
pub(crate) fn resolve<T>(
    services: &Services,
    argument: Option<&Value>,
    find: impl FnOnce(&RequestDatabase, i64) -> Result<Option<T>, Thrown>,
    permissions: &[&str],
) -> Result<T, Throwable> {
    let id = argument.map_or(0, to_int);
    let found = find(&services.database, id).map_err(throwable)?;
    let message = "The entity was not found by EntityValueResolver.";
    let found =
        found.ok_or_else(|| HttpException::not_found(HttpArgs::message(message)).throwable())?;
    for permission in permissions {
        deny_access_unless_granted(services, permission)?;
    }
    Ok(found)
}

/// `projects()`: all visible projects.
fn projects(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    deny_access_unless_granted(services, VIEW)?;
    let find = || {
        let projects = services.database.manager()?.get_repository(PROJECT)?;
        let (criteria, order) = (php_array!["visible" => true], php_array!["name" => "ASC"]);
        run_now(projects.find_by(&criteria, Some(&order), None, None))
    };
    let projects = find().map_err(throwable)?;
    let projects = PhpArray::list(projects.into_iter().map(Value::Object));
    let parameters = php_array!["projects" => projects];
    render(
        services,
        request,
        "@Kanban/board/projects.html.twig",
        parameters,
    )
}

fn find_project(database: &RequestDatabase, id: i64) -> Result<Option<Object>, Thrown> {
    run_now(database.manager()?.find(PROJECT, id.into()))
}

/// `getOrCreateBoard($project)`: a new board has its own activity and three
/// lists.
fn board_of(database: &RequestDatabase, project: &Object) -> Result<Board, Thrown> {
    let project_id = id(project)?;
    let find = || Board::of_project(database, project_id);
    if let Some(board) = find()? {
        return Ok(board);
    }
    let name = read_text(project, "name")?;
    let manager = database.manager()?;
    run_now(manager.begin_transaction())?;
    let create = || {
        let activity = construct(ACTIVITY, &[])?;
        write(&activity, "name", format!("Kanban: {name}").into())?;
        write(&activity, "project", Value::Object(project.clone()))?;
        database.store(&activity)?;
        let sql = "INSERT INTO kimai_kanban_boards (project_id, activity_id, title, created_at) \
                   VALUES (?, ?, ?, UTC_TIMESTAMP())";
        let values = php_array![project_id, id(&activity)?, name.as_str()];
        let board = insert(database, sql, &values)?;
        for (position, title) in (0..).zip(LISTS) {
            List::add(database, board, title, position)?;
        }
        Ok(())
    };
    let created: Result<(), Thrown> = create();
    if let Err(error) = created {
        run_now(manager.rollback())?;
        return Err(error);
    }
    run_now(manager.commit())?;
    find()?.ok_or_else(|| Thrown::new("LogicException", "The project has no board.", 0))
}

/// The board for a template, with its project.
fn board_value(board: &Board, project: Object) -> PhpArray {
    php_array![
        "id" => board.id,
        "title" => board.title.as_str(),
        "project" => Value::Object(project),
    ]
}

/// `KanbanExtension::formatDuration($seconds)`.
fn duration(seconds: i64) -> String {
    format!("{:02}:{:02}", seconds / 3600, seconds % 3600 / 60)
}

/// `KanbanExtension::contrastColor($hex)`: black or white, for a text on this
/// color.
fn contrast(color: &str) -> &'static str {
    let part = |from: usize| {
        let part = color.get(from..from + 2);
        part.and_then(|part| i64::from_str_radix(part, 16).ok())
    };
    let brightness = || Some(part(1)? * 299 + part(3)? * 587 + part(5)? * 114);
    if brightness().is_none_or(|brightness| brightness >= BRIGHT * 1000) {
        "#000000"
    } else {
        "#ffffff"
    }
}

/// A task for the templates.
fn task_value(task: &Task) -> Value {
    let [start, due, _] = &task.dates;
    let list = php_array!["id" => task.list, "title" => task.list_title.as_str()];
    php_array![
        "id" => task.id,
        "title" => task.title.as_str(),
        "taskList" => list,
        "startDate" => or_null(start.as_deref()),
        "dueDate" => or_null(due.as_deref()),
        "done" => task.is_done,
        "running" => task.running.is_some(),
        "checklistProgress" => task.progress_value(),
        "workedTime" => duration(task.worked),
    ]
    .into()
}

/// `projectBoard($project)`.
fn project_board(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let project = resolve(services, arguments.get(1), find_project, &[VIEW])?;
    let database = &services.database;
    let board = board_of(database, &project).map_err(throwable)?;
    let tasks = Task::of_board(database, board.id).map_err(throwable)?;
    let lists = List::all(database, board.id).map_err(throwable)?;
    let lists = lists.iter().map(|list| {
        let tasks = tasks.iter().filter(|task| task.list == list.id);
        Value::from(php_array![
            "id" => list.id,
            "title" => list.title.as_str(),
            "color" => or_null(list.color.as_deref()),
            "contrastColor" => or_null(list.color.as_deref().map(contrast)),
            "tasks" => PhpArray::list(tasks.map(task_value)),
        ])
    });
    let mut value = board_value(&board, project);
    value.insert("lists", PhpArray::list(lists).into());
    let parameters = php_array!["board" => value];
    render(
        services,
        request,
        "@Kanban/board/kanban.html.twig",
        parameters,
    )
}

/// `projectList($project)`.
fn project_list(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let project = resolve(services, arguments.get(1), find_project, &[VIEW])?;
    let board = board_of(&services.database, &project).map_err(throwable)?;
    let tasks = Task::of_board(&services.database, board.id).map_err(throwable)?;
    let parameters = php_array![
        "board" => board_value(&board, project),
        "tasks" => PhpArray::list(tasks.iter().map(task_value)),
    ];
    render(
        services,
        request,
        "@Kanban/board/list.html.twig",
        parameters,
    )
}

/// `createList($board, $request)`.
fn create_list(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let board = resolve(services, arguments.get(1), Board::with_id, &[VIEW, EDIT])?;
    let title = sent_words(request, "title")?;
    if title.is_empty() {
        return invalid(NO_TITLE);
    }
    let database = &services.database;
    let sql = "SELECT MAX(position) AS position FROM kimai_kanban_lists WHERE board_id = ?";
    let position = next_position(database, sql, board.id).map_err(throwable)?;
    let id = List::add(database, board.id, &title, position).map_err(throwable)?;
    json(php_array!["id" => id, "title" => title], 200)
}

/// The list of the route, for a user who can change it.
fn list_of(services: &Services, arguments: &[Value]) -> Result<List, Throwable> {
    resolve(services, arguments.get(1), List::with_id, &[VIEW, EDIT])
}

/// `renameList($list, $request)`.
fn rename_list(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let list = list_of(services, arguments)?;
    let title = sent_words(request, "title")?;
    if title.is_empty() {
        return invalid(NO_TITLE);
    }
    let sql = "UPDATE kimai_kanban_lists SET title = ? WHERE id = ?";
    let changed = services
        .database
        .execute(sql, &php_array![title.as_str(), list.id]);
    changed.map_err(throwable)?;
    json(php_array!["id" => list.id, "title" => title], 200)
}

/// `colorList($list, $request)`.
fn color_list(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let list = list_of(services, arguments)?;
    let color = sent(request, "color")?;
    let pattern = Pcre::new(COLOR).map_err(throwable)?;
    if !color.is_empty() && !pattern.is_match(color.as_bytes()).map_err(throwable)? {
        return invalid("kanban.list.invalid_color");
    }
    let color = Some(color).filter(|color| !color.is_empty());
    let sql = "UPDATE kimai_kanban_lists SET color = ? WHERE id = ?";
    let changed = services
        .database
        .execute(sql, &php_array![or_null(color.as_deref()), list.id]);
    changed.map_err(throwable)?;
    json(php_array!["id" => list.id, "color" => or_null(color)], 200)
}

/// `reorderList($list, $request)`.
fn reorder_list(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let list = list_of(services, arguments)?;
    let position = position(request)?;
    let database = &services.database;
    let lists = List::all(database, list.board).map_err(throwable)?;
    let others = lists.iter().map(|list| list.id);
    let others = others.filter(|id| *id != list.id).collect();
    let sql = "UPDATE kimai_kanban_lists SET position = ? WHERE id = ?";
    reorder(database, sql, others, (list.id, position)).map_err(throwable)?;
    success()
}

/// `(int) $request->request->get('position', 0)`.
pub(crate) fn position(request: &RequestHandle) -> Result<i64, Throwable> {
    Ok(to_int(&sent(request, "position")?.into()))
}

/// `deleteList($list)`: the database deletes the tasks too.
fn delete_list(
    services: &Arc<Services>,
    _: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let list = resolve(services, arguments.get(1), List::with_id, &[VIEW, DELETE])?;
    let sql = "DELETE FROM kimai_kanban_lists WHERE id = ?";
    let deleted = services.database.execute(sql, &php_array![list.id]);
    deleted.map_err(throwable)?;
    success()
}
