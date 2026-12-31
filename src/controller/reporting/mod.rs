//! `src/Controller/ReportingController.php` and `src/Controller/Reporting/`:
//! the reports.

mod customer;
mod project;
mod project_details;
mod user;
mod users;

use std::collections::BTreeMap;
use std::sync::Arc;

use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::date::object::{DateTime, date_of, thrown};
use php2rs_compatibility_tools::value::object::StdClass;
use php2rs_compatibility_tools::value::{Key, PhpArray, Thrown, Value, php_array};
use symfony_form::form_factory_interface::FormFactoryInterface as _;
use symfony_form::form_interface::FormRef;
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::controller_resolver::Class;
use symfony_http_kernel::exception::Throwable;
use symfony_translation_contracts::TranslatorInterface as _;

pub use self::users::users;
use super::entity_pages::signed_in;
use super::page_setup::PageSetup;
use super::timesheet_export::attachment;
use super::{action, deny_access_unless_granted, locale, render, render_view};
use crate::constants::SOFTWARE;
use crate::date_time_factory::{DateTimeFactory, end_of_month, start_of_month, year_of};
use crate::error::{message, throwable};
use crate::export::{FileFormat, html};
use crate::form::reporting::{
    MONTH_BY_USER_FORM, MONTHLY_USER_LIST_FORM, WEEK_BY_USER_FORM, WEEKLY_USER_LIST_FORM,
    YEAR_BY_USER_FORM, YEARLY_USER_LIST_FORM,
};
use crate::reporting::available;
use crate::reporting::statistic::Unit;
use crate::services::Services;
use crate::twig::translator::RequestTranslator;

const CLASS: &str = "App\\Controller\\ReportingController";

pub(super) fn classes(services: &Arc<Services>) -> Vec<Class> {
    let index = action(services, CLASS, "defaultReport", vec![], index);
    let mut classes = vec![Class::new(CLASS).with_method(index)];
    classes.push(customer::class(services));
    classes.push(project_details::class(services));
    classes.extend(project::classes(services));
    for period in [Period::Week, Period::Month, Period::Year] {
        classes.push(user::class(services, period));
        classes.push(users::class(services, period));
    }
    classes
}

/// `defaultReport()`: the list of the reports.
fn index(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    deny_access_unless_granted(services, "view_reporting")?;
    let reports = available(|permission, subject| {
        let subject = subject.map_or(Value::Null, Value::from);
        services.is_granted_on(permission, &subject)
    })?;
    let parameters = php_array![
        "page_setup" => PageSetup::new("menu.reporting").with_help("reporting.html").value(),
        "reports" => reports,
    ];
    render(services, request, "reporting/index.html.twig", parameters)
}

/// The length of the period of a report about users.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Period {
    Week,
    Month,
    Year,
}

impl Period {
    const fn name(self) -> &'static str {
        match self {
            Self::Week => "Week",
            Self::Month => "Month",
            Self::Year => "Year",
        }
    }

    /// What a column of the table stands for.
    const fn unit(self) -> Unit {
        match self {
            Self::Week | Self::Month => Unit::Day,
            Self::Year => Unit::Month,
        }
    }

    const fn user_form(self) -> &'static str {
        match self {
            Self::Week => WEEK_BY_USER_FORM,
            Self::Month => MONTH_BY_USER_FORM,
            Self::Year => YEAR_BY_USER_FORM,
        }
    }

    const fn users_form(self) -> &'static str {
        match self {
            Self::Week => WEEKLY_USER_LIST_FORM,
            Self::Month => MONTHLY_USER_LIST_FORM,
            Self::Year => YEARLY_USER_LIST_FORM,
        }
    }

    /// The first day of the period of today.
    fn first(self, dates: &DateTimeFactory) -> Result<DateTimeImmutable, Thrown> {
        let now = dates.date("now")?;
        match self {
            Self::Week => dates.start_of_week(&now),
            Self::Month => start_of_month(&now),
            Self::Year => dates.start_of_year(),
        }
    }

    /// The first and the last moment of the period with a date.
    fn range(self, dates: &DateTimeFactory, date: &Value) -> Result<Range, Thrown> {
        let day = match date_of(date) {
            Some(day) => day,
            None => self.first(dates)?,
        };
        let [begin, end] = match self {
            Self::Week => [dates.start_of_week(&day)?, dates.end_of_week(&day)?],
            Self::Month => {
                // The original changes the date of the form, so the form also
                // shows the first day of the month.
                let date = date
                    .as_object()
                    .and_then(|date| date.downcast_ref::<DateTime>());
                if let Some(date) = date {
                    let changed = date.modify("first day of 00:00:00");
                    changed.map_err(|error| thrown(&error))?;
                }
                [start_of_month(&day)?, end_of_month(&day)?]
            }
            Self::Year => year_of(&day)?,
        };
        Ok(Range { begin, end })
    }
}

/// The first and the last moment of the month with a date, or of this month.
/// As in the original, an object with the date then has the first day.
///
/// # Errors
///
/// The date is out of range.
pub fn month(dates: &DateTimeFactory, date: &Value) -> Result<[DateTimeImmutable; 2], Thrown> {
    let Range { begin, end } = Period::Month.range(dates, date)?;
    Ok([begin, end])
}

struct Range {
    begin: DateTimeImmutable,
    end: DateTimeImmutable,
}

/// The data of the form above a report.
pub struct Values(Value);

impl Values {
    /// The data of a form with other fields.
    pub fn of(values: PhpArray) -> Self {
        Self(StdClass::object(values))
    }

    pub(super) fn new(date: DateTimeImmutable, user: Value) -> Self {
        Self::of(php_array![
            "date" => DateTime::object(date),
            "user" => user,
            "team" => Value::Null,
            "project" => Value::Null,
            "sumType" => "duration",
        ])
    }

    /// The value of a field, or null.
    pub fn get(&self, name: &str) -> Value {
        let values = self.0.as_object().map(|values| values.properties());
        let value = values.and_then(|values| values.get(&Key::from(name)).cloned());
        value.unwrap_or_default()
    }
}

/// `createFormForGetRequest($type, $values, $options)` with the query of the
/// address. The options have the time zone and the first date.
///
/// # Errors
///
/// A type of the form does not exist, or the database reports something.
pub fn sent_form(
    services: &Services,
    request: &RequestHandle,
    form: &str,
    values: &Values,
    mut options: PhpArray,
) -> Result<FormRef, Throwable> {
    let user = signed_in(services)?;
    options.insert("timezone", user.timezone().into());
    options.insert("start_date", values.get("date"));
    options.insert("method", "GET".into());
    let factory = services.form_factory(request, &user)?;
    let form = factory.create_named("", form, values.0.clone(), options);
    let form = form.map_err(throwable)?;
    let query = request.with(|request| request.query().all().clone());
    form.submit(query.into(), false).map_err(throwable)?;
    Ok(form)
}

/// `trans($text)` for the texts of a workbook.
fn translations(
    request: &RequestHandle,
    texts: &[&str],
) -> Result<BTreeMap<String, String>, Throwable> {
    let translator = RequestTranslator::new(locale(request));
    let texts = texts.iter().map(|text| {
        let translated = translator.trans(Some(text.as_bytes()), &PhpArray::new(), None, None);
        let translated = translated.map_err(throwable)?;
        Ok((
            (*text).to_owned(),
            translated.to_string_lossy().into_owned(),
        ))
    });
    texts.collect()
}

/// A workbook with the name of a report and a month.
fn month_file(
    content: Vec<u8>,
    name: &str,
    month: &DateTimeImmutable,
) -> Result<Response, Throwable> {
    let (software, month) = (SOFTWARE.to_lowercase(), month.format("Y-m"));
    let name = format!("{software}-export-{name}_{month}.xlsx");
    attachment(content, &name, FileFormat::Xlsx.content_type())
}

/// The template as an XLSX file (`BinaryFileResponseWriter`).
///
/// # Errors
///
/// The template has an error.
pub fn template_file(
    services: &Services,
    request: &RequestHandle,
    template: &str,
    parameters: PhpArray,
    name: &str,
) -> Result<Response, Throwable> {
    let page = render_view(services, request, template, parameters)?;
    let rows = html::rows(&String::from_utf8_lossy(&page));
    let rows = rows.map_err(|error| message(&error))?;
    let content = html::file(&rows).map_err(throwable)?;
    // Kimai also writes the month after the minutes.
    let time = DateTimeImmutable::now().format("YmdHim");
    let name = format!("{}-export-{name}_{time}.xlsx", SOFTWARE.to_lowercase());
    attachment(content, &name, FileFormat::Xlsx.content_type())
}
