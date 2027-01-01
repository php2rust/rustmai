//! `Repository/`.

use std::collections::BTreeMap;

use kimai_rs::date_time_factory::in_utc;
use kimai_rs::doctrine::RequestDatabase;
use kimai_rs::doctrine::entity::text;
use kimai_rs::doctrine::mapping::{PROJECT, USER};
use kimai_rs::json;
use kimai_rs::user::User;
use php2rs_compatibility_tools::date::object::thrown;
use php2rs_compatibility_tools::date::{DateTimeImmutable, DateTimeZone};
use php2rs_compatibility_tools::value::ops::to_int;
use php2rs_compatibility_tools::value::{Key, Object, PhpArray, Thrown, Value, php_array};
use php2rs_doctrine_orm::run_now::run_now;

use crate::domain::day::PayTerms;
use crate::domain::fields::DayFields;
use crate::domain::mail::{MailSchedule, MailTemplate};
use crate::domain::names::{
    DayCategory, DayType, MailRhythm, MailStatus, MailTrigger, PayKind, catering_name,
};
use crate::domain::pdf_options::PdfOptions;
use crate::domain::units::domain_error;
use crate::film_time::{FIELD, OFF};
use crate::model::{
    CustomRules, Engagement, Entry, FilmDay, LoggedMail, MailSettings, Project, Signature, zone_of,
};

fn field<'a>(row: &'a PhpArray, name: &str) -> &'a Value {
    row.get(&Key::from(name)).unwrap_or(&Value::Null)
}

fn string(row: &PhpArray, name: &str) -> String {
    text(field(row, name)).unwrap_or_default()
}

fn number(row: &PhpArray, name: &str) -> i64 {
    to_int(field(row, name))
}

/// A number that can be missing.
fn optional(row: &PhpArray, name: &str) -> Option<i64> {
    let value = Some(field(row, name)).filter(|value| !value.is_null());
    value.map(to_int)
}

fn or_null<T: Into<Value>>(value: Option<T>) -> Value {
    value.map_or(Value::Null, Into::into)
}

/// The values with one more at the end.
fn followed(values: &PhpArray, last: i64) -> PhpArray {
    PhpArray::list(values.values().cloned().chain([last.into()]))
}

/// A stored enum case.
fn case<T>(row: &PhpArray, name: &str, of: fn(&str) -> Option<T>) -> Result<T, Thrown> {
    let value = string(row, name);
    let message = || domain_error(format!("\"{value}\" is not a valid {name}"));
    of(&value).ok_or_else(message)
}

/// A stored array.
fn array(row: &PhpArray, name: &str) -> Result<PhpArray, Thrown> {
    match json::value(&string(row, name)).map_err(domain_error)? {
        Value::Array(array) => Ok(array),
        _ => Ok(PhpArray::new()),
    }
}

/// The same for a column that can be empty.
fn optional_array(row: &PhpArray, name: &str) -> Result<Option<PhpArray>, Thrown> {
    if field(row, name).is_null() {
        return Ok(None);
    }
    array(row, name).map(Some)
}

/// A time of a record in the time zone of the record.
fn time(row: &PhpArray, name: &str) -> Result<Option<DateTimeImmutable>, Thrown> {
    let Some(time) = text(field(row, name)) else {
        return Ok(None);
    };
    let zone = |name: &str| DateTimeZone::new(name).map_err(|error| thrown(&error));
    let date =
        DateTimeImmutable::new(&time, Some(&zone("UTC")?)).map_err(|error| thrown(&error))?;
    Ok(Some(date.set_timezone(&zone(&string(row, "timezone"))?)))
}

fn film_day(row: &PhpArray) -> Result<FilmDay, Thrown> {
    let category = text(field(row, "category"));
    Ok(FilmDay {
        id: number(row, "id"),
        fields: DayFields {
            break_minutes: optional(row, "break_minutes"),
            has_catering: string(row, "catering") == catering_name(true),
            category: category.and_then(|name| DayCategory::of(&name)),
            kind: case(row, "day_type", DayType::of)?,
            production_day: optional(row, "production_day"),
            extra_pay_cents: number(row, "extra_pay_cents"),
            shooting_day: optional(row, "shooting_day_number"),
        },
    })
}

fn custom_rules(row: &PhpArray) -> Result<CustomRules, Thrown> {
    Ok(CustomRules {
        id: number(row, "id"),
        name: string(row, "name"),
        rules: array(row, "rules")?,
    })
}

fn mail_settings(row: &PhpArray) -> MailSettings {
    let (subject, body) = (text(field(row, "subject")), text(field(row, "body")));
    let has_template = subject.is_some() || body.is_some();
    MailSettings {
        id: number(row, "id"),
        engagement: number(row, "engagement_id"),
        email: string(row, "email"),
        template: has_template.then(|| MailTemplate {
            subject: subject.unwrap_or_default(),
            body: body.unwrap_or_default(),
        }),
        schedule: MailSchedule {
            rhythm: MailRhythm::of(&string(row, "rhythm")).unwrap_or(MailRhythm::Off),
            weekday: number(row, "weekday"),
            hour: number(row, "hour"),
        },
        last_slot: text(field(row, "last_slot")),
    }
}

fn logged_mail(row: &PhpArray) -> Result<LoggedMail, Thrown> {
    Ok(LoggedMail {
        id: number(row, "id"),
        engagement: number(row, "engagement_id"),
        attempted_at: string(row, "attempted_at"),
        slot: text(field(row, "slot")),
        trigger: case(row, "mail_trigger", MailTrigger::of)?,
        status: case(row, "status", MailStatus::of)?,
        recipient: string(row, "recipient"),
        from: string(row, "period_from"),
        to: string(row, "period_to"),
        attempts: number(row, "attempts"),
        error: text(field(row, "error")),
    })
}

/// The records of a user in a project.
#[derive(Clone, Copy)]
pub(crate) enum Entries {
    /// `findClosed()`: without a running record.
    Closed,
    /// `findStarting()`.
    All,
}

/// The tables of the plugin.
#[derive(Clone, Copy)]
pub(crate) struct Store<'a>(pub(crate) &'a RequestDatabase);

impl Store<'_> {
    fn last_id(self) -> Result<i64, Thrown> {
        let sql = "SELECT LAST_INSERT_ID() AS id";
        let rows = self.0.rows(sql, &PhpArray::new())?;
        Ok(rows.first().map_or(0, |row| number(row, "id")))
    }

    pub(crate) fn entity(self, class: &str, id: i64) -> Result<Option<Object>, Thrown> {
        run_now(self.0.manager()?.find(class, Value::Int(id)))
    }

    /// An entity that a foreign key names.
    fn existing(self, class: &str, id: i64) -> Result<Object, Thrown> {
        let missing = || domain_error(format!("{class} {id} does not exist."));
        self.entity(class, id)?.ok_or_else(missing)
    }

    fn engagement_of(self, row: &PhpArray) -> Result<Engagement, Thrown> {
        let user = User::from_entity(&self.existing(USER, number(row, "user_id"))?)?;
        let project = number(row, "project_id");
        let options = optional_array(row, "pdf_options")?;
        let pdf_options = options.map(|options| {
            let names: Vec<_> = options.values().filter_map(text).collect();
            PdfOptions::from_names(names.iter().map(String::as_str))
        });
        let activities = optional_array(row, "activity_ids")?.unwrap_or_default();
        let azv = Some(field(row, "azv")).filter(|value| !value.is_null());
        Ok(Engagement {
            id: number(row, "id"),
            zone: zone_of(&user)?,
            user,
            project: Project::from_entity(&self.existing(PROJECT, project)?, project)?,
            role: string(row, "role"),
            terms: PayTerms {
                kind: case(row, "pay_kind", PayKind::of)?,
                gage_cents: number(row, "gage_cents"),
                catering_deduction_cents: number(row, "catering_deduction_cents"),
            },
            has_default_catering: field(row, "catering_default").is_truthy(),
            valid_from: string(row, "valid_from"),
            valid_to: text(field(row, "valid_to")),
            ruleset_name: string(row, "ruleset_name"),
            rules: array(row, "rules")?,
            azv: azv.map(Value::is_truthy),
            pdf_options: pdf_options.unwrap_or_default(),
            activity_ids: activities.values().map(to_int).collect(),
        })
    }

    fn engagements(self, rest: &str, values: &PhpArray) -> Result<Vec<Engagement>, Thrown> {
        let sql = format!("SELECT e.* FROM kimai2_ext_drehzettel_engagement e {rest}");
        let rows = self.0.rows(&sql, values)?;
        rows.iter().map(|row| self.engagement_of(row)).collect()
    }

    pub(crate) fn engagement(self, id: i64) -> Result<Option<Engagement>, Thrown> {
        Ok(self.engagements("WHERE e.id = ?", &php_array![id])?.pop())
    }

    /// `findForUserProject($user, $project)`.
    pub(crate) fn engagements_in(self, user: i64, project: i64) -> Result<Vec<Engagement>, Thrown> {
        let rest = "WHERE e.user_id = ? AND e.project_id = ? ORDER BY e.valid_from, e.id";
        self.engagements(rest, &php_array![user, project])
    }

    /// `findActive($user, $project, $date)`.
    pub(crate) fn active(
        self,
        user: i64,
        project: i64,
        day: &str,
    ) -> Result<Option<Engagement>, Thrown> {
        let rest = "WHERE e.user_id = ? AND e.project_id = ? AND e.valid_from <= ? \
                    AND (e.valid_to IS NULL OR e.valid_to >= ?) LIMIT 1";
        let values = php_array![user, project, day, day];
        Ok(self.engagements(rest, &values)?.pop())
    }

    /// `findActiveForUser($user, $date)`.
    pub(crate) fn active_of(self, user: i64, day: &str) -> Result<Vec<Engagement>, Thrown> {
        let rest = "JOIN kimai2_projects p ON p.id = e.project_id WHERE e.user_id = ? \
                    AND e.valid_from <= ? AND (e.valid_to IS NULL OR e.valid_to >= ?) \
                    ORDER BY p.name";
        self.engagements(rest, &php_array![user, day, day])
    }

    /// `findForUser($user)`.
    pub(crate) fn engagements_of(self, user: i64) -> Result<Vec<Engagement>, Thrown> {
        let rest = "WHERE e.user_id = ? ORDER BY e.valid_from DESC";
        self.engagements(rest, &php_array![user])
    }

    /// `countForUser($user) > 0`.
    pub(crate) fn has_engagement(self, user: i64) -> Result<bool, Thrown> {
        let sql = "SELECT 1 FROM kimai2_ext_drehzettel_engagement WHERE user_id = ? LIMIT 1";
        Ok(!self.0.rows(sql, &php_array![user])?.is_empty())
    }

    /// `findAllSorted()`.
    pub(crate) fn all_engagements(self) -> Result<Vec<Engagement>, Thrown> {
        self.engagements("ORDER BY e.valid_from DESC", &PhpArray::new())
    }

    /// Stores an engagement. A new one gets its id.
    pub(crate) fn save_engagement(self, engagement: &mut Engagement) -> Result<(), Thrown> {
        let activities = engagement.activity_ids.iter().copied().map(Value::from);
        let activities = (!engagement.activity_ids.is_empty())
            .then(|| json::encode(&PhpArray::list(activities).into()));
        let values = php_array![
            engagement.user.id(),
            engagement.project.id,
            engagement.role.as_str(),
            engagement.terms.kind.name(),
            engagement.terms.gage_cents,
            engagement.terms.catering_deduction_cents,
            i64::from(engagement.has_default_catering),
            engagement.valid_from.as_str(),
            or_null(engagement.valid_to.as_deref()),
            engagement.ruleset_name.as_str(),
            json::encode(&engagement.rules.clone().into()),
            or_null(engagement.azv.map(i64::from)),
            or_null(activities),
        ];
        if engagement.id > 0 {
            let sql = "UPDATE kimai2_ext_drehzettel_engagement SET user_id = ?, project_id = ?, \
                       role = ?, pay_kind = ?, gage_cents = ?, catering_deduction_cents = ?, \
                       catering_default = ?, valid_from = ?, valid_to = ?, ruleset_name = ?, \
                       rules = ?, azv = ?, activity_ids = ? WHERE id = ?";
            return self
                .0
                .execute(sql, &followed(&values, engagement.id))
                .map(drop);
        }
        let sql = "INSERT INTO kimai2_ext_drehzettel_engagement (user_id, project_id, role, \
                   pay_kind, gage_cents, catering_deduction_cents, catering_default, valid_from, \
                   valid_to, ruleset_name, rules, azv, activity_ids) \
                   VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)";
        self.0.execute(sql, &values)?;
        engagement.id = self.last_id()?;
        Ok(())
    }

    /// Deletes an engagement. The database deletes what belongs to it.
    pub(crate) fn delete_engagement(self, id: i64) -> Result<(), Thrown> {
        let sql = "DELETE FROM kimai2_ext_drehzettel_engagement WHERE id = ?";
        self.0.execute(sql, &php_array![id]).map(drop)
    }

    /// `findOne($engagement, $date)`.
    pub(crate) fn film_day(self, engagement: i64, day: &str) -> Result<Option<FilmDay>, Thrown> {
        let sql =
            "SELECT * FROM kimai2_ext_drehzettel_day WHERE engagement_id = ? AND day_date = ?";
        let rows = self.0.rows(sql, &php_array![engagement, day])?;
        rows.first().map(film_day).transpose()
    }

    /// `findRange($engagement, $from, $to)`, by their days.
    pub(crate) fn film_days(
        self,
        engagement: i64,
        from: &str,
        to: &str,
    ) -> Result<BTreeMap<String, FilmDay>, Thrown> {
        let sql = "SELECT * FROM kimai2_ext_drehzettel_day WHERE engagement_id = ? \
                   AND day_date >= ? AND day_date < ?";
        let rows = self.0.rows(sql, &php_array![engagement, from, to])?;
        let days = rows.iter();
        days.map(|row| Ok((string(row, "day_date"), film_day(row)?)))
            .collect()
    }

    /// Stores what a user told about a day.
    pub(crate) fn save_film_day(
        self,
        engagement: i64,
        day: &str,
        fields: &DayFields,
    ) -> Result<(), Thrown> {
        let values = php_array![
            or_null(fields.break_minutes),
            catering_name(fields.has_catering),
            or_null(fields.category.map(DayCategory::name)),
            fields.kind.name(),
            or_null(fields.production_day),
            fields.extra_pay_cents,
            or_null(fields.shooting_day),
        ];
        if let Some(stored) = self.film_day(engagement, day)? {
            let sql = "UPDATE kimai2_ext_drehzettel_day SET break_minutes = ?, catering = ?, \
                       category = ?, day_type = ?, production_day = ?, extra_pay_cents = ?, \
                       shooting_day_number = ? WHERE id = ?";
            return self.0.execute(sql, &followed(&values, stored.id)).map(drop);
        }
        let sql = "INSERT INTO kimai2_ext_drehzettel_day (break_minutes, catering, category, \
                   day_type, production_day, extra_pay_cents, shooting_day_number, \
                   engagement_id, day_date) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)";
        let place = [Value::from(engagement), day.into()];
        let values = PhpArray::list(values.values().cloned().chain(place));
        self.0.execute(sql, &values).map(drop)
    }

    pub(crate) fn delete_film_day(self, id: i64) -> Result<(), Thrown> {
        let sql = "DELETE FROM kimai2_ext_drehzettel_day WHERE id = ?";
        self.0.execute(sql, &php_array![id]).map(drop)
    }

    /// `findRange($engagement, $from, $to)` of `AzvDayRepository`: the days.
    pub(crate) fn free_days(
        self,
        engagement: i64,
        from: &str,
        to: &str,
    ) -> Result<Vec<String>, Thrown> {
        let sql = "SELECT date FROM kimai2_ext_drehzettel_azv_day WHERE engagement_id = ? \
                   AND date >= ? AND date < ? ORDER BY date";
        let rows = self.0.rows(sql, &php_array![engagement, from, to])?;
        Ok(rows.iter().map(|row| string(row, "date")).collect())
    }

    /// Stores a free day, if it is not stored.
    pub(crate) fn save_free_day(self, engagement: i64, day: &str) -> Result<(), Thrown> {
        let sql = "INSERT IGNORE INTO kimai2_ext_drehzettel_azv_day (engagement_id, date) \
                   VALUES (?, ?)";
        self.0.execute(sql, &php_array![engagement, day]).map(drop)
    }

    pub(crate) fn delete_free_day(self, engagement: i64, day: &str) -> Result<(), Thrown> {
        let sql = "DELETE FROM kimai2_ext_drehzettel_azv_day WHERE engagement_id = ? AND date = ?";
        self.0.execute(sql, &php_array![engagement, day]).map(drop)
    }

    /// The records that begin in a period.
    pub(crate) fn entries(
        self,
        engagement: &Engagement,
        from: &DateTimeImmutable,
        to: &DateTimeImmutable,
        entries: Entries,
    ) -> Result<Vec<Entry>, Thrown> {
        let closed = match entries {
            Entries::Closed => "AND t.end_time IS NOT NULL",
            Entries::All => "",
        };
        let sql = format!(
            "SELECT t.id, t.activity_id, t.start_time, t.end_time, t.timezone, t.description, \
             m.value FROM kimai2_timesheet t LEFT JOIN kimai2_timesheet_meta m \
             ON m.timesheet_id = t.id AND m.name = ? WHERE t.user = ? AND t.project_id = ? \
             AND t.start_time >= ? AND t.start_time < ? {closed} ORDER BY t.start_time, t.id"
        );
        let (user, project) = (engagement.user.id(), engagement.project.id);
        let values = php_array![FIELD, user, project, in_utc(from)?, in_utc(to)?];
        let rows = self.0.rows(&sql, &values)?;
        let entry = |row: &PhpArray| {
            Ok(Entry {
                id: number(row, "id"),
                activity: optional(row, "activity_id"),
                begin: time(row, "start_time")?
                    .ok_or_else(|| domain_error("A record has no begin."))?,
                end: time(row, "end_time")?,
                description: string(row, "description"),
                is_left_out: text(field(row, "value")).as_deref() == Some(OFF),
            })
        };
        rows.iter().map(entry).collect()
    }

    /// `findAllSorted()` of `FilmRulesetRepository`.
    pub(crate) fn rulesets(self) -> Result<Vec<CustomRules>, Thrown> {
        let sql = "SELECT * FROM kimai2_ext_drehzettel_ruleset ORDER BY name";
        let rows = self.0.rows(sql, &PhpArray::new())?;
        rows.iter().map(custom_rules).collect()
    }

    fn rules_by(self, sql: &str, value: Value) -> Result<Option<CustomRules>, Thrown> {
        let rows = self.0.rows(sql, &php_array![value])?;
        rows.first().map(custom_rules).transpose()
    }

    pub(crate) fn rules(self, id: i64) -> Result<Option<CustomRules>, Thrown> {
        let sql = "SELECT * FROM kimai2_ext_drehzettel_ruleset WHERE id = ?";
        self.rules_by(sql, id.into())
    }

    /// `findByName($name)`.
    pub(crate) fn rules_named(self, name: &str) -> Result<Option<CustomRules>, Thrown> {
        let sql = "SELECT * FROM kimai2_ext_drehzettel_ruleset WHERE name = ?";
        self.rules_by(sql, name.into())
    }

    /// Stores rules. New ones get their id.
    pub(crate) fn save_rules(self, rules: &mut CustomRules) -> Result<(), Thrown> {
        let values = php_array![
            rules.name.as_str(),
            json::encode(&rules.rules.clone().into())
        ];
        if rules.id > 0 {
            let sql = "UPDATE kimai2_ext_drehzettel_ruleset SET name = ?, rules = ? WHERE id = ?";
            return self.0.execute(sql, &followed(&values, rules.id)).map(drop);
        }
        let sql = "INSERT INTO kimai2_ext_drehzettel_ruleset (name, rules) VALUES (?, ?)";
        self.0.execute(sql, &values)?;
        rules.id = self.last_id()?;
        Ok(())
    }

    pub(crate) fn delete_rules(self, id: i64) -> Result<(), Thrown> {
        let sql = "DELETE FROM kimai2_ext_drehzettel_ruleset WHERE id = ?";
        self.0.execute(sql, &php_array![id]).map(drop)
    }

    /// `settingsFor($engagement)`: the stored settings, or new ones.
    pub(crate) fn mail_settings(self, engagement: i64) -> Result<MailSettings, Thrown> {
        let sql = "SELECT * FROM kimai2_ext_drehzettel_mail_recipient WHERE engagement_id = ?";
        let rows = self.0.rows(sql, &php_array![engagement])?;
        Ok(rows.first().map_or_else(
            || MailSettings {
                engagement,
                ..MailSettings::default()
            },
            mail_settings,
        ))
    }

    /// `findScheduled()`.
    pub(crate) fn scheduled_mails(self) -> Result<Vec<MailSettings>, Thrown> {
        let sql = "SELECT * FROM kimai2_ext_drehzettel_mail_recipient \
                   WHERE rhythm != ? AND email != '' ORDER BY id";
        let rows = self.0.rows(sql, &php_array![MailRhythm::Off.name()])?;
        Ok(rows.iter().map(mail_settings).collect())
    }

    pub(crate) fn save_mail_settings(self, settings: &MailSettings) -> Result<(), Thrown> {
        let template = settings.template.as_ref();
        let values = php_array![
            settings.email.as_str(),
            or_null(template.map(|template| template.subject.as_str())),
            or_null(template.map(|template| template.body.as_str())),
            settings.schedule.rhythm.name(),
            settings.schedule.weekday,
            settings.schedule.hour,
            or_null(settings.last_slot.as_deref()),
        ];
        if settings.id > 0 {
            let sql = "UPDATE kimai2_ext_drehzettel_mail_recipient SET email = ?, subject = ?, \
                       body = ?, rhythm = ?, weekday = ?, hour = ?, last_slot = ? WHERE id = ?";
            return self
                .0
                .execute(sql, &followed(&values, settings.id))
                .map(drop);
        }
        let sql = "INSERT INTO kimai2_ext_drehzettel_mail_recipient (email, subject, body, \
                   rhythm, weekday, hour, last_slot, engagement_id) \
                   VALUES (?, ?, ?, ?, ?, ?, ?, ?)";
        let values = followed(&values, settings.engagement);
        self.0.execute(sql, &values).map(drop)
    }

    /// `claim($recipient, $slot)`: no other process handles this mail. It is
    /// false if another process has it already.
    pub(crate) fn claim(self, settings: &MailSettings, slot: &str) -> Result<bool, Thrown> {
        let sql = "UPDATE kimai2_ext_drehzettel_mail_recipient SET last_slot = ? \
                   WHERE id = ? AND (last_slot IS NULL OR last_slot = ?) \
                   AND NOT last_slot <=> ?";
        let previous = or_null(settings.last_slot.as_deref());
        let changed = self
            .0
            .execute(sql, &php_array![slot, settings.id, previous, slot])?;
        Ok(changed == 1)
    }

    /// `release($recipient, $previous)`.
    pub(crate) fn release(self, settings: &MailSettings) -> Result<(), Thrown> {
        let sql = "UPDATE kimai2_ext_drehzettel_mail_recipient SET last_slot = ? WHERE id = ?";
        let previous = or_null(settings.last_slot.as_deref());
        self.0
            .execute(sql, &php_array![previous, settings.id])
            .map(drop)
    }

    /// `findForSlot($engagement, $slot)`.
    pub(crate) fn mail_for(
        self,
        engagement: i64,
        slot: &str,
    ) -> Result<Option<LoggedMail>, Thrown> {
        let sql = "SELECT * FROM kimai2_ext_drehzettel_mail_log WHERE engagement_id = ? \
                   AND slot = ? LIMIT 1";
        let rows = self.0.rows(sql, &php_array![engagement, slot])?;
        rows.first().map(logged_mail).transpose()
    }

    /// `findLatest($engagement, $limit)`.
    pub(crate) fn latest_mails(
        self,
        engagement: i64,
        limit: usize,
    ) -> Result<Vec<LoggedMail>, Thrown> {
        let sql = format!(
            "SELECT * FROM kimai2_ext_drehzettel_mail_log WHERE engagement_id = ? \
             ORDER BY attempted_at DESC, id DESC LIMIT {limit}"
        );
        let rows = self.0.rows(&sql, &php_array![engagement])?;
        rows.iter().map(logged_mail).collect()
    }

    pub(crate) fn save_mail(self, mail: &LoggedMail) -> Result<(), Thrown> {
        let values = php_array![
            mail.engagement,
            mail.attempted_at.as_str(),
            or_null(mail.slot.as_deref()),
            mail.trigger.name(),
            mail.status.name(),
            mail.recipient.as_str(),
            mail.from.as_str(),
            mail.to.as_str(),
            mail.attempts,
            or_null(mail.error.as_deref()),
        ];
        if mail.id > 0 {
            let sql = "UPDATE kimai2_ext_drehzettel_mail_log SET engagement_id = ?, \
                       attempted_at = ?, slot = ?, mail_trigger = ?, status = ?, recipient = ?, \
                       period_from = ?, period_to = ?, attempts = ?, error = ? WHERE id = ?";
            return self.0.execute(sql, &followed(&values, mail.id)).map(drop);
        }
        let sql = "INSERT INTO kimai2_ext_drehzettel_mail_log (engagement_id, attempted_at, slot, \
                   mail_trigger, status, recipient, period_from, period_to, attempts, error) \
                   VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?)";
        self.0.execute(sql, &values).map(drop)
    }

    /// `findForUser($user)` of `SignatureRepository`.
    pub(crate) fn signature(self, user: i64) -> Result<Option<Signature>, Thrown> {
        let sql = "SELECT mime, data FROM kimai2_ext_drehzettel_signature WHERE user_id = ?";
        let rows = self.0.rows(sql, &php_array![user])?;
        Ok(rows.first().map(|row| Signature {
            mime: string(row, "mime"),
            data: string(row, "data"),
        }))
    }

    pub(crate) fn save_signature(self, user: i64, signature: &Signature) -> Result<(), Thrown> {
        let sql = "INSERT INTO kimai2_ext_drehzettel_signature (user_id, mime, data) \
                   VALUES (?, ?, ?) ON DUPLICATE KEY UPDATE mime = VALUES(mime), \
                   data = VALUES(data)";
        let values = php_array![user, signature.mime.as_str(), signature.data.as_str()];
        self.0.execute(sql, &values).map(drop)
    }

    pub(crate) fn delete_signature(self, user: i64) -> Result<(), Thrown> {
        let sql = "DELETE FROM kimai2_ext_drehzettel_signature WHERE user_id = ?";
        self.0.execute(sql, &php_array![user]).map(drop)
    }

    /// `executed()` of `MigrationRepository`: the versions, or none if the
    /// plugin was never installed.
    pub(crate) fn migrations(self) -> Result<Vec<String>, Thrown> {
        let table = "bundle_migration_drehzettel";
        let sql = "SELECT 1 FROM information_schema.tables WHERE table_schema = DATABASE() \
                   AND table_name = ?";
        let known = self.0.rows(sql, &php_array![table])?;
        if known.is_empty() {
            return Ok(Vec::new());
        }
        let sql = format!("SELECT version FROM {table}");
        let rows = self.0.rows(&sql, &PhpArray::new())?;
        Ok(rows.iter().map(|row| string(row, "version")).collect())
    }
}
