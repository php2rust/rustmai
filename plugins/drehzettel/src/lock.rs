//! `Service/EntryLock.php`: the signed-in user cannot change a record.

use kimai_rs::error::throwable;
use kimai_rs::lockdown::Lockdown;
use kimai_rs::security::timesheet::is_locked_at;
use kimai_rs::services::Services;
use kimai_rs::timesheet::record::Timesheet;
use php2rs_compatibility_tools::date::DateTimeImmutable;
use symfony_http_kernel::exception::Throwable;

/// `isLocked($timesheet)`.
pub(crate) fn is_locked(services: &Services, record: &Timesheet) -> Result<bool, Throwable> {
    let is_exported = record.is_exported().map_err(throwable)?;
    if is_exported && !services.is_granted("edit_exported_timesheet")? {
        return Ok(true);
    }
    let Some(begin) = record.begin().map_err(throwable)? else {
        return Ok(false);
    };
    if is_in_lockdown(services, &begin)? {
        return Ok(true);
    }
    if record.is_running().map_err(throwable)? {
        return Ok(false);
    }
    let project = record.project().map_err(throwable)?;
    let is_locked = project.map(|project| is_locked_at(&project, Some(&begin)));
    Ok(is_locked
        .transpose()
        .map_err(throwable)?
        .unwrap_or_default())
}

fn is_in_lockdown(services: &Services, begin: &DateTimeImmutable) -> Result<bool, Throwable> {
    let lockdown = Lockdown::new(&services.configuration);
    if !lockdown.is_active() || services.is_granted("lockdown_override_timesheet")? {
        return Ok(false);
    }
    let ignores_grace = services.is_granted("lockdown_grace_timesheet")?;
    Ok(!lockdown.is_editable(begin, &DateTimeImmutable::now(), ignores_grace))
}
