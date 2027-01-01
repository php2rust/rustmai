//! `Controller/SharedReportController.php`: the list of the links.

use std::sync::Arc;

use kimai_rs::controller::form_page::is_sent;
use kimai_rs::controller::{
    Body, access_denied, action, deny_access_unless_granted, find, flash, locale, number_of,
    redirect_to_route, render, signed_in,
};
use kimai_rs::doctrine::entity::{change, text, write};
use kimai_rs::doctrine::mapping::{ACTIVITY, CUSTOMER, PROJECT, USER};
use kimai_rs::error::throwable;
use kimai_rs::services::Services;
use kimai_rs::twig::translator::RequestTranslator;
use kimai_rs::user::external::load;
use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::date::object::thrown;
use php2rs_compatibility_tools::value::numeric::is_numeric;
use php2rs_compatibility_tools::value::ops::to_int;
use php2rs_compatibility_tools::value::{Object, PhpArray, Thrown, Value, php_array};
use symfony_form::form_error::FormError;
use symfony_form::form_factory_interface::FormFactoryInterface as _;
use symfony_form::form_view::view_object;
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::controller::Parameter;
use symfony_http_kernel::controller_resolver::Class;
use symfony_http_kernel::exception::Throwable;
use symfony_security_csrf::csrf_token::CsrfToken;
use symfony_translation_contracts::TranslatorInterface as _;

use crate::entity::{REPORT, new_report, set_date};
use crate::form::FORM;
use crate::manager::{self, Problem};
use crate::{DOMAIN, TEAMLEAD, repository};

const CLASS: &str = "KimaiPlugin\\ClientReportBundle\\Controller\\SharedReportController";
pub(crate) const ROUTE: &str = "client_report_index";
pub(crate) const CREATE_ROUTE: &str = "client_report_create";
const DAY: &str = "Y-m-d";
/// The name of the token in the addresses that change a link.
const TOKEN: &str = "client_report";

pub(crate) fn class(services: &Arc<Services>) -> Class {
    let method = |name, parameters, body: Body| action(services, CLASS, name, parameters, body);
    let link = || {
        vec![
            Parameter::new("id").typed("string"),
            Parameter::new("csrfToken").typed("string"),
        ]
    };
    Class::new(CLASS)
        .with_method(method("index", vec![], index))
        .with_method(method("create", vec![], create))
        .with_method(method("revoke", link(), revoke))
        .with_method(method("restore", link(), restore))
        .with_method(method("delete", link(), delete))
}

/// `trans($key)`. The layout does not know the messages of a plugin.
pub(crate) fn translate(locale: String, key: &str) -> Result<String, Thrown> {
    let translator = RequestTranslator::new(locale);
    let text = translator.trans(Some(key.as_bytes()), &PhpArray::new(), Some(DOMAIN), None)?;
    Ok(text.to_string_lossy().into_owned())
}

/// The page with the list and a message.
fn finished(
    services: &Services,
    request: &RequestHandle,
    message: &str,
) -> Result<Response, Throwable> {
    let message = translate(locale(request), message).map_err(throwable)?;
    flash(request, "success", &message)?;
    redirect_to_route(services, request, ROUTE)
}

/// `index()`.
fn index(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    deny_access_unless_granted(services, TEAMLEAD)?;
    let reports = repository::find_all(&services.database).map_err(throwable)?;
    let reports = PhpArray::list(reports.into_iter().map(Value::Object));
    render(
        services,
        request,
        "@ClientReport/admin/index.html.twig",
        php_array!["reports" => reports],
    )
}

/// What the address of the form has.
#[derive(Default)]
struct Prefill {
    begin: String,
    end: String,
    project: i64,
    customer: i64,
    non_billable: String,
    users: String,
    activities: String,
}

impl Prefill {
    fn of(request: &RequestHandle) -> Result<Self, Throwable> {
        request.with(|request| {
            let query = request.query();
            let value = |name: &str| {
                let value = query.get(name, "".into()).map_err(throwable)?;
                Ok::<_, Throwable>(text(&value).unwrap_or_default())
            };
            Ok(Self {
                begin: value("begin")?,
                end: value("end")?,
                project: number_of(query, "project")?,
                customer: number_of(query, "customer")?,
                non_billable: value("nonBillable")?,
                users: value("users")?,
                activities: value("activities")?,
            })
        })
    }

    /// `prefill($report, $request)`: a value that is not valid has no effect.
    fn apply(&self, services: &Services, report: &Object) -> Result<(), Thrown> {
        let database = &services.database;
        let day = |text| DateTimeImmutable::create_from_format(DAY, text, None).ok();
        if let (Some(begin), Some(end)) = (day(&self.begin), day(&self.end))
            && end.format(DAY) >= begin.format(DAY)
        {
            set_date(report, "dateStart", Some(begin))?;
            set_date(report, "dateEnd", Some(end))?;
        }
        let scope = if self.project > 0 {
            Some(("project", PROJECT, self.project))
        } else {
            (self.customer > 0).then_some(("customer", CUSTOMER, self.customer))
        };
        if let Some((property, class, id)) = scope {
            let scope = repository::find(database, class, id)?;
            write(report, property, scope.map_or(Value::Null, Value::Object))?;
        }
        if self.non_billable == "0" {
            write(report, "showNonBillable", false.into())?;
        }
        for (property, class, ids) in [
            ("users", USER, &self.users),
            ("activities", ACTIVITY, &self.activities),
        ] {
            let ids = ids.split(',').filter(|id| is_numeric(id.as_bytes()));
            for id in ids {
                if let Some(entity) = repository::find(database, class, to_int(&id.into()))? {
                    change(report, property, &entity, true)?;
                }
            }
        }
        Ok(())
    }
}

/// A report about this week.
fn report_of_this_week() -> Result<Object, Thrown> {
    let report = new_report()?;
    let monday = DateTimeImmutable::new("monday this week", None);
    let monday = monday.map_err(|error| thrown(&error))?;
    let sunday = monday.modify("+6 days").map_err(|error| thrown(&error))?;
    set_date(&report, "dateStart", Some(monday))?;
    set_date(&report, "dateEnd", Some(sunday))?;
    Ok(report)
}

/// `create()`.
fn create(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    deny_access_unless_granted(services, TEAMLEAD)?;
    let report = report_of_this_week().map_err(throwable)?;
    let prefill = Prefill::of(request)?;
    prefill.apply(services, &report).map_err(throwable)?;
    let user = signed_in(services)?;
    let factory = services.form_factory(request, &user)?;
    let form = factory.create(FORM, Value::Object(report.clone()), PhpArray::new());
    let form = form.map_err(throwable)?;
    if is_sent(request, &form)? {
        let Some(problem) = manager::validate(&report).map_err(throwable)? else {
            if let Some(creator) = load(&services.database, &user).map_err(throwable)? {
                manager::create(&services.database, &report, creator).map_err(throwable)?;
            }
            return finished(services, request, "flash.created");
        };
        let field = if problem == Problem::EndBeforeStart {
            "dateEnd"
        } else {
            "project"
        };
        let message = translate(locale(request), problem.message()).map_err(throwable)?;
        let field = form.get(field).map_err(throwable)?;
        field
            .add_error(FormError::message(message))
            .map_err(throwable)?;
    }
    let view = form.create_view(None).map_err(throwable)?;
    render(
        services,
        request,
        "@ClientReport/admin/edit.html.twig",
        php_array!["form" => view_object(&view)],
    )
}

/// The link of the address, whose token must be valid.
fn report_of(services: &Services, arguments: &[Value]) -> Result<Object, Throwable> {
    let report = find(services, REPORT, arguments.get(1).map_or(0, to_int))?;
    deny_access_unless_granted(services, TEAMLEAD)?;
    let token = CsrfToken::new(TOKEN, arguments.get(2).and_then(text).as_deref());
    if services
        .csrf_tokens
        .is_token_valid(&token)
        .map_err(throwable)?
    {
        Ok(report)
    } else {
        Err(access_denied("Invalid CSRF token"))
    }
}

/// `revoke($report, $csrfToken)`.
fn revoke(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let report = report_of(services, arguments)?;
    set_date(&report, "revokedAt", Some(DateTimeImmutable::now())).map_err(throwable)?;
    repository::save(&services.database, &report).map_err(throwable)?;
    finished(services, request, "flash.revoked")
}

/// `restore($report, $csrfToken)`.
fn restore(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let report = report_of(services, arguments)?;
    set_date(&report, "revokedAt", None).map_err(throwable)?;
    repository::save(&services.database, &report).map_err(throwable)?;
    finished(services, request, "flash.restored")
}

/// `delete($report, $csrfToken)`.
fn delete(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let report = report_of(services, arguments)?;
    repository::remove(&services.database, &report).map_err(throwable)?;
    finished(services, request, "flash.deleted")
}
