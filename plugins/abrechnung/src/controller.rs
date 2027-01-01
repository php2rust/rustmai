//! `Controller/AbrechnungController.php`.

use std::sync::Arc;

use kimai_rs::controller::data_table::{Columns, DataTable};
use kimai_rs::controller::page_setup::PageSetup;
use kimai_rs::controller::search::{handle_search_without, query_object_with};
use kimai_rs::controller::{
    Body, action, deny_access_unless_granted, flash, locale, redirect_to, redirect_to_route,
    render, signed_in, url,
};
use kimai_rs::date_time_factory::{DateTimeFactory, end_of_month, start_of_month, year_of};
use kimai_rs::error::throwable;
use kimai_rs::format::{date_short, month_and_year};
use kimai_rs::pagination::Pagination;
use kimai_rs::services::Services;
use kimai_rs::twig::object::view_object;
use kimai_rs::user::User;
use php2rs_compatibility_tools::value::filter::{FILTER_VALIDATE_INT, filter_var};
use php2rs_compatibility_tools::value::ops::to_int;
use php2rs_compatibility_tools::value::{Key, PhpArray, PhpString, Thrown, Value, php_array};
use symfony_form::form_factory_interface::FormFactoryInterface as _;
use symfony_form::form_interface::FormRef;
use symfony_http_foundation::header_bag::ResponseHeaderBag;
use symfony_http_foundation::header_utils::{DISPOSITION_ATTACHMENT, make_disposition};
use symfony_http_foundation::json_response::JsonResponse;
use symfony_http_foundation::request::Request;
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::controller::Parameter;
use symfony_http_kernel::controller_resolver::Class;
use symfony_http_kernel::exception::Throwable;
use symfony_security_csrf::CsrfToken;

use crate::billing::{Action, Billing, Outcome};
use crate::filter::{Filter, Period, State, clean};
use crate::form::{self, SEARCH_FORM, Selection};
use crate::items::{Groups, Range};
use crate::undo::{self, Entry};
use crate::{Texts, UPDATE_CHECK, csv};

const CLASS: &str = "KimaiPlugin\\AbrechnungBundle\\Controller\\AbrechnungController";
pub(crate) const INDEX: &str = "abrechnung_index";
pub(crate) const MARK: &str = "abrechnung_mark";
const TOKEN: &str = "abrechnung.mark";
const HELP: &str =
    "https://github.com/shrippen/kimai-abrechnung-bundle/blob/main/docs/abrechnung.md";
const PERFORM: &str = "performSearch";
const NO_SELECTION: &str = "abrechnung.no_selection";
/// `DateRangeType::DATE_SPACER`.
const DATE_SPACER: &str = " - ";
/// The parameters that the page for the export has with the same name.
const SHARED: [&str; 3] = ["customers", "users", "searchTerm"];

const BAD_REQUEST: i64 = 400;
const FORBIDDEN: i64 = 403;
const CONFLICT: i64 = 409;
const GONE: i64 = 410;
const UNPROCESSABLE: i64 = 422;

pub(crate) fn class(services: &Arc<Services>) -> Class {
    let method = |name, parameters, body: Body| action(services, CLASS, name, parameters, body);
    let parameter = Parameter::new("undo").typed("string");
    Class::new(CLASS)
        .with_method(method("index", vec![], index))
        .with_method(method("csv", vec![], download))
        .with_method(method("mark", vec![], mark))
        .with_method(method("undo", vec![parameter], take_back))
}

/// The list with its filter.
struct List {
    filter: Filter,
    selection: Selection,
    form: FormRef,
    search: kimai_rs::controller::search::Search,
}

impl List {
    /// Reads the filter of the request. The answer is nothing if the user
    /// changed the default search. The period is not a part of it.
    fn of(
        services: &Arc<Services>,
        request: &RequestHandle,
        user: &User,
    ) -> Result<Option<Self>, Throwable> {
        let mut filter = Filter::default();
        let options = php_array![
            "method" => "GET",
            "action" => url(services, INDEX, PhpArray::new())?,
        ];
        let factory = services.form_factory(request, user)?;
        let form = factory.create_named("", SEARCH_FORM, form::data(&filter), options);
        let form = form.map_err(throwable)?;
        let name = "AbrechnungQuery";
        let hidden = &["period"];
        let search = handle_search_without(services, request, user, &form, name, hidden)?;
        let Some(search) = search else {
            return Ok(None);
        };
        let selection = if form.is_submitted() {
            form::apply(&form, &mut filter).map_err(throwable)?
        } else {
            Selection::default()
        };
        Ok(Some(Self {
            filter,
            selection,
            form,
            search,
        }))
    }

    fn query(&self) -> Value {
        let filter = &self.filter;
        let search = filter.base.search_term.as_ref();
        let search = search.map_or(Value::Null, |search| {
            let original = Value::from(search.original());
            view_object("App\\Utils\\SearchTerm", [("getOriginalSearch", original)])
        });
        query_object_with(
            "KimaiPlugin\\AbrechnungBundle\\Repository\\Query\\AbrechnungQuery",
            &filter.base,
            filter.count(),
            &self.search,
            [
                ("getState", filter.state.name().into()),
                ("getCustomers", self.selection.customers.clone().into()),
                ("getUsers", self.selection.users.clone().into()),
                ("getSearchTerm", search),
            ],
        )
    }
}

/// `periodRange($query)`: in the time zone of the user.
fn range(dates: &DateTimeFactory, period: Option<Period>) -> Result<Range, Thrown> {
    Ok(match period {
        None => None,
        Some(period @ Period::Month { .. }) => {
            let day = dates.date(&format!("{}-01 12:00:00", period.text()))?;
            Some([start_of_month(&day)?, end_of_month(&day)?])
        }
        Some(Period::Year(year)) => {
            let day = dates.date(&format!("{year}-06-01 12:00:00"))?;
            Some(year_of(&day)?)
        }
    })
}

/// The parameters with a new period, for a link that starts a search.
fn with_period(mut parameters: PhpArray, period: Period) -> PhpArray {
    parameters.insert("period", period.text().into());
    parameters.insert(PERFORM, 1.into());
    parameters
}

/// `periodNav($query, $label)`: the links to other periods.
fn navigation(
    services: &Services,
    dates: &DateTimeFactory,
    filter: &Filter,
    label: &str,
) -> Result<PhpArray, Throwable> {
    let period = filter.period;
    let today = dates.date("now").map_err(throwable)?;
    let part = |format: &str| to_int(&today.format(format).into());
    let (year, month) = (part("Y"), part("n"));
    let this_month = Period::month(year, month);
    let is_year = matches!(period, Some(Period::Year(_)));
    let current = if is_year {
        Period::year(year)
    } else {
        this_month
    };
    let month = match period {
        Some(Period::Year(known)) if known != year => Period::month(known, 1),
        _ => this_month,
    };
    let link = |period: Option<Period>| match period {
        Some(period) => url(services, INDEX, with_period(filter.parameters(), period)),
        None => Ok(Value::Null),
    };
    let step = |by| link(period.and_then(|period| period.step(by)));
    Ok(php_array![
        "unit" => period.map_or(Value::Null, |period| period.unit().into()),
        "label" => label,
        "prev" => step(-1)?,
        "next" => step(1)?,
        "today" => link(current.filter(|_| period != current))?,
        "units" => php_array![
            "month" => link(month)?,
            "year" => link(Period::year(period.map_or(year, Period::year_of)))?,
        ],
    ])
}

/// `exportParams($query, $daterange)`: the page for the export with the same
/// records.
fn export_parameters(filter: &Filter, range: Option<String>) -> PhpArray {
    let mut parameters = php_array![
        PERFORM => 1,
        "exported" => filter.state.exported_filter(),
        "state" => 3,
        "billable" => 1,
    ];
    if let Some(range) = range {
        parameters.insert("daterange", range.into());
    }
    let own = filter.parameters();
    for (name, value) in own.iter() {
        if SHARED.iter().any(|shared| *name == Key::from(*shared)) {
            parameters.insert(name.clone(), value.clone());
        }
    }
    parameters
}

/// `getLegacyParams($request)`: the links of version 1 of the plugin.
fn old_parameters(request: &RequestHandle) -> Result<Option<PhpArray>, Throwable> {
    let has = |name: &&str| request.with(|request| request.query().has(name));
    if !["year", "month", "customer", "user"].iter().any(has) {
        return Ok(None);
    }
    let get = |name: &str| {
        let value = request.with(|request| request.query().get(name, Value::Null));
        value.map_err(throwable)
    };
    let mut parameters = php_array![PERFORM => 1];
    let (year, month) = (to_int(&get("year")?), to_int(&get("month")?));
    if let Some(period) = Period::month(year, month).or_else(|| Period::year(year)) {
        parameters.insert("period", period.text().into());
    }
    for (old, new) in [("customer", "customers"), ("user", "users")] {
        let options = php_array!["options" => php_array!["min_range" => 1]];
        let id = filter_var(&get(old)?, FILTER_VALIDATE_INT, &options.into());
        let id = id.map_err(throwable)?;
        if matches!(id, Value::Int(_)) {
            parameters.insert(new, PhpArray::list([id]).into());
        }
    }
    Ok(Some(parameters))
}

fn redirect(services: &Services, parameters: PhpArray) -> Result<Response, Throwable> {
    redirect_to(text(&url(services, INDEX, parameters)?), 302)
}

fn text(value: &Value) -> PhpString {
    value.to_php_string().unwrap_or_default()
}

fn token(services: &Services) -> Result<Value, Throwable> {
    let token = services.csrf_tokens.get_token(TOKEN).map_err(throwable)?;
    Ok(token.get_value().into())
}

/// `index($request)`.
fn index(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    deny_access_unless_granted(services, "view_invoice")?;
    if let Some(parameters) = old_parameters(request)? {
        return redirect(services, parameters);
    }
    let user = signed_in(services)?;
    let Some(list) = List::of(services, request, &user)? else {
        return redirect_to_route(services, request, INDEX);
    };
    let filter = &list.filter;
    let dates = DateTimeFactory::for_user(&user).map_err(throwable)?;
    let range = range(&dates, filter.period).map_err(throwable)?;
    let days = range.as_ref().map(|days| {
        let day = |day| date_short(user.locale(), user.timezone(), day);
        Ok(format!("{}{DATE_SPACER}{}", day(&days[0])?, day(&days[1])?))
    });
    let days: Option<Result<String, Thrown>> = days;
    let days = days.transpose().map_err(throwable)?;
    let texts = Texts::new(&locale(request));
    let label = match (filter.period, &range) {
        (Some(Period::Month { .. }), Some([begin, _])) => month_and_year(user.locale(), begin),
        (Some(period), _) => Ok(period.text()),
        (None, _) => texts.text("abrechnung.period_all"),
    };
    let label = label.map_err(throwable)?;
    let groups = Groups::load(services, services.viewer(&user)?, filter, range)?;

    let parameters = filter.parameters();
    let mut search = parameters.clone();
    search.insert(PERFORM, 1.into());
    let mut billed = parameters.clone();
    billed.insert("state", State::Billed.name().into());
    billed.insert(PERFORM, 1.into());
    let csv_url = if groups.customers.is_empty() {
        Value::Null
    } else {
        url(services, "abrechnung_csv", search)?
    };
    let payload = php_array![
        "mark_all" => php_array![
            "url" => url(services, MARK, php_array!["action" => Action::Mark.name()])?,
            "token" => token(services)?,
            "ids" => crate::items::list(&groups.sums.markable),
        ],
        "csv_url" => csv_url,
        "export_params" => export_parameters(filter, days),
    ];
    let query = list.query();
    let table = DataTable {
        name: "abrechnung".into(),
        query: query.clone(),
        records: Vec::new(),
        pagination: Pagination::new(0, 1, 1),
        pagination_route: None,
        reload_events: "",
        search_form: Some(list.form.clone()),
        batch_form: None,
        columns: Columns::default(),
    };
    let title = texts.with(
        "abrechnung.page_title",
        [("%period%", label.as_str().into())],
    );
    let setup = PageSetup::new(title.map_err(throwable)?)
        .with_help(HELP)
        .with_entity_actions("abrechnung", "index", payload)
        .with_table(table);
    let can_view_rate = services.is_granted("view_rate_own_timesheet")?
        || services.is_granted("view_rate_other_timesheet")?;
    let update_check = services.configuration.find(UPDATE_CHECK);
    let mut variables = php_array![
        "page_setup" => setup.value(),
        "query" => query,
        "period_label" => label.as_str(),
        "nav" => navigation(services, &dates, filter, &label)?,
        "filter_params" => parameters,
        "reset_url" => url(services, INDEX, php_array![PERFORM => 1])?,
        "billed_url" => url(services, INDEX, billed)?,
        "can_view_rate" => can_view_rate,
        "can_reopen" => services.is_granted("edit_exported_timesheet")?,
        "csrf_token_id" => TOKEN,
        "plugin_version" => env!("CARGO_PKG_VERSION"),
        "update_check" => update_check.is_null() || update_check.is_truthy(),
    ];
    for (name, value) in groups.view().iter() {
        variables.insert(name.clone(), value.clone());
    }
    render(
        services,
        request,
        "@Abrechnung/abrechnung/index.html.twig",
        variables,
    )
}

/// `csv($request)`: the sums of the list.
fn download(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    deny_access_unless_granted(services, "view_invoice")?;
    let user = signed_in(services)?;
    let Some(list) = List::of(services, request, &user)? else {
        return redirect_to_route(services, request, INDEX);
    };
    let period = list.filter.period;
    let dates = DateTimeFactory::for_user(&user).map_err(throwable)?;
    let range = range(&dates, period).map_err(throwable)?;
    let groups = Groups::load(services, services.viewer(&user)?, &list.filter, range)?;
    let texts = Texts::new(&locale(request));
    let content = csv::build(&groups, user.locale(), &texts).map_err(throwable)?;
    let period = period.map(|period| format!("-{}", period.text()));
    let name = format!("abrechnung{}.csv", period.unwrap_or_default());
    let disposition = make_disposition(DISPOSITION_ATTACHMENT.as_bytes(), name.as_bytes(), b"");
    let headers = ResponseHeaderBag::new([
        ("Content-Type", PhpString::from("text/csv; charset=UTF-8")),
        ("Content-Disposition", disposition.map_err(throwable)?),
    ]);
    let headers = headers.map_err(throwable)?;
    Response::new(Some(content), 200, headers).map_err(throwable)
}

/// The answer to a request that changes something.
struct Reply<'a> {
    services: &'a Services,
    request: &'a RequestHandle,
    texts: Texts,
    /// The filter of the list.
    parameters: PhpArray,
}

impl Reply<'_> {
    /// `wantsJson($request)`.
    fn wants_json(&self) -> Result<bool, Throwable> {
        let is_script = self.request.with(Request::is_xml_http_request);
        if is_script {
            return Ok(true);
        }
        let types = self.request.with_mut(Request::get_acceptable_content_types);
        let types = types.map_err(throwable)?;
        Ok(types
            .iter()
            .any(|kind| kind.as_bytes() == b"application/json"))
    }

    fn json(data: PhpArray, status: i64) -> Result<Response, Throwable> {
        JsonResponse::new(data.into(), status, Vec::<(&str, &str)>::new(), false)
            .map(Response::from)
            .map_err(throwable)
    }

    /// `refuse()`: nothing changed. `error` is the name of the error for a
    /// script.
    fn refuse(self, message: &str, status: i64, error: &str) -> Result<Response, Throwable> {
        if self.wants_json()? {
            let text = self.texts.flash(message).map_err(throwable)?;
            let data = php_array!["success" => false, "error" => error, "message" => text];
            return Self::json(data, status);
        }
        let kind = if message == NO_SELECTION {
            "warning"
        } else {
            "error"
        };
        flash(self.request, kind, message)?;
        redirect(self.services, self.parameters)
    }

    fn refuse_token(self, error: &str) -> Result<Response, Throwable> {
        self.refuse("action.csrf.error", BAD_REQUEST, error)
    }

    /// `answer()`. `nothing_done` is the status when no record changed.
    fn answer(
        self,
        outcome: &Outcome,
        nothing_done: i64,
        undo: Option<Value>,
    ) -> Result<Response, Throwable> {
        if self.wants_json()? {
            let mut data = outcome.json();
            if let Some(undo) = undo {
                data.insert("undo", undo);
            }
            let is_nothing = outcome.changed.is_empty() && !outcome.is_complete();
            return Self::json(data, if is_nothing { nothing_done } else { 200 });
        }
        flash(self.request, "kpu_result", &outcome.message)?;
        redirect(self.services, self.parameters)
    }
}

/// `isCsrfTokenValid(self::CSRF_TOKEN_ID, $request->request->get('_token'))`.
fn has_token(services: &Services, request: &RequestHandle) -> Result<bool, Throwable> {
    let token = request.with(|request| request.request().get("_token", Value::Null));
    let token = text(&token.map_err(throwable)?);
    let token = CsrfToken::new(TOKEN, Some(&token.to_string_lossy()));
    services
        .csrf_tokens
        .is_token_valid(&token)
        .map_err(throwable)
}

/// The numbers of an array of the form, each once.
fn sent_ids(request: &RequestHandle, names: &[&str]) -> Result<Vec<i64>, Throwable> {
    let mut ids = Vec::new();
    for name in names {
        let sent = request.with(|request| request.request().all_of(name));
        for id in sent.map_err(throwable)?.values().map(to_int) {
            if !ids.contains(&id) {
                ids.push(id);
            }
        }
    }
    Ok(ids)
}

fn billing<'a>(
    services: &'a Services,
    request: &RequestHandle,
    user: &User,
    texts: &'a Texts,
) -> Result<Billing<'a>, Throwable> {
    Ok(Billing {
        services,
        timesheets: services.timesheet_service(request, user)?,
        texts,
    })
}

/// `mark($request)`.
fn mark(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    deny_access_unless_granted(services, "view_invoice")?;
    let mut parameters = clean(&request.with(|request| request.query().all().clone()));
    // Without it, Kimai loads the default search.
    parameters.insert(PERFORM, 1.into());
    let reply = Reply {
        services,
        request,
        texts: Texts::new(&locale(request)),
        parameters,
    };
    if !has_token(services, request)? {
        return reply.refuse_token("invalid_csrf_token");
    }
    let action = request.with(|request| {
        let usual = request.query().get("action", Value::Null)?;
        request.request().get("action", usual)
    });
    let action = text(&action.map_err(throwable)?);
    let Some(action) = Action::of(&action.to_string_lossy()) else {
        return reply.refuse("abrechnung.invalid_action", BAD_REQUEST, "invalid_action");
    };
    let mut ids = sent_ids(request, &["ids", "timesheets"])?;
    ids.retain(|id| *id > 0);
    if ids.is_empty() {
        return reply.refuse(NO_SELECTION, BAD_REQUEST, "no_selection");
    }
    let user = signed_in(services)?;
    let outcome = billing(services, request, &user, &reply.texts)?.apply(&ids, action)?;
    let undo = if outcome.changed.is_empty() {
        Value::Null
    } else {
        let entry = Entry {
            user: user.id(),
            action,
            changed: outcome.changed.clone(),
        };
        let name = undo::remember(request, &entry)?;
        php_array![
            "url" => url(services, "abrechnung_undo", php_array!["undo" => name])?,
            "token" => token(services)?,
            "ids" => outcome.changed_ids(),
        ]
        .into()
    };
    reply.answer(&outcome, UNPROCESSABLE, Some(undo))
}

/// `undo($request, $undo)`: only the same user takes the action back, in the
/// same session and in 15 minutes.
fn take_back(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    deny_access_unless_granted(services, "view_invoice")?;
    let reply = Reply {
        services,
        request,
        texts: Texts::new(&locale(request)),
        parameters: PhpArray::new(),
    };
    if !has_token(services, request)? {
        return reply.refuse_token("action.csrf.error");
    }
    let name = text(arguments.get(1).unwrap_or(&Value::Null));
    let name = name.to_string_lossy();
    let Some(entry) = undo::find(request, &name)? else {
        let message = "abrechnung.undo.expired";
        return reply.refuse(message, GONE, message);
    };
    let user = signed_in(services)?;
    let mut ids = sent_ids(request, &["ids"])?;
    if !entry.allows(user.id(), &ids) {
        let message = "abrechnung.undo.not_allowed";
        return reply.refuse(message, FORBIDDEN, message);
    }
    if ids.is_empty() {
        ids = entry.changed.iter().map(|(id, _)| *id).collect();
    }
    let outcome = billing(services, request, &user, &reply.texts)?.undo(&entry, &ids)?;
    undo::forget(request, &name)?;
    reply.answer(&outcome, CONFLICT, None)
}
