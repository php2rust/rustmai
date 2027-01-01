//! `Service/EntryWriter.php`: starts, changes and adds the records of the
//! user.

use inline_edit::quick_creator::Failure;
use kimai_rs::doctrine::entity::{id_of, read, write};
use kimai_rs::doctrine::mapping::{TAG, TIMESHEET};
use kimai_rs::error::throwable;
use kimai_rs::repository::timesheet::active_entries;
use kimai_rs::services::Services;
use kimai_rs::timesheet::record::{BillableMode, Timesheet};
use kimai_rs::timesheet::service::TimesheetService;
use kimai_rs::user::User;
use kimai_rs::user::external::load;
use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::value::{Object, PhpArray, Thrown, php_array};
use php2rs_doctrine_orm::entity_manager::EntityManager;
use php2rs_doctrine_orm::object::construct;
use php2rs_doctrine_orm::run_now::run_now;
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_kernel::exception::Throwable;

use crate::input::Input;

/// The most new tags of one change.
const MOST_NEW_TAGS: usize = 20;

/// The records of the user that run, the newest one first.
pub(crate) fn running(manager: &EntityManager, user: &User) -> Result<Vec<Timesheet>, Thrown> {
    let records = active_entries(manager, Some(user.id()))?;
    Ok(records.into_iter().map(Timesheet::from_object).collect())
}

/// Changes the records of the user who is signed in.
pub(crate) struct Writer<'a> {
    pub(crate) services: &'a Services,
    pub(crate) user: &'a User,
    records: TimesheetService,
}

impl<'a> Writer<'a> {
    pub(crate) fn new(
        services: &'a Services,
        request: &RequestHandle,
        user: &'a User,
    ) -> Result<Self, Throwable> {
        Ok(Self {
            services,
            user,
            records: services.timesheet_service(request, user)?,
        })
    }

    /// `findOwnEntry($user, $id)`.
    pub(crate) fn find(&self, id: i64) -> Result<Option<Timesheet>, Thrown> {
        let manager = self.services.database.manager()?;
        let record = run_now(manager.find(TIMESHEET, id.into()))?;
        let Some(record) = record.map(Timesheet::from_object) else {
            return Ok(None);
        };
        let owner = record.user()?.map(|user| id_of(&user)).transpose()?;
        Ok((owner.flatten() == Some(self.user.id())).then_some(record))
    }

    /// `createNew($user)`.
    fn create(&self) -> Result<Timesheet, Failure> {
        let account = load(&self.services.database, self.user)?;
        let account = account.ok_or_else(|| Thrown::new("LogicException", "No user.", 0))?;
        let record = Timesheet::new(&account)?;
        self.records.prepare(&record, &PhpArray::new())?;
        Ok(record)
    }

    /// `start()` and `add()`: a record without an end runs.
    pub(crate) fn add(
        &self,
        input: &Input,
        begin: Option<&DateTimeImmutable>,
        end: Option<&DateTimeImmutable>,
    ) -> Result<(), Failure> {
        let record = self.create()?;
        if let Some(begin) = begin {
            record.set_begin(begin)?;
        }
        if end.is_some() {
            record.set_end(end)?;
        }
        self.apply(&record, input)?;
        Ok(self.records.save(&record)?)
    }

    /// `update()`.
    pub(crate) fn update(
        &self,
        record: &Timesheet,
        input: &Input,
        begin: Option<&DateTimeImmutable>,
        end: Option<&DateTimeImmutable>,
    ) -> Result<(), Failure> {
        for tag in record.tags()? {
            record.remove_tag(&tag)?;
        }
        self.apply(record, input)?;
        if let Some(begin) = begin {
            record.set_begin(begin)?;
        }
        if end.is_some() {
            record.set_end(end)?;
        }
        self.records.validate(record)?;
        Ok(self.records.save(record)?)
    }

    /// `continueEntry()`: a new record with the work of an old one.
    pub(crate) fn restart(&self, source: &Timesheet) -> Result<(), Failure> {
        let record = self.create()?;
        record.copy_work(source)?;
        // An empty text is not the same as no text.
        let description = read(source.object(), "description")?;
        write(record.object(), "description", description)?;
        for tag in source.tags()? {
            record.add_tag(&tag)?;
        }
        if let Some(mode) = source.billable_mode()? {
            record.set_billable_mode(mode)?;
        }
        Ok(self.records.restart(&record, source)?)
    }

    /// `stopTimesheet()`.
    pub(crate) fn stop(&self, record: &Timesheet) -> Result<(), Failure> {
        Ok(self.records.stop(record)?)
    }

    /// `apply($timesheet, $input)`.
    fn apply(&self, record: &Timesheet, input: &Input) -> Result<(), Failure> {
        record.set_project(&input.project)?;
        record.set_activity(&input.activity)?;
        record.set_description(Some(&input.description))?;
        for tag in input.tags.iter().chain(&self.new_tags(&input.new_tags)?) {
            record.add_tag(tag)?;
        }
        let value = record.value();
        if self.services.is_granted_on("edit_billable", &value)? {
            record.set_billable_mode(input.billable)?;
        }
        Ok(())
    }

    /// `createTags($names)`: a new tag is stored with the record.
    fn new_tags(&self, names: &[String]) -> Result<Vec<Object>, Failure> {
        if names.is_empty() || !self.services.is_granted("create_tag")? {
            return Ok(Vec::new());
        }
        let manager = self.services.database.manager()?;
        let tags = names.iter().take(MOST_NEW_TAGS).map(|name| {
            let repository = manager.get_repository(TAG)?;
            let criteria = php_array!["name" => name.as_str()];
            if let Some(known) = run_now(repository.find_one_by(&criteria, None))? {
                return Ok(known);
            }
            let tag = construct(TAG, &[])?;
            write(&tag, "name", name.as_str().into())?;
            Ok(tag)
        });
        Ok(tags.collect::<Result<Vec<_>, Thrown>>()?)
    }

    /// `findRunningEntryById()`, if the user has the permission for it.
    pub(crate) fn running(
        &self,
        id: i64,
        permission: &str,
    ) -> Result<Option<Timesheet>, Throwable> {
        let manager = self.services.database.manager().map_err(throwable)?;
        for record in running(manager, self.user).map_err(throwable)? {
            if record.id().map_err(throwable)? == Some(id) {
                let is_granted = self.services.is_granted_on(permission, &record.value())?;
                return Ok(is_granted.then_some(record));
            }
        }
        Ok(None)
    }
}

/// `match ($billable)`: another text is the choice of the project.
pub(crate) fn billable_mode(name: &str) -> BillableMode {
    match name {
        "yes" => BillableMode::Yes,
        "no" => BillableMode::No,
        _ => BillableMode::Automatic,
    }
}
