//! `Controller/FortnoxController.php`.

use std::sync::Arc;

use kimai_rs::controller::form_page::is_sent;
use kimai_rs::controller::page_setup::PageSetup;
use kimai_rs::controller::{
    action, attachment, deny_access_unless_granted, flash, is_on, locale, number_of, redirect_to,
    render, signed_in, url,
};
use kimai_rs::date_time_factory::{DateTimeFactory, modify};
use kimai_rs::doctrine::entity::{id, related, text};
use kimai_rs::doctrine::mapping::PROJECT;
use kimai_rs::error::throwable;
use kimai_rs::repository::find_by_ids;
use kimai_rs::repository::query::Viewer;
use kimai_rs::services::Services;
use kimai_rs::twig::translator::RequestTranslator;
use kimai_rs::user::User;
use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::date::object::{DateTime, date_of};
use php2rs_compatibility_tools::value::{Object, PhpArray, Thrown, Value, php_array};
use symfony_form::form_factory_interface::FormFactoryInterface as _;
use symfony_form::form_view::view_object;
use symfony_http_foundation::header_bag::ResponseHeaderBag;
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::controller_resolver::Class;
use symfony_http_kernel::exception::Throwable;
use symfony_translation_contracts::TranslatorInterface as _;

use crate::PERMISSION;
use crate::archive::{archive, generate, name};
use crate::form::{Filter, REPORT_FORM};
use crate::report::{Choice, DAY, Days, ORDER, Only, find, summary, total};

const CLASS: &str = "KimaiPlugin\\FortnoxBundle\\Controller\\FortnoxController";
pub(crate) const OVERVIEW: &str = "fortnox_overview";
const REPORT: &str = "fortnox_report";
const INVALID_RANGE: &str = "fortnox.overview.invalid_range";

pub(crate) fn class(services: &Arc<Services>) -> Class {
    Class::new(CLASS)
        .with_method(action(services, CLASS, "overview", vec![], overview))
        .with_method(action(services, CLASS, "exportMonth", vec![], export_month))
        .with_method(action(services, CLASS, "report", vec![], report))
}

/// What the pages know of the user, after the attribute `#[IsGranted]`.
struct Page<'a> {
    services: &'a Services,
    request: &'a RequestHandle,
    user: User,
    viewer: Viewer,
    today: DateTimeImmutable,
}

impl<'a> Page<'a> {
    fn new(services: &'a Services, request: &'a RequestHandle) -> Result<Self, Throwable> {
        deny_access_unless_granted(services, PERMISSION)?;
        let user = signed_in(services)?;
        let today = DateTimeFactory::for_user(&user).and_then(|dates| dates.date("today"));
        Ok(Self {
            services,
            request,
            viewer: services.viewer(&user)?,
            user,
            today: today.map_err(throwable)?,
        })
    }

    /// The text of a parameter in the address.
    fn field(&self, name: &str) -> Result<Option<String>, Throwable> {
        let value = self
            .request
            .with(|request| request.query().get(name, Value::Null));
        Ok(text(&value.map_err(throwable)?))
    }

    fn has(&self, name: &str) -> bool {
        self.request.with(|request| request.query().has(name))
    }

    fn is_on(&self, name: &str) -> bool {
        self.request.with(|request| is_on(request.query(), name))
    }

    /// The address has a period, so the user sent the form.
    fn has_period(&self) -> bool {
        self.has("month") || self.has("begin")
    }

    /// `createFromFormat($format, …)` for a parameter: a day in the time zone
    /// of the user.
    fn date(&self, name: &str, format: &str) -> Result<Option<DateTimeImmutable>, Throwable> {
        let value = self.field(name)?.unwrap_or_default();
        let zone = self.today.get_timezone();
        Ok(DateTimeImmutable::create_from_format(format, &value, Some(&zone)).ok())
    }

    /// `period($request)`: the days, and if they are not a month. Nothing if
    /// the last day is before the first.
    fn period(&self) -> Result<Option<(Days, bool)>, Throwable> {
        let begin = self.date("begin", "!Y-m-d")?;
        let end = self.date("end", "!Y-m-d")?;
        if let (Some(begin), Some(end)) = (begin, end) {
            let days = Days::new(&begin, &end).map_err(throwable)?;
            return Ok(days.map(|days| (days, true)));
        }
        let month = self.date("month", "!Y-m")?;
        let month = month.unwrap_or_else(|| self.today.clone());
        let days = Days::month(&month).map_err(throwable)?;
        Ok(Some((days, false)))
    }

    /// `addFlash('error', $translator->trans($message))`.
    fn flash(&self, message: &str) -> Result<(), Throwable> {
        let translator = RequestTranslator::new(locale(self.request));
        let text = translator.trans(Some(message.as_bytes()), &PhpArray::new(), None, None);
        let text = text.map_err(throwable)?;
        flash(self.request, "error", &text.to_string_lossy())
    }

    /// `applyQuery($filter, $request)`: the project and the days of a link in
    /// the overview.
    fn linked(&self, filter: Filter) -> Result<Filter, Throwable> {
        let project = self
            .request
            .with(|request| number_of(request.query(), "project"))?;
        let manager = self.services.database.manager().map_err(throwable)?;
        let found = find_by_ids(manager, PROJECT, &[project], &[]).map_err(throwable)?;
        let Some(project) = found.into_iter().next() else {
            return Ok(filter);
        };
        let customer = related(&project, "customer").map_err(throwable)?;
        let mut values = php_array![
            "project" => Value::Object(project),
            "customer" => customer.map_or(Value::Null, Value::Object),
        ];
        for name in ["begin", "end"] {
            if let Some(day) = self.date(name, "!Y-m-d")? {
                values.insert(name, DateTime::object(day));
            }
        }
        for name in ["billableOnly", "notExportedOnly"] {
            values.insert(name, (!self.has(name) || self.is_on(name)).into());
        }
        Ok(filter.with(&values))
    }
}

/// `overview($request)`: the customers and the projects of a period.
fn overview(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    let page = Page::new(services, request)?;
    let is_sent = page.has_period();
    let choice = Choice::new([
        (Only::Billable, !is_sent || page.is_on("billableOnly")),
        (Only::NotExported, !is_sent || page.is_on("notExportedOnly")),
    ]);
    let (days, is_custom) = if let Some(period) = page.period()? {
        period
    } else {
        page.flash(INVALID_RANGE)?;
        (Days::month(&page.today).map_err(throwable)?, false)
    };
    let load = || {
        let customers = summary(&services.database, &days, choice)?;
        let query = if is_custom {
            let [begin, end] = days.texts(DAY);
            php_array!["begin" => begin, "end" => end]
        } else {
            php_array!["month" => days.begin.format("Y-m")]
        };
        let date = |date: DateTimeImmutable| DateTime::object(date);
        Ok::<_, Thrown>(php_array![
            "page_setup" => PageSetup::new("fortnox.title").with_actions(OVERVIEW).value(),
            "custom" => is_custom,
            "periodQuery" => query,
            "previousMonth" => date(modify(&days.begin, "-1 month")?),
            "nextMonth" => date(modify(&days.begin, "+1 month")?),
            "begin" => date(days.begin.clone()),
            "end" => date(days.end.clone()),
            "billableOnly" => choice.has(Only::Billable),
            "notExportedOnly" => choice.has(Only::NotExported),
            "customers" => PhpArray::list(customers.into_iter().map(Value::from)),
        ])
    };
    let parameters = load().map_err(throwable)?;
    let template = "@Fortnox/fortnox/overview.html.twig";
    render(services, request, template, parameters)
}

/// `exportMonth($request)`: the reports of all projects.
fn export_month(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    let page = Page::new(services, request)?;
    let choice = Choice::new([
        (Only::Billable, page.is_on("billableOnly")),
        (Only::NotExported, page.is_on("notExportedOnly")),
    ]);
    let mut message = "fortnox.overview.export_nothing";
    // Without a period, the user selected nothing.
    if page.has_period() {
        if let Some((days, _)) = page.period()? {
            let found = archive(services, request, &page.viewer, &days, choice)?;
            if let Some((content, name)) = found {
                return attachment(content, &name, "application/zip");
            }
        } else {
            message = INVALID_RANGE;
        }
    }
    page.flash(message)?;
    let mut parameters = PhpArray::new();
    for name in ["month", "begin", "end"] {
        let value = page.field(name)?;
        parameters.insert(name, value.map_or(Value::Null, Value::from));
    }
    parameters.insert("billableOnly", i64::from(choice.has(Only::Billable)).into());
    parameters.insert(
        "notExportedOnly",
        i64::from(choice.has(Only::NotExported)).into(),
    );
    let target = url(services, OVERVIEW, parameters)?;
    redirect_to(target.to_php_string().unwrap_or_default(), 302)
}

/// The records that the form selects.
struct Selection {
    customer: Object,
    project: Object,
    days: Days,
    entries: Vec<Object>,
}

/// `find($filter, $user)` for the values of the form. The error is a text for
/// the page.
fn select(page: &Page<'_>, filter: &Filter) -> Result<Result<Selection, &'static str>, Thrown> {
    let values = [filter.get("customer"), filter.get("project")];
    let days = [filter.get("begin"), filter.get("end")];
    let [Value::Object(customer), Value::Object(project)] = values else {
        return Ok(Err(ORDER));
    };
    let [Some(begin), Some(end)] = days.map(|day| date_of(&day)) else {
        return Ok(Err(ORDER));
    };
    let owner = related(&project, "customer")?;
    let owner = owner.as_ref().map(id).transpose()?;
    let ids = [id(&customer)?, id(&project)?];
    if owner != Some(ids[0]) {
        return Ok(Err(
            "The selected project does not belong to the selected customer.",
        ));
    }
    let Some(days) = Days::new(&begin, &end)? else {
        return Ok(Err(ORDER));
    };
    let choice = Choice::new([
        (Only::Billable, filter.get("billableOnly").is_truthy()),
        (Only::NotExported, filter.get("notExportedOnly").is_truthy()),
    ]);
    let database = &page.services.database;
    let entries = find(database, page.viewer.clone(), ids, &days, choice)?;
    Ok(Ok(Selection {
        customer,
        project,
        days,
        entries,
    }))
}

/// `formData($filter)`: the values as a browser sends them.
fn form_data(filter: &Filter) -> Result<PhpArray, Thrown> {
    let mut data = PhpArray::new();
    for name in ["customer", "project"] {
        let entity = filter.get(name).as_object().map(id).transpose()?;
        data.insert(name, entity.map_or(Value::Null, Value::Int));
    }
    for name in ["begin", "end"] {
        let day = date_of(&filter.get(name)).map(|day| day.format(DAY));
        data.insert(name, day.map_or(Value::Null, Value::from));
    }
    for name in ["billableOnly", "notExportedOnly"] {
        if filter.get(name).is_truthy() {
            data.insert(name, "1".into());
        }
    }
    Ok(data)
}

/// `report($request)`: the records of one project, and their PDF.
fn report(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    let page = Page::new(services, request)?;
    let month = Days::month(&page.today).map_err(throwable)?;
    let end = kimai_rs::date_time_factory::start_of_day(&month.end).map_err(throwable)?;
    let mut filter = Filter::new(DateTime::object(month.begin), DateTime::object(end));
    let is_post = request.with_mut(|request| request.is_method("POST"));
    let is_post = is_post.map_err(throwable)?;
    let is_linked = !is_post && page.has("project");
    if is_linked {
        filter = page.linked(filter)?;
    }
    let options = php_array![
        "method" => "POST",
        "action" => url(services, REPORT, PhpArray::new())?,
    ];
    let factory = services.form_factory(request, &page.user)?;
    let form = factory.create(REPORT_FORM, filter.0.clone(), options);
    let form = form.map_err(throwable)?;
    let is_valid = if is_linked && !filter.get("project").is_null() {
        let data = form_data(&filter).map_err(throwable)?;
        form.submit(data.into(), true).map_err(throwable)?;
        form.is_valid().map_err(throwable)?
    } else {
        is_sent(request, &form)?
    };

    let mut entries = Vec::new();
    let mut error = None;
    if is_valid {
        match select(&page, &filter).map_err(throwable)? {
            Ok(selection) => {
                let wants_file = request.with(|request| request.request().has("download"));
                if wants_file && !selection.entries.is_empty() {
                    return file(services, request, &selection);
                }
                entries = selection.entries;
            }
            Err(message) => error = Some(message),
        }
    }
    let sum = total(&entries).map_err(throwable)?;
    let view = form.create_view(None).map_err(throwable)?;
    let parameters = php_array![
        "page_setup" => PageSetup::new("fortnox.title").with_actions(REPORT).value(),
        "form" => view_object(&view),
        "entries" => PhpArray::list(entries.into_iter().map(Value::Object)),
        "totalDuration" => sum,
        "searched" => is_valid && error.is_none(),
        "error" => error.map_or(Value::Null, Value::from),
    ];
    let template = "@Fortnox/fortnox/index.html.twig";
    render(services, request, template, parameters)
}

/// The PDF of the selected records.
fn file(
    services: &Services,
    request: &RequestHandle,
    selection: &Selection,
) -> Result<Response, Throwable> {
    let content = generate(
        services,
        request,
        (&selection.project, &selection.days),
        &selection.entries,
    )?;
    let name = name(&selection.customer, &selection.project, &selection.days);
    let name = format!("attachment; filename=\"{}.pdf\"", name.map_err(throwable)?);
    let headers = ResponseHeaderBag::new([
        ("Content-Type", "application/pdf"),
        ("Content-Disposition", name.as_str()),
        ("Content-Length", content.len().to_string().as_str()),
    ]);
    Response::new(Some(content), 200, headers.map_err(throwable)?).map_err(throwable)
}
