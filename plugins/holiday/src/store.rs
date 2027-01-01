//! `Repository/`. The original gives the dates of a query to the database as
//! times in UTC, so it loses a day at one end of the period if the user is not
//! in UTC. The port uses the dates.

use std::collections::{BTreeMap, HashMap};

use kimai_rs::date_time_factory::in_utc;
use kimai_rs::doctrine::RequestDatabase;
use kimai_rs::doctrine::entity::text;
use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::value::ops::{to_float, to_int};
use php2rs_compatibility_tools::value::{Key, PhpArray, Thrown, Value, php_array};

use crate::model::{
    Absence, Amount, BOOKING_HOLIDAY, BOOKING_TIME, Booking, Group, Holiday, Kind, Status, range_of,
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
    Some(field(row, name))
        .filter(|value| !value.is_null())
        .map(to_int)
}

fn or_null<T: Into<Value>>(value: Option<T>) -> Value {
    value.map_or(Value::Null, Into::into)
}

/// The time of now for the database.
pub(crate) fn now() -> Result<Value, Thrown> {
    in_utc(&DateTimeImmutable::now())
}

fn absence(row: &PhpArray) -> Result<Absence, Thrown> {
    let invalid = |name: &str| {
        let message = format!("The absence has a wrong {name}.");
        Thrown::new("ValueError", message, 0)
    };
    Ok(Absence {
        id: Some(number(row, "id")),
        user: number(row, "user_id"),
        kind: Kind::of(&string(row, "type")).ok_or_else(|| invalid("type"))?,
        status: Status::of(&string(row, "status")).ok_or_else(|| invalid("status"))?,
        start: string(row, "start_date"),
        end: string(row, "end_date"),
        is_half_day: field(row, "half_day").is_truthy(),
        duration: optional(row, "duration"),
        comment: text(field(row, "comment")),
        approved_by: optional(row, "approved_by_id"),
        approved_at: text(field(row, "approved_at")),
    })
}

fn holiday(row: &PhpArray) -> Holiday {
    Holiday {
        id: number(row, "id"),
        group: number(row, "holiday_group_id"),
        date: string(row, "holiday_date"),
        name: string(row, "name"),
        is_half_day: field(row, "half_day").is_truthy(),
    }
}

fn group(row: &PhpArray) -> Group {
    Group {
        id: number(row, "id"),
        name: string(row, "name"),
        country: text(field(row, "country")),
        region: text(field(row, "region")),
        ics_url: text(field(row, "ics_url")),
        ics_from_year: optional(row, "ics_from_year"),
    }
}

/// The tables of the plugin.
#[derive(Clone, Copy)]
pub(crate) struct Store<'a>(pub(crate) &'a RequestDatabase);

/// The values with one more at the end.
fn followed(values: PhpArray, last: Value) -> PhpArray {
    PhpArray::list(values.values().cloned().chain([last]))
}

impl Store<'_> {
    fn absences(&self, condition: &str, values: &PhpArray) -> Result<Vec<Absence>, Thrown> {
        let sql = format!(
            "SELECT * FROM kimai2_ext_holiday_absence WHERE {condition} ORDER BY start_date, id"
        );
        self.0.rows(&sql, values)?.iter().map(absence).collect()
    }

    pub(crate) fn absence(&self, id: i64) -> Result<Option<Absence>, Thrown> {
        Ok(self.absences("id = ?", &php_array![id])?.pop())
    }

    /// `findBy(['id' => $ids], ['startDate' => 'ASC'])`.
    pub(crate) fn absences_with(&self, ids: &[i64]) -> Result<Vec<Absence>, Thrown> {
        if ids.is_empty() {
            return Ok(Vec::new());
        }
        let places = vec!["?"; ids.len()].join(", ");
        let values = PhpArray::list(ids.iter().copied().map(Value::from));
        self.absences(&format!("id IN ({places})"), &values)
    }

    /// `findByUserAndYear($user, $year)`.
    pub(crate) fn absences_of_year(&self, user: i64, year: i64) -> Result<Vec<Absence>, Thrown> {
        let [start, end] = range_of(year);
        let condition = "user_id = ? AND start_date <= ? AND end_date >= ?";
        self.absences(condition, &php_array![user, end, start])
    }

    /// `findApprovedBetween($user, $from, $to)`.
    pub(crate) fn approved(&self, user: i64, from: &str, to: &str) -> Result<Vec<Absence>, Thrown> {
        let condition = "user_id = ? AND status = ? AND start_date <= ? AND end_date >= ?";
        let values = php_array![user, Status::Approved.name(), to, from];
        self.absences(condition, &values)
    }

    /// `findVisibleForUsersBetween($users, $from, $to)`.
    pub(crate) fn visible(
        &self,
        users: &[i64],
        from: &str,
        to: &str,
    ) -> Result<Vec<Absence>, Thrown> {
        if users.is_empty() {
            return Ok(Vec::new());
        }
        let places = vec!["?"; users.len()].join(", ");
        let condition = format!(
            "user_id IN ({places}) AND status IN (?, ?) AND start_date <= ? AND end_date >= ?"
        );
        let values = users.iter().map(|user| Value::from(*user));
        let period = [Status::Approved.name(), Status::Requested.name(), to, from];
        let values = PhpArray::list(values.chain(period.map(Value::from)));
        self.absences(&condition, &values)
    }

    /// `findOverlapping()`: the user has another absence on one of the days.
    pub(crate) fn overlaps(&self, absence: &Absence) -> Result<bool, Thrown> {
        let sql = "SELECT 1 FROM kimai2_ext_holiday_absence WHERE user_id = ? AND status != ? \
                   AND start_date <= ? AND end_date >= ? AND id != ? LIMIT 1";
        let rejected = Status::Rejected.name();
        let id = absence.id.unwrap_or_default();
        let (start, end) = (absence.start.as_str(), absence.end.as_str());
        let values = php_array![absence.user, rejected, end, start, id];
        Ok(!self.0.rows(sql, &values)?.is_empty())
    }

    /// Stores an absence. A new one gets its id.
    pub(crate) fn save(&self, absence: &mut Absence) -> Result<(), Thrown> {
        let values = php_array![
            absence.user,
            absence.kind.name(),
            absence.status.name(),
            absence.start.as_str(),
            absence.end.as_str(),
            i64::from(absence.is_half_day),
            or_null(absence.duration),
            or_null(absence.comment.as_deref()),
            or_null(absence.approved_by),
            or_null(absence.approved_at.as_deref()),
        ];
        if let Some(id) = absence.id {
            let values = followed(values, id.into());
            let sql = "UPDATE kimai2_ext_holiday_absence SET user_id = ?, type = ?, status = ?, \
                       start_date = ?, end_date = ?, half_day = ?, duration = ?, comment = ?, \
                       approved_by_id = ?, approved_at = ? WHERE id = ?";
            return self.0.execute(sql, &values).map(drop);
        }
        let values = followed(values, now()?);
        let sql = "INSERT INTO kimai2_ext_holiday_absence (user_id, type, status, start_date, \
                   end_date, half_day, duration, comment, approved_by_id, approved_at, \
                   created_at) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)";
        self.0.execute(sql, &values)?;
        absence.id = Some(self.last_id()?);
        Ok(())
    }

    fn last_id(&self) -> Result<i64, Thrown> {
        let rows = self
            .0
            .rows("SELECT LAST_INSERT_ID() AS id", &PhpArray::new())?;
        Ok(rows.first().map_or(0, |row| number(row, "id")))
    }

    pub(crate) fn delete_absence(&self, id: i64) -> Result<(), Thrown> {
        let sql = "DELETE FROM kimai2_ext_holiday_absence WHERE id = ?";
        self.0.execute(sql, &php_array![id]).map(drop)
    }

    /// `findAllOrdered()`.
    pub(crate) fn groups(&self) -> Result<Vec<Group>, Thrown> {
        let sql = "SELECT * FROM kimai2_ext_holiday_ph_group ORDER BY name, id";
        Ok(self
            .0
            .rows(sql, &PhpArray::new())?
            .iter()
            .map(group)
            .collect())
    }

    pub(crate) fn group(&self, id: i64) -> Result<Option<Group>, Thrown> {
        let sql = "SELECT * FROM kimai2_ext_holiday_ph_group WHERE id = ?";
        Ok(self.0.rows(sql, &php_array![id])?.first().map(group))
    }

    /// Stores a group. A new one gets its id.
    pub(crate) fn save_group(&self, group: &mut Group) -> Result<(), Thrown> {
        let values = php_array![
            group.name.as_str(),
            or_null(group.country.as_deref()),
            or_null(group.region.as_deref()),
            or_null(group.ics_url.as_deref()),
            or_null(group.ics_from_year),
        ];
        if group.id > 0 {
            let values = followed(values, group.id.into());
            let sql = "UPDATE kimai2_ext_holiday_ph_group SET name = ?, country = ?, region = ?, \
                       ics_url = ?, ics_from_year = ? WHERE id = ?";
            return self.0.execute(sql, &values).map(drop);
        }
        let sql = "INSERT INTO kimai2_ext_holiday_ph_group (name, country, region, ics_url, \
                   ics_from_year) VALUES (?, ?, ?, ?, ?)";
        self.0.execute(sql, &values)?;
        group.id = self.last_id()?;
        Ok(())
    }

    /// Deletes a group. The database deletes its holidays.
    pub(crate) fn delete_group(&self, id: i64) -> Result<(), Thrown> {
        let sql = "DELETE FROM kimai2_ext_holiday_ph_group WHERE id = ?";
        self.0.execute(sql, &php_array![id]).map(drop)
    }

    /// `findByGroupBetween($group, $from, $to)`.
    pub(crate) fn holidays(
        &self,
        group: i64,
        from: &str,
        to: &str,
    ) -> Result<Vec<Holiday>, Thrown> {
        let sql = "SELECT * FROM kimai2_ext_holiday_public WHERE holiday_group_id = ? \
                   AND holiday_date BETWEEN ? AND ? ORDER BY holiday_date, id";
        let rows = self.0.rows(sql, &php_array![group, from, to])?;
        Ok(rows.iter().map(holiday).collect())
    }

    /// `findByGroupAndYear($group, $year)`.
    pub(crate) fn holidays_of_year(&self, group: i64, year: i64) -> Result<Vec<Holiday>, Thrown> {
        let [start, end] = range_of(year);
        self.holidays(group, &start, &end)
    }

    pub(crate) fn holiday(&self, id: i64) -> Result<Option<Holiday>, Thrown> {
        let sql = "SELECT * FROM kimai2_ext_holiday_public WHERE id = ?";
        Ok(self.0.rows(sql, &php_array![id])?.first().map(holiday))
    }

    /// Stores a holiday. A new one has the id 0.
    pub(crate) fn save_holiday(&self, holiday: &Holiday) -> Result<(), Thrown> {
        let is_half_day = i64::from(holiday.is_half_day);
        let (date, name) = (holiday.date.as_str(), holiday.name.as_str());
        let values = php_array![holiday.group, date, name, is_half_day];
        if holiday.id > 0 {
            let sql = "UPDATE kimai2_ext_holiday_public SET holiday_group_id = ?, \
                       holiday_date = ?, name = ?, half_day = ? WHERE id = ?";
            let values = followed(values, holiday.id.into());
            return self.0.execute(sql, &values).map(drop);
        }
        let sql = "INSERT INTO kimai2_ext_holiday_public (holiday_group_id, holiday_date, name, \
                   half_day) VALUES (?, ?, ?, ?)";
        self.0.execute(sql, &values).map(drop)
    }

    pub(crate) fn delete_holiday(&self, id: i64) -> Result<(), Thrown> {
        let sql = "DELETE FROM kimai2_ext_holiday_public WHERE id = ?";
        self.0.execute(sql, &php_array![id]).map(drop)
    }

    /// `save($booking)`.
    pub(crate) fn add_booking(&self, booking: &Booking, author: i64) -> Result<(), Thrown> {
        let (kind, seconds, days) = match booking.amount {
            Amount::Seconds(seconds) => (BOOKING_TIME, seconds, 0.0),
            Amount::Days(days) => (BOOKING_HOLIDAY, 0, days),
        };
        let (date, comment) = (booking.date.as_str(), booking.comment.as_str());
        let values = php_array![
            booking.user,
            kind,
            seconds,
            days,
            date,
            comment,
            author,
            now()?
        ];
        let sql = "INSERT INTO kimai2_ext_holiday_booking (user_id, kind, amount_seconds, \
                   amount_days, booking_date, comment, created_by_id, created_at) \
                   VALUES (?, ?, ?, ?, ?, ?, ?, ?)";
        self.0.execute(sql, &values).map(drop)
    }

    /// The first column of the only row.
    fn single(&self, sql: &str, values: &PhpArray) -> Result<Value, Thrown> {
        let rows = self.0.rows(sql, values)?;
        let value = rows.first().and_then(|row| row.values().next().cloned());
        Ok(value.unwrap_or_default())
    }

    /// `sumHolidayDaysInYear($user, $year, $until)`.
    pub(crate) fn booked_days(&self, user: i64, from: &str, to: &str) -> Result<f64, Thrown> {
        let sql = "SELECT COALESCE(SUM(amount_days), 0) FROM kimai2_ext_holiday_booking \
                   WHERE user_id = ? AND kind = ? AND booking_date BETWEEN ? AND ?";
        let days = self.single(sql, &php_array![user, BOOKING_HOLIDAY, from, to])?;
        Ok(to_float(&days))
    }

    pub(crate) fn has_bookings(&self, user: i64, from: &str, to: &str) -> Result<bool, Thrown> {
        let sql = "SELECT 1 FROM kimai2_ext_holiday_booking \
                   WHERE user_id = ? AND booking_date BETWEEN ? AND ? LIMIT 1";
        Ok(!self.0.rows(sql, &php_array![user, from, to])?.is_empty())
    }

    /// `getLocksMap($user, $year)`: if each month is locked.
    pub(crate) fn locks(&self, user: i64, year: i64) -> Result<BTreeMap<i64, bool>, Thrown> {
        let sql = "SELECT month FROM kimai2_ext_holiday_month_lock WHERE user_id = ? AND year = ?";
        let rows = self.0.rows(sql, &php_array![user, year])?;
        let mut locks: BTreeMap<i64, bool> = (1..=12).map(|month| (month, false)).collect();
        locks.extend(rows.iter().map(|row| (number(row, "month"), true)));
        Ok(locks)
    }

    /// `isDateLocked($user, $date)`, for the month of a date.
    pub(crate) fn is_locked(&self, user: i64, day: &str) -> Result<bool, Thrown> {
        let month = day.get(5..7).and_then(|month| month.parse().ok());
        let locks = self.locks(user, crate::model::year_of(day))?;
        Ok(locks.get(&month.unwrap_or(0)).copied().unwrap_or_default())
    }

    /// `lock()` of `MonthLockService`: locks the months of a year until `month`.
    pub(crate) fn lock(
        &self,
        user: i64,
        [year, month]: [i64; 2],
        author: i64,
    ) -> Result<(), Thrown> {
        let sql = "INSERT INTO kimai2_ext_holiday_month_lock (user_id, year, month, \
                   locked_by_id, locked_at) VALUES (?, ?, ?, ?, ?)";
        let locks = self.locks(user, year)?;
        for (open, _) in locks.range(..=month).filter(|(_, is_locked)| !**is_locked) {
            let values = php_array![user, year, *open, author, now()?];
            self.0.execute(sql, &values)?;
        }
        Ok(())
    }

    /// `unlock()` of `MonthLockService`: opens the months of a year from `month`.
    pub(crate) fn unlock(&self, user: i64, [year, month]: [i64; 2]) -> Result<(), Thrown> {
        let sql = "DELETE FROM kimai2_ext_holiday_month_lock \
                   WHERE user_id = ? AND year = ? AND month >= ?";
        self.0
            .execute(sql, &php_array![user, year, month])
            .map(drop)
    }

    /// `findSecondsByDay($user, $from, $to)`.
    pub(crate) fn worked(
        &self,
        user: i64,
        from: &str,
        to: &str,
    ) -> Result<HashMap<String, i64>, Thrown> {
        let sql = "SELECT DATE(date_tz) AS day, COALESCE(SUM(duration), 0) AS seconds \
                   FROM kimai2_timesheet WHERE user = ? AND end_time IS NOT NULL \
                   AND date_tz BETWEEN ? AND ? GROUP BY day";
        let rows = self.0.rows(sql, &php_array![user, from, to])?;
        let rows = rows.iter();
        Ok(rows
            .map(|row| (string(row, "day"), number(row, "seconds")))
            .collect())
    }

    /// `getToken($user)`.
    pub(crate) fn token(&self, user: i64) -> Result<Option<String>, Thrown> {
        let sql = "SELECT token FROM kimai2_ext_holiday_ics_token WHERE user_id = ?";
        Ok(text(&self.single(sql, &php_array![user])?))
    }

    pub(crate) fn save_token(&self, user: i64, token: &str) -> Result<(), Thrown> {
        let sql = "INSERT INTO kimai2_ext_holiday_ics_token (user_id, token) VALUES (?, ?) \
                   ON DUPLICATE KEY UPDATE token = VALUES(token)";
        self.0.execute(sql, &php_array![user, token]).map(drop)
    }

    /// The user with a token.
    pub(crate) fn user_of_token(&self, token: &str) -> Result<Option<i64>, Thrown> {
        let sql = "SELECT user_id FROM kimai2_ext_holiday_ics_token WHERE token = ?";
        let rows = self.0.rows(sql, &php_array![token])?;
        Ok(rows.first().map(|row| number(row, "user_id")))
    }
}
