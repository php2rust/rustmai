//! `Controller/ExpenseController.php` and
//! `Controller/ExpenseCategoryController.php`.

use std::sync::Arc;

use kimai_rs::controller::form_page::is_sent;
use kimai_rs::controller::{
    Body, action, deny_access_unless_granted, flash, has_token, redirect_to_route, render,
    signed_in, url,
};
use kimai_rs::doctrine::entity::{id_of, read, related, write};
use kimai_rs::error::throwable;
use kimai_rs::services::Services;
use kimai_rs::user::external::load;
use php2rs_compatibility_tools::value::ops::to_int;
use php2rs_compatibility_tools::value::{Object, PhpArray, Value, php_array};
use php2rs_doctrine_orm::object::construct;
use symfony_form::form_factory_interface::FormFactoryInterface as _;
use symfony_form::form_interface::FormRef;
use symfony_form::form_view::view_object;
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::controller::Parameter;
use symfony_http_kernel::controller_resolver::Class;
use symfony_http_kernel::exception::{HttpArgs, HttpException, Throwable};

use crate::entity::{CATEGORY, EXPENSE, new_expense, reset_cost};
use crate::form::{CATEGORY_FORM, EXPENSE_FORM};
use crate::repository;

const EXPENSES: &str = "KimaiPlugin\\KimaiExpensesCommunityBundle\\Controller\\ExpenseController";
const CATEGORIES: &str =
    "KimaiPlugin\\KimaiExpensesCommunityBundle\\Controller\\ExpenseCategoryController";
pub(crate) const EXPENSE_ROUTE: &str = "kimai_expenses_community";
const CATEGORY_ROUTE: &str = "kimai_expenses_community_category";

/// The permission to open the list, and that to change a cost.
pub(crate) const VIEW: &str = "view_kimai_expenses_community";
const EDIT_COST: &str = "edit_kimai_expenses_community_cost";
const MANAGE_CATEGORIES: &str = "manage_kimai_expenses_community_category";
/// The user sees and changes the expenses of all users.
const VIEW_OTHERS: &str = "view_other_timesheet";

pub(crate) fn classes(services: &Arc<Services>) -> Vec<Class> {
    let class = |name, [index, create, edit, delete]: [Body; 4]| {
        let id = || vec![Parameter::new("id").typed("int")];
        Class::new(name)
            .with_method(action(services, name, "index", vec![], index))
            .with_method(action(services, name, "create", vec![], create))
            .with_method(action(services, name, "edit", id(), edit))
            .with_method(action(services, name, "delete", id(), delete))
    };
    vec![
        class(EXPENSES, [index, create, edit, delete]),
        class(
            CATEGORIES,
            [
                category_index,
                create_category,
                edit_category,
                delete_category,
            ],
        ),
    ]
}

fn denied(message: &str) -> Throwable {
    throwable(HttpException::access_denied(HttpArgs::message(message)))
}

/// The entity of the page.
fn find(
    services: &Services,
    class: &str,
    arguments: &[Value],
    missing: &str,
) -> Result<(i64, Object), Throwable> {
    let id = arguments.get(1).map_or(0, to_int);
    let entity = repository::find(&services.database, class, id).map_err(throwable)?;
    let not_found = || throwable(HttpException::not_found(HttpArgs::message(missing)));
    Ok((id, entity.ok_or_else(not_found)?))
}

/// `index()` of the expenses.
fn index(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    deny_access_unless_granted(services, VIEW)?;
    let user = signed_in(services)?;
    let owner = (!services.is_granted(VIEW_OTHERS)?).then_some(user.id());
    let expenses = repository::find_visible(&services.database, owner).map_err(throwable)?;
    let parameters = php_array![
        "expenses" => expenses,
        "title" => "Expenses",
        "timezone" => user.timezone(),
    ];
    let page = "@KimaiExpensesCommunity/expense/index.html.twig";
    render(services, request, page, parameters)
}

/// The form of an entity, whose answer goes to the page `action`.
fn form(
    services: &Arc<Services>,
    request: &RequestHandle,
    class: &str,
    entity: &Object,
    options: PhpArray,
) -> Result<FormRef, Throwable> {
    let factory = services.form_factory(request, &signed_in(services)?)?;
    let form = factory.create(class, Value::Object(entity.clone()), options);
    form.map_err(throwable)
}

/// The page with a form. It has the status 200 also after a wrong answer,
/// because the original gives the view of the form to the template.
fn form_page(
    services: &Arc<Services>,
    request: &RequestHandle,
    page: &str,
    form: &FormRef,
    title: &str,
) -> Result<Response, Throwable> {
    let view = form.create_view(None).map_err(throwable)?;
    let parameters = php_array!["form" => view_object(&view), "title" => title];
    render(services, request, page, parameters)
}

fn expense_form(
    services: &Arc<Services>,
    request: &RequestHandle,
    expense: &Object,
    action: Value,
) -> Result<FormRef, Throwable> {
    let options = php_array![
        "action" => action,
        "can_edit_cost" => services.is_granted(EDIT_COST)?,
        "timezone" => signed_in(services)?.timezone(),
    ];
    form(services, request, EXPENSE_FORM, expense, options)
}

const EXPENSE_PAGE: &str = "@KimaiExpensesCommunity/expense/form.html.twig";

/// `create()` of an expense.
fn create(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    deny_access_unless_granted(services, "create_kimai_expenses_community")?;
    let user = load(&services.database, &signed_in(services)?).map_err(throwable)?;
    let user = user.ok_or_else(|| denied("A logged-in Kimai user is required."))?;
    let expense = new_expense(user).map_err(throwable)?;
    let action = url(services, "kimai_expenses_community_create", PhpArray::new())?;
    let form = expense_form(services, request, &expense, action)?;
    if !is_sent(request, &form)? {
        return form_page(services, request, EXPENSE_PAGE, &form, "New expense");
    }
    if !services.is_granted(EDIT_COST)? {
        reset_cost(&expense).map_err(throwable)?;
    }
    repository::save(&services.database, &expense).map_err(throwable)?;
    flash(request, "success", "Expense created.")?;
    redirect_to_route(services, request, EXPENSE_ROUTE)
}

/// `findExpense($id)` and `assertUserCanModify($expense)`.
fn find_expense(services: &Services, arguments: &[Value]) -> Result<(i64, Object), Throwable> {
    let (id, expense) = find(services, EXPENSE, arguments, "Expense not found.")?;
    let is_exported = read(&expense, "exported").map_err(throwable)?;
    if is_exported.is_truthy() && !services.is_granted("edit_exported_kimai_expenses_community")? {
        return Err(denied("Exported expenses cannot be changed."));
    }
    if !services.is_granted(VIEW_OTHERS)? {
        let owner = related(&expense, "user").map_err(throwable)?;
        let owner = owner.map(|owner| id_of(&owner)).transpose();
        if owner.map_err(throwable)?.flatten() != Some(signed_in(services)?.id()) {
            return Err(denied("Access Denied."));
        }
    }
    Ok((id, expense))
}

/// `edit($id)` of an expense.
fn edit(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    deny_access_unless_granted(services, "edit_kimai_expenses_community")?;
    let (id, expense) = find_expense(services, arguments)?;
    let cost = read(&expense, "cost").map_err(throwable)?;
    let action = url(
        services,
        "kimai_expenses_community_edit",
        php_array!["id" => id],
    )?;
    let form = expense_form(services, request, &expense, action)?;
    if !is_sent(request, &form)? {
        return form_page(services, request, EXPENSE_PAGE, &form, "Edit expense");
    }
    if !services.is_granted(EDIT_COST)? {
        write(&expense, "cost", cost).map_err(throwable)?;
    }
    repository::save(&services.database, &expense).map_err(throwable)?;
    flash(request, "success", "Expense updated.")?;
    redirect_to_route(services, request, EXPENSE_ROUTE)
}

/// `isCsrfTokenValid($name, $token)`.
fn check_token(services: &Services, request: &RequestHandle, name: &str) -> Result<(), Throwable> {
    if has_token(services, request, name)? {
        return Ok(());
    }
    Err(denied("Invalid CSRF token."))
}

/// `delete($id)` of an expense.
fn delete(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    deny_access_unless_granted(services, "delete_kimai_expenses_community")?;
    let (id, expense) = find_expense(services, arguments)?;
    check_token(services, request, &format!("delete-expense-{id}"))?;
    repository::remove(&services.database, &expense).map_err(throwable)?;
    flash(request, "success", "Expense deleted.")?;
    redirect_to_route(services, request, EXPENSE_ROUTE)
}

/// `index()` of the categories.
fn category_index(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    deny_access_unless_granted(services, MANAGE_CATEGORIES)?;
    let categories = repository::categories(&services.database).map_err(throwable)?;
    let parameters = php_array!["categories" => categories, "title" => "Expense categories"];
    let page = "@KimaiExpensesCommunity/category/index.html.twig";
    render(services, request, page, parameters)
}

/// The page with the form of a category. `message` is for a stored category.
fn save_category(
    services: &Arc<Services>,
    request: &RequestHandle,
    category: &Object,
    action: Value,
    [title, message]: [&str; 2],
) -> Result<Response, Throwable> {
    let options = php_array!["action" => action];
    let form = form(services, request, CATEGORY_FORM, category, options)?;
    if !is_sent(request, &form)? {
        let page = "@KimaiExpensesCommunity/category/form.html.twig";
        return form_page(services, request, page, &form, title);
    }
    repository::save(&services.database, category).map_err(throwable)?;
    flash(request, "success", message)?;
    redirect_to_route(services, request, CATEGORY_ROUTE)
}

/// `create()` of a category.
fn create_category(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    deny_access_unless_granted(services, MANAGE_CATEGORIES)?;
    let category = construct(CATEGORY, &[]).map_err(throwable)?;
    let route = "kimai_expenses_community_category_create";
    let action = url(services, route, PhpArray::new())?;
    let texts = ["New expense category", "Category created."];
    save_category(services, request, &category, action, texts)
}

fn find_category(services: &Services, arguments: &[Value]) -> Result<(i64, Object), Throwable> {
    deny_access_unless_granted(services, MANAGE_CATEGORIES)?;
    find(services, CATEGORY, arguments, "Expense category not found.")
}

/// `edit($id)` of a category.
fn edit_category(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let (id, category) = find_category(services, arguments)?;
    let route = "kimai_expenses_community_category_edit";
    let action = url(services, route, php_array!["id" => id])?;
    let texts = ["Edit expense category", "Category updated."];
    save_category(services, request, &category, action, texts)
}

/// `delete($id)` of a category.
fn delete_category(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let (id, category) = find_category(services, arguments)?;
    check_token(services, request, &format!("delete-category-{id}"))?;
    let (kind, message) = if repository::is_used(&services.database, id).map_err(throwable)? {
        let message = "This category cannot be deleted because expenses already use it. \
                       Hide it instead.";
        ("danger", message)
    } else {
        repository::remove(&services.database, &category).map_err(throwable)?;
        ("success", "Category deleted.")
    };
    flash(request, kind, message)?;
    redirect_to_route(services, request, CATEGORY_ROUTE)
}
