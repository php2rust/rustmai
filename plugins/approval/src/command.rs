//! `Command/`: the mails about the weeks that are not submitted.

use kimai_rs::command::environment::Environment;
use kimai_rs::command::{ConsoleCommand, Definition, Result, SUCCESS};
use kimai_rs::doctrine::entity::read_text;
use kimai_rs::doctrine::mapping::TEAM;
use kimai_rs::locales::DEFAULT;
use kimai_rs::repository::user::find_with_role;
use kimai_rs::services::Services;
use kimai_rs::user::{ROLE_ADMIN, ROLE_SUPER_ADMIN, User};
use php2rs_compatibility_tools::value::{Key, Object, PhpArray, Thrown, Value, php_array};
use php2rs_doctrine_orm::run_now::run_now;
use symfony_console::ConsoleError;
use symfony_console::command::command::Command;
use symfony_console::input::input::Input;
use symfony_console::output::output::OutputInterface;

use crate::mail::Mails;
use crate::people::{self, Team};
use crate::settings::Settings;
use crate::status::NOT_SUBMITTED;
use crate::week::Weeks;

/// Who gets the mails.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Reminder {
    /// `AdminNotSubmittedCommand`.
    Administrators,
    /// `TeamleadNotSubmittedCommand`.
    Teamleads,
    /// `UserNotSubmittedCommand`.
    Users,
}

/// The mails of one run.
struct Run<'a, 'b> {
    services: &'a Services,
    weeks: &'a Weeks<'a>,
    reminder: Reminder,
    output: &'b mut dyn OutputInterface,
}

fn failed(error: Thrown) -> ConsoleError {
    ConsoleError::Thrown(error)
}

impl Run<'_, '_> {
    fn mails(&self) -> Mails<'_> {
        Mails {
            services: self.services,
            weeks: self.weeks,
            locale: DEFAULT,
        }
    }

    /// `getAllNotSubmittedApprovals($users)`: the open weeks of each user.
    fn open(&self, users: &[User]) -> std::result::Result<PhpArray, Thrown> {
        let mut open: Vec<(i64, Vec<Value>)> = Vec::new();
        for week in self.weeks.all(users)? {
            if week.status != NOT_SUBMITTED {
                continue;
            }
            let mut value = week.value();
            value.insert("url", self.mails().link(week.user, &week.start)?.into());
            match open.iter_mut().find(|(user, _)| *user == week.user) {
                Some((_, weeks)) => weeks.push(value.into()),
                None => open.push((week.user, vec![value.into()])),
            }
        }
        let open = open.into_iter();
        Ok(open
            .map(|(user, weeks)| (Key::Int(user), PhpArray::list(weeks).into()))
            .collect())
    }

    /// Sends the open weeks of the users. The mails stop if the server
    /// refuses one.
    fn send(&mut self, users: &[User], recipients: &[Object]) -> Result<()> {
        let open = self.open(users).map_err(failed)?;
        if open.is_empty() {
            return Ok(());
        }
        let (subject, template) = match self.reminder {
            Reminder::Administrators => ("adminNotSubmittedSubject", "adminNotSubmitted"),
            Reminder::Teamleads => (
                "teamleadNotSubmittedUsersSubject",
                "teamleadNotSubmittedUsers",
            ),
            Reminder::Users => ("userNotSubmittedWeeksSubject", "userNotSubmittedWeeks"),
        };
        let subject = self.weeks.translated(&format!("email.cronjob.{subject}"));
        let subject = subject.map_err(failed)?;
        let template = format!("cronjob.{template}");
        for recipient in recipients {
            let context = php_array!["context" => open.clone()];
            let sent = self.mails().send(recipient, &subject, &template, context);
            if let Err(error) = sent {
                tracing::error!("The mail {template} was not sent: {}", error.message);
                break;
            }
            let address = read_text(recipient, "email").map_err(failed)?;
            self.output.writeln(&format!("<info>{address}</info>"))?;
        }
        Ok(())
    }

    fn tell_administrators(&mut self) -> Result<()> {
        let manager = self.services.database.manager().map_err(failed)?;
        let mut recipients = find_with_role(manager, ROLE_SUPER_ADMIN).map_err(failed)?;
        recipients.extend(find_with_role(manager, ROLE_ADMIN).map_err(failed)?);
        let users = people::employees(self.services).map_err(failed)?;
        self.send(&users, &recipients)
    }

    fn tell_teamleads(&mut self) -> Result<()> {
        let manager = self.services.database.manager().map_err(failed)?;
        let teams = manager.get_repository(TEAM).map_err(failed)?;
        for team in run_now(teams.find_all()).map_err(failed)? {
            let team = Team::of(&team).map_err(failed)?;
            let users = employees(&team.users).map_err(failed)?;
            let users: Vec<User> = users.into_iter().map(|(user, _)| user).collect();
            let leads = employees(&team.leads).map_err(failed)?;
            let leads: Vec<Object> = leads.into_iter().map(|(_, lead)| lead).collect();
            self.send(&users, &leads)?;
        }
        Ok(())
    }

    fn tell_users(&mut self) -> Result<()> {
        for user in people::employees(self.services).map_err(failed)? {
            let entity = people::find(self.services, user.id()).map_err(failed)?;
            self.send(&[user], entity.as_slice())?;
        }
        Ok(())
    }
}

/// The users that are enabled and no super administrator.
fn employees(users: &[Object]) -> std::result::Result<Vec<(User, Object)>, Thrown> {
    let mut employees = Vec::new();
    for entity in users {
        let user = User::from_entity(entity)?;
        if user.is_enabled() && !user.is_super_admin() {
            employees.push((user, entity.clone()));
        }
    }
    Ok(employees)
}

impl ConsoleCommand for Reminder {
    fn definition(&self) -> Definition {
        let name = match self {
            Self::Administrators => "kimai:bundle:approval:admin-not-submitted-users",
            Self::Teamleads => "kimai:bundle:approval:teamlead-not-submitted-last-week",
            Self::Users => "kimai:bundle:approval:user-not-submitted-weeks",
        };
        Definition::new(name, "")
    }

    fn configure(&self, command: &mut Command) -> Result<()> {
        command.set_help(match self {
            Self::Administrators => {
                "Sends emails to SUPER_ADMIN with users who have not yet submitted their status"
            }
            Self::Teamleads => {
                "Sends emails to the Teamlead with a list of team users which did not yet submit their status"
            }
            Self::Users => {
                "Sends an email with a list of past \"not submitted\" weeks to the user"
            }
        });
        Ok(())
    }

    fn execute(&self, _: &Input, output: &mut dyn OutputInterface) -> Result<i64> {
        let services = Environment::new()?.services;
        let settings = Settings::load(&services.database).map_err(failed)?;
        let weeks = Weeks::new(&services.database, &settings, DEFAULT);
        let mut run = Run {
            services: &services,
            weeks: &weeks,
            reminder: *self,
            output,
        };
        match self {
            Self::Administrators => run.tell_administrators()?,
            Self::Teamleads => run.tell_teamleads()?,
            Self::Users => run.tell_users()?,
        }
        Ok(SUCCESS)
    }
}
