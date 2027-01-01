//! `Service/AbsenceApprovalService.php`: the steps of an absence.

use kimai_rs::date_time_factory::{modify, utc_date};
use kimai_rs::doctrine::entity::text;
use kimai_rs::services::Services;
use kimai_rs::user::User;
use kimai_rs::working_time::latest_approval;
use php2rs_compatibility_tools::value::Thrown;

use crate::access::entity;
use crate::contract::Contract;
use crate::error::Problem;
use crate::model::{Absence, DAY, Kind, Status};
use crate::notifier::{Notice, Notifier};
use crate::records::Records;
use crate::settings::Settings;
use crate::store::{Store, now};

const MAX_DURATION: i64 = 86400;

/// Creates and changes absences.
pub(crate) struct Approval<'a> {
    pub(crate) services: &'a Services,
    pub(crate) settings: &'a Settings,
}

impl<'a> Approval<'a> {
    fn store(&self) -> Store<'a> {
        Store(&self.services.database)
    }

    fn records(&self) -> Records<'a> {
        Records {
            database: &self.services.database,
            settings: self.settings,
        }
    }

    fn owner(&self, absence: &Absence) -> Result<Option<User>, Thrown> {
        let user = entity(self.services, absence.user)?;
        user.as_ref().map(User::from_entity).transpose()
    }

    /// `validate($absence)`.
    pub(crate) fn validate(&self, absence: &Absence) -> Result<(), Problem> {
        // The original fails for a form without a date.
        let problem = if absence.start.is_empty() || absence.end.is_empty() {
            Some("holiday.error.invalid_date")
        } else if absence.end < absence.start {
            Some("holiday.error.end_before_start")
        } else if is_too_long(absence)? {
            Some("holiday.error.range_too_long")
        } else if absence
            .duration
            .is_some_and(|duration| !(0..=MAX_DURATION).contains(&duration))
        {
            Some("holiday.error.invalid_duration")
        } else if absence.kind == Kind::Vacation
            && absence.is_half_day
            && !self.settings.allows_half_day_vacation()
        {
            Some("holiday.error.half_day_not_allowed")
        } else if self.store().overlaps(absence)? {
            Some("holiday.error.overlap")
        } else {
            None
        };
        problem.map_or(Ok(()), |problem| Err(Problem::Refused(problem)))
    }

    /// `assertRangeNotLocked($user, $start, $end)`.
    fn check_lock(&self, absence: &Absence) -> Result<(), Problem> {
        let locked = || Err(Problem::Refused("holiday.error.month_locked"));
        let (database, configuration) = (&self.services.database, &self.services.configuration);
        if let Some(user) = self.owner(absence)?
            && let Some(until) = latest_approval(database, &user, Some(configuration))?
            && absence.start <= until.format(DAY)
        {
            return locked();
        }
        let mut month = modify(&utc_date(&absence.start)?, "first day of this month")?;
        while month.format(DAY) <= absence.end {
            if self.store().is_locked(absence.user, &month.format(DAY))? {
                return locked();
            }
            month = modify(&month, "+1 month")?;
        }
        Ok(())
    }

    fn check_comment(&self, absence: &Absence) -> Result<(), Problem> {
        let comment = absence.comment.as_deref().unwrap_or_default();
        if self.settings.is_comment_required() && comment.trim().is_empty() {
            return Err(Problem::Refused("holiday.error.comment_required"));
        }
        Ok(())
    }

    fn tell(&self, absence: &Absence, notice: Notice) -> Result<(), Thrown> {
        Notifier(self.services).tell(absence, notice)
    }

    /// Stores the absence and writes its time records.
    fn store_approved(&self, absence: &mut Absence, user: i64) -> Result<(), Problem> {
        absence.status = Status::Approved;
        absence.approved_by = Some(user);
        absence.approved_at = text(&now()?);
        self.store().save(absence)?;
        if let Some(owner) = self.owner(absence)? {
            let contract = Contract::new(self.store(), &owner)?;
            self.records().sync(absence, &contract)?;
        }
        Ok(self.tell(absence, Notice::Approved)?)
    }

    /// A new or changed absence needs an approval, if its type does.
    fn submit(&self, absence: &mut Absence, user: i64) -> Result<(), Problem> {
        if !absence.kind.requires_approval() {
            return self.store_approved(absence, user);
        }
        absence.status = Status::Requested;
        absence.approved_by = None;
        absence.approved_at = None;
        self.store().save(absence)?;
        Ok(self.tell(absence, Notice::Requested)?)
    }

    /// `create($absence, $actor)`.
    pub(crate) fn create(&self, absence: &mut Absence, user: i64) -> Result<(), Problem> {
        self.validate(absence)?;
        self.check_lock(absence)?;
        self.check_comment(absence)?;
        self.submit(absence, user)
    }

    /// `update($absence, $actor, $previousStart, $previousEnd)`.
    pub(crate) fn update(
        &self,
        absence: &mut Absence,
        previous: &Absence,
        user: i64,
    ) -> Result<(), Problem> {
        self.check_lock(previous)?;
        self.validate(absence)?;
        self.check_lock(absence)?;
        self.check_comment(absence)?;
        self.records().remove(absence)?;
        self.submit(absence, user)
    }

    /// `request($absence, $notify)`.
    pub(crate) fn request(&self, absence: &mut Absence, tells: bool) -> Result<(), Problem> {
        self.check_lock(absence)?;
        self.records().remove(absence)?;
        absence.status = Status::Requested;
        absence.approved_by = None;
        absence.approved_at = None;
        self.store().save(absence)?;
        if tells {
            self.tell(absence, Notice::Requested)?;
        }
        Ok(())
    }

    fn check_requested(absence: &Absence) -> Result<(), Problem> {
        if absence.status == Status::Requested {
            Ok(())
        } else {
            Err(Problem::Refused("holiday.error.not_requested"))
        }
    }

    /// `approve($absence, $approver)`.
    pub(crate) fn approve(&self, absence: &mut Absence, user: i64) -> Result<(), Problem> {
        Self::check_requested(absence)?;
        self.check_lock(absence)?;
        self.store_approved(absence, user)
    }

    /// `reject($absence, $approver)`.
    pub(crate) fn reject(&self, absence: &mut Absence, user: i64) -> Result<(), Problem> {
        Self::check_requested(absence)?;
        self.check_lock(absence)?;
        self.records().remove(absence)?;
        absence.status = Status::Rejected;
        absence.approved_by = Some(user);
        absence.approved_at = text(&now()?);
        self.store().save(absence)?;
        Ok(self.tell(absence, Notice::Rejected)?)
    }

    /// `delete($absence)`.
    pub(crate) fn delete(&self, absence: &Absence) -> Result<(), Problem> {
        self.check_lock(absence)?;
        self.records().remove(absence)?;
        if let Some(id) = absence.id {
            self.store().delete_absence(id)?;
        }
        Ok(())
    }
}

/// Tells if the absence has more than 366 days (`MAX_DAYS`).
fn is_too_long(absence: &Absence) -> Result<bool, Thrown> {
    let after = modify(&utc_date(&absence.start)?, "+366 days")?;
    Ok(absence.end >= after.format(DAY))
}
