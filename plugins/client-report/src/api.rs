//! `Controller/Api/ClientReportApiController.php`,
//! `WorkReportApiController.php` and `ApiJson.php`.

use std::sync::Arc;

use kimai_rs::controller::{Body, action, deny_access_unless_granted, is_on, number_of, signed_in};
use kimai_rs::doctrine::RequestDatabase;
use kimai_rs::doctrine::entity::{change, id, items, read, read_text, related, text, write};
use kimai_rs::doctrine::getters::local_date;
use kimai_rs::doctrine::mapping::{ACTIVITY, CUSTOMER, PROJECT, TAG, USER};
use kimai_rs::error::throwable;
use kimai_rs::services::Services;
use kimai_rs::user::display_name_of;
use kimai_rs::user::external::load;
use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::value::ops::to_int;
use php2rs_compatibility_tools::value::{Key, Object, PhpArray, Thrown, Value, php_array};
use symfony_http_foundation::header_bag::ResponseHeaderBag;
use symfony_http_foundation::json_response::JsonResponse;
use symfony_http_foundation::request::Request;
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::controller::Parameter;
use symfony_http_kernel::controller_resolver::Class;
use symfony_http_kernel::exception::Throwable;

use crate::entity::{REPORT, date, is_expired, is_revoked, new_report, set_date};
use crate::labels::{ENGLISH, LANGUAGES};
use crate::manage::translate;
use crate::numbers::hm;
use crate::report::{ReportData, duration, is_billable};
use crate::request::{DAY, Failure, Parser, day, is_digits};
use crate::share::{PDF_ROUTE, ROUTE, absolute_url, address_of};
use crate::work::{ATOM, extend};
use crate::{TEAMLEAD, VIEW, manager, repository, work, work_page};

const LINKS: &str = "KimaiPlugin\\ClientReportBundle\\Controller\\Api\\ClientReportApiController";
const WORK: &str = "KimaiPlugin\\ClientReportBundle\\Controller\\Api\\WorkReportApiController";
/// `DEFAULT_ENCODING_OPTIONS | UNESCAPED_SLASHES | UNESCAPED_UNICODE | PRESERVE_ZERO_FRACTION`.
const FLAGS: i64 = 15 | 64 | 256 | 1024;
const OK: i64 = 200;
const CREATED: i64 = 201;
const NO_CONTENT: i64 = 204;
const NOT_VALID: i64 = 400;
const NOT_FOUND: i64 = 404;
const STATES: [&str; 3] = ["active", "revoked", "expired"];
const LONGEST_TITLE: usize = 255;
/// The fields of a new link.
const FIELDS: [&str; 12] = [
    "customer",
    "project",
    "begin",
    "end",
    "locale",
    "showNonBillable",
    "title",
    "expiresAt",
    "users",
    "activities",
    "tags",
    "excludedProjects",
];

pub(crate) fn classes(services: &Arc<Services>) -> [Class; 2] {
    let method =
        |class, name, parameters, body: Body| action(services, class, name, parameters, body);
    let link = || vec![Parameter::new("id").typed("int")];
    [
        Class::new(LINKS)
            .with_method(method(LINKS, "list", vec![], list))
            .with_method(method(LINKS, "create", vec![], create))
            .with_method(method(LINKS, "get", link(), get))
            .with_method(method(LINKS, "data", link(), data))
            .with_method(method(LINKS, "delete", link(), delete))
            .with_method(method(LINKS, "restore", link(), restore)),
        Class::new(WORK)
            .with_method(method(WORK, "report", vec![], report))
            .with_method(method(WORK, "pdf", vec![], pdf)),
    ]
}

/// `ApiJson::ok($data, $status)`.
fn json(data: &Value, status: i64) -> Result<Response, Throwable> {
    let headers = Vec::<(&str, &str)>::new();
    let response = JsonResponse::new(Value::Null, status, headers, false);
    let mut response = response.map_err(throwable)?;
    response.set_encoding_options(FLAGS).map_err(throwable)?;
    response.set_data(data).map_err(throwable)?;
    Ok(Response::from(response))
}

/// `ApiJson::error($message, $status)`.
fn failed(message: &str, status: i64) -> Result<Response, Throwable> {
    let error = php_array!["code" => status, "message" => message];
    json(&Value::Array(error), status)
}

/// `state($report)`.
fn state(report: &Object) -> Result<&'static str, Thrown> {
    Ok(if is_revoked(report)? {
        "revoked"
    } else if is_expired(report)? {
        "expired"
    } else {
        "active"
    })
}

/// The customer of the report, or that of its project.
fn customer_of(report: &Object) -> Result<Option<Object>, Thrown> {
    if let Some(customer) = related(report, "customer")? {
        return Ok(Some(customer));
    }
    let project = related(report, "project")?;
    project.map_or(Ok(None), |project| related(&project, "customer"))
}

/// `list($request)`.
fn list(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    deny_access_unless_granted(services, TEAMLEAD)?;
    let (wanted, customer, project) = request.with(|request| {
        let query = request.query();
        let wanted = query.get("state", "".into()).map_err(throwable)?;
        let wanted = text(&wanted).unwrap_or_default();
        if !wanted.is_empty() && !STATES.contains(&wanted.as_str()) {
            return Ok((None, 0, 0));
        }
        let (customer, project) = (number_of(query, "customer")?, number_of(query, "project")?);
        Ok::<_, Throwable>((Some(wanted), customer, project))
    })?;
    let Some(wanted) = wanted else {
        let message = "\"state\" must be one of: active, revoked, expired.";
        return failed(message, NOT_VALID);
    };
    let is_wanted = |report: &Object| -> Result<bool, Thrown> {
        let is = |entity: Option<Object>, wanted: i64| -> Result<bool, Thrown> {
            let id = entity.as_ref().map(id).transpose()?;
            Ok(wanted <= 0 || id == Some(wanted))
        };
        Ok(is(customer_of(report)?, customer)?
            && is(related(report, "project")?, project)?
            && (wanted.is_empty() || state(report)? == wanted))
    };
    let mut result = Vec::new();
    for report in repository::find_all(&services.database).map_err(throwable)? {
        if is_wanted(&report).map_err(throwable)? {
            result.push(normalize(services, &report)?);
        }
    }
    json(&PhpArray::list(result).into(), OK)
}

/// A wrong field: the message and the status.
struct Wrong(String, i64);

enum Refusal {
    Wrong(Wrong),
    Other(Thrown),
}

impl From<Thrown> for Refusal {
    fn from(error: Thrown) -> Self {
        Self::Other(error)
    }
}

fn wrong(message: impl Into<String>) -> Refusal {
    Refusal::Wrong(Wrong(message.into(), NOT_VALID))
}

/// The fields of a new link.
struct Fields<'a> {
    database: &'a RequestDatabase,
    data: PhpArray,
}

/// An id, which is a number or a text with digits.
fn number(value: &Value) -> Option<i64> {
    match value {
        Value::Int(number) => Some(*number),
        Value::String(_) => {
            let digits = text(value).filter(|text| is_digits(text))?;
            Some(to_int(&digits.into()))
        }
        _ => None,
    }
}

impl Fields<'_> {
    /// A field that is not `null`.
    fn get(&self, name: &str) -> Option<&Value> {
        let value = self.data.get(&Key::from(name));
        value.filter(|value| !value.is_null())
    }

    /// `date($value, $field)`.
    fn date(&self, name: &str) -> Result<DateTimeImmutable, Refusal> {
        let value = self.get(name);
        let Some(text) = value
            .filter(|value| matches!(value, Value::String(_)))
            .and_then(text)
        else {
            return Err(wrong(format!("\"{name}\" is required, format YYYY-MM-DD.")));
        };
        day(&text, None).ok_or_else(|| {
            wrong(format!(
                "\"{name}\" must be a date in the format YYYY-MM-DD, got \"{text}\"."
            ))
        })
    }

    /// `entity($repository, $id, $label)`.
    fn entity(&self, class: &str, value: &Value, label: &str) -> Result<Object, Refusal> {
        let id = number(value);
        let id = id.ok_or_else(|| wrong(format!("\"{label}\" must be a numeric id.")))?;
        let entity = repository::find(self.database, class, id)?;
        entity.ok_or_else(|| Refusal::Wrong(Wrong(format!("Unknown {label} {id}."), NOT_FOUND)))
    }

    /// `ids($data, $field)`.
    fn ids(&self, name: &str) -> Result<Vec<Value>, Refusal> {
        let values = match self.get(name) {
            None => return Ok(Vec::new()),
            Some(Value::Array(values)) => values.values().cloned().collect::<Vec<_>>(),
            Some(_) => return Err(wrong(format!("\"{name}\" must be a list of ids."))),
        };
        if values.iter().any(|value| number(value).is_none()) {
            let message = format!("\"{name}\" must be a list of numeric ids.");
            return Err(wrong(message));
        }
        Ok(values)
    }

    /// The report that these fields describe.
    fn report(&self) -> Result<Object, Refusal> {
        let report = new_report()?;
        if self.get("customer").is_some() && self.get("project").is_some() {
            let message = "Pass either \"customer\" or \"project\", not both.";
            return Err(wrong(message));
        }
        for (name, class) in [("project", PROJECT), ("customer", CUSTOMER)] {
            if let Some(value) = self.get(name) {
                let entity = self.entity(class, value, name)?;
                write(&report, name, Value::Object(entity))?;
            }
        }
        set_date(&report, "dateStart", Some(self.date("begin")?))?;
        set_date(&report, "dateEnd", Some(self.date("end")?))?;
        if self.get("expiresAt").is_some() {
            set_date(&report, "expiresAt", Some(self.date("expiresAt")?))?;
        }
        let locale = self.get("locale").map_or(Some(ENGLISH), |value| {
            let text = text(value).filter(|_| matches!(value, Value::String(_)))?;
            let mut known = LANGUAGES.iter().map(|(_, locale)| *locale);
            known.find(|locale| *locale == text)
        });
        let Some(locale) = locale else {
            let known = LANGUAGES.map(|(_, locale)| locale).join(", ");
            return Err(wrong(format!("\"locale\" must be one of: {known}.")));
        };
        write(&report, "locale", locale.into())?;
        match self.data.get(&Key::from("showNonBillable")) {
            None => {}
            Some(Value::Bool(shows)) => write(&report, "showNonBillable", (*shows).into())?,
            Some(_) => return Err(wrong("\"showNonBillable\" must be true or false.")),
        }
        if let Some(value) = self.get("title") {
            let title = text(value).filter(|_| matches!(value, Value::String(_)));
            let Some(title) = title.filter(|title| title.chars().count() <= LONGEST_TITLE) else {
                let message = "\"title\" must be a string of at most 255 characters.";
                return Err(wrong(message));
            };
            if !title.is_empty() {
                write(&report, "title", title.into())?;
            }
        }
        for (name, class, label) in [
            ("users", USER, "user"),
            ("activities", ACTIVITY, "activity"),
            ("tags", TAG, "tag"),
            ("excludedProjects", PROJECT, "project"),
        ] {
            for value in self.ids(name)? {
                let entity = self.entity(class, &value, label)?;
                change(&report, name, &entity, true)?;
            }
        }
        Ok(report)
    }
}

/// `create($request)`.
fn create(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    deny_access_unless_granted(services, TEAMLEAD)?;
    let Ok(data) = request.with_mut(Request::to_array) else {
        return failed("The body must be a JSON object.", NOT_VALID);
    };
    let names = data
        .keys()
        .map(|name| String::from_utf8_lossy(&name.bytes()).into_owned());
    let unknown: Vec<_> = names
        .filter(|name| !FIELDS.contains(&name.as_str()))
        .collect();
    if !unknown.is_empty() {
        let (unknown, known) = (unknown.join(", "), FIELDS.join(", "));
        let message = format!("Unknown field(s): {unknown}. Allowed: {known}.");
        return failed(&message, NOT_VALID);
    }
    let database = &services.database;
    let report = match (Fields { database, data }).report() {
        Ok(report) => report,
        Err(Refusal::Wrong(Wrong(message, status))) => return failed(&message, status),
        Err(Refusal::Other(error)) => return Err(throwable(error)),
    };
    if let Some(problem) = manager::validate(&report).map_err(throwable)? {
        let message = translate(ENGLISH.to_owned(), problem.message()).map_err(throwable)?;
        return failed(&message, NOT_VALID);
    }
    let user = signed_in(services)?;
    if let Some(creator) = load(database, &user).map_err(throwable)? {
        manager::create(database, &report, creator).map_err(throwable)?;
    }
    json(&normalize(services, &report)?, CREATED)
}

/// The link of the address. The result is `Err` with the answer for an
/// unknown one.
fn link(services: &Services, arguments: &[Value]) -> Result<Result<Object, Response>, Throwable> {
    deny_access_unless_granted(services, TEAMLEAD)?;
    let id = arguments.get(1).map_or(0, to_int);
    let report = repository::find(&services.database, REPORT, id).map_err(throwable)?;
    Ok(match report {
        Some(report) => Ok(report),
        None => Err(failed(
            &format!("Client report {id} not found."),
            NOT_FOUND,
        )?),
    })
}

/// `get($id)`.
fn get(
    services: &Arc<Services>,
    _: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    match link(services, arguments)? {
        Ok(report) => json(&normalize(services, &report)?, OK),
        Err(answer) => Ok(answer),
    }
}

fn name_of(entry: &Object, property: &str) -> Result<Value, Thrown> {
    let entity = related(entry, property)?;
    entity.map_or(Ok(Value::Null), |entity| read(&entity, "name"))
}

/// A record as the client sees it.
fn entry_data(entry: &Object) -> Result<Value, Thrown> {
    let moment = |property| -> Result<Value, Thrown> {
        let date = local_date(entry, property)?;
        Ok(date.map_or(Value::Null, |date| date.format(ATOM).into()))
    };
    let user = related(entry, "user")?;
    let user = user.map(|user| display_name_of(&user)).transpose()?;
    let seconds = duration(entry)?;
    Ok(php_array![
        "id" => id(entry)?,
        "begin" => moment("begin")?,
        "end" => moment("end")?,
        "seconds" => seconds,
        "hm" => hm(seconds),
        "user" => user.map_or(Value::Null, Value::from),
        "project" => name_of(entry, "project")?,
        "activity" => name_of(entry, "activity")?,
        "description" => read_text(entry, "description")?,
        "billable" => is_billable(entry)?,
    ]
    .into())
}

/// `data($id)`: the numbers that the client sees.
fn data(
    services: &Arc<Services>,
    _: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let report = match link(services, arguments)? {
        Ok(report) => report,
        Err(answer) => return Ok(answer),
    };
    let numbers = || -> Result<PhpArray, Thrown> {
        let data = ReportData::new(&services.database, &report)?;
        let count = |number: usize| i64::try_from(number).unwrap_or(i64::MAX);
        let by_name = |list: &[(String, i64)]| -> PhpArray {
            let list = list.iter().map(|(name, seconds)| {
                let row = php_array!["seconds" => *seconds, "hm" => hm(*seconds)];
                (name.as_str(), Value::Array(row))
            });
            list.collect()
        };
        let entries = data.entries.iter().map(entry_data);
        Ok(php_array![
            "totals" => php_array![
                "seconds" => data.total,
                "hm" => hm(data.total),
                "billableSeconds" => data.billable,
                "billableHm" => hm(data.billable),
                "nonBillableSeconds" => data.non_billable(),
                "nonBillableHm" => hm(data.non_billable()),
                "billablePercent" => data.percent(),
                "entries" => count(data.entry_count),
                "people" => count(data.people),
                "days" => count(data.days),
                "averageDailyBillableSeconds" => data.per_day(),
            ],
            "billableByPerson" => by_name(&data.per_person),
            "billableByActivity" => by_name(&data.per_activity),
            "entriesShown" => count(data.entries.len()),
            "entries" => PhpArray::list(entries.collect::<Result<Vec<_>, _>>()?),
        ])
    };
    let mut answer = php_array!["report" => normalize(services, &report)?];
    extend(&mut answer, &numbers().map_err(throwable)?);
    json(&answer.into(), OK)
}

/// `delete($id, $request)`.
fn delete(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let report = match link(services, arguments)? {
        Ok(report) => report,
        Err(answer) => return Ok(answer),
    };
    if request.with(|request| is_on(request.query(), "purge")) {
        repository::remove(&services.database, &report).map_err(throwable)?;
        let headers = ResponseHeaderBag::new(Vec::<(&str, &str)>::new()).map_err(throwable)?;
        return Response::new(None::<&str>, NO_CONTENT, headers).map_err(throwable);
    }
    change_state(services, &report, Some(DateTimeImmutable::now()))
}

/// `restore($id)`.
fn restore(
    services: &Arc<Services>,
    _: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    match link(services, arguments)? {
        Ok(report) => change_state(services, &report, None),
        Err(answer) => Ok(answer),
    }
}

fn change_state(
    services: &Services,
    report: &Object,
    revoked_at: Option<DateTimeImmutable>,
) -> Result<Response, Throwable> {
    set_date(report, "revokedAt", revoked_at).map_err(throwable)?;
    repository::save(&services.database, report).map_err(throwable)?;
    json(&normalize(services, report)?, OK)
}

/// The id and the name of an entity.
fn named(entity: &Object) -> Result<Value, Thrown> {
    let name = if entity.instance_of(USER) {
        display_name_of(entity)?.into()
    } else {
        read(entity, "name")?
    };
    Ok(php_array!["id" => id(entity)?, "name" => name].into())
}

/// `normalize($report)`.
fn normalize(services: &Services, report: &Object) -> Result<Value, Throwable> {
    let [url, pdf_url] = [
        address_of(services, report, ROUTE)?,
        address_of(services, report, PDF_ROUTE)?,
    ];
    let fields = || -> Result<PhpArray, Thrown> {
        let optional =
            |entity: Option<Object>| entity.map_or(Ok(Value::Null), |entity| named(&entity));
        let moment = |property, format| -> Result<Value, Thrown> {
            let date = date(report, property)?;
            Ok(date.map_or(Value::Null, |date| date.format(format).into()))
        };
        let list = |property| -> Result<PhpArray, Thrown> {
            let entities = items(report, property)?;
            let entities = entities.iter().map(named);
            Ok(PhpArray::list(entities.collect::<Result<Vec<_>, _>>()?))
        };
        let project = related(report, "project")?;
        let scope = if project.is_some() {
            "project"
        } else {
            "customer"
        };
        let creator = related(report, "createdBy")?;
        let creator = creator.map_or(Ok(Value::Null), |creator| read(&creator, "username"))?;
        Ok(php_array![
            "id" => id(report)?,
            "token" => read(report, "token")?,
            "url" => url,
            "pdfUrl" => pdf_url,
            "title" => read(report, "title")?,
            "customer" => optional(customer_of(report)?)?,
            "project" => optional(project)?,
            "scope" => scope,
            "begin" => moment("dateStart", DAY)?,
            "end" => moment("dateEnd", DAY)?,
            "locale" => read(report, "locale")?,
            "showNonBillable" => read(report, "showNonBillable")?,
            "users" => list("users")?,
            "activities" => list("activities")?,
            "tags" => list("tags")?,
            "excludedProjects" => list("excludedProjects")?,
            "state" => state(report)?,
            "expiresAt" => moment("expiresAt", DAY)?,
            "revokedAt" => moment("revokedAt", ATOM)?,
            "views" => read(report, "views")?,
            "lastViewAt" => moment("lastViewAt", ATOM)?,
            "createdAt" => moment("createdAt", ATOM)?,
            "createdBy" => creator,
        ])
    };
    Ok(fields().map_err(throwable)?.into())
}

/// `report($request)`: the work report with the addresses of its page and its
/// PDF.
fn report(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    deny_access_unless_granted(services, VIEW)?;
    let user = signed_in(services)?;
    let parser = Parser::new(services, request, &user)?;
    let query = match parser.parse(request) {
        Ok(query) => query,
        Err(Failure::Request { message, status }) => return failed(&message, status),
        Err(Failure::Other(error)) => return Err(error),
    };
    let mut report = work::build(&parser, &query)?;
    let address = |route, name: &str, value: &str| {
        let mut parameters = query.parameters().map_err(throwable)?;
        parameters.insert(name, value.into());
        absolute_url(services, route, parameters)
    };
    let links = php_array![
        "panel" => address(work_page::ROUTE, "_locale", user.language())?,
        "pdf" => address(
            "client_report_api_work_report_pdf",
            "timezone",
            &query.zone.get_name(),
        )?,
    ];
    report.insert("links", links.into());
    json(&report.into(), OK)
}

/// `pdf($request)`.
fn pdf(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    deny_access_unless_granted(services, VIEW)?;
    let user = signed_in(services)?;
    let parser = Parser::new(services, request, &user)?;
    let query = match parser.parse(request) {
        Ok(query) => query,
        Err(Failure::Request { message, status }) => return failed(&message, status),
        Err(Failure::Other(error)) => return Err(error),
    };
    let language = request.with(|request| request.query().get("locale", user.language().into()));
    let language = text(&language.map_err(throwable)?).unwrap_or_default();
    let mut known = LANGUAGES.iter().map(|(_, locale)| *locale);
    let language = known.find(|locale| *locale == language).unwrap_or(ENGLISH);
    work_page::pdf_response(&parser, request, &query, language)
}
