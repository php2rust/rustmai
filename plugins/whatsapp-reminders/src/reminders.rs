//! `Reminder/Reminders.php`: finds what is new for each user and sends it.

use kimai_rs::doctrine::entity::{id, read_text, related};
use kimai_rs::doctrine::mapping::{TIMESHEET, USER};
use kimai_rs::repository::objects;
use kimai_rs::services::Services;
use kimai_rs::timesheet::record::Timesheet;
use kimai_rs::twig::translator::RequestTranslator;
use kimai_rs::user::User;
use php2rs_compatibility_tools::date::object::thrown;
use php2rs_compatibility_tools::date::{DateTimeImmutable, DateTimeZone};
use php2rs_compatibility_tools::value::ops::to_int;
use php2rs_compatibility_tools::value::{Key, Object, PhpArray, Thrown, Value};
use symfony_translation_contracts::TranslatorInterface as _;

use crate::memory::{Memory, Outcome};
use crate::number;
use crate::preferences::{DAY, NUMBER, TIMER};
use crate::sender::Sender;
use crate::settings::{DAY_HOUR, TIMER_HOURS};
use crate::work_days::WorkDays;

/// No message arrives at night, in the time of the person who gets it. What
/// came up in the night waits for the morning.
const DAYTIME: std::ops::Range<i64> = 7..22;

/// The messages of a run.
#[derive(Default)]
pub(crate) struct Counts {
    pub(crate) sent: usize,
    pub(crate) failed: usize,
}

/// The service for one command.
pub(crate) struct Reminders<'a> {
    services: &'a Services,
    sender: &'a Sender,
}

/// The user wants this kind of reminders.
fn wants(user: &User, preference: &str) -> bool {
    let value = user.preference(preference);
    value.is_some_and(|value| Value::from(value).is_truthy())
}

fn number_of(user: &User) -> Option<String> {
    number::read(user.preference(NUMBER).unwrap_or_default())
}

/// `work($entry)`: the customer, the project and the activity.
fn work(record: &Timesheet) -> Result<String, Thrown> {
    let project = record.project()?;
    let customer = project.as_ref().map(|project| related(project, "customer"));
    let entities = [customer.transpose()?.flatten(), project, record.activity()?];
    let mut names = Vec::new();
    for entity in entities.iter().flatten() {
        let name = read_text(entity, "name")?;
        if !name.is_empty() {
            names.push(name);
        }
    }
    Ok(names.join(" / "))
}

impl<'a> Reminders<'a> {
    pub(crate) const fn new(services: &'a Services, sender: &'a Sender) -> Self {
        Self { services, sender }
    }

    /// `run()`: none when another run is still at work.
    pub(crate) fn run(&self) -> Result<Option<Counts>, Thrown> {
        let refused = |_| {
            let message = "The file whatsapp-reminders.json in Kimai's data directory cannot be \
                           written.";
            Thrown::new("RuntimeException", message, 0)
        };
        let directory = &self.services.config().data_dir;
        let Some(mut memory) = Memory::open(directory).map_err(refused)? else {
            return Ok(None);
        };
        let mut counts = Counts::default();
        for user in self.users()? {
            let user = User::from_entity(&user)?;
            let Some(number) = number_of(&user) else {
                continue;
            };
            let (has_timer, has_day) = (wants(&user, TIMER), wants(&user, DAY));
            let now = now(&user)?;
            let hour = to_int(&now.format("G").into());
            if !(has_timer || has_day) || !DAYTIME.contains(&hour) {
                continue;
            }
            let running = self.running(&user)?;
            let mut tell = |memory: &mut Memory, key: &str, text: &str| {
                let is_sent = self.tell(memory, &user, &number, (key, text))?;
                *(if is_sent {
                    &mut counts.sent
                } else {
                    &mut counts.failed
                }) += 1;
                Ok::<_, Thrown>(())
            };
            if has_timer {
                for record in &running {
                    let key = format!("timer {}", id(record.object())?);
                    if !memory.is_done(&key)
                        && let Some(text) = self.timer(record, &now)?
                    {
                        tell(&mut memory, &key, &text)?;
                    }
                }
            }
            let first = to_int(&self.services.configuration.find(DAY_HOUR));
            let key = format!("day {} {}", user.id(), now.format("Y-m-d"));
            if has_day && hour >= first && !memory.is_done(&key) {
                let days = WorkDays {
                    services: self.services,
                    user: &user,
                    running: &running,
                };
                if let Some(missing) = days.missing(&now)? {
                    let date = missing.format("Y-m-d");
                    let text = self.text("day", &[("%date%", date)])?;
                    tell(&mut memory, &key, &text)?;
                } else {
                    // Asked once a day, not in every run.
                    memory.note(&key, Outcome::Sent).map_err(refused)?;
                }
            }
        }
        Ok(Some(counts))
    }

    /// `test($user)`: the reason when the message was not accepted.
    pub(crate) fn test(&self, user: &Object) -> Result<Option<String>, Thrown> {
        let user = User::from_entity(user)?;
        let Some(number) = number_of(&user) else {
            let reason = "This user has no WhatsApp number in the preferences.";
            return Ok(Some(reason.to_owned()));
        };
        let text = self.text("test", &[])?;
        let (outcome, reason) = self.sender.send(&number, [user.display_name(), &text]);
        Ok((outcome != Outcome::Sent).then_some(reason))
    }

    /// The enabled users.
    fn users(&self) -> Result<Vec<Object>, Thrown> {
        let mut builder = self.services.database.manager()?.create_query_builder();
        builder
            .select(vec!["u".into()])?
            .from(USER, "u", None)?
            .and_where(vec!["u.enabled = 1".into(), "u.systemAccount = 0".into()])?;
        objects(&builder)
    }

    /// `getActiveEntries($user)`.
    fn running(&self, user: &User) -> Result<Vec<Timesheet>, Thrown> {
        let mut builder = self.services.database.manager()?.create_query_builder();
        let of_user = format!("t.user = {}", user.id());
        builder
            .select(vec!["t".into()])?
            .from(TIMESHEET, "t", None)?
            .and_where(vec!["t.end IS NULL".into(), of_user.into()])?
            .add_order_by("t.begin", Some("DESC".into()))?;
        let records = objects(&builder)?.into_iter();
        Ok(records
            .filter_map(|record| Timesheet::of(&Value::Object(record)))
            .collect())
    }

    /// The text about a timer that runs too long.
    fn timer(&self, record: &Timesheet, now: &DateTimeImmutable) -> Result<Option<String>, Thrown> {
        let hours = to_int(&self.services.configuration.find(TIMER_HOURS));
        let begin = record.begin()?.map(|begin| begin.get_timestamp());
        let seconds = begin.map_or(0, |begin| now.get_timestamp() - begin);
        if seconds < hours.max(1) * 3600 {
            return Ok(None);
        }
        let duration = format!("{}:{:02}", seconds / 3600, seconds % 3600 / 60);
        let values = [("%duration%", duration), ("%work%", work(record)?)];
        self.text("timer", &values).map(Some)
    }

    /// `tell($user, $key, $text)`.
    fn tell(
        &self,
        memory: &mut Memory,
        user: &User,
        number: &str,
        (key, text): (&str, &str),
    ) -> Result<bool, Thrown> {
        let (outcome, reason) = self.sender.send(number, [user.display_name(), text]);
        let stored = memory.note(key, outcome);
        stored.map_err(|error| Thrown::new("RuntimeException", error.to_string(), 0))?;
        if outcome != Outcome::Sent {
            let number = number::hidden(number);
            tracing::error!("WhatsApp reminder to {number}: {reason}");
        }
        Ok(outcome == Outcome::Sent)
    }

    /// `text($name, $values)` in the language of the template, because the
    /// rest of the message is in it.
    fn text(&self, name: &str, values: &[(&str, String)]) -> Result<String, Thrown> {
        let language: String = self.sender.language.chars().take(2).collect();
        let values = values.iter();
        let values = values.map(|(name, value)| (Key::from(*name), value.clone().into()));
        let id = format!("whatsapp_reminders.message.{name}");
        let translator = RequestTranslator::new(language);
        let values = PhpArray::from_iter(values);
        let text = translator.trans(Some(id.as_bytes()), &values, None, None)?;
        Ok(text.to_string_lossy().into_owned())
    }
}

/// The time in the time zone of a user.
fn now(user: &User) -> Result<DateTimeImmutable, Thrown> {
    let zone = DateTimeZone::new(user.timezone()).map_err(|error| thrown(&error))?;
    Ok(DateTimeImmutable::now().set_timezone(&zone))
}
