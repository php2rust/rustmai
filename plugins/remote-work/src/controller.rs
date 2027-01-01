//! `Controller/RemoteWorkController.php`.

use std::collections::BTreeMap;
use std::sync::Arc;

use kimai_rs::controller::data_table::{Columns, DataTable};
use kimai_rs::controller::entity_pages::redirect_after_create;
use kimai_rs::controller::form_page::{flash_error, is_sent};
use kimai_rs::controller::page_setup::PageSetup;
use kimai_rs::controller::reporting::{Values, sent_form};
use kimai_rs::controller::search::{Search, query_object};
use kimai_rs::controller::{
    Body, access_denied, action, attachment, deny_access_unless_granted, find, flash, has_token,
    is_on, locale, redirect_to, redirect_to_route, render, signed_in, url,
};
use kimai_rs::date_time_factory::DateTimeFactory;
use kimai_rs::doctrine::entity::{id, read_text, related};
use kimai_rs::doctrine::mapping::USER;
use kimai_rs::error::throwable;
use kimai_rs::export::FileFormat;
use kimai_rs::export::entity::{self, Column, Extra, Kind as CellKind, Table};
use kimai_rs::export::filename::ascii;
use kimai_rs::form::multi_update::{self, MULTI_UPDATE_TABLE};
use kimai_rs::form::reporting::CONTRACT_BY_USER_FORM;
use kimai_rs::pagination::Pagination;
use kimai_rs::repository::query::{BaseQuery, Order};
use kimai_rs::services::Services;
use kimai_rs::twig::translator::RequestTranslator;
use kimai_rs::user::{User, display_name_of};
use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::date::object::{DateTime, date_of};
use php2rs_compatibility_tools::value::ops::to_int;
use php2rs_compatibility_tools::value::{Key, Object, PhpArray, Thrown, Value, php_array};
use php2rs_doctrine_orm::run_now::run_now;
use symfony_form::form_factory_interface::FormFactoryInterface as _;
use symfony_form::form_interface::FormRef;
use symfony_form::form_view::view_object as form_view;
use symfony_http_foundation::header_bag::ResponseHeaderBag;
use symfony_http_foundation::request::Request;
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::controller::Parameter;
use symfony_http_kernel::controller_resolver::Class;
use symfony_http_kernel::exception::{HttpArgs, HttpException, Throwable};
use symfony_translation_contracts::TranslatorInterface as _;

use crate::calendar::Calendar;
use crate::entity::{NEW, REMOTE_WORK, date, has_status, new_entry, set_date};
use crate::form::{FORM, INCLUDE_USER, IS_EDIT, YEAR};
use crate::kind::{KINDS, Kind};
use crate::service::{DAY, Service, end, of_month, of_year, overlaps, statistic};
use crate::settings::Settings;

const CLASS: &str = "KimaiPlugin\\RemoteWorkBundle\\Controller\\RemoteWorkController";
/// The page with the days, which is also its title.
pub(crate) const ROUTE: &str = "remote_work";
/// The name of the buttons of the page.
pub(crate) const PAGE_ACTIONS: &str = "remote_work_page";

pub(crate) const VIEW: &str = "view_own_remote_work";
pub(crate) const VIEW_OTHERS: &str = "view_other_remote_work";
pub(crate) const EDIT: &str = "edit_own_remote_work";
pub(crate) const EDIT_OTHERS: &str = "edit_other_remote_work";
pub(crate) const DELETE: &str = "delete_own_remote_work";
pub(crate) const DELETE_OTHERS: &str = "delete_other_remote_work";
const APPROVE: &str = "approve_remote_work";

/// A list has all days of a month on one page.
const PAGE_SIZE: i64 = 999;

pub(crate) fn class(services: &Arc<Services>) -> Class {
    let method = |name, parameters: &[(&str, &str)], body: Body| {
        let parameters = parameters
            .iter()
            .map(|(name, kind)| Parameter::new(*name).typed(*kind));
        action(services, CLASS, name, parameters.collect(), body)
    };
    let text = "string";
    let of_year = [("year", "DateTimeInterface"), ("profile", text)];
    let of_batch = [("year", text), ("user", text)];
    let entity = [("id", text)];
    let new = [("type", text), ("profile", text), ("date", text)];
    let month = [("year", "int"), ("month", "int"), ("profile", text)];
    Class::new(CLASS)
        .with_method(method("index", &[], index))
        .with_method(method("create", &new, create))
        .with_method(method("edit", &entity, edit))
        .with_method(method("batchDelete", &of_batch, delete_selected))
        .with_method(method("batchApprove", &of_batch, approve_selected))
        .with_method(method("batchReject", &of_batch, reject_selected))
        .with_method(method("delete", &entity, delete))
        .with_method(method("syncToCalendar", &month, synchronize))
        .with_method(method("export", &of_year, export))
        .with_method(method("icalExport", &of_year, export_calendar))
}

fn page_setup() -> PageSetup {
    PageSetup::new(ROUTE).with_actions(PAGE_ACTIONS)
}

fn argument(arguments: &[Value], place: usize) -> Value {
    arguments.get(place).cloned().unwrap_or_default()
}

/// The id of the signed-in user, who has the permission for the pages.
fn viewer(services: &Services) -> Result<User, Throwable> {
    deny_access_unless_granted(services, VIEW)?;
    signed_in(services)
}

/// The user of an address.
fn user_of(services: &Services, argument: &Value) -> Result<(i64, Object), Throwable> {
    let user = find(services, USER, to_int(argument))?;
    Ok((id(&user).map_err(throwable)?, user))
}

/// Refuses the page of another user without the permission.
fn check(services: &Services, is_own: bool, other: &str, message: &str) -> Result<(), Throwable> {
    if is_own || services.is_granted(other)? {
        return Ok(());
    }
    Err(access_denied(message))
}

/// `redirectToRoute('remote_work', ['user' => $user, 'date' => $date])`.
fn redirect_to_year(services: &Services, user: i64, date: &str) -> Result<Response, Throwable> {
    let url = url(services, ROUTE, php_array!["user" => user, "date" => date])?;
    redirect_to(url.to_php_string().unwrap_or_default(), 302)
}

/// The days of a month.
#[derive(Default)]
struct Month {
    works: Vec<Object>,
    has_new: bool,
}

/// The months with their days.
fn by_month(works: &[Object]) -> Result<BTreeMap<String, Month>, Thrown> {
    let mut months = BTreeMap::<String, Month>::new();
    for work in works {
        let Some(date) = date(work)? else {
            continue;
        };
        let month = months.entry(date.format("Y-m")).or_default();
        month.has_new |= has_status(work, NEW)?;
        month.works.push(work.clone());
    }
    Ok(months)
}

/// What is the same in the tables of all months.
struct Tables<'a> {
    services: &'a Arc<Services>,
    request: &'a RequestHandle,
    needs_approval: bool,
    /// The CSS classes of the column with the name, for another user.
    user_column: Option<&'static str>,
    year: String,
    user: i64,
}

impl Tables<'_> {
    fn table(&self, name: &str, month: Month) -> Result<DataTable, Throwable> {
        let batch_form = if month.has_new && self.needs_approval {
            batch_form(self.services, self.request, (&self.year, self.user), "new")?
        } else {
            None
        };
        let mut columns = if batch_form.is_some() {
            Columns::with_selection()
        } else {
            Columns::default()
        };
        let mut add = |name, class| {
            columns.add_column(name, php_array!["class" => class, "orderBy" => false]);
        };
        let narrow = "alwaysVisible w-min";
        add("date", narrow);
        add("type", narrow);
        add("time", narrow);
        if self.needs_approval {
            add("status", narrow);
        }
        if let Some(class) = self.user_column {
            add("user", class);
        }
        add("comment", "d-none d-md-table-cell");
        columns.add_column("actions", php_array!["class" => "actions"]);
        let total = i64::try_from(month.works.len()).map_err(throwable)?;
        Ok(DataTable {
            name: format!("remote_work_{name}").into(),
            query: query_object(
                "App\\Repository\\Query\\BaseQuery",
                &BaseQuery::new("id", Order::Ascending),
                0,
                &Search::default(),
            ),
            records: month.works,
            pagination: Pagination::new(total, PAGE_SIZE, 1),
            pagination_route: None,
            reload_events: "kimai.remoteWork",
            search_form: None,
            batch_form,
            columns,
        })
    }
}

/// `index()`.
fn index(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    let current = viewer(services)?;
    let sees_others = services.is_granted(VIEW_OTHERS)?;
    let dates = DateTimeFactory::for_user(&current).map_err(throwable)?;
    let first_day = dates.start_of_year().map_err(throwable)?;
    let now = dates.date("now").map_err(throwable)?;

    let user = find(services, USER, current.id())?;
    let values = Values::of(php_array![
        "date" => DateTime::object(first_day.clone()),
        "user" => Value::Object(user.clone()),
    ]);
    let options = php_array!["include_user" => sees_others];
    let form = sent_form(services, request, CONTRACT_BY_USER_FORM, &values, options)?;
    let user = values.get("user").as_object().cloned().unwrap_or(user);
    let user_id = id(&user).map_err(throwable)?;
    let is_own = user_id == current.id();
    check(
        services,
        is_own,
        VIEW_OTHERS,
        "Cannot access other user's remote work",
    )?;
    let year = date_of(&values.get("date")).unwrap_or(first_day);

    let works = of_year(&services.database, user_id, &year.format("Y")).map_err(throwable)?;
    let settings = Settings(&services.configuration);
    let tables = Tables {
        services,
        request,
        needs_approval: settings.needs_approval(),
        user_column: (sees_others && !is_own).then_some("d-none d-sm-table-cell w-min"),
        year: year.format(DAY),
        user: user_id,
    };
    let mut months = PhpArray::new();
    for (name, month) in by_month(&works).map_err(throwable)?.into_iter().rev() {
        let has_new = month.has_new;
        let table = Value::new_object(tables.table(&name, month)?);
        months.insert(
            name.as_str(),
            php_array!["table" => table, "hasNew" => has_new].into(),
        );
    }

    let is_this_year = year.format("Y") == now.format("Y");
    let new_day = if is_this_year { &now } else { &year }.format(DAY);
    let view = form.create_view(None).map_err(throwable)?;
    let year = DateTime::object(year);
    let payload = php_array!["year" => year.clone(), "profile" => Value::Object(user.clone())];
    let page = PageSetup::new(ROUTE)
        .with_entity_actions(PAGE_ACTIONS, "index", payload)
        .with_pagination_form(form_view(&view));
    let parameters = php_array![
        "stats" => statistic(works).map_err(throwable)?,
        "types" => PhpArray::list(KINDS.map(Kind::value)),
        "page_setup" => page.value(),
        "now" => DateTime::object(now),
        "year" => year,
        "user" => Value::Object(user),
        "dataTables" => months,
        "create_date" => new_day,
        "approval_required" => settings.needs_approval(),
        "caldav_enabled" => settings.has_calendar(),
        "caldav_host" => settings.domain(),
    ];
    render(
        services,
        request,
        "@RemoteWork/remote-work.html.twig",
        parameters,
    )
}

/// The page with the form of a day.
fn form_page(
    services: &Arc<Services>,
    request: &RequestHandle,
    (kind, work): (Kind, &Object),
    form: &FormRef,
    overlaps: PhpArray,
) -> Result<Response, Throwable> {
    let view = form.create_view(None).map_err(throwable)?;
    let parameters = php_array![
        "type" => kind.value(),
        "entity" => Value::Object(work.clone()),
        "form" => form_view(&view),
        "page_setup" => page_setup().value(),
        "overlaps" => overlaps,
    ];
    let page = "@RemoteWork/remote-work-edit.html.twig";
    render(services, request, page, parameters)
}

fn work_form(
    services: &Arc<Services>,
    request: &RequestHandle,
    work: &Object,
    options: PhpArray,
) -> Result<FormRef, Throwable> {
    let factory = services.form_factory(request, &signed_in(services)?)?;
    let form = factory.create(FORM, Value::Object(work.clone()), options);
    form.map_err(throwable)
}

/// `create($type, $profile, $date)`. An address without a known user is for
/// the signed-in user.
fn create(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let current = viewer(services)?;
    let dates = DateTimeFactory::for_user(&current).map_err(throwable)?;
    let now = dates.date("now").map_err(throwable)?;
    let [kind, profile, day] = [1, 2, 3].map(|place| read_argument(arguments, place));
    let first = dates.date(&day).unwrap_or_else(|_| now.clone());
    let Some(kind) = Kind::named(&kind) else {
        let message = format!("Invalid type given: {kind}");
        return Err(throwable(HttpException::not_found(HttpArgs::message(
            message,
        ))));
    };

    let author = find(services, USER, current.id())?;
    let manager = services.database.manager().map_err(throwable)?;
    let profile = run_now(manager.find(USER, to_int(&profile.into()).into()));
    let profile = profile
        .map_err(throwable)?
        .unwrap_or_else(|| author.clone());
    let profile_id = id(&profile).map_err(throwable)?;
    let edits_others = services.is_granted(EDIT_OTHERS)?;
    if profile_id != current.id() && !edits_others {
        return Err(access_denied("Cannot create remote work for other user"));
    }

    let work = new_entry(&author, now.clone()).map_err(throwable)?;
    let values = [("type", kind.name.into()), ("user", Value::Object(profile))];
    for (property, value) in values {
        kimai_rs::doctrine::entity::write(&work, property, value).map_err(throwable)?;
    }
    set_date(&work, Some(first.clone())).map_err(throwable)?;
    let address = php_array!["type" => kind.name, "profile" => profile_id, "date" => day];
    let options = php_array![
        INCLUDE_USER => edits_others,
        YEAR => first.format("Y"),
        "action" => url(services, "remote_work_create", address)?,
    ];
    let form = work_form(services, request, &work, options)?;
    if !is_sent(request, &form)? {
        return form_page(services, request, (kind, &work), &form, PhpArray::new());
    }

    let service = Service::new(services, locale(request));
    let last = end(&work).map_err(throwable)?;
    if !request.with(|request| is_on(request.request(), "ignore_warning")) {
        let found = overlaps(&services.database, &work, last.as_ref()).map_err(throwable)?;
        if !found.is_empty() {
            return form_page(services, request, (kind, &work), &form, found);
        }
    }
    match service.create((&author, &now), &work, last.as_ref()) {
        Ok(()) => flash(request, "success", "remote_work.created")?,
        Err(error) => flash_failure(request, &error, "action.update.error")?,
    }
    let address = php_array!["user" => profile_id, "date" => first.format("Y-01-01")];
    redirect_after_create(&url(services, ROUTE, address)?)
}

/// An argument as a text.
fn read_argument(arguments: &[Value], place: usize) -> String {
    let argument = argument(arguments, place).to_php_string();
    let argument = argument.map(|argument| argument.to_string_lossy().into_owned());
    argument.unwrap_or_default()
}

/// `flashException($exception, $translationKey)`.
fn flash_failure(request: &RequestHandle, error: &Thrown, key: &str) -> Result<(), Throwable> {
    let message = error.message.to_string_lossy();
    tracing::error!("{message}");
    flash_error(request, &message, key)
}

/// The day of an address, if the user can change it. The permissions are for
/// an own day and for one of another user, and the messages too.
fn granted(
    services: &Services,
    arguments: &[Value],
    permissions: [&str; 2],
    messages: [&str; 2],
) -> Result<Object, Throwable> {
    let work = find(services, REMOTE_WORK, to_int(&argument(arguments, 1)))?;
    let current = viewer(services)?;
    let owner = related(&work, "user").map_err(throwable)?;
    let owner = owner.map(|owner| id(&owner)).transpose();
    let is_other = owner.map_err(throwable)? != Some(current.id());
    let place = usize::from(is_other);
    if !services.is_granted(permissions[place])? {
        return Err(access_denied(messages[place]));
    }
    Ok(work)
}

/// `edit($entity)`.
fn edit(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let messages = [
        "Cannot edit own remote work",
        "Cannot edit other user's remote work",
    ];
    let work = granted(services, arguments, [EDIT, EDIT_OTHERS], messages)?;
    let name = read_text(&work, "type").map_err(throwable)?;
    let Some(kind) = Kind::named(&name) else {
        let message = format!("Unknown remote work type: {name}");
        return Err(throwable(Thrown::new(
            "InvalidArgumentException",
            message,
            0,
        )));
    };
    let address = php_array!["id" => id(&work).map_err(throwable)?];
    let options = php_array![
        IS_EDIT => true,
        "action" => url(services, "remote_work_edit", address)?,
    ];
    let form = work_form(services, request, &work, options)?;
    if !is_sent(request, &form)? {
        return form_page(services, request, (kind, &work), &form, PhpArray::new());
    }
    match Service::new(services, locale(request)).save(&work) {
        Ok(()) => flash(request, "success", "remote_work.updated")?,
        Err(error) => flash_failure(request, &error, "action.update.error")?,
    }
    redirect_to_route(services, request, ROUTE)
}

/// `getMultiUpdateForm($year, $user, $action)`: the actions for the days that
/// the user selected.
fn batch_form(
    services: &Arc<Services>,
    request: &RequestHandle,
    (year, user): (&str, i64),
    action: &str,
) -> Result<Option<FormRef>, Throwable> {
    let route = |name| url(services, name, php_array!["user" => user, "year" => year]);
    let needs_approval = Settings(&services.configuration).needs_approval();
    let mut actions = PhpArray::new();
    if action == "new" && needs_approval && services.is_granted(APPROVE)? {
        actions.insert("approve", route("remote_work_batch_approve")?);
        actions.insert("reject", route("remote_work_batch_reject")?);
    }
    let current = signed_in(services)?;
    let deletes_own = user == current.id() && services.is_granted(DELETE)?;
    if deletes_own || services.is_granted(DELETE_OTHERS)? {
        actions.insert("delete", route("remote_work_batch_delete")?);
    }
    if actions.is_empty() {
        return Ok(None);
    }
    let options = php_array![
        "action" => url(services, ROUTE, PhpArray::new())?,
        "method" => "POST",
        "actions" => actions,
        "entity_class" => REMOTE_WORK,
    ];
    let factory = services.form_factory(request, &current)?;
    let form = factory.create(MULTI_UPDATE_TABLE, multi_update::table_data(), options);
    form.map(Some).map_err(throwable)
}

/// An action for the selected days.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Change {
    Delete,
    Approve,
    Reject,
}

impl Change {
    const fn name(self) -> &'static str {
        match self {
            Self::Delete => "delete",
            Self::Approve => "approve",
            Self::Reject => "reject",
        }
    }

    /// The message after the change.
    const fn message(self) -> &'static str {
        match self {
            Self::Delete => "remote_work.deleted",
            Self::Approve => "remote_work.approved",
            Self::Reject => "remote_work.rejected",
        }
    }

    /// The message for a user without the permission.
    const fn refusal(self, is_own: bool) -> &'static str {
        match (self, is_own) {
            (Self::Delete, true) => "Not allowed to delete own remote work",
            (Self::Delete, false) => "Not allowed to delete other remote work",
            (Self::Approve, _) => "Not allowed to approve remote work",
            (Self::Reject, _) => "Not allowed to reject remote work",
        }
    }

    const fn permission(self, is_own: bool) -> &'static str {
        match (self, is_own) {
            (Self::Delete, true) => DELETE,
            (Self::Delete, false) => DELETE_OTHERS,
            _ => APPROVE,
        }
    }

    /// Why the user cannot change the days, if there is a reason.
    fn problem(
        self,
        services: &Services,
        works: &[Object],
        (user, is_own): (i64, bool),
    ) -> Result<Option<&'static str>, Throwable> {
        for work in works {
            let owner = related(work, "user").map_err(throwable)?;
            let owner = owner.map(|owner| id(&owner)).transpose();
            if owner.map_err(throwable)? != Some(user) {
                return Ok(Some("Entry does not belong to user"));
            }
        }
        // Without a day, there is nothing to delete.
        if self == Self::Delete && works.is_empty() {
            return Ok(None);
        }
        let is_granted = services.is_granted(self.permission(is_own))?;
        Ok((!is_granted).then(|| self.refusal(is_own)))
    }
}

/// `batchAction($year, $user, $request, $action)`.
fn change_selected(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
    change: Change,
) -> Result<Response, Throwable> {
    let (user, _) = user_of(services, &argument(arguments, 2))?;
    let current = viewer(services)?;
    let year = read_argument(arguments, 1);
    let form = batch_form(services, request, (&year, user), change.name())?;
    let Some(form) = form else {
        return redirect_to_year(services, user, &year);
    };
    if !is_sent(request, &form)? {
        return redirect_to_year(services, user, &year);
    }
    let data = form.get_data().map_err(throwable)?;
    let works: Vec<Object> = match multi_update::values(&data).get(&Key::from("entities")) {
        Some(Value::Array(works)) => works
            .values()
            .filter_map(Value::as_object)
            .cloned()
            .collect(),
        _ => Vec::new(),
    };
    let is_own = user == current.id();
    let result = if let Some(problem) = change.problem(services, &works, (user, is_own))? {
        Err(Thrown::new("AccessDeniedException", problem, 0))
    } else {
        let service = Service::new(services, locale(request));
        match change {
            Change::Delete if works.is_empty() => {
                return redirect_to_year(services, user, &year);
            }
            Change::Delete => service.delete(&works),
            Change::Reject => service.reject(&works),
            Change::Approve => {
                let author = find(services, USER, current.id())?;
                DateTimeFactory::for_user(&current)
                    .and_then(|dates| dates.date("now"))
                    .and_then(|now| service.approve(&works, &author, &now))
            }
        }
    };
    match result {
        Ok(()) => flash(request, "success", change.message())?,
        Err(error) => {
            let message = error.message.to_string_lossy();
            let key = format!("Could not change remote work: {message}");
            flash_failure(request, &error, &key)?;
        }
    }
    redirect_to_year(services, user, &year)
}

/// `batchDelete($year, $user)`.
fn delete_selected(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    change_selected(services, request, arguments, Change::Delete)
}

/// `batchApprove($year, $user)`.
fn approve_selected(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    change_selected(services, request, arguments, Change::Approve)
}

/// `batchReject($year, $user)`.
fn reject_selected(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    change_selected(services, request, arguments, Change::Reject)
}

/// `delete($entity)`.
fn delete(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let messages = [
        "Cannot delete own remote work",
        "Cannot delete other user's remote work",
    ];
    let work = granted(services, arguments, [DELETE, DELETE_OTHERS], messages)?;
    match Service::new(services, locale(request)).delete(&[work]) {
        Ok(()) => flash(request, "success", "remote_work.deleted")?,
        Err(error) => flash_failure(request, &error, "action.delete.error")?,
    }
    redirect_to_route(services, request, ROUTE)
}

/// `syncToCalendar($year, $month, $profile)`.
fn synchronize(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let (user, _) = user_of(services, &argument(arguments, 3))?;
    let is_own = viewer(services)?.id() == user;
    let message = "Cannot sync other user's remote work";
    check(services, is_own, VIEW_OTHERS, message)?;
    let [year, month] = [1, 2].map(|place| to_int(&argument(arguments, place)));
    let first = format!("{year}-01-01");
    if !has_token(services, request, "remote_work.sync")? {
        flash_error(request, "", "action.csrf.error")?;
        return redirect_to_year(services, user, &first);
    }
    let works = of_month(&services.database, user, (year, month)).map_err(throwable)?;
    let service = Service::new(services, locale(request));
    if service.store_events(&works).map_err(throwable)? > 0 {
        flash(request, "success", "remote_work.synced")?;
    } else {
        flash(request, "warning", "remote_work.sync_nothing")?;
    }
    redirect_to_year(services, user, &first)
}

/// The days of a year for a file, with the user and the name of the file.
struct File {
    works: Vec<Object>,
    user: String,
    name: String,
}

impl File {
    fn of(services: &Services, arguments: &[Value]) -> Result<Self, Throwable> {
        let (user_id, user) = user_of(services, &argument(arguments, 2))?;
        let is_own = viewer(services)?.id() == user_id;
        let message = "Cannot export other user's remote work";
        check(services, is_own, VIEW_OTHERS, message)?;
        let year = date_of(&argument(arguments, 1)).unwrap_or_else(DateTimeImmutable::now);
        let year = year.format("Y");
        let user = display_name_of(&user).map_err(throwable)?;
        Ok(Self {
            works: of_year(&services.database, user_id, &year).map_err(throwable)?,
            name: ascii(&format!("{user}-{year}-remote-work")).map_err(throwable)?,
            user,
        })
    }
}

/// The name of the user of a day.
fn owner_name(work: &Object, _: &str) -> Result<Value, Thrown> {
    match related(work, "user")? {
        Some(user) => Ok(display_name_of(&user)?.into()),
        None => Ok(Value::Null),
    }
}

/// `#[Exporter\Expose]` of the entity.
const COLUMNS: [Column; 6] = [
    Column {
        read: owner_name,
        ..Column::text("user", "username")
    },
    Column::text("type", "type"),
    Column::new("date", "date", CellKind::Date),
    Column::new("halfDay", "day_half", CellKind::Boolean),
    Column::text("status", "status"),
    Column::text("comment", "comment"),
];

/// `export($year, $profile)`.
fn export(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let file = File::of(services, arguments)?;
    let texts = RequestTranslator::new(locale(request));
    let title = |label: &str| {
        let title = texts.trans(Some(label.as_bytes()), &PhpArray::new(), None, None);
        Ok(title.map_err(throwable)?.to_string_lossy().into_owned())
    };
    let table = Table::new(&COLUMNS, Extra::Nothing, &file.works, title, |_, _| {
        Ok(true)
    })?;
    let content = entity::file(&table).map_err(throwable)?;
    // The original also writes the month after the minutes.
    let time = DateTimeImmutable::now().format("YmdHim");
    let name = format!("{}_{time}.xlsx", file.name);
    attachment(content, &name, FileFormat::Xlsx.content_type())
}

/// `icalExport($year, $profile)`.
fn export_calendar(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let file = File::of(services, arguments)?;
    let host = request.with_mut(Request::get_host).map_err(throwable)?;
    let calendar = Calendar::new(locale(request), host.to_string_lossy().into_owned());
    let content = calendar
        .of_user(&file.user, &file.works)
        .map_err(throwable)?;
    let name = format!("attachment; filename=\"{}.ics\"", file.name);
    let headers = [
        ("Content-Type", "text/calendar; charset=utf-8"),
        ("Content-Disposition", name.as_str()),
    ];
    let headers = ResponseHeaderBag::new(headers).map_err(throwable)?;
    Response::new(Some(content), 200, headers).map_err(throwable)
}
