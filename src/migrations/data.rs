//! The migrations that change rows by what the tables have.
//!
//! Each function reads the rows and gives the statements. All other
//! statements are in the files of the directory `migrations/`.

use php2rs_compatibility_tools::date::DateTimeZone;
use php2rs_compatibility_tools::date::object::thrown;
use php2rs_compatibility_tools::value::constants::Registry;
use php2rs_compatibility_tools::value::json::{self, Encoded, decode_assoc};
use php2rs_compatibility_tools::value::serialize::{Classes, Unserializer};
use php2rs_compatibility_tools::value::{Key, PhpArray, Thrown, Value};
use php2rs_doctrine_dbal::Connection;

use super::{Changes, Statement};
use crate::date_time_factory::utc_date;
use crate::doctrine::{exception, rows};

/// `TRANSLATED_LOCALES` of `Version20260917080000`: the languages at that
/// version.
const TRANSLATED_LOCALES: [&str; 42] = [
    "ar",
    "bg",
    "ca",
    "cs",
    "da",
    "de",
    "de_CH",
    "el",
    "en",
    "eo",
    "es",
    "eu",
    "fa",
    "fi",
    "fo",
    "fr",
    "he",
    "hr",
    "hu",
    "id",
    "it",
    "ja",
    "ko",
    "nb_NO",
    "nl",
    "pa",
    "pl",
    "pt",
    "pt_BR",
    "ro",
    "ru",
    "sk",
    "sl",
    "sr",
    "sv",
    "ta",
    "tr",
    "uk",
    "vi",
    "zh_CN",
    "zh_Hant",
    "zh_Hant_TW",
];

/// How deep PHP reads and writes JSON.
const JSON_DEPTH: usize = 512;

/// A column of a row.
fn column(row: &PhpArray, name: &str) -> Value {
    row.get(&Key::from(name)).cloned().unwrap_or_default()
}

/// A column of a row, as text. `NULL` is an empty text.
fn text(row: &PhpArray, name: &str) -> String {
    let text = column(row, name).to_php_string().unwrap_or_default();
    text.to_string_lossy().into_owned()
}

/// The rows of a query without parameters.
fn read(connection: &Connection, sql: &str) -> Result<Vec<PhpArray>, Thrown> {
    rows(connection, sql, &PhpArray::new())
}

/// `Version20200205115244`: the rates of the activities, projects and
/// customers get tables of their own.
pub fn move_rates(connection: &Connection) -> Result<Changes, Thrown> {
    let mut changes = Changes::default();
    for (table, owner) in [
        ("kimai2_activities", "activity_id"),
        ("kimai2_projects", "project_id"),
        ("kimai2_customers", "customer_id"),
    ] {
        let sql = format!(
            "SELECT id, fixed_rate, hourly_rate FROM {table} \
             WHERE fixed_rate IS NOT NULL OR hourly_rate IS NOT NULL"
        );
        for row in read(connection, &sql)? {
            let fixed_rate = column(&row, "fixed_rate");
            let is_fixed = !matches!(fixed_rate, Value::Null);
            let rate = if is_fixed {
                fixed_rate
            } else {
                column(&row, "hourly_rate")
            };
            changes.before.push(Statement::new(
                format!(
                    "INSERT INTO {table}_rates (user_id, {owner}, rate, fixed) \
                     VALUES (NULL, ?, ?, ?)"
                ),
                [column(&row, "id"), rate, Value::from(i64::from(is_fixed))],
            ));
        }
    }
    Ok(changes)
}

/// `Version20210802152814`: the day of a record, in its own time zone.
pub fn set_dates(connection: &Connection) -> Result<Changes, Thrown> {
    let mut changes = Changes::default();
    let sql = "SELECT id, start_time, timezone FROM kimai2_timesheet WHERE date_tz IS NULL";
    for row in read(connection, sql)? {
        let zone = DateTimeZone::new(&text(&row, "timezone")).map_err(|error| thrown(&error))?;
        let start = utc_date(&text(&row, "start_time"))?;
        let day = start.set_timezone(&zone).format("Y-m-d");
        changes.before.push(Statement::new(
            "UPDATE kimai2_timesheet SET date_tz = ? WHERE id = ?",
            [Value::from(day), column(&row, "id")],
        ));
    }
    Ok(changes)
}

/// `Version20210802174319`: a team can have more than one team lead.
pub fn mark_teamleads(connection: &Connection) -> Result<Changes, Thrown> {
    let teams = read(connection, "SELECT id, teamlead_id FROM kimai2_teams")?;
    let statement = |row: &PhpArray| {
        Statement::new(
            "UPDATE kimai2_users_teams SET teamlead = 1 WHERE user_id = ? AND team_id = ?",
            [column(row, "teamlead_id"), column(row, "id")],
        )
    };
    Ok(Changes {
        before: teams.iter().map(statement).collect(),
        ..Changes::default()
    })
}

/// `Version20240920105524`: a user with working hours works by the day.
pub fn add_contract_types(connection: &Connection) -> Result<Changes, Thrown> {
    let users = read(
        connection,
        "SELECT DISTINCT user_id FROM kimai2_user_preferences AS kp \
         WHERE kp.value > 0 AND kp.name IN ('work_monday', 'work_tuesday', 'work_wednesday', \
         'work_thursday', 'work_friday', 'work_saturday', 'work_sunday') \
         AND NOT EXISTS (SELECT 1 FROM kimai2_user_preferences AS kp2 \
         WHERE kp2.user_id = kp.user_id AND kp2.name = 'work_contract_type')",
    )?;
    let statement = |row: &PhpArray| {
        Statement::new(
            "INSERT INTO kimai2_user_preferences (`user_id`, `name`, `value`) \
             VALUES (?, 'work_contract_type', 'day')",
            [column(row, "user_id")],
        )
    };
    Ok(Changes {
        before: users.iter().map(statement).collect(),
        ..Changes::default()
    })
}

/// `Version20260802183206`: the customers get the language of new users.
pub fn set_customer_language(connection: &Connection) -> Result<Changes, Thrown> {
    let configured = read(
        connection,
        "SELECT `value` FROM kimai2_configuration WHERE `name` = 'defaults.user.language'",
    )?;
    let language = configured
        .first()
        .map(|row| text(row, "value"))
        .filter(|language| !["", "0"].contains(&language.as_str()))
        .unwrap_or_else(|| "en".to_owned());
    let mut changes = Changes::default();
    if language != "en" {
        changes.after.push(Statement::new(
            "UPDATE kimai2_customers SET `language` = ?",
            [Value::from(language.as_str())],
        ));
    }
    changes.after.push(Statement::new(
        "DELETE FROM kimai2_configuration WHERE `name` = 'defaults.customer.language'",
        [],
    ));
    changes.after.push(Statement::new(
        "INSERT INTO kimai2_configuration (`name`, `value`) \
         VALUES ('defaults.customer.language', ?)",
        [Value::from(language)],
    ));
    Ok(changes)
}

/// `getNearestTranslationLocale($locale)`.
pub fn nearest_translation(locale: &str) -> &str {
    let language = locale.split('_').next().unwrap_or_default();
    if language.len() == 2 && TRANSLATED_LOCALES.contains(&language) {
        language
    } else {
        "en"
    }
}

/// `Version20260917080000`: a user has only a language with a translation.
pub fn replace_languages(connection: &Connection) -> Result<Changes, Thrown> {
    let mut changes = Changes::default();
    let sql = "SELECT DISTINCT `value` FROM kimai2_user_preferences \
               WHERE `name` = 'language' AND `value` IS NOT NULL";
    for row in read(connection, sql)? {
        let language = text(&row, "value");
        if TRANSLATED_LOCALES.contains(&language.as_str()) {
            continue;
        }
        changes.before.push(Statement::new(
            "UPDATE kimai2_user_preferences SET `value` = ? \
             WHERE `name` = 'language' AND `value` = ?",
            [
                Value::from(nearest_translation(&language)),
                Value::from(language.as_str()),
            ],
        ));
    }
    Ok(changes)
}

/// `convertToJson($roles)`: the JSON for the roles that PHP wrote with
/// `serialize()`, or nothing for a text that is not a list of names.
///
/// # Errors
///
/// A name is not UTF-8.
pub fn roles_to_json(roles: &[u8]) -> Result<Option<String>, Thrown> {
    // A run that stopped can leave some users with JSON.
    let stored = match decode_assoc(roles, JSON_DEPTH, false) {
        Ok(Value::Array(roles)) => Some(Value::Array(roles)),
        _ => Unserializer::new(&Classes::default(), &Registry::default()).unserialize(roles)?,
    };
    let Some(Value::Array(stored)) = stored else {
        return Ok(None);
    };
    let mut names: Vec<Value> = Vec::new();
    for role in stored.values() {
        if !matches!(role, Value::String(_)) {
            return Ok(None);
        }
        if !names.contains(role) {
            names.push(role.clone());
        }
    }
    let names = Value::Array(PhpArray::list(names));
    match json::encode(&names, 0, JSON_DEPTH) {
        Ok(Encoded {
            json: Some(json),
            error: None,
        }) => Ok(Some(json)),
        _ => Err(exception("the name of a role is not UTF-8")),
    }
}

/// `Version20261025120000`: the roles of the users become JSON.
pub fn convert_roles(connection: &Connection) -> Result<Changes, Thrown> {
    let mut changes = Changes::default();
    for row in read(connection, "SELECT `id`, `roles` FROM kimai2_users")? {
        let roles = column(&row, "roles").to_php_string().unwrap_or_default();
        let json = roles_to_json(&roles)?.unwrap_or_else(|| {
            let id = text(&row, "id");
            changes
                .warnings
                .push(format!("Removed invalid roles from user with ID {id}"));
            "[]".to_owned()
        });
        changes.before.push(Statement::new(
            "UPDATE kimai2_users SET `roles` = ? WHERE `id` = ?",
            [Value::from(json), column(&row, "id")],
        ));
    }
    Ok(changes)
}
