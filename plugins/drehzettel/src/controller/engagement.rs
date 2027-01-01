//! `Controller/EngagementController.php`.

use std::sync::Arc;

use kimai_rs::controller::form_page::is_sent;
use kimai_rs::doctrine::entity::{id_of, read_text, text};
use kimai_rs::doctrine::mapping::ACTIVITY;
use kimai_rs::error::throwable;
use kimai_rs::services::Services;
use kimai_rs::user::User;
use php2rs_compatibility_tools::value::object::StdClass;
use php2rs_compatibility_tools::value::ops::{to_float, to_int};
use php2rs_compatibility_tools::value::string::strnatcasecmp;
use php2rs_compatibility_tools::value::{Object, PhpArray, Thrown, Value, php_array};
use php2rs_doctrine_orm::run_now::run_now;
use symfony_form::form_interface::FormRef;
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::controller_resolver::Class;
use symfony_http_kernel::exception::Throwable;

use super::{id, numbers};
use crate::domain::azv::{by_default, is_eligible};
use crate::domain::day::PayTerms;
use crate::domain::names::PayKind;
use crate::domain::pdf_options::PdfOptions;
use crate::domain::rules_form::{from_form, to_form};
use crate::domain::units::{amount, cents, domain_error};
use crate::engagements::DEFAULT_RULES;
use crate::form::{ENGAGEMENT_FORM, ENGAGEMENT_TOKEN, RULES_FORM, day, property};
use crate::model::{Engagement, Project, local_date, zone_of};
use crate::page::{After, MANAGE, Page, Target, form_view};

const CLASS: &str = "KimaiPlugin\\DrehzettelBundle\\Controller\\EngagementController";
const EDIT: &str = "drehzettel_engagement_edit";
const NEW: &str = "drehzettel_engagement_new";
const DELETE: &str = "drehzettel_engagement_delete";
const WEEK: &str = "drehzettel_week";
const OVERVIEW: &str = "drehzettel_overview";
/// The name of the error if the days of an engagement are not possible.
const DOMAIN_ERROR: &str = "DomainException";

pub(crate) fn class(services: &Arc<Services>) -> Class {
    let method = |name, parameters: &[&str], body| numbers(services, CLASS, name, parameters, body);
    Class::new(CLASS)
        .with_method(method("new", &[], create))
        .with_method(method("edit", &["id"], edit))
        .with_method(method("rules", &["id"], rules))
        .with_method(method("delete", &["id"], delete))
}

/// `EngagementData`: the values of an engagement in the form.
fn data(engagement: &Engagement) -> Result<Value, Thrown> {
    let date = |day: &str| local_date(day).map(Value::new_object);
    let valid_to = engagement.valid_to.as_deref().map(date).transpose()?;
    let terms = &engagement.terms;
    Ok(StdClass::object(php_array![
        "user" => Value::Null,
        "project" => Value::Null,
        "ruleset" => Value::Null,
        "role" => engagement.role.as_str(),
        "payKind" => terms.kind.name(),
        "gage" => amount(terms.gage_cents),
        "cateringDeduction" => amount(terms.catering_deduction_cents),
        "cateringDefault" => engagement.has_default_catering,
        "validFrom" => date(&engagement.valid_from)?,
        "validTo" => valid_to.unwrap_or_default(),
        "azv" => is_eligible(engagement),
    ]))
}

/// The values of a new engagement.
fn new_data() -> Result<Value, Thrown> {
    Ok(StdClass::object(php_array![
        "user" => Value::Null,
        "project" => Value::Null,
        "ruleset" => DEFAULT_RULES,
        "role" => Value::Null,
        "payKind" => PayKind::Weekly.name(),
        "gage" => Value::Null,
        "cateringDeduction" => Value::Null,
        "cateringDefault" => false,
        "validFrom" => Value::new_object(local_date("today")?),
        "validTo" => Value::Null,
        "azv" => false,
    ]))
}

/// `terms()`.
fn terms(data: &Value) -> PayTerms {
    let money = |name| cents(to_float(&property(data, name)));
    let kind = text(&property(data, "payKind"));
    PayTerms {
        kind: kind
            .and_then(|kind| PayKind::of(&kind))
            .unwrap_or(PayKind::Weekly),
        gage_cents: money("gage"),
        catering_deduction_cents: money("cateringDeduction"),
    }
}

/// `activityIdsFromRequest($request)`.
fn sent_activities(page: &Page<'_>) -> Result<Vec<i64>, Throwable> {
    let sent = page
        .request
        .with(|request| request.request().all_of("activities"))
        .map_err(throwable)?;
    let mut ids = Vec::new();
    for id in sent.values() {
        let is_empty = text(id).is_none_or(|id| id.is_empty());
        let id = to_int(id);
        if !is_empty && !ids.contains(&id) {
            ids.push(id);
        }
    }
    Ok(ids)
}

/// `open(…)` of `EngagementService`. As in the original, a new engagement
/// does not keep the switch for the catering.
fn open(page: &Page<'_>, data: &Value, activity_ids: Vec<i64>) -> Result<Engagement, Thrown> {
    let missing = |name: &str| domain_error(format!("The {name} is missing."));
    let (Value::Object(user), Value::Object(project)) =
        (property(data, "user"), property(data, "project"))
    else {
        return Err(missing("user or the project"));
    };
    let store = page.store();
    let key = text(&property(data, "ruleset")).unwrap_or_default();
    let rules = store.ruleset(&key)?.ok_or_else(|| missing("ruleset"))?;
    let user = User::from_entity(&user)?;
    let id = id_of(&project)?.unwrap_or_default();
    let mut engagement = Engagement {
        id: 0,
        zone: zone_of(&user)?,
        user,
        project: Project::from_entity(&project, id)?,
        role: text(&property(data, "role")).unwrap_or_default(),
        terms: terms(data),
        has_default_catering: false,
        valid_from: day(data, "validFrom").ok_or_else(|| missing("first day"))?,
        valid_to: day(data, "validTo"),
        ruleset_name: String::new(),
        rules: PhpArray::new(),
        azv: None,
        pdf_options: PdfOptions::default(),
        activity_ids,
    };
    engagement.use_rules(&rules);
    store.save_checked(&mut engagement)?;
    Ok(engagement)
}

/// `applyTo($engagement)`.
fn apply(data: &Value, engagement: &mut Engagement) {
    engagement.role = text(&property(data, "role")).unwrap_or_default();
    engagement.terms = terms(data);
    engagement.has_default_catering = property(data, "cateringDefault").is_truthy();
    if let Some(day) = day(data, "validFrom") {
        engagement.valid_from = day;
    }
    engagement.valid_to = day(data, "validTo");
    let azv = property(data, "azv").is_truthy();
    let default = by_default(&engagement.ruleset_name, &engagement.valid_from);
    engagement.azv = (azv != default).then_some(azv);
}

/// What the page around the form shows.
struct Editor {
    title: &'static str,
    back: Target,
    engagement: Value,
    activities: Vec<Object>,
    selected: Vec<i64>,
}

impl Editor {
    /// `renderEditor(…)`.
    fn show(self, page: &Page<'_>, form: &FormRef) -> Result<Response, Throwable> {
        let title = page.text(self.title)?;
        let back = page.url(self.back)?;
        let payload = php_array!["back" => back.clone()];
        let activities = self.activities.into_iter().map(Value::Object);
        let selected = self.selected.into_iter().map(Value::from);
        let parameters = php_array![
            "page_setup" => page.setup("drehzettel_form", Some(&title), payload)?,
            "form" => form_view(form)?,
            "title" => title,
            "engagement" => self.engagement,
            "back" => back,
            "activities" => PhpArray::list(activities),
            "selectedActivityIds" => PhpArray::list(selected),
        ];
        page.render("engagement_form", parameters)
    }
}

/// The form again if the days are not possible, or the other error.
fn overlap(page: &Page<'_>, form: &FormRef, error: Thrown) -> Result<(), Throwable> {
    if error.class != DOMAIN_ERROR {
        return Err(throwable(error));
    }
    page.add_error(form, Some("validFrom"), "drehzettel.engagement.overlap")
}

/// `new()`.
fn create(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    let page = Page::new(services, request, MANAGE)?;
    let names = page.store().rule_names().map_err(throwable)?;
    let names = names
        .into_iter()
        .map(|(key, name)| (name, Value::from(key)));
    let options = php_array![
        "action" => page.url(Target::plain(NEW))?,
        "rulesets" => PhpArray::from_iter(names),
    ];
    let form = page.form(ENGAGEMENT_FORM, new_data().map_err(throwable)?, options)?;
    if is_sent(request, &form)? {
        let data = form.get_data().map_err(throwable)?;
        match open(&page, &data, sent_activities(&page)?) {
            Ok(engagement) => {
                page.flash_success("action.update.success")?;
                return page.done(Target::of(WEEK, engagement.id), After::Open);
            }
            Err(error) => overlap(&page, &form, error)?,
        }
    }
    let activities = || {
        let repository = services.database.manager()?.get_repository(ACTIVITY)?;
        let visible = php_array!["visible" => true];
        let order = php_array!["name" => "ASC"];
        run_now(repository.find_by(&visible, Some(&order), None, None))
    };
    let editor = Editor {
        title: "drehzettel.engagement.new",
        back: Target::plain(OVERVIEW),
        engagement: Value::Null,
        activities: activities().map_err(throwable)?,
        selected: Vec::new(),
    };
    editor.show(&page, &form)
}

/// `activitiesForProject($project)`.
fn activities_of(page: &Page<'_>, project: i64) -> Result<Vec<Object>, Thrown> {
    let repository = page.services.database.manager()?.get_repository(ACTIVITY)?;
    let mut activities: Vec<(String, Object)> = Vec::new();
    for project in [Value::Int(project), Value::Null] {
        let of_project = php_array!["project" => project];
        for activity in run_now(repository.find_by(&of_project, None, None, None))? {
            activities.push((read_text(&activity, "name")?, activity));
        }
    }
    activities.sort_by(|(one, _), (other, _)| strnatcasecmp(one.as_bytes(), other.as_bytes()));
    Ok(activities
        .into_iter()
        .map(|(_, activity)| activity)
        .collect())
}

/// `edit($id)`.
fn edit(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let page = Page::new(services, request, MANAGE)?;
    let mut engagement = page.engagement(id(arguments))?;
    let options = php_array!["currency" => engagement.project.currency.as_str()];
    let first = data(&engagement).map_err(throwable)?;
    let action = Target::of(EDIT, engagement.id);
    let form = page.dialog(ENGAGEMENT_FORM, first, action, options)?;
    let back = Target::of(WEEK, engagement.id);
    if is_sent(request, &form)? {
        apply(&form.get_data().map_err(throwable)?, &mut engagement);
        engagement.activity_ids = sent_activities(&page)?;
        match page.store().save_checked(&mut engagement) {
            Ok(()) => {
                page.flash_success("action.update.success")?;
                return page.done(back, After::Stay);
            }
            Err(error) => overlap(&page, &form, error)?,
        }
    }
    let activities = activities_of(&page, engagement.project.id).map_err(throwable)?;
    let editor = Editor {
        title: "drehzettel.engagement.edit",
        back,
        engagement: engagement.value().map_err(throwable)?,
        activities,
        selected: engagement.activity_ids,
    };
    editor.show(&page, &form)
}

/// `rules($id)`.
fn rules(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let page = Page::new(services, request, MANAGE)?;
    let mut engagement = page.engagement(id(arguments))?;
    let back = Target::of(WEEK, engagement.id);
    let first = to_form(&engagement.ruleset().map_err(throwable)?);
    let options = php_array!["csrf_token_id" => ENGAGEMENT_TOKEN];
    let form = page.form(RULES_FORM, first.into(), options)?;
    if is_sent(request, &form)? {
        let data = form.get_data().map_err(throwable)?;
        let mut data = data.as_array().cloned().unwrap_or_default();
        data.insert("name", engagement.ruleset_name.as_str().into());
        if let Ok(rules) = from_form(&data) {
            engagement.use_rules(&rules);
            let saved = page.store().save_engagement(&mut engagement);
            saved.map_err(throwable)?;
            page.flash_success("action.update.success")?;
            return page.redirect(back);
        }
        page.add_error(&form, None, "drehzettel.rules.invalid")?;
    }
    let back = page.url(back)?;
    let title = page.text("drehzettel.rules.edit")?;
    let payload = php_array!["back" => back.clone()];
    let context = [
        engagement.project.name.as_str(),
        &engagement.role,
        engagement.user.display_name(),
    ];
    let parameters = php_array![
        "page_setup" => page.setup("drehzettel_form", Some(&title), payload)?,
        "form" => form_view(&form)?,
        "title" => engagement.ruleset_name.as_str(),
        "context" => PhpArray::list(context.map(Value::from)),
        "back" => back,
    ];
    page.render("ruleset_form", parameters)
}

/// `delete($id)`.
fn delete(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let page = Page::new(services, request, MANAGE)?;
    let engagement = page.engagement(id(arguments))?;
    let form = page.plain_form(ENGAGEMENT_TOKEN, Target::of(DELETE, engagement.id))?;
    if is_sent(request, &form)? {
        let deleted = page.store().delete_engagement(engagement.id);
        deleted.map_err(throwable)?;
        page.flash_success("action.delete.success")?;
        return page.done(Target::plain(OVERVIEW), After::Open);
    }
    let title = page.text("action.delete")?;
    let item = [
        engagement.project.name.as_str(),
        &engagement.role,
        engagement.user.display_name(),
    ];
    let parameters = php_array![
        "page_setup" => page.setup("drehzettel_form", Some(&title), PhpArray::new())?,
        "form" => form_view(&form)?,
        "item" => item.join(" · "),
        "message" => page.text("drehzettel.engagement.delete_warning")?,
        "back" => page.url(Target::of(WEEK, engagement.id))?,
    ];
    page.render("delete", parameters)
}
