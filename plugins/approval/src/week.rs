//! The lists of weeks in `Repository/ApprovalRepository.php`.

use std::collections::HashSet;

use kimai_rs::date_time_factory::modify;
use kimai_rs::doctrine::RequestDatabase;
use kimai_rs::doctrine::entity::text;
use kimai_rs::twig::translator::RequestTranslator;
use kimai_rs::user::User;
use php2rs_compatibility_tools::date::object::{DateTime, thrown};
use php2rs_compatibility_tools::date::{DateTimeImmutable, DateTimeZone};
use php2rs_compatibility_tools::value::object::StdClass;
use php2rs_compatibility_tools::value::{Key, PhpArray, Thrown, Value, php_array};
use symfony_translation_contracts::TranslatorInterface as _;

use crate::settings::{FREE_DAYS_CUSTOMER, Settings, WORKFLOW_START};
use crate::status::{APPROVED, DENIED, NOT_SUBMITTED, SUBMITTED};
use crate::work::{DAY, date, durations_of_year, field, number, string};

/// The longest list that the original sorts.
const LIMIT: usize = 5000;
/// The approvals with their last status. An approval without a status is not
/// in the lists.
const APPROVALS: &str = include_str!("approvals.sql");

/// What is stored with an approval.
#[derive(Debug, Clone)]
pub(crate) struct Stored {
    pub(crate) end: String,
    expected: i64,
    actual: i64,
}

/// A week of a user in a list.
#[derive(Debug, Clone)]
pub(crate) struct Week {
    pub(crate) user: i64,
    pub(crate) name: String,
    /// The first day as `Y-m-d`.
    pub(crate) start: String,
    pub(crate) date: DateTimeImmutable,
    pub(crate) label: String,
    pub(crate) status: String,
    /// Nothing, if the user never submitted the week.
    pub(crate) stored: Option<Stored>,
}

impl Week {
    fn is_week_of(&self, other: &Self) -> bool {
        self.name == other.name && self.start == other.start
    }

    /// The week as the templates and the API read it.
    pub(crate) fn value(&self) -> PhpArray {
        let mut value = php_array!["userId" => self.user, "startDate" => self.start.as_str()];
        if let Some(stored) = &self.stored {
            value.insert("endDate", stored.end.as_str().into());
            value.insert("expectedDuration", stored.expected.into());
            value.insert("actualDuration", stored.actual.into());
        }
        value.insert("user", self.name.as_str().into());
        let week = php_array![
            "label" => self.label.as_str(),
            "value" => DateTime::object(self.date.clone()),
        ];
        value.insert("week", StdClass::object(week));
        value.insert("status", self.status.as_str().into());
        value
    }
}

/// The last of the weeks that follow each other and are the same week of the
/// same user (`getNewestPerUser()` and `deleteHistoryFromArray()`).
pub(crate) fn newest(weeks: Vec<Week>) -> Vec<Week> {
    let mut newest: Vec<Week> = Vec::new();
    for week in weeks {
        match newest.last_mut() {
            Some(last) if last.is_week_of(&week) => *last = week,
            _ => newest.push(week),
        }
    }
    newest
}

/// Reads the weeks for one request.
pub(crate) struct Weeks<'a> {
    pub(crate) database: &'a RequestDatabase,
    pub(crate) settings: &'a Settings,
    translator: RequestTranslator,
}

impl<'a> Weeks<'a> {
    pub(crate) fn new(
        database: &'a RequestDatabase,
        settings: &'a Settings,
        locale: impl Into<String>,
    ) -> Self {
        Self {
            database,
            settings,
            translator: RequestTranslator::new(locale.into()),
        }
    }

    /// `trans($text)`.
    pub(crate) fn translated(&self, text: &str) -> Result<String, Thrown> {
        let nothing = PhpArray::new();
        let text = self
            .translator
            .trans(Some(text.as_bytes()), &nothing, None, None);
        let text = text.map_err(|error| Thrown::new("RuntimeException", error.to_string(), 0))?;
        Ok(text.to_string_lossy().into_owned())
    }

    /// `parseDate($date)`: the month, the number and the days of a week.
    pub(crate) fn label(&self, day: &DateTimeImmutable) -> Result<String, Thrown> {
        let begin = if day.format("D") == "Mon" {
            day.clone()
        } else {
            modify(day, "last monday")?
        };
        let end = modify(day, "next sunday")?;
        Ok(format!(
            "{} - {} {} [{} - {}]",
            day.format("F Y"),
            self.translated("agendaWeek")?,
            day.format("W"),
            begin.format("d.m.Y"),
            end.format("d.m.Y")
        ))
    }

    /// The week before the one in which the approvals start.
    fn week_before_start(&self) -> Result<Option<String>, Thrown> {
        Ok(match self.settings.text(WORKFLOW_START) {
            "" => None,
            start => Some(modify(&date(start)?, "-7 day")?.format(DAY)),
        })
    }

    fn stored_week(&self, row: &PhpArray) -> Result<Week, Thrown> {
        let start = string(row, "start_date");
        let date = date(&start)?;
        Ok(Week {
            user: number(row, "user_id"),
            name: string(row, "name"),
            label: self.label(&date)?,
            start,
            date,
            status: string(row, "status"),
            stored: Some(Stored {
                end: string(row, "end_date"),
                expected: number(row, "expected_duration"),
                actual: number(row, "actual_duration"),
            }),
        })
    }

    /// `getUserApprovals($users, $begin)`. `begin` is a date of the database.
    pub(crate) fn submitted(
        &self,
        users: &[User],
        begin: Option<&str>,
    ) -> Result<Vec<Week>, Thrown> {
        if users.is_empty() {
            return Ok(Vec::new());
        }
        let begin = match begin {
            Some(begin) => begin.to_owned(),
            None => self
                .week_before_start()?
                .unwrap_or_else(|| "0000-01-01".to_owned()),
        };
        let ids: Vec<String> = users.iter().map(|user| user.id().to_string()).collect();
        let sql = format!(
            "{APPROVALS} WHERE ap.user_id IN ({}) AND ap.start_date >= ? \
             ORDER BY ap.start_date, u.username, ap.creation_date, ap.id",
            ids.join(", ")
        );
        let rows = self.database.rows(&sql, &php_array![begin])?;
        let weeks = rows.iter().map(|row| self.stored_week(row));
        Ok(newest(weeks.collect::<Result<_, _>>()?))
    }

    /// The weeks of a month that are approved (`getWeekUserList($date)`).
    fn approved_names(&self, day: &DateTimeImmutable) -> Result<HashSet<String>, Thrown> {
        let sql = format!("{APPROVALS} WHERE ap.start_date = ? ORDER BY ap.user_id, ap.id");
        let rows = self.database.rows(&sql, &php_array![day.format(DAY)])?;
        let weeks = rows.iter().map(|row| self.stored_week(row));
        let mut weeks = newest(weeks.collect::<Result<_, _>>()?);
        weeks.retain(|week| week.status == APPROVED);
        Ok(weeks.into_iter().map(|week| week.name).collect())
    }

    /// `areAllUsersApproved($date, $users)`. As in the original, a user with
    /// an alias never counts as approved.
    pub(crate) fn is_month_closed(
        &self,
        day: &DateTimeImmutable,
        users: &[User],
    ) -> Result<bool, Thrown> {
        let mut monday = modify(day, "first day of this month")?;
        let end = modify(day, "last day of this month")?;
        if monday.format("N") != "1" {
            monday = modify(&monday, "previous monday")?;
        }
        while monday <= end {
            let approved = self.approved_names(&monday)?;
            if users.iter().any(|user| !approved.contains(user.username())) {
                return Ok(false);
            }
            monday = modify(&monday, "next monday")?;
        }
        Ok(true)
    }

    /// The begin of the first record of a user that is not a day off.
    fn first_work(&self, user: i64) -> Result<DateTimeImmutable, Thrown> {
        let customer = self.settings.text(FREE_DAYS_CUSTOMER);
        let rows = if ["", "0"].contains(&customer) {
            let sql = "SELECT t.start_time, t.timezone FROM kimai2_timesheet t \
                       WHERE t.user = ? ORDER BY t.start_time LIMIT 1";
            self.database.rows(sql, &php_array![user])?
        } else {
            let sql = "SELECT t.start_time, t.timezone FROM kimai2_timesheet t \
                       INNER JOIN kimai2_projects p ON p.id = t.project_id \
                       WHERE t.user = ? AND p.customer_id != ? ORDER BY t.start_time LIMIT 1";
            self.database.rows(sql, &php_array![user, customer])?
        };
        let Some(row) = rows.first() else {
            return date("today");
        };
        let zone = |name: &str| DateTimeZone::new(name).map_err(|error| thrown(&error));
        let begin = text(field(row, "start_time")).unwrap_or_default();
        let begin = DateTimeImmutable::new(&begin, Some(&zone("UTC")?));
        let begin = begin.map_err(|error| thrown(&error))?;
        Ok(begin.set_timezone(&zone(&string(row, "timezone"))?))
    }

    /// `getWeeks($user)`: the weeks before this one that are neither
    /// submitted nor approved. The original removes the last week of the list,
    /// which is not this week if the user submitted that.
    fn open(&self, user: &User) -> Result<Vec<Week>, Thrown> {
        let sql = format!("{APPROVALS} WHERE ap.user_id = ? AND s.name = ?");
        let rows = self
            .database
            .rows(&sql, &php_array![user.id(), SUBMITTED])?;
        let submitted = rows.iter().map(|row| date(&string(row, "start_date")));
        let submitted: Vec<_> = submitted.collect::<Result<_, _>>()?;
        let before = self.week_before_start()?.unwrap_or_default();
        let today = date("today")?;
        let mut day = self.first_work(user.id())?;
        if day.format("D") != "Mon" {
            day = date(&modify(&day, "last monday")?.format("Y-m-d H:i:s"))?;
        }
        let mut weeks = Vec::new();
        while day <= today {
            let start = day.format(DAY);
            if !submitted.contains(&day) && start > before {
                weeks.push(Week {
                    user: user.id(),
                    name: user.display_name().to_owned(),
                    label: self.label(&day)?,
                    start,
                    date: day.clone(),
                    status: NOT_SUBMITTED.to_owned(),
                    stored: None,
                });
            }
            day = modify(&day, "next monday")?;
        }
        weeks.pop();
        Ok(weeks)
    }

    /// `findAllWeek($users)`.
    pub(crate) fn all(&self, users: &[User]) -> Result<Vec<Week>, Thrown> {
        let mut weeks = self.submitted(users, None)?;
        let known = weeks.iter().map(|week| (week.user, week.start.clone()));
        let known: HashSet<_> = known.collect();
        for user in users {
            let open = self.open(user)?.into_iter();
            weeks.extend(open.filter(|week| !known.contains(&(week.user, week.start.clone()))));
        }
        weeks.truncate(LIMIT);
        weeks.sort_by_cached_key(|week| (week.start.clone(), week.name.to_ascii_uppercase()));
        Ok(newest(weeks))
    }

    /// `findAllWeekForUser($user, $begin)`. The original removes weeks from
    /// the array, and then counts from zero to the length of the array. So a
    /// week that was taken back becomes a row with only the overtime.
    pub(crate) fn with_overtime(
        &self,
        user: &User,
        begin: Option<&str>,
    ) -> Result<PhpArray, Thrown> {
        let users = std::slice::from_ref(user);
        let mut rows = PhpArray::new();
        for (key, week) in (0..).zip(self.submitted(users, begin)?) {
            if week.status != NOT_SUBMITTED {
                rows.insert(Key::Int(key), week.value().into());
            }
        }
        for key in 0.. {
            if usize::try_from(key).is_ok_and(|key| key >= rows.len()) {
                break;
            }
            let key = Key::Int(key);
            let row = rows.get(&key).and_then(Value::as_array);
            let mut row = row.cloned().unwrap_or_default();
            let end = text(field(&row, "endDate"));
            let end = date(end.as_deref().unwrap_or("now"))?;
            let year = durations_of_year(self.database, user, &end)?;
            let year = year.as_ref();
            let value = |value: Option<i64>| value.map_or(Value::Null, Value::Int);
            row.insert("overtimeYearly", value(year.map(|year| year.overtime)));
            row.insert("manualAdoption", value(year.map(|year| year.correction)));
            rows.insert(key, row.into());
        }
        Ok(rows)
    }

    /// `getNextApproveWeek($user)`: the first week that is not submitted, or
    /// the week after the last one.
    pub(crate) fn next(&self, user: &User) -> Result<Option<String>, Thrown> {
        let weeks = self.all(std::slice::from_ref(user))?;
        let open = weeks.iter().find(|week| week.status == NOT_SUBMITTED);
        if let Some(open) = open {
            return Ok(Some(open.start.clone()));
        }
        let last = weeks.last().map(|week| modify(&week.date, "+7 days"));
        Ok(last.transpose()?.map(|next| next.format(DAY)))
    }
}

/// `filterPastWeeksNotApproved()`: the status of a week that needs work.
pub(crate) fn needs_work(week: &Week) -> bool {
    [SUBMITTED, NOT_SUBMITTED, DENIED].contains(&week.status.as_str())
}
