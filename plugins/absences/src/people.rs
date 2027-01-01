//! `Service/TeamScope.php` and `Service/ContractHours.php`: the users, and the
//! hours that they work on a day.

use kimai_rs::doctrine::RequestDatabase;
use kimai_rs::doctrine::entity::{id, items, read, related};
use kimai_rs::doctrine::mapping::USER;
use kimai_rs::user::{User, display_name_of, preference_of, teams_of, timezone_of};
use php2rs_compatibility_tools::date::object::thrown;
use php2rs_compatibility_tools::date::{DateTimeImmutable, DateTimeZone};
use php2rs_compatibility_tools::value::numeric::round;
use php2rs_compatibility_tools::value::ops::{to_float, to_int};
use php2rs_compatibility_tools::value::{Object, PhpArray, Thrown, Value};
use php2rs_doctrine_orm::run_now::run_now;

/// The hours of each day, from Monday to Sunday.
const DAY_PREFERENCES: [&str; 7] = [
    "work_monday",
    "work_tuesday",
    "work_wednesday",
    "work_thursday",
    "work_friday",
    "work_saturday",
    "work_sunday",
];
/// The preference of Kimai for the days of vacation in a year.
pub(crate) const VACATION_DAYS: &str = "holidays";
const HOUR: f64 = 3600.0;

/// A user with the times of the contract.
#[derive(Clone)]
pub(crate) struct Person {
    pub(crate) id: i64,
    pub(crate) entity: Object,
    pub(crate) name: String,
    /// The seconds of each day, from Monday to Sunday.
    seconds: [i64; 7],
    /// `vacationDays($user)`: nothing when an administrator did not set them.
    /// A new user has 0.
    pub(crate) vacation: Option<f64>,
}

impl Person {
    pub(crate) fn new(entity: Object) -> Result<Self, Thrown> {
        let mut seconds = [0; 7];
        for (day, name) in seconds.iter_mut().zip(DAY_PREFERENCES) {
            *day = preference_of(&entity, name)?.map_or(0, |value| to_int(&value.into()));
        }
        let vacation = preference_of(&entity, VACATION_DAYS)?;
        let vacation = vacation.map(|days| to_float(&days.into()));
        Ok(Self {
            id: id(&entity)?,
            name: display_name_of(&entity)?,
            seconds,
            vacation: vacation.filter(|days| *days > 0.0),
            entity,
        })
    }

    /// The user with this id, who exists.
    pub(crate) fn find(database: &RequestDatabase, id: i64) -> Result<Self, Thrown> {
        let entity = run_now(database.manager()?.find(USER, id.into()))?;
        let missing = || Thrown::new("LogicException", "The user does not exist.", 0);
        Self::new(entity.ok_or_else(missing)?)
    }

    pub(crate) fn timezone(&self) -> Result<DateTimeZone, Thrown> {
        DateTimeZone::new(&timezone_of(&self.entity)?).map_err(|error| thrown(&error))
    }

    /// `ContractHours::secondsFor($user, $day)`.
    pub(crate) fn seconds_on(&self, day: &DateTimeImmutable) -> i64 {
        let weekday = day.format("N").parse::<usize>().unwrap_or(1);
        self.seconds.get(weekday - 1).copied().unwrap_or_default()
    }

    /// `ContractHours::hoursFor($user, $day)`.
    #[expect(
        clippy::cast_precision_loss,
        reason = "PHP also divides the seconds as a float"
    )]
    pub(crate) fn hours_on(&self, day: &DateTimeImmutable) -> f64 {
        round(self.seconds_on(day) as f64 / HOUR, 2)
    }
}

/// Some users by their names.
pub(crate) struct People(Vec<Person>);

impl People {
    fn new(entities: Vec<Object>) -> Result<Self, Thrown> {
        let mut people = Vec::<Person>::new();
        for entity in entities {
            let person = Person::new(entity)?;
            if !people.iter().any(|known| known.id == person.id) {
                people.push(person);
            }
        }
        people.sort_by_key(|person| person.name.to_ascii_lowercase());
        Ok(Self(people))
    }

    /// `everyone()`: the users who can sign in. System accounts do not work.
    pub(crate) fn everyone(database: &RequestDatabase) -> Result<Self, Thrown> {
        let mut users = run_now(database.manager()?.get_repository(USER)?.find_all())?;
        let mut error = None;
        users.retain(|user| {
            let is_shown = || {
                let is_enabled = read(user, "enabled")?.is_truthy();
                Ok(is_enabled && !read(user, "systemAccount")?.is_truthy())
            };
            is_shown().unwrap_or_else(|thrown| {
                error = Some(thrown);
                false
            })
        });
        error.map_or_else(|| Self::new(users), Err)
    }

    /// `people($viewer)`: the members of the teams that the user leads. An
    /// administrator gets all users.
    pub(crate) fn of(database: &RequestDatabase, viewer: &User) -> Result<Self, Thrown> {
        if viewer.is_admin() || viewer.is_super_admin() {
            return Self::everyone(database);
        }
        let Some(user) = run_now(database.manager()?.find(USER, viewer.id().into()))? else {
            return Ok(Self(Vec::new()));
        };
        let mut members = Vec::new();
        for team in teams_of(&user)? {
            let mut of_team = Vec::new();
            let mut is_led = false;
            for member in items(&team, "members")? {
                let Some(person) = related(&member, "user")? else {
                    continue;
                };
                if id(&person)? == viewer.id() {
                    is_led = read(&member, "teamlead")?.is_truthy();
                }
                if read(&person, "enabled")?.is_truthy() {
                    of_team.push(person);
                }
            }
            if is_led {
                members.extend(of_team);
            }
        }
        Self::new(members)
    }

    pub(crate) fn iter(&self) -> impl Iterator<Item = &Person> {
        self.0.iter()
    }

    pub(crate) fn first(&self) -> Option<&Person> {
        self.0.first()
    }

    pub(crate) fn get(&self, id: i64) -> Option<&Person> {
        self.iter().find(|person| person.id == id)
    }

    pub(crate) fn ids(&self) -> Vec<i64> {
        self.iter().map(|person| person.id).collect()
    }

    /// The entities by their ids.
    pub(crate) fn value(&self) -> PhpArray {
        let entity = |person: &Person| (person.id, Value::Object(person.entity.clone()));
        self.iter().map(entity).collect()
    }
}
