//! `Controller/PersonalTaskController.php`.

use std::sync::Arc;

use kimai_rs::controller::form_page::is_sent;
use kimai_rs::controller::{
    Body, action, deny_access_unless_granted, flash, redirect_to, redirect_to_route, render,
    signed_in, url,
};
use kimai_rs::doctrine::entity::{text, write};
use kimai_rs::error::throwable;
use kimai_rs::services::Services;
use kimai_rs::user::external::load;
use php2rs_compatibility_tools::value::ops::to_int;
use php2rs_compatibility_tools::value::{Key, Object, PhpArray, Value, php_array};
use symfony_form::form_factory_interface::FormFactoryInterface as _;
use symfony_form::form_view::view_object;
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::controller::Parameter;
use symfony_http_kernel::controller_resolver::Class;
use symfony_http_kernel::exception::{HttpArgs, HttpException, Throwable};
use symfony_security_csrf::csrf_token::CsrfToken;

use crate::form::TASK_FORM;
use crate::repository;
use crate::task::{STATUSES, new_task};

const CLASS: &str = "KimaiPlugin\\PersonalTasksBundle\\Controller\\PersonalTaskController";
pub(crate) const ROUTE: &str = "personal_tasks_index";

pub(crate) fn class(services: &Arc<Services>) -> Class {
    let id = || Parameter::new("id").typed("int");
    let action = |name, parameters, body: Body| action(services, CLASS, name, parameters, body);
    Class::new(CLASS)
        .with_method(action("index", vec![], index))
        .with_method(action("create", vec![], create))
        .with_method(action("edit", vec![id()], edit))
        .with_method(action(
            "transition",
            vec![id(), Parameter::new("status").typed("string")],
            transition,
        ))
        .with_method(action("delete", vec![id()], delete))
}

fn is_status(status: &str) -> bool {
    STATUSES.iter().any(|(key, _)| *key == status)
}

/// `$request->query->getString($name)`.
fn query_text(request: &RequestHandle, name: &str) -> Result<String, Throwable> {
    let value = request.with(|request| request.query().get_string(name, ""));
    Ok(value.map_err(throwable)?.to_string_lossy().into_owned())
}

/// `$request->query->getInt($name, 0)`.
fn query_number(request: &RequestHandle, name: &str) -> Result<i64, Throwable> {
    let value = request.with(|request| request.query().get_int(name, 0));
    value.map_err(throwable)
}

/// `index()`.
fn index(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    deny_access_unless_granted(services, "ROLE_USER")?;
    let user = signed_in(services)?.id();
    let status = query_text(request, "status")?;
    let project = query_number(request, "project")?;
    let database = &services.database;
    let tasks = repository::find_all(database, user, &status, project);
    let names = STATUSES.iter();
    let names = names.map(|(key, name)| (Key::from(*key), Value::from(*name)));
    let parameters = php_array![
        "tasks" => tasks.map_err(throwable)?,
        "counts" => repository::counts(database, user).map_err(throwable)?,
        "statuses" => names.collect::<PhpArray>(),
        "projects" => repository::projects(database).map_err(throwable)?,
        "currentStatus" => status,
        "currentProject" => project,
    ];
    render(
        services,
        request,
        "@PersonalTasks/index.html.twig",
        parameters,
    )
}

/// The page with the form of a task.
fn save(
    services: &Arc<Services>,
    request: &RequestHandle,
    task: &Object,
    is_new: bool,
) -> Result<Response, Throwable> {
    let factory = services.form_factory(request, &signed_in(services)?)?;
    let form = factory.create(TASK_FORM, Value::Object(task.clone()), PhpArray::new());
    let form = form.map_err(throwable)?;
    if is_sent(request, &form)? {
        repository::save(&services.database, task).map_err(throwable)?;
        let message = if is_new {
            "Tarea creada correctamente."
        } else {
            "Tarea actualizada."
        };
        flash(request, "success", message)?;
        return redirect_to_route(services, request, ROUTE);
    }
    let view = form.create_view(None).map_err(throwable)?;
    let parameters = php_array![
        "form" => view_object(&view),
        "task" => Value::Object(task.clone()),
        "isNew" => is_new,
    ];
    let page = "@PersonalTasks/form.html.twig";
    let mut response = render(services, request, page, parameters)?;
    // `render()` gives this status, because its parameter is the form and not a view.
    if form.is_submitted() && !form.is_valid().map_err(throwable)? {
        response.set_status_code(422, None).map_err(throwable)?;
    }
    Ok(response)
}

/// `create()`.
fn create(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    deny_access_unless_granted(services, "ROLE_USER")?;
    let user = load(&services.database, &signed_in(services)?).map_err(throwable)?;
    let user = user.ok_or_else(|| throwable(not_found("Tarea no encontrada.")))?;
    let task = new_task(user).map_err(throwable)?;
    let status = query_text(request, "status")?;
    if is_status(&status) {
        write(&task, "status", status.into()).map_err(throwable)?;
    }
    save(services, request, &task, true)
}

fn not_found(message: &str) -> HttpException {
    HttpException::not_found(HttpArgs::message(message))
}

/// `getOwnedTaskOrThrow($id)`.
fn find(services: &Services, arguments: &[Value]) -> Result<(i64, Object), Throwable> {
    deny_access_unless_granted(services, "ROLE_USER")?;
    let id = arguments.get(1).map_or(0, to_int);
    let user = signed_in(services)?.id();
    let task = repository::find(&services.database, id, user).map_err(throwable)?;
    let task = task.ok_or_else(|| throwable(not_found("Tarea no encontrada.")))?;
    Ok((id, task))
}

/// `edit($id)`.
fn edit(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let (_, task) = find(services, arguments)?;
    save(services, request, &task, false)
}

/// `isCsrfTokenValid('personal_task_action_' . $id, $token)`.
fn check_token(services: &Services, request: &RequestHandle, id: i64) -> Result<(), Throwable> {
    let token = request.with(|request| request.request().get_string("_token", ""));
    let token = token.map_err(throwable)?;
    let name = format!("personal_task_action_{id}");
    let token = CsrfToken::new(&name, Some(&token.to_string_lossy()));
    let is_valid = services.csrf_tokens.is_token_valid(&token);
    if is_valid.map_err(throwable)? {
        return Ok(());
    }
    let message = HttpArgs::message("Token CSRF inválido.");
    Err(throwable(HttpException::access_denied(message)))
}

/// `transition($id, $status)`.
fn transition(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let (id, task) = find(services, arguments)?;
    check_token(services, request, id)?;
    let status = arguments.get(2).and_then(text).unwrap_or_default();
    if !is_status(&status) {
        return Err(throwable(not_found("Estado no válido.")));
    }
    write(&task, "status", status.into()).map_err(throwable)?;
    repository::save(&services.database, &task).map_err(throwable)?;
    let project = query_number(request, "filter_project")?;
    let filters = php_array![
        "status" => query_text(request, "filter_status")?,
        "project" => if project == 0 { Value::Null } else { project.into() },
    ];
    let page = url(services, ROUTE, filters)?;
    redirect_to(page.to_php_string().unwrap_or_default(), 302)
}

/// `delete($id)`.
fn delete(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let (id, task) = find(services, arguments)?;
    check_token(services, request, id)?;
    repository::remove(&services.database, &task).map_err(throwable)?;
    flash(request, "success", "Tarea eliminada.")?;
    redirect_to_route(services, request, ROUTE)
}
