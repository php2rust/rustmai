//! `Controller/PlanningController.php`: the plan of a user for a week.

use std::sync::Arc;

use kimai_rs::controller::page_setup::PageSetup;
use kimai_rs::controller::{
    action, deny_access_unless_granted, flash, redirect_to, render_view, signed_in, url,
};
use kimai_rs::date_time_factory::modify;
use kimai_rs::doctrine::RequestDatabase;
use kimai_rs::doctrine::entity::{read, text};
use kimai_rs::error::throwable;
use kimai_rs::services::Services;
use kimai_rs::user::User;
use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::value::ops::to_int;
use php2rs_compatibility_tools::value::{PhpArray, PhpString, Thrown, Value, php_array};
use symfony_http_foundation::header_bag::ResponseHeaderBag;
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::controller_resolver::Class;
use symfony_http_kernel::exception::Throwable;
use symfony_security_csrf::CsrfToken;

use crate::budget::{Forecast, Forecaster};
use crate::form::{Draft, Sent, total};
use crate::hours::{format, from_seconds, nullable, round, sum};
use crate::page::{Texts, query, sent};
use crate::plan::{self, Period, Plan, Target};
use crate::scope::{Person, Scope};
use crate::week::{self, DAY, Dates};
use crate::{PERMISSION, PLANNING, capacity, records};

const CLASS: &str = "KimaiPlugin\\WeeklyPlanningBundle\\Controller\\PlanningController";
/// How many weeks `firstOpenWeek()` skips.
const MOST_SKIPPED: usize = 52;
const UNPROCESSABLE: i64 = 422;

pub(crate) fn class(services: &Arc<Services>) -> Class {
    Class::new(CLASS)
        .with_method(action(services, CLASS, "index", vec![], index))
        .with_method(action(services, CLASS, "save", vec![], save))
        .with_method(action(services, CLASS, "status", vec![], status))
}

/// What each action reads.
struct Planner<'a> {
    services: &'a Services,
    request: &'a RequestHandle,
    user: User,
    scope: Scope,
    texts: Texts,
    dates: Dates,
}

/// What the planner sent, and the errors.
#[derive(Default)]
struct Wrong {
    draft: Vec<Draft>,
    errors: Vec<String>,
}

fn id_of(text: &str) -> i64 {
    to_int(&text.into())
}

impl<'a> Planner<'a> {
    fn new(services: &'a Services, request: &'a RequestHandle) -> Result<Self, Throwable> {
        deny_access_unless_granted(services, PERMISSION)?;
        let user = signed_in(services)?;
        Ok(Self {
            services,
            request,
            scope: Scope::of(&services.database, &user).map_err(throwable)?,
            texts: Texts::of(request),
            dates: Dates::of(&user),
            user,
        })
    }

    fn database(&self) -> &'a RequestDatabase {
        &self.services.database
    }

    /// The week and the user of a form.
    fn sent_target(&self) -> Result<(Option<DateTimeImmutable>, Option<&Person>), Throwable> {
        let monday = week::parse(&sent(self.request, "week")?, &self.user);
        let person = self.scope.user(id_of(&sent(self.request, "user")?));
        Ok((monday.map_err(throwable)?, person))
    }

    /// `isCsrfTokenValid($name, $request->request->get('_token'))`.
    fn has_token(&self, name: &str) -> Result<bool, Throwable> {
        let token = sent(self.request, "_token")?;
        let token = CsrfToken::new(name, Some(&token));
        let is_valid = self.services.csrf_tokens.is_token_valid(&token);
        is_valid.map_err(throwable)
    }

    /// `redirectToPage($monday, $target)`.
    fn redirect(
        &self,
        monday: Option<&DateTimeImmutable>,
        person: Option<&Person>,
    ) -> Result<Response, Throwable> {
        let mut parameters = PhpArray::new();
        if let Some(monday) = monday {
            parameters.insert("week", monday.format(DAY).into());
        }
        if let Some(person) = person {
            parameters.insert("user", person.id.into());
        }
        let address = url(self.services, PLANNING, parameters)?;
        let address: PhpString = address.to_php_string().unwrap_or_default();
        redirect_to(address, 302)
    }

    /// `firstOpenWeek($current)`: the first week from this one that is still a
    /// draft, and a text when it is not this one.
    fn first_open_week(&self) -> Result<(DateTimeImmutable, Option<String>), Thrown> {
        let current = week::current(&self.user)?;
        let first = plan::period(self.database(), &current)?;
        let mut monday = current.clone();
        let is_done = |period: Option<&Period>| period.is_some_and(|it| it.status != plan::DRAFT);
        let mut is_skipped = is_done(first.as_ref());
        for _ in 0..MOST_SKIPPED {
            if !is_skipped {
                break;
            }
            monday = modify(&monday, "+7 days")?;
            is_skipped = is_done(plan::period(self.database(), &monday)?.as_ref());
        }
        if monday == current {
            return Ok((monday, None));
        }
        let is_closed = first.is_some_and(|period| period.is_closed());
        let state = if is_closed { "closed" } else { "published" };
        let values = php_array!["%week%" => self.dates.week(&current)?];
        let key = format!("weekly_planning.week_skipped.{state}");
        Ok((monday, Some(self.texts.text_with(&key, &values)?)))
    }

    /// `loadDraft($scope, $period, $target, $monday)`: the plan of the week,
    /// the records of the last week or the plan before, and a text that says
    /// where the rows are from.
    fn draft(
        &self,
        period: Option<&Period>,
        person: &Person,
        monday: &DateTimeImmutable,
    ) -> Result<(Vec<Draft>, Option<String>), Thrown> {
        let database = self.database();
        if let Some(plan) = plan::find(database, period, person.id)?
            && !plan.allocations.is_empty()
        {
            return Ok((plan.allocations.iter().map(Draft::of).collect(), None));
        }
        let days = [modify(monday, "-7 days")?, modify(monday, "-1 day")?];
        let recorded = records::by_project(database, person.id, &days)?;
        let rows = recorded.into_iter().filter_map(|(project, seconds)| {
            let hours = from_seconds(seconds);
            let is_shown = hours > 0.0 && self.scope.has_project(project);
            is_shown.then(|| Draft::new(project, hours, ""))
        });
        let rows: Vec<_> = rows.collect();
        if !rows.is_empty() {
            let values = php_array![
                "%from%" => self.dates.date(&days[0])?,
                "%to%" => self.dates.date(&days[1])?,
            ];
            let key = "weekly_planning.prefill.actuals";
            return Ok((rows, Some(self.texts.text_with(key, &values)?)));
        }
        let Some(plan) = plan::latest_before(database, person.id, monday)? else {
            return Ok((rows, None));
        };
        let known = plan.allocations.iter();
        let known = known.filter(|allocation| self.scope.has_project(allocation.project));
        let rows: Vec<_> = known.map(Draft::of).collect();
        if rows.is_empty() {
            return Ok((rows, None));
        }
        let week = week::parse(&plan.week, &self.user)?;
        let week = week.as_ref().map(|monday| self.dates.week(monday));
        let values = php_array!["%week%" => week.transpose()?.unwrap_or_default()];
        let key = "weekly_planning.prefill.earlier";
        Ok((rows, Some(self.texts.text_with(key, &values)?)))
    }

    /// `periodSummary($scope, $period)`: how many users have a plan, and the
    /// hours of all.
    fn summary(&self, period: Option<&Period>) -> Result<(usize, f64), Thrown> {
        let mut plans = plan::of_period(self.database(), period)?;
        plans.retain(|plan| self.scope.has_plan_of(plan.user));
        let hours = |plan: &Plan| sum(plan.allocations.iter().map(|row| row.hours));
        Ok((plans.len(), round(sum(plans.iter().map(hours)))))
    }

    /// The labels of the users in the select box.
    fn persons(&self) -> Result<PhpArray, Thrown> {
        let mut persons = PhpArray::new();
        for person in &self.scope.users {
            let email = text(&read(&person.entity, "email")?).unwrap_or_default();
            let email = if email.is_empty() {
                self.texts.text("weekly_planning.no_email")?
            } else {
                email
            };
            persons.insert(person.id, format!("{} ({email})", person.name).into());
        }
        Ok(persons)
    }

    /// The labels of the projects, with what is left of a budget.
    fn projects(&self, budgets: &[Forecast]) -> Result<PhpArray, Thrown> {
        let mut projects = PhpArray::new();
        for project in &self.scope.projects {
            let mut label = project.label.clone();
            if let Some(budget) = budgets.iter().find(|budget| budget.id == project.id) {
                let values = php_array!["%hours%" => format(budget.open)];
                let left = self
                    .texts
                    .text_with("weekly_planning.budget.left", &values)?;
                label.push_str(" · ");
                label.push_str(&left);
            }
            projects.insert(project.id, label.into());
        }
        Ok(projects)
    }

    /// `renderPage(…)`: `wrong` has the rows that the planner sent.
    fn page(
        &self,
        monday: &DateTimeImmutable,
        person: Option<&Person>,
        wrong: Option<Wrong>,
        notice: Option<String>,
    ) -> Result<Response, Throwable> {
        let status = if wrong.is_some() { UNPROCESSABLE } else { 200 };
        let parameters = self.parameters(monday, person, wrong, notice);
        let page = render_view(
            self.services,
            self.request,
            "@WeeklyPlanning/planning.html.twig",
            parameters.map_err(throwable)?,
        )?;
        let headers = ResponseHeaderBag::new(Vec::<(&str, &str)>::new()).map_err(throwable)?;
        Response::new(Some(page), status, headers).map_err(throwable)
    }

    fn parameters(
        &self,
        monday: &DateTimeImmutable,
        person: Option<&Person>,
        wrong: Option<Wrong>,
        notice: Option<String>,
    ) -> Result<PhpArray, Thrown> {
        let period = plan::period(self.database(), monday)?;
        let (mut draft, mut errors, mut info) = (Vec::new(), Vec::new(), None);
        if let Some(wrong) = wrong {
            (draft, errors) = (wrong.draft, wrong.errors);
        } else if let Some(person) = person {
            (draft, info) = self.draft(period.as_ref(), person, monday)?;
        }
        if draft.is_empty() {
            draft.push(Draft::default());
        }
        let capacity = match person {
            Some(person) => capacity::of_week(self.database(), person, monday)?,
            None => 0.0,
        };
        let assigned = total(&draft);
        let (planned_users, saved) = self.summary(period.as_ref())?;
        let ids: Vec<_> = self
            .scope
            .projects
            .iter()
            .map(|project| project.id)
            .collect();
        let forecaster = Forecaster {
            database: self.database(),
            texts: &self.texts,
            dates: &self.dates,
            today: &week::today(&self.user)?,
            monday,
        };
        let budgets = forecaster.projects(&ids)?;
        let user = person.map_or(0, |person| person.id);
        let budget_values = budgets.iter().map(|budget| (budget.id, budget.value(user)));
        let status = period.as_ref().map_or(plan::DRAFT, |period| &period.status);
        let page = PageSetup::new("weekly_planning.title.planning").with_actions(PLANNING);
        Ok(php_array![
            "page_setup" => page.value(),
            "scope" => self.scope.value(&self.texts)?,
            "week" => monday.format(DAY),
            "week_label" => self.dates.week(monday)?,
            "prev_week" => modify(monday, "-7 days")?.format(DAY),
            "next_week" => modify(monday, "+7 days")?.format(DAY),
            "status" => status,
            "status_labels" => plan::states(),
            "closed" => period.as_ref().is_some_and(Period::is_closed),
            "persons" => self.persons()?,
            "target" => nullable(person.map(|person| Value::Object(person.entity.clone()))),
            "projects" => self.projects(&budgets)?,
            "rows" => PhpArray::list(draft.iter().map(Draft::value)),
            "errors" => PhpArray::list(errors.into_iter().map(Value::from)),
            "info" => nullable(info),
            "week_notice" => nullable(notice),
            "budgets" => budget_values.collect::<PhpArray>(),
            "capacity" => capacity,
            "capacity_formatted" => format(capacity),
            "assigned_formatted" => format(assigned),
            "difference_formatted" => format(round(capacity - assigned)),
            "over_capacity" => assigned > capacity,
            "planned_users" => i64::try_from(planned_users).unwrap_or(i64::MAX),
            "saved_hours" => format(saved),
        ])
    }

    /// The rows of the form.
    fn rows(&self) -> Result<PhpArray, Throwable> {
        let rows = self
            .request
            .with(|request| request.request().all_of("rows"));
        rows.map_err(throwable)
    }
}

/// `index($request)`.
fn index(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    let planner = Planner::new(services, request)?;
    let wanted = week::parse(&query(request, "week")?, &planner.user).map_err(throwable)?;
    let (monday, notice) = match wanted {
        Some(monday) => (monday, None),
        None => planner.first_open_week().map_err(throwable)?,
    };
    let person = planner.scope.user(id_of(&query(request, "user")?));
    let person = person.or_else(|| planner.scope.users.first());
    planner.page(&monday, person, None, notice)
}

/// `save($request)`.
fn save(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    let planner = Planner::new(services, request)?;
    let (monday, person) = planner.sent_target()?;
    if !planner.has_token("weekly_planning_save")? {
        flash(request, "error", "action.csrf.error")?;
        return planner.redirect(monday.as_ref(), person);
    }
    let (Some(monday), Some(person)) = (&monday, person) else {
        flash(request, "error", "weekly_planning.flash.out_of_scope")?;
        return planner.redirect(monday.as_ref(), None);
    };
    let texts = &planner.texts;
    let database = planner.database();
    let period = plan::period(database, monday).map_err(throwable)?;
    let sent = Sent::new(&planner.rows()?, &planner.scope, texts).map_err(throwable)?;
    let capacity = capacity::of_week(database, person, monday).map_err(throwable)?;
    let is_closed = period.is_some_and(|period| period.is_closed());
    let error = if is_closed {
        Some("weekly_planning.closed_notice")
    } else if sent.errors.is_empty() {
        sent.error_of_total(capacity)
    } else {
        None
    };
    let errors = match error {
        Some(key) => vec![texts.text(key).map_err(throwable)?],
        None => sent.errors.clone(),
    };
    if !errors.is_empty() {
        let draft = sent.draft;
        return planner.page(monday, Some(person), Some(Wrong { draft, errors }), None);
    }
    let target = Target {
        monday,
        person,
        actor: planner.user.id(),
    };
    target
        .save(database, capacity, &sent.rows)
        .map_err(throwable)?;
    flash(request, "success", "weekly_planning.flash.saved")?;
    if sent.total() < capacity {
        flash(request, "warning", "weekly_planning.flash.capacity_left")?;
    }
    planner.redirect(Some(monday), Some(person))
}

/// `status($request)`.
fn status(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    let planner = Planner::new(services, request)?;
    let (monday, person) = planner.sent_target()?;
    let status = sent(request, "status")?;
    let is_status = plan::STATES.iter().any(|(name, _)| *name == status);
    let week = monday.as_ref();
    let week = week.filter(|_| is_status && planner.scope.can_plan());
    if !planner.has_token("weekly_planning_status")? {
        flash(request, "error", "action.csrf.error")?;
    } else if let Some(monday) = week {
        plan::set_status(planner.database(), monday, &status).map_err(throwable)?;
        flash(request, "success", "weekly_planning.flash.status_updated")?;
    } else {
        flash(request, "error", "weekly_planning.flash.status_failed")?;
    }
    planner.redirect(monday.as_ref(), person)
}
