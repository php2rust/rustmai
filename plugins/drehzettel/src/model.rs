//! `Entity/`: what the tables of the plugin have.

use kimai_rs::doctrine::entity::{read_text, related};
use kimai_rs::user::User;
use php2rs_compatibility_tools::date::object::thrown;
use php2rs_compatibility_tools::date::{DateTimeImmutable, DateTimeZone};
use php2rs_compatibility_tools::value::{Object, PhpArray, Thrown, Value, php_array};

use crate::domain::day::PayTerms;
use crate::domain::fields::DayFields;
use crate::domain::mail::{MailSchedule, MailTemplate};
use crate::domain::names::{MailStatus, MailTrigger, PayKind};
use crate::domain::pdf_options::PdfOptions;
use crate::domain::rules::Ruleset;
use crate::domain::units::{CURRENCY, DAY, key};

/// The format of a time that is stored as a text.
pub(crate) const ATOM: &str = "Y-m-d\\TH:i:sP";

/// A stored day at midnight in the time zone of the user of the request.
pub(crate) fn local_date(day: &str) -> Result<DateTimeImmutable, Thrown> {
    DateTimeImmutable::new(day, None).map_err(|error| thrown(&error))
}

/// This moment in a time zone.
pub(crate) fn now_in(zone: &DateTimeZone) -> Result<DateTimeImmutable, Thrown> {
    DateTimeImmutable::new("now", Some(zone)).map_err(|error| thrown(&error))
}

/// The time zone of a user.
pub(crate) fn zone_of(user: &User) -> Result<DateTimeZone, Thrown> {
    DateTimeZone::new(user.timezone()).map_err(|error| thrown(&error))
}

/// What the plugin needs of a project.
#[derive(Debug, Clone)]
pub(crate) struct Project {
    pub(crate) id: i64,
    pub(crate) name: String,
    pub(crate) customer: String,
    pub(crate) currency: String,
}

impl Project {
    pub(crate) fn from_entity(project: &Object, id: i64) -> Result<Self, Thrown> {
        let customer = related(project, "customer")?;
        let of_customer = |name| {
            let text = customer.as_ref().map(|customer| read_text(customer, name));
            text.transpose().map(Option::unwrap_or_default)
        };
        let currency = of_customer("currency")?;
        Ok(Self {
            id,
            name: read_text(project, "name")?,
            customer: of_customer("name")?,
            currency: if currency.is_empty() {
                CURRENCY.to_owned()
            } else {
                currency
            },
        })
    }
}

/// `Engagement`: a job of a user in a project. The days are texts (`Y-m-d`).
#[derive(Debug, Clone)]
pub(crate) struct Engagement {
    /// 0 for a new one.
    pub(crate) id: i64,
    pub(crate) user: User,
    pub(crate) zone: DateTimeZone,
    pub(crate) project: Project,
    pub(crate) role: String,
    pub(crate) terms: PayTerms,
    pub(crate) has_default_catering: bool,
    pub(crate) valid_from: String,
    pub(crate) valid_to: Option<String>,
    pub(crate) ruleset_name: String,
    pub(crate) rules: PhpArray,
    /// Without a value, the rules and the first day tell it.
    pub(crate) azv: Option<bool>,
    pub(crate) pdf_options: PdfOptions,
    /// Without an id, each activity belongs to it.
    pub(crate) activity_ids: Vec<i64>,
}

impl Engagement {
    /// `appliesToActivity($activity)`.
    pub(crate) fn has_activity(&self, activity: Option<i64>) -> bool {
        self.activity_ids.is_empty()
            || activity.is_some_and(|activity| self.activity_ids.contains(&activity))
    }

    /// `EngagementService::ruleset($engagement)`.
    pub(crate) fn ruleset(&self) -> Result<Ruleset, Thrown> {
        Ruleset::from_array(&self.rules)
    }

    pub(crate) fn has_pay(&self) -> bool {
        self.terms.gage_cents > 0
    }

    /// A day at midnight in the time zone of the user.
    pub(crate) fn day(&self, day: &str) -> Result<DateTimeImmutable, Thrown> {
        DateTimeImmutable::new(day, Some(&self.zone)).map_err(|error| thrown(&error))
    }

    /// The same day in the time zone of the user.
    pub(crate) fn local(&self, date: &DateTimeImmutable) -> Result<DateTimeImmutable, Thrown> {
        self.day(&key(date))
    }

    pub(crate) fn is_valid_on(&self, day: &str) -> bool {
        let end = self.valid_to.as_deref();
        day >= self.valid_from.as_str() && end.is_none_or(|end| day <= end)
    }

    /// `endsBefore($date)`.
    pub(crate) fn ends_before(&self, day: &str) -> bool {
        self.valid_to.as_deref().is_some_and(|end| end < day)
    }

    /// `setRules()` and `setRulesetName()`.
    pub(crate) fn use_rules(&mut self, rules: &Ruleset) {
        self.ruleset_name.clone_from(&rules.name);
        self.rules = rules.to_array();
    }

    /// The engagement for a template.
    pub(crate) fn value(&self) -> Result<Value, Thrown> {
        let date = |day: &str| local_date(day).map(Value::new_object);
        let valid_to = self.valid_to.as_deref().map(date).transpose()?;
        let value = php_array![
            "id" => self.id,
            "project" => php_array![
                "id" => self.project.id,
                "name" => self.project.name.as_str(),
            ],
            "user" => php_array![
                "id" => self.user.id(),
                "displayName" => self.user.display_name(),
            ],
            "role" => self.role.as_str(),
            "currency" => self.project.currency.as_str(),
            "rulesetName" => self.ruleset_name.as_str(),
            "validFrom" => date(&self.valid_from)?,
            "validTo" => valid_to.unwrap_or_default(),
        ];
        Ok(value.into())
    }
}

/// `FilmDay`: what a user told about a day.
#[derive(Debug, Clone)]
pub(crate) struct FilmDay {
    pub(crate) id: i64,
    pub(crate) fields: DayFields,
}

/// `FilmRuleset`: rules of this installation.
#[derive(Debug, Clone)]
pub(crate) struct CustomRules {
    /// 0 for a new one.
    pub(crate) id: i64,
    pub(crate) name: String,
    pub(crate) rules: PhpArray,
}

/// `MailRecipient`: the settings for the mails of an engagement.
#[derive(Debug, Clone, Default)]
pub(crate) struct MailSettings {
    /// 0 for a new one.
    pub(crate) id: i64,
    pub(crate) engagement: i64,
    pub(crate) email: String,
    pub(crate) template: Option<MailTemplate>,
    pub(crate) schedule: MailSchedule,
    pub(crate) last_slot: Option<String>,
}

impl MailSettings {
    /// `isHandled($slot)`.
    pub(crate) fn is_handled(&self, slot: &DateTimeImmutable) -> bool {
        self.last_slot.as_deref() == Some(slot.format(ATOM).as_str())
    }
}

/// `MailLog`: a mail that was sent, or that could not be sent.
#[derive(Debug, Clone)]
pub(crate) struct LoggedMail {
    /// 0 for a new one.
    pub(crate) id: i64,
    pub(crate) engagement: i64,
    /// In UTC.
    pub(crate) attempted_at: String,
    pub(crate) slot: Option<String>,
    pub(crate) trigger: MailTrigger,
    pub(crate) status: MailStatus,
    pub(crate) recipient: String,
    pub(crate) from: String,
    pub(crate) to: String,
    pub(crate) attempts: i64,
    pub(crate) error: Option<String>,
}

/// `Signature`: a picture in base64.
#[derive(Debug, Clone)]
pub(crate) struct Signature {
    pub(crate) mime: String,
    pub(crate) data: String,
}

/// What the plugin needs of a record.
#[derive(Debug, Clone)]
pub(crate) struct Entry {
    pub(crate) id: i64,
    pub(crate) activity: Option<i64>,
    /// In the time zone of the record.
    pub(crate) begin: DateTimeImmutable,
    pub(crate) end: Option<DateTimeImmutable>,
    pub(crate) description: String,
    /// `FilmTime::isLeftOut($entry)`.
    pub(crate) is_left_out: bool,
}

impl Entry {
    /// `EngagementService::dateOf($entry)`.
    pub(crate) fn day(&self) -> String {
        self.begin.format(DAY)
    }

    /// `FilmTime::counts($engagement, $entry)`.
    pub(crate) fn counts(&self, engagement: &Engagement) -> bool {
        engagement.has_activity(self.activity) && !self.is_left_out
    }
}

impl Signature {
    /// `dataUri($user)`.
    pub(crate) fn data_uri(&self) -> String {
        format!("data:{};base64,{}", self.mime, self.data)
    }
}

impl LoggedMail {
    /// The mail for a template.
    pub(crate) fn value(&self, zone: &DateTimeZone) -> Result<Value, Thrown> {
        let utc = DateTimeZone::new("UTC").map_err(|error| thrown(&error))?;
        let at = DateTimeImmutable::new(&self.attempted_at, Some(&utc));
        let at = at.map_err(|error| thrown(&error))?.set_timezone(zone);
        let value = php_array![
            "attemptedAt" => Value::new_object(at),
            "from" => Value::new_object(local_date(&self.from)?),
            "to" => Value::new_object(local_date(&self.to)?),
            "recipient" => self.recipient.as_str(),
            "trigger" => php_array!["value" => self.trigger.name()],
            "status" => php_array!["value" => self.status.name()],
            "attempts" => self.attempts,
            "error" => self.error.as_deref().map_or(Value::Null, Value::from),
        ];
        Ok(value.into())
    }
}
