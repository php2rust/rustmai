//! `Controller/McpController.php`: the tools for one record of time.

use kimai_rs::doctrine::entity::{id, related};
use kimai_rs::doctrine::mapping::{ACTIVITY, PROJECT, TIMESHEET, USER};
use kimai_rs::timesheet::TrackingMode;
use kimai_rs::timesheet::record::{BillableMode, Timesheet};
use kimai_rs::timesheet::service::TimesheetService;
use php2rs_compatibility_tools::value::{Object, PhpArray, php_array};

use super::arguments::{ACTIVITY_ID, Arguments, ID, PROJECT_ID, USER_ID};
use super::output::{timesheet, timesheet_of_user};
use super::records::deleted;
use super::{Context, Done, Stop};

fn done(action: &str, record: &Timesheet) -> Done {
    Ok(php_array![action => true, "timesheet" => timesheet_of_user(record)?])
}

impl Context<'_> {
    fn service(&self) -> Result<TimesheetService, Stop> {
        Ok(self.services.timesheet_service(self.request, &self.user)?)
    }

    fn time(&self, arguments: Arguments<'_>, action: &str) -> Result<Timesheet, Stop> {
        let record = self.record(arguments, (TIMESHEET, "timesheet"), action)?;
        Ok(Timesheet::from_object(record))
    }

    /// The signed-in user as an entity.
    fn me_entity(&self) -> Result<Object, Stop> {
        self.find(USER, "user", self.user.id())
    }

    fn needs_own(&self) -> Result<(), Stop> {
        let is_granted = self.may("create_own_timesheet")?;
        self.needs(is_granted, "missing own timesheet create permission.")
    }

    /// `toolGetTimesheet($arguments)`.
    pub(super) fn timesheet(&self, arguments: Arguments<'_>) -> Done {
        let record = self.time(arguments, "view")?;
        Ok(php_array!["timesheet" => timesheet_of_user(&record)?])
    }

    /// `toolStopTimesheet($arguments)`.
    pub(super) fn stop_timesheet(&self, arguments: Arguments<'_>) -> Done {
        let record = self.find(TIMESHEET, "timesheet", arguments.id(ID)?)?;
        let record = Timesheet::from_object(record);
        if !self.services.is_granted_on("stop", &record.value())? {
            return Err(Stop::Runtime("Forbidden".to_owned()));
        }
        self.service()?.stop(&record)?;
        Ok(php_array![
            "stopped" => !record.is_running()?,
            "timesheet" => timesheet(&record)?,
        ])
    }

    /// `resolveTimesheetOwnerForCreate($arguments)`.
    fn owner(&self, arguments: Arguments<'_>) -> Result<Object, Stop> {
        if !arguments.has(USER_ID) {
            self.needs_own()?;
            return self.me_entity();
        }
        let owner = arguments.id(USER_ID)?;
        let entity = self.find(USER, "user", owner)?;
        if owner == self.user.id() {
            self.needs_own()?;
        } else {
            let is_granted = self.may("create_other_timesheet")?;
            self.needs(
                is_granted,
                "missing other-user timesheet create permission.",
            )?;
        }
        Ok(entity)
    }

    /// `toolCreateTimesheet($arguments)`.
    pub(super) fn create_timesheet(&self, arguments: Arguments<'_>) -> Done {
        let record = Timesheet::new(&self.owner(arguments)?)?;
        let service = self.service()?;
        service.prepare(&record, &PhpArray::new())?;
        self.change_time(&record, arguments, "create_other_timesheet")?;
        for (is_missing, name) in [
            (record.project()?.is_none(), "project_id"),
            (record.activity()?.is_none(), "activity_id"),
        ] {
            if is_missing {
                let message = format!("Argument \"{name}\" is required.");
                return Err(Stop::Argument(message));
            }
        }
        service.save(&record)?;
        done("created", &record)
    }

    /// `toolUpdateTimesheet($arguments)`.
    pub(super) fn update_timesheet(&self, arguments: Arguments<'_>) -> Done {
        let record = self.time(arguments, "edit")?;
        self.change_time(&record, arguments, "edit_other_timesheet")?;
        self.service()?.save(&record)?;
        done("updated", &record)
    }

    /// `toolDeleteTimesheet($arguments)`.
    pub(super) fn delete_timesheet(&self, arguments: Arguments<'_>) -> Done {
        let record = self.time(arguments, "delete")?;
        let id = id(record.object())?;
        self.service()?.delete(&record)?;
        Ok(deleted(id))
    }

    /// `toolRestartTimesheet($arguments)`.
    pub(super) fn restart_timesheet(&self, arguments: Arguments<'_>) -> Done {
        let source = self.time(arguments, "start")?;
        self.needs_own()?;
        let copy = Timesheet::new(&self.me_entity()?)?;
        let dates = self.dates()?;
        let begin = arguments.strict_date(&["begin"], &dates)?;
        let begin = begin.map_or_else(|| dates.date("now"), Ok)?;
        copy.set_begin(&begin)?;
        copy.copy_work(&source)?;
        if arguments.flag(&["copy"]) == Some(true) {
            copy.set_hourly_rate(source.hourly_rate()?)?;
            copy.set_fixed_rate(source.fixed_rate()?)?;
            copy.copy_details(&source)?;
        }
        let service = self.service()?;
        service.prepare(&copy, &PhpArray::new())?;
        service.restart(&copy, &source)?;
        done("created", &copy)
    }

    /// `toolDuplicateTimesheet($arguments)`.
    pub(super) fn duplicate_timesheet(&self, arguments: Arguments<'_>) -> Done {
        let source = self.time(arguments, "duplicate")?;
        self.needs_own()?;
        if source.is_running()? {
            let message = "Cannot duplicate a currently running timesheet. Stop it first.";
            return Err(Stop::Runtime(message.to_owned()));
        }
        let copy = source.duplicate()?;
        copy.set_user(&self.me_entity()?)?;
        self.service()?.save_copy(&copy, &source)?;
        done("created", &copy)
    }

    /// The user can change the mark for exported records.
    fn needs_export(&self, record: &Timesheet) -> Result<(), Stop> {
        let message = "missing timesheet export permission.";
        self.needs_on("edit_export", record.object(), message)?;
        let can_change = !record.is_exported()? || self.may("edit_exported_timesheet")?;
        self.needs(can_change, "cannot modify exported timesheet.")
    }

    /// `toolToggleTimesheetExport($arguments)`.
    pub(super) fn toggle_export(&self, arguments: Arguments<'_>) -> Done {
        let record = self.find(TIMESHEET, "timesheet", arguments.id(ID)?)?;
        let record = Timesheet::from_object(record);
        self.needs_export(&record)?;
        record.set_exported(!record.is_exported()?)?;
        self.service()?.save(&record)?;
        done("updated", &record)
    }

    /// The project, the activity and the user of the arguments.
    fn change_work(
        &self,
        record: &Timesheet,
        arguments: Arguments<'_>,
        permission: &str,
    ) -> Result<(), Stop> {
        let project = self.visible_if_named(arguments, PROJECT_ID, PROJECT, "project")?;
        if let Some(project) = &project {
            record.set_project(project)?;
        }
        let activity = self.visible_if_named(arguments, ACTIVITY_ID, ACTIVITY, "activity")?;
        if let Some(activity) = &activity {
            record.set_activity(activity)?;
        }
        if let (Some(project), Some(activity)) = (&project, &activity)
            && let Some(owner) = related(activity, "project")?
            && id(&owner)? != id(project)?
        {
            let message = "Given activity does not belong to the given project.";
            return Err(Stop::Argument(message.to_owned()));
        }
        if arguments.has(USER_ID) {
            let user = arguments.id(USER_ID)?;
            let entity = self.find(USER, "user", user)?;
            let is_granted = user == self.user.id() || self.may(permission)?;
            let message = "missing permission to assign timesheets to other users.";
            self.needs(is_granted, message)?;
            record.set_user(&entity)?;
        }
        Ok(())
    }

    fn change_times(&self, record: &Timesheet, arguments: Arguments<'_>) -> Result<(), Stop> {
        let has_end = arguments.has(&["end"]);
        let mode = TrackingMode::active(&self.services.configuration)?;
        if (has_end || arguments.has(&["begin"])) && !mode.can_update_times_with_api() {
            let message = "Current tracking mode does not allow setting begin/end via API.";
            return Err(Stop::Runtime(message.to_owned()));
        }
        let dates = self.dates()?;
        if let Some(begin) = arguments.strict_date(&["begin"], &dates)? {
            record.set_begin(&begin)?;
        }
        if has_end {
            let end = arguments.strict_date(&["end"], &dates)?;
            if end.is_none() {
                let message = "missing timesheet start permission.";
                self.needs_on("start", record.object(), message)?;
            }
            record.set_end(end.as_ref())?;
        }
        Ok(())
    }

    /// `applyTimesheetChanges($timesheet, $arguments, $isCreate)`. `permission`
    /// is that for the records of other users.
    fn change_time(
        &self,
        record: &Timesheet,
        arguments: Arguments<'_>,
        permission: &str,
    ) -> Result<(), Stop> {
        self.change_work(record, arguments, permission)?;
        self.change_times(record, arguments)?;
        if let Some(text) = arguments.text(&["description"]) {
            record.set_description(Some(text.as_str()).filter(|text| !text.is_empty()))?;
        }
        if let Some(is_billable) = arguments.flag(&["billable"]) {
            record.set_billable(is_billable)?;
            record.set_billable_mode(if is_billable {
                BillableMode::Yes
            } else {
                BillableMode::No
            })?;
        }
        if let Some(is_exported) = arguments.flag(&["exported"]) {
            self.needs_export(record)?;
            record.set_exported(is_exported)?;
        }
        if let Some(pause) = arguments.integer(&["break"]) {
            if pause < 0 {
                let message = "Argument \"break\" must be >= 0.";
                return Err(Stop::Argument(message.to_owned()));
            }
            record.set_pause(pause)?;
        }
        if let Some(rate) = arguments.float(&["hourly_rate", "hourlyRate"]) {
            record.set_hourly_rate(Some(rate))?;
        }
        if let Some(rate) = arguments.float(&["fixed_rate", "fixedRate"]) {
            record.set_fixed_rate(Some(rate))?;
        }
        if let Some(rate) = arguments.float(&["internal_rate", "internalRate"]) {
            record.set_internal_rate(Some(rate))?;
        }
        if ["tags", "tag_ids", "tag_names"]
            .iter()
            .any(|name| arguments.0.contains_key(&(*name).into()))
        {
            self.change_tags(record, arguments)?;
        }
        Ok(())
    }

    /// `resolveTagsForWrite($arguments)`, and the record gets only these tags.
    fn change_tags(&self, record: &Timesheet, arguments: Arguments<'_>) -> Result<(), Stop> {
        let wanted = arguments.tags();
        let found = self.tags_named(&wanted)?;
        if wanted.names.is_empty() && found.len() != wanted.ids.len() {
            let message = "One or more tag IDs are unknown.";
            return Err(Stop::Argument(message.to_owned()));
        }
        for tag in record.tags()? {
            record.remove_tag(&tag)?;
        }
        for tag in &found {
            record.add_tag(tag)?;
        }
        Ok(())
    }
}
