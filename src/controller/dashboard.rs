//! `src/Controller/DashboardController.php`, `src/API/DashboardController.php`
//! and `src/Controller/WidgetController.php`.

use std::sync::Arc;

use php2rs_compatibility_tools::value::{Key, PhpArray, Value, php_array};
use symfony_form::extension::core::types::{choice_type, form_type};
use symfony_form::form_factory_interface::FormFactoryInterface as _;
use symfony_form::form_interface::FormRef;
use symfony_form::form_view::view_object;
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::controller::Parameter;
use symfony_http_kernel::controller_resolver::Class;
use symfony_http_kernel::exception::{HttpArgs, HttpException, Throwable};
use symfony_security_core::user::user_interface::user_value;

use super::entity_pages::signed_in;
use super::form_page::{UPDATE_SUCCESS, flash_error, is_sent};
use super::page_setup::PageSetup;
use super::{action, deny_access_unless_granted, flash, redirect_to_route, render, url};
use crate::api::no_content;
use crate::doctrine::entity::text;
use crate::error::throwable;
use crate::services::Services;
use crate::widget::dashboard::{self, Available};

const CLASS: &str = "App\\Controller\\DashboardController";
const API_CLASS: &str = "App\\API\\DashboardController";
const WIDGET_CLASS: &str = "App\\Controller\\WidgetController";

pub(super) fn classes(services: &Arc<Services>) -> [Class; 3] {
    let widget = vec![Parameter::new("widget")];
    let week = ["year", "week"].map(Parameter::new).into();
    let chart = action(
        services,
        WIDGET_CLASS,
        "workingtimechartAction",
        week,
        chart,
    );
    [
        Class::new(CLASS)
            .with_method(action(services, CLASS, "index", vec![], index))
            .with_method(action(services, CLASS, "edit", vec![], edit)),
        Class::new(API_CLASS)
            .with_method(action(services, API_CLASS, "addWidget", widget, add))
            .with_method(action(services, API_CLASS, "resetWidgets", vec![], reset)),
        Class::new(WIDGET_CLASS).with_method(chart),
    ]
}

fn available(services: &Services) -> Result<Available, Throwable> {
    Available::new(|permission| services.is_granted(permission))
}

/// The boxes for a page and its buttons.
struct Boxes {
    available: Available,
    selected: PhpArray,
}

impl Boxes {
    fn load(services: &Services) -> Result<Self, Throwable> {
        let user = signed_in(services)?;
        let selected = dashboard::selected(&services.database, user.id()).map_err(throwable)?;
        let available = available(services)?;
        Ok(Self {
            selected: available.selected(&selected),
            available,
        })
    }

    fn setup(&self, view: &'static str) -> PageSetup {
        let payload = php_array![
            "widgets" => self.selected.clone(),
            "available" => self.available.values(),
        ];
        PageSetup::new("dashboard.title")
            .with_help("dashboard.html")
            .with_entity_actions("dashboard", view, payload)
    }
}

/// `index()`.
fn index(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    deny_access_unless_granted(services, "IS_AUTHENTICATED_REMEMBERED")?;
    let boxes = Boxes::load(services)?;
    let parameters = php_array![
        "page_setup" => boxes.setup("index").value(),
        "widgets" => boxes.selected.clone(),
        "available" => boxes.available.values(),
    ];
    render(services, request, "dashboard/index.html.twig", parameters)
}

/// The form with the names of the boxes. A script fills it.
fn form(
    services: &Services,
    request: &RequestHandle,
    available: &Available,
) -> Result<FormRef, Throwable> {
    let user = signed_in(services)?;
    let factory = services.form_factory(request, &user)?;
    let choices: PhpArray = available.ids().map(|id| (id, Value::from(id))).collect();
    let options = php_array!["choices" => choices, "multiple" => true];
    let builder = factory
        .create_builder(form_type::CLASS, Value::Null, PhpArray::new())
        .map_err(throwable)?;
    builder
        .add("widgets".into(), Some(choice_type::CLASS), options)
        .map_err(throwable)?;
    let action = url(services, "dashboard_edit", PhpArray::new())?;
    builder
        .set_action(&text(&action).unwrap_or_default())
        .map_err(throwable)?;
    builder.set_method("POST").map_err(throwable)?;
    builder.get_form().map_err(throwable)
}

/// `edit()`: the boxes without their content, which the user can move.
fn edit(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    deny_access_unless_granted(services, "IS_AUTHENTICATED_REMEMBERED")?;
    let boxes = Boxes::load(services)?;
    let form = form(services, request, &boxes.available)?;
    if is_sent(request, &form)? {
        let user = signed_in(services)?;
        let ids = sent_ids(&form.get_data().map_err(throwable)?);
        match dashboard::save(&services.database, user.id(), &ids) {
            Ok(()) => {
                flash(request, "success", UPDATE_SUCCESS)?;
                return redirect_to_route(services, request, "dashboard");
            }
            Err(error) => {
                let reason = error.message.to_string_lossy();
                flash_error(request, &reason, "action.delete.error")?;
            }
        }
    }
    let view = form.create_view(None).map_err(throwable)?;
    let parameters = php_array![
        "page_setup" => boxes.setup("edit").value(),
        "widgets" => boxes.selected,
        "form" => view_object(&view),
    ];
    render(services, request, "dashboard/grid.html.twig", parameters)
}

/// The names in the data of the form.
fn sent_ids(data: &Value) -> Vec<String> {
    let widgets = data
        .as_array()
        .and_then(|data| data.get(&Key::from("widgets")));
    let widgets = widgets.and_then(Value::as_array).into_iter();
    widgets
        .flat_map(PhpArray::values)
        .filter_map(text)
        .collect()
}

/// `addWidget($widget)`.
fn add(
    services: &Arc<Services>,
    _: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    deny_access_unless_granted(services, "API")?;
    let id = arguments.get(1).and_then(text).unwrap_or_default();
    if !available(services)?.is_selectable(&id) {
        let arguments = HttpArgs::message(format!("Unknown widget: {id}"));
        return Err(HttpException::not_found(arguments).throwable());
    }
    let user = signed_in(services)?;
    dashboard::add(&services.database, user.id(), &id).map_err(throwable)?;
    no_content()
}

/// `resetWidgets()`.
fn reset(services: &Arc<Services>, _: &RequestHandle, _: &[Value]) -> Result<Response, Throwable> {
    deny_access_unless_granted(services, "API")?;
    let user = signed_in(services)?;
    dashboard::reset(&services.database, user.id()).map_err(throwable)?;
    no_content()
}

/// `workingtimechartAction($year, $week)`: the chart of another week, which a
/// script loads.
fn chart(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    deny_access_unless_granted(services, "IS_AUTHENTICATED_REMEMBERED")?;
    deny_access_unless_granted(services, "view_own_timesheet")?;
    let argument = |index| arguments.get(index).cloned().unwrap_or_default();
    let parameters = php_array![
        "user" => services.user()?.as_ref().map_or(Value::Null, user_value),
        "year" => argument(1),
        "week" => argument(2),
    ];
    let template = "widget/paginatedworkingtimechart.html.twig";
    render(services, request, template, parameters)
}
