//! `src/Controller/InvoiceController.php`: the page that makes invoices. The
//! list of the invoices is in [`super::invoice_archive`], and their templates
//! are in [`super::invoice_template`].

use std::sync::Arc;

use php2rs_compatibility_tools::value::ops::to_int;
use php2rs_compatibility_tools::value::{Key, Object, PhpArray, Thrown, Value, php_array};
use symfony_form::form_factory_interface::FormFactoryInterface;
use symfony_form::form_interface::FormRef;
use symfony_form::form_view::view_object as form_object;
use symfony_http_foundation::header_utils::DISPOSITION_INLINE;
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::controller::Parameter;
use symfony_http_kernel::controller_resolver::Class;
use symfony_http_kernel::exception::Throwable;
use symfony_security_csrf::csrf_token::CsrfToken;

use super::entity_pages::signed_in;
use super::form_page::{UPDATE_ERROR, UPDATE_SUCCESS, flash_error};
use super::page_setup::PageSetup;
use super::search::{Search, handle_search, query_object};
use super::timesheet_form::find;
use super::{
    Body, action, deny_access_unless_granted, deny_access_unless_granted_on, flash,
    invoice_archive, invoice_file, invoice_template, redirect_to, redirect_to_route, render, url,
};
use crate::date_time_factory::{DateTimeFactory, end_of_month, start_of_month};
use crate::doctrine::entity::{id, id_of, related, write};
use crate::doctrine::mapping::CUSTOMER;
use crate::error::throwable;
use crate::form::invoice::INVOICE_CUSTOMER_FORM;
use crate::form::toolbar::invoice::{self as toolbar, INVOICE_TOOLBAR_FORM};
use crate::form::toolbar::timesheet::INCLUDE_USER;
use crate::invoice::item::Item;
use crate::invoice::model::{Model, Purpose, Query};
use crate::repository::invoice::has_template;
use crate::repository::query::{Order, State, TimesheetQuery};
use crate::services::Services;
use crate::twig::object::view_object;
use crate::user::User;

pub(super) const CLASS: &str = "App\\Controller\\InvoiceController";
const ROUTE: &str = "invoice";
/// `getSearchName($query)`.
const QUERY: &str = "InvoiceQuery";
/// The largest number of lines that the page shows completely.
const PREVIEW: usize = 500;

pub(super) fn class(services: &Arc<Services>) -> Class {
    let action = |name, parameters, body: Body| action(services, CLASS, name, parameters, body);
    let customer = Parameter::new("customer").typed("int");
    let token = Parameter::new("token").typed("string");
    let class = Class::new(CLASS)
        .with_method(action("indexAction", vec![], index))
        .with_method(action(
            "previewAction",
            vec![customer.clone(), token],
            preview,
        ))
        .with_method(action("createInvoiceAction", vec![customer], create));
    invoice_template::add_methods(services, invoice_archive::add_methods(services, class))
}

/// The attributes of the class.
pub(super) fn deny_access(services: &Services) -> Result<(), Throwable> {
    deny_access_unless_granted(services, "IS_AUTHENTICATED_FULLY")?;
    deny_access_unless_granted(services, "view_invoice")
}

/// `createPageSetup($title)`.
pub(super) fn page_setup(title: &'static str) -> PageSetup {
    PageSetup::new(title).with_help("invoices.html")
}

/// `getRequestToken($request)`, and if it is that for the action `name`.
pub fn has_token(
    services: &Services,
    request: &RequestHandle,
    name: &str,
) -> Result<bool, Throwable> {
    let token = request.with(|request| request.request().all().get(&Key::from("_token")).cloned());
    let token = match token {
        Some(Value::String(token)) => Some(token.to_string_lossy().into_owned()),
        _ => None,
    };
    let token = CsrfToken::new(name, token.as_deref());
    services
        .csrf_tokens
        .is_token_valid(&token)
        .map_err(throwable)
}

/// `flashUpdateException($exception)`.
pub(super) fn flash_exception(request: &RequestHandle, error: &Throwable) -> Result<(), Throwable> {
    let text = error.downcast_ref::<Thrown>().map_or_else(
        || error.to_string(),
        |error| error.message.to_string_lossy().into_owned(),
    );
    flash_error(request, &text, UPDATE_ERROR)
}

/// `getDefaultQuery()`: the records of this month that are on no invoice.
fn default_query(services: &Services, user: &User) -> Result<Query, Throwable> {
    let today = DateTimeFactory::for_user(user).and_then(|dates| dates.date("now"));
    let today = today.map_err(throwable)?;
    let mut records = TimesheetQuery::new(Some(services.viewer(user)?));
    records.base.order = Order::Ascending;
    records.begin = Some(start_of_month(&today).map_err(throwable)?);
    records.end = Some(end_of_month(&today).map_err(throwable)?);
    records.state = Some(State::Stopped);
    records.is_exported = Some(false);
    records.is_billable = Some(true);
    if !services.is_granted("view_other_timesheet")? {
        records.user = Some(user.id());
    }
    Ok(Query {
        records,
        template: None,
        prefers_customer_template: true,
        date: Some(today),
        projects: Vec::new(),
        activities: Vec::new(),
    })
}

/// `getToolbarForm($query)`.
fn toolbar_form(
    services: &Services,
    factory: &dyn FormFactoryInterface,
    query: &Query,
) -> Result<FormRef, Throwable> {
    let options = php_array![
        "action" => url(services, ROUTE, PhpArray::new())?,
        INCLUDE_USER => services.is_granted("view_other_timesheet")?,
        "method" => "GET",
        "attr" => php_array!["id" => "invoice-print-form"],
    ];
    factory
        .create_named("", INVOICE_TOOLBAR_FORM, toolbar::data(query), options)
        .map_err(throwable)
}

/// `CalculatorInterface` as the template reads it.
fn calculator_view(model: &Model<'_>) -> Value {
    let items = model.items.iter().map(Item::value);
    view_object(
        "App\\Invoice\\CalculatorInterface",
        [
            ("getEntries", PhpArray::list(items).into()),
            ("getTimeWorked", model.sums.time_worked.into()),
            ("getTotal", model.sums.total.into()),
            ("getTax", model.sums.tax.into()),
        ],
    )
}

/// `InvoiceModel` as the template reads it.
fn model_view(model: &Model<'_>, query: &Value) -> Result<Value, Throwable> {
    Ok(view_object(
        "App\\Invoice\\InvoiceModel",
        [
            ("getCalculator", calculator_view(model)),
            ("getCustomer", Value::Object(model.customer.clone())),
            ("getCurrency", model.currency().map_err(throwable)?.into()),
            ("getQuery", query.clone()),
        ],
    ))
}

/// The form with the template and the date of one invoice.
fn customer_form(
    factory: &dyn FormFactoryInterface,
    model: &Model<'_>,
) -> Result<Value, Throwable> {
    let name = format!("customer_{}", id(&model.customer).map_err(throwable)?);
    let data = php_array![
        "invoiceDate" => Value::Null,
        "template" => Value::Object(model.template.clone()),
    ];
    let form = factory
        .create_named(&name, INVOICE_CUSTOMER_FORM, data.into(), PhpArray::new())
        .map_err(throwable)?;
    let view = form.create_view(None).map_err(throwable)?;
    Ok(form_object(&view))
}

/// `indexAction()`: the search form, and the invoices that are possible.
fn index(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    deny_access(services)?;
    deny_access_unless_granted(services, "create_invoice")?;
    let manager = services.database.manager().map_err(throwable)?;
    if !has_template(manager).map_err(throwable)? {
        if services.is_granted("manage_invoice_template")? {
            return redirect_to_route(services, request, "admin_invoice_template_create");
        }
        flash(request, "warning", "invoice.first_template")?;
    }
    let user = signed_in(services)?;
    let default = default_query(services, &user)?;
    let factory = services.form_factory(request, &user)?;
    let form = toolbar_form(services, &*factory, &default)?;
    let Some(search) = handle_search(services, request, &user, &form, QUERY)? else {
        return redirect_to_route(services, request, ROUTE);
    };

    let mut query = default.clone();
    let mut models = Vec::new();
    let mut is_searched = false;
    if form.is_submitted() {
        toolbar::apply(&form, &mut query).map_err(throwable)?;
        // An old default search can have a date.
        query.date.clone_from(&default.date);
        if form.is_valid().map_err(throwable)? && query.template.is_some() {
            match invoice_file::models(services, &user, &query) {
                Ok(found) => {
                    models = found;
                    is_searched = true;
                }
                Err(error) => flash_exception(request, &error)?,
            }
        }
    }

    let search = search_view(&query, &default, &search);
    let lines: usize = models.iter().map(|model| model.items.len()).sum();
    let views = models.iter().map(|model| model_view(model, &search));
    let views = views.collect::<Result<Vec<_>, _>>()?;
    let forms = models.iter().map(|model| customer_form(&*factory, model));
    let forms = forms.collect::<Result<Vec<_>, _>>()?;
    let view = form.create_view(None).map_err(throwable)?;
    // The button of the form reads the query.
    view.set_var("data", search);
    let parameters = php_array![
        "page_setup" => page_setup("invoices").value(),
        "models" => PhpArray::list(views),
        "forms" => PhpArray::list(forms),
        "form" => form_object(&view),
        "limit_preview" => lines > PREVIEW,
        "searched" => is_searched,
    ];
    render(services, request, "invoice/index.html.twig", parameters)
}

/// The query as the templates read it.
fn search_view(query: &Query, default: &Query, search: &Search) -> Value {
    let changes = query.records.count_changes(&default.records);
    query_object(
        "App\\Repository\\Query\\InvoiceQuery",
        &query.records.base,
        changes,
        search,
    )
}

/// The customer of the argument, if the user can see it.
fn customer(services: &Services, arguments: &[Value]) -> Result<Object, Throwable> {
    let customer = find(services, CUSTOMER, arguments.get(1).map_or(0, to_int))?;
    deny_access(services)?;
    deny_access_unless_granted(services, "create_invoice")?;
    deny_access_unless_granted_on(services, "access", &Value::Object(customer.clone()))?;
    Ok(customer)
}

/// `flashFormError($form)`: each error with the name of its field.
fn flash_form_error(request: &RequestHandle, form: &FormRef) -> Result<(), Throwable> {
    let errors = form.get_errors(true, true).map_err(throwable)?;
    let errors = errors.iter().filter_map(|error| error.error());
    let reasons: Vec<_> = errors
        .map(|error| {
            let field = error.get_origin();
            let field = field.map_or_default(|field| field.get_name());
            format!("\n[{field}] {}", error.get_message())
        })
        .collect();
    flash_error(request, &reasons.concat(), UPDATE_ERROR)
}

/// Uses the search of the page for one customer: `body` gets the invoice. An
/// error brings the user back to the page.
fn with_model(
    services: &Arc<Services>,
    request: &RequestHandle,
    customer: Object,
    body: impl FnOnce(&mut Model<'_>) -> Result<Response, Throwable>,
) -> Result<Response, Throwable> {
    let user = signed_in(services)?;
    let mut query = default_query(services, &user)?;
    query.prefers_customer_template = false;
    let factory = services.form_factory(request, &user)?;
    let form = toolbar_form(services, &*factory, &query)?;
    let has_search = handle_search(services, request, &user, &form, QUERY)?.is_some();
    if !has_search || !form.is_submitted() {
        return redirect_to_route(services, request, ROUTE);
    }
    if form.is_valid().map_err(throwable)? {
        toolbar::apply(&form, &mut query).map_err(throwable)?;
        let model = invoice_file::model(services, &user, &query, customer);
        match model.and_then(|mut model| body(&mut model)) {
            Ok(response) => return Ok(response),
            Err(error) => flash_exception(request, &error)?,
        }
    } else {
        flash_form_error(request, &form)?;
    }
    redirect_to_route(services, request, ROUTE)
}

/// `previewAction($customer, $token)`: the file of an invoice that is not
/// stored.
fn preview(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let customer = customer(services, arguments)?;
    let token = arguments.get(2).and_then(Value::to_php_string);
    let token = token.unwrap_or_default().to_string_lossy().into_owned();
    let token = CsrfToken::new("invoice.preview", Some(&token));
    let is_valid = services.csrf_tokens.is_token_valid(&token);
    if !is_valid.map_err(throwable)? {
        flash_error(request, "", "action.csrf.error")?;
        return redirect_to_route(services, request, ROUTE);
    }
    with_model(services, request, customer, |model| {
        model.purpose = Purpose::Preview;
        invoice_file::preview(services, request, model)?.response(DISPOSITION_INLINE)
    })
}

/// `createInvoiceAction($customer)`: makes and stores an invoice. Its
/// template becomes that of the customer, if the customer has none.
fn create(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let customer = customer(services, arguments)?;
    if !has_token(services, request, "invoice.create")? {
        flash_error(request, "", "action.csrf.error")?;
        return redirect_to_route(services, request, ROUTE);
    }
    with_model(services, request, customer, |model| {
        let customer = &model.customer;
        let template = related(customer, "invoiceTemplate").map_err(throwable)?;
        if template.is_none() {
            let template = Value::Object(model.template.clone());
            write(customer, "invoiceTemplate", template).map_err(throwable)?;
            services.database.store(customer).map_err(throwable)?;
        }
        let invoice = invoice_file::create(services, request, model)?;
        flash(request, "success", UPDATE_SUCCESS)?;
        let id = id_of(&invoice).map_err(throwable)?;
        let parameters = php_array!["id" => id.map_or(Value::Null, Value::Int)];
        let url = url(services, "admin_invoice_list", parameters)?;
        redirect_to(url.to_php_string().unwrap_or_default(), 302)
    })
}
