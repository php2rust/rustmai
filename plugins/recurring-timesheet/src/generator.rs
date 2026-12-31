//! `Recurrence/RecurringTimesheetGenerator.php`,
//! `Repository/RecurringTimesheetRepository.php` and `Security/RunAsUser.php`:
//! writes the records that are due.

use std::sync::Arc;

use kimai_rs::command::environment::Environment;
use kimai_rs::doctrine::RequestDatabase;
use kimai_rs::doctrine::entity::read;
use kimai_rs::security::FIREWALL;
use kimai_rs::timesheet::record::Timesheet;
use kimai_rs::timesheet::service::Error;
use kimai_rs::user::User;
use kimai_rs::validator::timesheet::{BEGIN_IN_FUTURE, END_IN_FUTURE};
use php2rs_compatibility_tools::date::object::thrown;
use php2rs_compatibility_tools::date::{DateTimeImmutable, DateTimeZone};
use php2rs_compatibility_tools::value::{PhpArray, Thrown};
use php2rs_doctrine_orm::query::context::HYDRATE_OBJECT;
use php2rs_doctrine_orm::run_now::run_now;
use symfony_http_kernel::exception::Throwable;
use symfony_security_core::authentication::token::storage::TokenStorageInterface as _;
use symfony_security_core::authentication::token::username_password_token::UsernamePasswordToken;
use symfony_security_core::user::user_interface::UserInterface as _;

use crate::occurrence;
use crate::settings::{RECURRING, SERIES, Settings};

/// A daily series that nobody continued for years does not run without an end.
const MAX_OCCURRENCES: usize = 100;
/// The command runs before the work of the day.
const FUTURE: &[&str] = &[BEGIN_IN_FUTURE, END_IN_FUTURE];

/// What happened to a series.
pub(crate) struct Row {
    pub(crate) series: String,
    pub(crate) template: i64,
    pub(crate) user: String,
    pub(crate) created: usize,
    pub(crate) error: Option<String>,
}

/// `findActiveTemplates()`: the last record of each series, if it is recurring
/// and has ended.
fn templates(database: &RequestDatabase) -> Result<Vec<Timesheet>, Thrown> {
    let query = database
        .manager()?
        .create_query(include_str!("templates.dql"));
    query.set_parameter("seriesName", SERIES, None);
    query.set_parameter("recurringName", RECURRING, None);
    query.set_parameter("yes", "1", None);
    let found = run_now(query.get_result(HYDRATE_OBJECT))?;
    let found = found.as_array().into_iter().flat_map(PhpArray::values);
    Ok(found.filter_map(|record| Timesheet::of(&record)).collect())
}

/// The text of a refusal, with the errors of the fields.
fn message(error: &Error) -> String {
    let (Error::Invalid(violations) | Error::CannotStop(violations)) = error else {
        return error.message();
    };
    let mut texts: Vec<String> = Vec::new();
    for violation in violations.iter() {
        let message = violation.get_message().to_php_string();
        let path = violation.get_property_path();
        let text = format!("{path}: {}", message.to_string_lossy());
        if !texts.contains(&text) {
            texts.push(text);
        }
    }
    if texts.is_empty() {
        error.message()
    } else {
        texts.join("; ")
    }
}

fn plain(error: &Throwable) -> Error {
    Error::Other(kimai_rs::mail::exception(error))
}

/// The records of one series.
struct Run<'a> {
    environment: &'a Environment,
    now: &'a DateTimeImmutable,
    is_dry: bool,
}

impl Run<'_> {
    /// `run($user, $callback)`: the owner of the series is the one who creates
    /// the records, so that the permissions of the owner count.
    fn as_owner(
        &self,
        owner: &User,
        callback: impl FnOnce() -> Result<(), Error>,
    ) -> Result<(), Error> {
        let tokens = &self.environment.services.token_storage;
        let error = |error: &dyn std::fmt::Display| Error::Other(kimai_rs::mail::exception(error));
        let previous = tokens.get_token().map_err(|failure| error(&failure))?;
        let token =
            UsernamePasswordToken::new(Arc::new(owner.clone()) as _, FIREWALL, owner.get_roles());
        let token = token.map_err(|failure| error(&failure))?;
        let set = |token| tokens.set_token(token).map_err(|failure| error(&failure));
        set(Some(Arc::new(token) as _))?;
        let result = callback();
        set(previous)?;
        result
    }

    fn continue_series(
        &self,
        template: &Timesheet,
        settings: &Settings,
        owner: &User,
        created: &mut usize,
    ) -> Result<(), Error> {
        let services = &self.environment.services;
        let zone = DateTimeZone::new(owner.timezone()).map_err(|error| thrown(&error))?;
        let now = self.now.set_timezone(&zone);
        let service = services.timesheet_service(&self.environment.request, owner);
        let service = service
            .map_err(|error| plain(&error))?
            .without_rules(FUTURE);
        let mut current = template.clone();
        while *created < MAX_OCCURRENCES {
            let Some(next) = occurrence::next(&current, settings, &now)? else {
                break;
            };
            if !self.is_dry {
                service.save(&next)?;
            } else if !service.rules().is_granted("create", &next.value())? {
                let text = "You are not allowed to create this timesheet record";
                return Err(Error::Denied(text.to_owned()));
            }
            *created += 1;
            current = next;
        }
        Ok(())
    }

    /// The new records of one series, and why there are not more.
    fn series(&self, template: &Timesheet, settings: &Settings) -> Result<Row, Thrown> {
        let owner = template.user()?;
        let user = owner.as_ref().map(User::from_entity).transpose()?;
        let mut row = Row {
            series: settings.series.clone().unwrap_or_else(|| "?".to_owned()),
            template: template.id()?.unwrap_or_default(),
            user: user.as_ref().map_or("?", User::username).to_owned(),
            created: 0,
            error: None,
        };
        if settings.valid_interval().is_none() {
            row.error = Some("Incomplete recurrence settings".to_owned());
            return Ok(row);
        }
        let is_enabled = match &owner {
            Some(owner) => read(owner, "enabled")?.is_truthy(),
            None => false,
        };
        let Some(user) = user.filter(|_| is_enabled) else {
            row.error = Some("User is disabled".to_owned());
            return Ok(row);
        };
        let result = self.as_owner(&user, || {
            self.continue_series(template, settings, &user, &mut row.created)
        });
        if let Err(error) = result {
            let (series, text) = (&row.series, message(&error));
            tracing::error!("Recurring timesheet series {series} failed: {text}");
            row.error = Some(text);
        }
        Ok(row)
    }
}

/// `generate($now, $dryRun)`.
pub(crate) fn generate(
    environment: &Environment,
    now: &DateTimeImmutable,
    is_dry: bool,
) -> Result<Vec<Row>, Thrown> {
    let run = Run {
        environment,
        now,
        is_dry,
    };
    templates(&environment.services.database)?
        .iter()
        .map(|template| run.series(template, &Settings::of(template)?))
        .collect()
}
