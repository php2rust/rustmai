//! `Controller/Api/DrehzettelApiController.php` with `Domain/ApiQuery.php`,
//! `Domain/ApiJson.php`, `Domain/ApiInfo.php` and `Service/DaySummaryService.php`.

use std::sync::Arc;

use kimai_rs::controller::{Body, action, signed_in};
use kimai_rs::date_time_factory::modify;
use kimai_rs::doctrine::mapping::{ACTIVITY, PROJECT, USER};
use kimai_rs::error::throwable;
use kimai_rs::services::Services;
use kimai_rs::user::User;
use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::value::filter::{FILTER_VALIDATE_INT, filter_var};
use php2rs_compatibility_tools::value::json::decode_assoc;
use php2rs_compatibility_tools::value::ops::to_int;
use php2rs_compatibility_tools::value::{PhpArray, Thrown, Value, php_array};
use symfony_http_foundation::json_response::JsonResponse;
use symfony_http_foundation::request::ContentValue;
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::controller::Parameter;
use symfony_http_kernel::controller_resolver::Class;
use symfony_http_kernel::exception::Throwable;

use crate::api_error::ApiError;
use crate::domain::azv::{AzvBalance, is_eligible};
use crate::domain::compliance::{Warning, check};
use crate::domain::day::DayResult;
use crate::domain::fields::DayFields;
use crate::domain::names::{ComplianceIssue, DayCategory};
use crate::domain::patch::Patch;
use crate::domain::period::Period;
use crate::domain::rounding::Share;
use crate::domain::units::{key, percent};
use crate::domain::week::WeekResult;
use crate::film::{Drafts, Film, week_of};
use crate::model::{ATOM, Engagement, local_date};
use crate::notes::Writer;
use crate::page::{OWN, can_manage, can_view};
use crate::store::Store;

const CLASS: &str = "KimaiPlugin\\DrehzettelBundle\\Controller\\Api\\DrehzettelApiController";
const OK: i64 = 200;
/// The levels that `json_decode()` goes down.
const DEPTH: usize = 512;
const FEATURES: [&str; 12] = [
    "errorCodes",
    "engagements",
    "defaults",
    "extraPay",
    "daySummary",
    "shootingDayNumber",
    "azv",
    "travelDays",
    "categoryShares",
    "activityIds",
    "cateringDefault",
    "azvDays",
];

type Answer = Result<PhpArray, ApiError>;

/// One request of a client.
struct Call<'a> {
    services: &'a Services,
    request: &'a RequestHandle,
    /// The user who is signed in.
    user: User,
}

#[expect(
    clippy::redundant_closure_for_method_calls,
    reason = "a method of `Call` is not general enough for all lifetimes of the request"
)]
pub(crate) fn class(services: &Arc<Services>) -> Class {
    let method = |name, parameters: Vec<Parameter>, body: Body| {
        action(services, CLASS, name, parameters, body)
    };
    let date = || vec![Parameter::new("date").typed("string")];
    let id = vec![Parameter::new("id").typed("int")];
    Class::new(CLASS)
        .with_method(method("ping", Vec::new(), |services, request, _| {
            respond(services, request, |call| call.ping())
        }))
        .with_method(method(
            "engagementStatus",
            Vec::new(),
            |services, request, _| respond(services, request, |call| call.status()),
        ))
        .with_method(method(
            "engagementList",
            Vec::new(),
            |services, request, _| respond(services, request, |call| call.engagements()),
        ))
        .with_method(method(
            "engagementAzv",
            id,
            |services, request, arguments| {
                let id = arguments.get(1).map_or(0, to_int);
                respond(services, request, |call| call.azv(id))
            },
        ))
        .with_method(method(
            "filmDayGet",
            date(),
            |services, request, arguments| {
                respond(services, request, |call| call.film_day(&day_of(arguments)))
            },
        ))
        .with_method(method(
            "filmDayPut",
            date(),
            |services, request, arguments| {
                respond(services, request, |call| call.change(&day_of(arguments)))
            },
        ))
        .with_method(method(
            "daySummary",
            date(),
            |services, request, arguments| {
                respond(services, request, |call| call.summary(&day_of(arguments)))
            },
        ))
}

fn day_of(arguments: &[Value]) -> String {
    let day = arguments.get(1).and_then(Value::to_php_string);
    day.unwrap_or_default().to_string_lossy().into_owned()
}

/// `new JsonResponse($value, $status)`.
pub(crate) fn json(value: PhpArray, status: i64) -> Result<Response, Throwable> {
    JsonResponse::new(value.into(), status, Vec::<(&str, &str)>::new(), false)
        .map(Response::from)
        .map_err(throwable)
}

/// `respond($action)`.
fn respond(
    services: &Services,
    request: &RequestHandle,
    answer: impl FnOnce(&Call<'_>) -> Answer,
) -> Result<Response, Throwable> {
    kimai_rs::controller::deny_access_unless_granted(services, "API")?;
    let call = Call {
        services,
        request,
        user: signed_in(services)?,
    };
    match answer(&call) {
        Ok(value) => json(value, OK),
        Err(error) => error.response(),
    }
}

fn or_null<T: Into<Value>>(value: Option<T>) -> Value {
    value.map_or(Value::Null, Into::into)
}

/// `ApiQuery::date($value, $default)`.
fn date(value: &Value, default: &str) -> Result<DateTimeImmutable, ApiError> {
    let sent = value.to_php_string().unwrap_or_default();
    let sent = sent.to_string_lossy();
    if sent.is_empty() {
        return Ok(local_date(default)?);
    }
    let zone = local_date("today")?.get_timezone();
    let date = DateTimeImmutable::create_from_format("!Y-m-d", &sent, Some(&zone));
    let date = date.ok().filter(|date| key(date) == sent);
    date.ok_or_else(|| ApiError::bad_request("invalid_date", "Invalid date, expected YYYY-MM-DD."))
}

/// A day of the address.
fn address_date(day: &str) -> Result<DateTimeImmutable, ApiError> {
    date(&day.into(), "today")
}

/// The project, the activity or the user of the query.
#[derive(Clone, Copy)]
struct Subject {
    name: &'static str,
    class: &'static str,
}

const ACTIVITY_SUBJECT: Subject = Subject {
    name: "activity",
    class: ACTIVITY,
};
const PROJECT_SUBJECT: Subject = Subject {
    name: "project",
    class: PROJECT,
};
const USER_SUBJECT: Subject = Subject {
    name: "user",
    class: USER,
};

impl Call<'_> {
    fn store(&self) -> Store<'_> {
        Store(&self.services.database)
    }

    fn film(&self) -> Film<'_> {
        Film::new(&self.services.database)
    }

    fn query(&self, name: &str) -> Result<Value, ApiError> {
        let value = self
            .request
            .with(|request| request.query().get(name, Value::Null));
        Ok(value.map_err(throwable)?)
    }

    /// `ApiQuery::id($value)` and the check that it exists: `None` without a
    /// value.
    fn subject(&self, subject: Subject) -> Result<Option<i64>, ApiError> {
        let Subject { name, class } = subject;
        let value = self.query(name)?;
        if value.is_null() || value.to_php_string().is_some_and(|value| value.is_empty()) {
            return Ok(None);
        }
        let options = php_array!["options" => php_array!["min_range" => 1]];
        let id = filter_var(&value, FILTER_VALIDATE_INT, &options.into());
        let Value::Int(id) = id.map_err(throwable)? else {
            let message = format!("{name} must be a positive integer.");
            return Err(ApiError::bad_request(&format!("invalid_{name}"), message));
        };
        if self.store().entity(class, id)?.is_none() {
            let message = format!("Unknown {name}.");
            return Err(ApiError::not_found(&format!("unknown_{name}"), message));
        }
        Ok(Some(id))
    }

    fn project(&self) -> Result<i64, ApiError> {
        let project = self.subject(PROJECT_SUBJECT)?;
        project.ok_or_else(|| {
            ApiError::bad_request("missing_project", "Missing query parameter project.")
        })
    }

    /// `requireUser($request)`: without a value, it is the signed-in user.
    fn owner(&self) -> Result<i64, ApiError> {
        Ok(self
            .subject(USER_SUBJECT)?
            .unwrap_or_else(|| self.user.id()))
    }

    /// `assertCanQuery($user)`.
    fn require_query(&self, user: i64) -> Result<(), ApiError> {
        if user == self.user.id() || can_manage(self.services)? {
            return Ok(());
        }
        Err(ApiError::forbidden(
            "Querying another user's engagements needs the permission drehzettel_manage.",
        ))
    }

    fn require_view(&self, engagement: &Engagement) -> Result<(), ApiError> {
        if can_view(self.services, &self.user, engagement)? {
            return Ok(());
        }
        Err(ApiError::forbidden(
            "This engagement belongs to someone else.",
        ))
    }

    /// `ping()`.
    fn ping(&self) -> Answer {
        let permissions = php_array![
            "view" => can_manage(self.services)? || self.services.is_granted(OWN)?,
            "manage" => can_manage(self.services)?,
        ];
        Ok(php_array![
            "installed" => true,
            "pluginVersion" => env!("CARGO_PKG_VERSION"),
            "apiVersions" => php_array!["v1"],
            "permissions" => permissions,
            "features" => PhpArray::list(FEATURES.map(Value::from)),
        ])
    }

    /// `engagementStatus()`.
    fn status(&self) -> Answer {
        let (project, user) = (self.project()?, self.owner()?);
        let date = date(&self.query("date")?, "today")?;
        let activity = self.subject(ACTIVITY_SUBJECT)?;
        self.require_query(user)?;
        let engagement = self.active(project, user, &key(&date), activity)?;
        let engagement = engagement.as_ref();
        Ok(php_array![
            "active" => engagement.is_some(),
            "engagementId" => or_null(engagement.map(|engagement| engagement.id)),
            "toggleDefault" => engagement.is_some(),
            "rulesetName" => or_null(engagement.map(|engagement| engagement.ruleset_name.as_str())),
        ])
    }

    fn active(
        &self,
        project: i64,
        user: i64,
        day: &str,
        activity: Option<i64>,
    ) -> Result<Option<Engagement>, Thrown> {
        let engagement = self.store().active(user, project, day)?;
        Ok(engagement.filter(|engagement| activity.is_none() || engagement.has_activity(activity)))
    }

    /// `engagementList()`.
    fn engagements(&self) -> Answer {
        let user = self.owner()?;
        let date = date(&self.query("date")?, "today")?;
        self.require_query(user)?;
        let mut engagements = Vec::new();
        for engagement in self.store().active_of(user, &key(&date))? {
            if can_view(self.services, &self.user, &engagement)? {
                engagements.push(Value::from(engagement_value(&engagement)?));
            }
        }
        Ok(PhpArray::list(engagements))
    }

    /// `engagementAzv($id)`.
    fn azv(&self, id: i64) -> Answer {
        let date = date(&self.query("date")?, "today")?;
        let engagement = self.store().engagement(id)?;
        let engagement = engagement
            .ok_or_else(|| ApiError::not_found("unknown_engagement", "Unknown engagement."))?;
        self.require_view(&engagement)?;
        let balance = self.balance(&engagement, &date)?;
        Ok(balance.api_value(engagement.id))
    }

    /// The credit with the day.
    fn balance(
        &self,
        engagement: &Engagement,
        date: &DateTimeImmutable,
    ) -> Result<AzvBalance, Thrown> {
        let next = modify(date, "+1 day")?;
        self.film().azv(engagement, &next, &Drafts::new())
    }

    /// `requireEngagement($request, $date)`.
    fn engagement(&self, day: &str) -> Result<Engagement, ApiError> {
        let (project, user) = (self.project()?, self.owner()?);
        let activity = self.subject(ACTIVITY_SUBJECT)?;
        self.require_query(user)?;
        let day = key(&address_date(day)?);
        let engagement = self.active(project, user, &day, activity)?;
        let engagement = engagement.ok_or_else(|| {
            let error = "No active engagement for this project, user, activity and date.";
            ApiError::not_found("no_engagement", error)
        })?;
        self.require_view(&engagement)?;
        Ok(engagement)
    }

    /// `filmDayGet($date)`.
    fn film_day(&self, day: &str) -> Answer {
        let engagement = self.engagement(day)?;
        let stored = self.store().film_day(engagement.id, day)?;
        let fields = stored.map(|stored| stored.fields);
        self.film_day_value(&engagement, day, fields.as_ref())
    }

    /// `filmDayJson($date, $engagement, $day)`.
    fn film_day_value(
        &self,
        engagement: &Engagement,
        day: &str,
        stored: Option<&DayFields>,
    ) -> Answer {
        let film = self.film();
        let date = address_date(day)?;
        let usual = DayFields::new(engagement.has_default_catering);
        let fields = stored.unwrap_or(&usual);
        let category = film.category(engagement, &date)?;
        let note = film.note(engagement, &date)?;
        Ok(php_array![
            "date" => day,
            "engagementId" => engagement.id,
            "breakMinutes" => or_null(fields.break_minutes),
            "catering" => fields.has_catering,
            "category" => or_null(fields.category.map(DayCategory::name)),
            "note" => or_null(note),
            "dayType" => fields.kind.name(),
            "productionDay" => or_null(fields.production_day),
            "extraPayCents" => fields.extra_pay_cents,
            "shootingDayNumber" => or_null(fields.shooting_day),
            "defaultBreakMinutes" => engagement.ruleset()?.default_break,
            "effectiveCategory" => fields.category.unwrap_or(category).name(),
        ])
    }

    fn body(&self) -> Result<PhpArray, ApiError> {
        let content = self.request.with_mut(|request| request.get_content(false));
        let body = match content.map_err(throwable)? {
            ContentValue::String(content) => decode_assoc(&content, DEPTH, false).ok(),
            ContentValue::Resource(_) => None,
        };
        let body = body.and_then(|body| body.as_array().cloned());
        body.ok_or_else(|| ApiError::bad_request("invalid_json", "Invalid JSON body."))
    }

    /// `filmDayPut($date)`.
    fn change(&self, day: &str) -> Answer {
        let engagement = self.engagement(day)?;
        let patch = Patch::from_array(&self.body()?).map_err(|error| {
            ApiError::bad_request("invalid_value", error.message.to_string_lossy())
        })?;
        let (film, date) = (self.film(), address_date(day)?);
        let (services, note) = (self.services, patch.note());
        if patch.has_note() && film.refuses_note(services, &engagement, &date, note)? {
            return Err(ApiError::note_locked(
                "The note is the description of an entry Kimai has locked (exported, lockdown \
                 period or locked project). Nothing was saved.",
            ));
        }
        let fields = film.patch(&engagement, day, &patch)?;
        if patch.has_note() {
            let records = services.timesheet_service(self.request, &self.user)?;
            let writer = Writer {
                services,
                records: &records,
            };
            film.write_note(writer, &engagement, &date, note)?;
        }
        self.film_day_value(&engagement, day, Some(&fields))
    }

    /// `daySummary($date)`.
    fn summary(&self, day: &str) -> Answer {
        let engagement = self.engagement(day)?;
        let (film, date) = (self.film(), address_date(day)?);
        let number = week_of(&date);
        let period = Period::week(number, &engagement.zone)?;
        let week = film.week(&engagement, number, &Drafts::new())?;
        let previous = film.last_day_before(&engagement, &period.from)?;
        let warnings = check(&week, previous.as_ref())?;
        let azv = self.balance(&engagement, &date)?;
        let mut value = summary(&week, day, &warnings);
        value.insert("engagementId", engagement.id.into());
        value.insert("currency", engagement.project.currency.as_str().into());
        value.insert(
            "azvMinutesToDate",
            or_null(azv.is_eligible.then(|| azv.minutes())),
        );
        if !engagement.has_pay() {
            value.insert("payCents", Value::Null);
        }
        Ok(value)
    }
}

/// `ApiJson::engagement($engagement, $rules)`.
fn engagement_value(engagement: &Engagement) -> Result<PhpArray, Thrown> {
    let project = &engagement.project;
    let activities = engagement.activity_ids.iter();
    Ok(php_array![
        "engagementId" => engagement.id,
        "projectId" => project.id,
        "projectName" => project.name.as_str(),
        "customerName" => project.customer.as_str(),
        "rulesetName" => engagement.ruleset_name.as_str(),
        "crewRole" => engagement.role.as_str(),
        "validFrom" => engagement.valid_from.as_str(),
        "validTo" => or_null(engagement.valid_to.as_deref()),
        "toggleDefault" => true,
        "azvEligible" => is_eligible(engagement),
        "travelDays" => engagement.ruleset()?.travel_days.name(),
        "activityIds" => PhpArray::list(activities.map(|id| Value::from(*id))),
        "cateringDefault" => engagement.has_default_catering,
    ])
}

fn shares(shares: &[Share]) -> PhpArray {
    let shares = shares.iter().map(|share| {
        php_array![
            "percent" => percent(share.basis_points),
            "minutes" => share.minutes,
        ]
        .into()
    });
    PhpArray::list(shares)
}

fn warnings_of(warnings: &[Warning], day: &str) -> PhpArray {
    let own = warnings
        .iter()
        .filter(|warning| warning.issue == ComplianceIssue::WeeklyMax || key(&warning.date) == day);
    PhpArray::list(own.map(|warning| {
        php_array![
            "issue" => warning.issue.name(),
            "minutes" => warning.minutes,
            "limitMinutes" => warning.limit,
        ]
        .into()
    }))
}

/// `DaySummary::of(…)`, without the values of the engagement, for which it has
/// a place.
fn summary(week: &WeekResult, date: &str, warnings: &[Warning]) -> PhpArray {
    let mut days = week.days.iter().rev();
    let day = days.find(|day| key(&day.input.begin) == date);
    let free_day = week
        .free_days
        .iter()
        .rev()
        .find(|day| key(&day.date) == date);
    let number = |value: fn(&DayResult) -> i64| day.map_or(0, value);
    let list = |value: fn(&DayResult) -> &[Share]| {
        day.map_or_else(PhpArray::new, |day| shares(value(day)))
    };
    let surcharge = day.and_then(|day| day.category_surcharge.as_ref());
    let waived = day.and_then(|day| day.waived_category);
    let pay = day.and_then(|day| day.amount_cents);
    php_array![
        "date" => date,
        "engagementId" => Value::Null,
        "hasEntry" => day.is_some(),
        "begin" => or_null(day.map(|day| day.input.begin.format(ATOM))),
        "end" => or_null(day.map(|day| day.input.end.format(ATOM))),
        "workMinutes" => number(|day| day.work),
        "breakMinutes" => number(|day| day.break_minutes),
        "overtime" => list(|day| &day.daily_shares),
        "nightMinutes" => number(|day| day.night),
        "underMinutes" => number(|day| day.under),
        "category" => or_null(day.map(|day| day.input.category.name())),
        "categoryPercent" => or_null(surcharge.map(|surcharge| percent(surcharge.basis_points))),
        "categoryShares" => list(|day| &day.category_shares),
        "waivedCategory" => or_null(waived.map(DayCategory::name)),
        "dayNumber" => or_null(day.map(|day| day.number)),
        "shootingDayNumber" => or_null(day.and_then(|day| day.input.shooting_day)),
        "weeklyOvertimeMinutes" => week.pool,
        "warnings" => day.map_or_else(PhpArray::new, |_| warnings_of(warnings, date)),
        "payCents" => or_null(pay.or_else(|| free_day.map(|day| day.cents))),
        "extraPayCents" => number(|day| day.input.extra_pay_cents),
        "currency" => Value::Null,
        "azvMinutesToDate" => Value::Null,
        "azvDay" => free_day.is_some(),
    ]
}
