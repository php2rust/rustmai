//! `Service/ContractsService.php`: the hours that the contracts of the users
//! have for each day of a week.

use kimai_rs::doctrine::RequestDatabase;
use kimai_rs::doctrine::entity::{read, text};
use kimai_rs::doctrine::mapping::USER;
use kimai_rs::user::{User, display_name_of};
use php2rs_compatibility_tools::value::ops::{compare, to_int};
use php2rs_compatibility_tools::value::{Object, PhpArray, Thrown, Value, php_array};
use php2rs_doctrine_orm::run_now::run_now;

use crate::text::duration;

/// The names of the settings, from Monday to Sunday.
const DAYS: [&str; 7] = [
    "work_monday",
    "work_tuesday",
    "work_wednesday",
    "work_thursday",
    "work_friday",
    "work_saturday",
    "work_sunday",
];
const NO_CONTRACT: &str = "none";

/// The contract of a user.
pub(crate) struct Contract {
    user: Object,
    pub(crate) name: String,
    pub(crate) email: Option<String>,
    /// The seconds of each day.
    pub(crate) days: [i64; 7],
    /// The seconds of a week.
    pub(crate) week: i64,
    /// The name of a text, or a kind that the plugin does not know.
    pub(crate) kind: String,
    pub(crate) warning: Option<&'static str>,
}

impl Contract {
    fn read(entity: Object, user: &User) -> Result<Self, Thrown> {
        let seconds = |name: &str| {
            let value = user.preference(name);
            value.map_or(0, |value| to_int(&value.into()))
        };
        let days = DAYS.map(seconds);
        let week = days.iter().sum();
        let mode = user.contract_mode();
        let kind = match mode {
            "day" => "management_reports.contracts.type.day",
            "week" => "management_reports.contracts.type.week",
            NO_CONTRACT => "management_reports.contracts.type.none",
            other => other,
        };
        let warning = if week == 0 {
            Some("management_reports.contracts.warning.no_hours")
        } else if mode == NO_CONTRACT {
            // Without a kind of contract, the program expects no hours.
            Some("management_reports.contracts.warning.no_contract_type")
        } else {
            None
        };
        Ok(Self {
            name: display_name_of(&entity)?,
            email: text(&read(&entity, "email")?),
            user: entity,
            days,
            week,
            kind: kind.to_owned(),
            warning,
        })
    }

    /// The row as the template reads it.
    pub(crate) fn value(&self) -> PhpArray {
        php_array![
            "user" => Value::Object(self.user.clone()),
            "days" => PhpArray::list(self.days.map(|day| duration(day).into())),
            "weekly" => duration(self.week),
            "contractType" => self.kind.as_str(),
            "warning" => self.warning.map_or(Value::Null, Value::from),
        ]
    }
}

/// `getRows()`: the users who have working hours, the longest week first.
pub(crate) fn contracts(database: &RequestDatabase) -> Result<Vec<Contract>, Thrown> {
    let mut contracts = Vec::new();
    for entity in run_now(database.manager()?.get_repository(USER)?.find_all())? {
        let user = User::from_entity(&entity)?;
        let has_hours = user.is_enabled()
            && !user.is_system_account()
            && !user.is_admin()
            && !user.is_super_admin();
        if has_hours {
            contracts.push(Contract::read(entity, &user)?);
        }
    }
    let name = |contract: &Contract| Value::from(contract.name.to_ascii_lowercase());
    contracts.sort_by(|a, b| b.week.cmp(&a.week).then(compare(&name(a), &name(b))));
    Ok(contracts)
}
