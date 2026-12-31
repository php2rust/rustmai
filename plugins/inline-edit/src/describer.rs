//! `Service/EntryDescriber.php`: the values of the records that the user can
//! edit. A record that runs is not one of them.

use kimai_rs::date_time_factory::DateTimeFactory;
use kimai_rs::doctrine::entity::{id_of, read_text};
use kimai_rs::doctrine::mapping::TIMESHEET;
use kimai_rs::error::throwable;
use kimai_rs::timesheet::record::Timesheet;
use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::value::{Key, Object, PhpArray, Thrown, Value, php_array};
use php2rs_doctrine_orm::run_now::run_now;
use symfony_http_kernel::exception::Throwable;

use crate::editor::{Editor, MINUTE};

/// The most records of one answer.
const MOST_RECORDS: usize = 500;

/// The id and the name of a project or an activity.
fn id_and_name(entity: Option<&Object>) -> Result<(i64, String), Thrown> {
    let Some(entity) = entity else {
        return Ok((0, String::new()));
    };
    let id = id_of(entity)?.unwrap_or_default();
    Ok((id, read_text(entity, "name")?))
}

impl Editor<'_> {
    /// `isEditable($user, $entry)`: a finished record of the user.
    fn is_editable(&self, record: &Timesheet) -> Result<bool, Throwable> {
        let owner = || {
            Ok(record
                .user()?
                .map(|user| id_of(&user))
                .transpose()?
                .flatten())
        };
        let is_own = owner().map_err(|error: Thrown| throwable(error))? == Some(self.user.id());
        if !is_own || record.is_running().map_err(throwable)? {
            return Ok(false);
        }
        self.options.services.is_granted_on("edit", &record.value())
    }

    /// `findEditable($user, $id)`.
    pub(crate) fn find(&self, id: i64) -> Result<Option<Timesheet>, Throwable> {
        if id <= 0 {
            return Ok(None);
        }
        let manager = self
            .options
            .services
            .database
            .manager()
            .map_err(throwable)?;
        let record = run_now(manager.find(TIMESHEET, id.into())).map_err(throwable)?;
        match record.map(Timesheet::from_object) {
            Some(record) if self.is_editable(&record)? => Ok(Some(record)),
            _ => Ok(None),
        }
    }

    /// `describe($user, $ids)`.
    pub(crate) fn describe(&self, ids: &[i64]) -> Result<PhpArray, Throwable> {
        let mut wanted: Vec<i64> = Vec::new();
        for id in ids {
            if !wanted.contains(id) && wanted.len() < MOST_RECORDS {
                wanted.push(*id);
            }
        }
        let find = || {
            let manager = self.options.services.database.manager()?;
            let repository = manager.get_repository(TIMESHEET)?;
            let ids = PhpArray::list(wanted.iter().copied().map(Value::Int));
            run_now(repository.find_by(&php_array!["id" => ids], None, None, None))
        };
        let mut entries = PhpArray::new();
        for record in find().map_err(throwable)? {
            let record = Timesheet::from_object(record);
            let Some(begin) = record.begin().map_err(throwable)? else {
                continue;
            };
            if self.is_editable(&record)? {
                let id = record.id().map_err(throwable)?.unwrap_or_default();
                let fields = self.fields(&record)?;
                let entry = self.entry(&record, &begin, &fields).map_err(throwable)?;
                entries.insert(Key::Int(id), entry.into());
            }
        }
        Ok(entries)
    }

    /// `describeEntry($entry, $begin, $timezone)`.
    fn entry(
        &self,
        record: &Timesheet,
        begin: &DateTimeImmutable,
        fields: &[&'static str],
    ) -> Result<PhpArray, Thrown> {
        let zone = DateTimeFactory::for_user(self.user)?
            .date("now")?
            .get_timezone();
        let begin = begin.set_timezone(&zone);
        let end = record
            .end()?
            .map(|end| end.set_timezone(&zone).format("H:i"));
        let (project_id, project_name) = id_and_name(record.project()?.as_ref())?;
        let (activity_id, activity_name) = id_and_name(record.activity()?.as_ref())?;
        let tags = record.tag_names()?.into_iter().map(Value::from);
        Ok(php_array![
            "date" => begin.format("Y-m-d"),
            "begin" => begin.format("H:i"),
            "end" => end.unwrap_or_default(),
            "duration" => record.duration()?.unwrap_or_default() / MINUTE,
            "break" => record.pause()? / MINUTE,
            "description" => record.description()?,
            "projectId" => project_id,
            "projectName" => project_name,
            "activityId" => activity_id,
            "activityName" => activity_name,
            "tags" => PhpArray::list(tags),
            "billable" => record.is_billable()?,
            "fields" => PhpArray::list(fields.iter().copied().map(Value::from)),
        ])
    }
}
