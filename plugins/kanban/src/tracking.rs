//! `Service/TaskTimeTrackingService.php`: the records of the tasks.

use kimai_rs::doctrine::RequestDatabase;
use kimai_rs::doctrine::mapping::{ACTIVITY, PROJECT, TIMESHEET};
use kimai_rs::timesheet::record::Timesheet;
use kimai_rs::user::User;
use kimai_rs::user::external::load;
use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::value::ops::to_int;
use php2rs_compatibility_tools::value::{Key, PhpArray, Thrown, Value, php_array};
use php2rs_doctrine_orm::run_now::run_now;

use crate::store::{Board, Task, or_null};

const RUNS: &str = "kanban.task.already_running";
const NO_ACTIVITY: &str = "kanban.board.no_activity";
const OTHER_RUNS: &str = "kanban.task.other_record_running";
const IS_RUNNING: &str = "kanban.task.log.cannot_delete_running";

/// The result of a change, or the key of the reason why it is refused.
type Outcome = Result<Result<(), &'static str>, Thrown>;

/// Changes the records of a task.
pub(crate) struct Tracking<'a> {
    pub(crate) database: &'a RequestDatabase,
    pub(crate) task: &'a Task,
}

impl Tracking<'_> {
    /// The record with this number.
    pub(crate) fn record(&self, id: i64) -> Result<Option<Timesheet>, Thrown> {
        let manager = self.database.manager()?;
        let record = run_now(manager.find(TIMESHEET, id.into()))?;
        Ok(record.map(Timesheet::from_object))
    }

    /// `getTimesheets()`.
    pub(crate) fn records(&self) -> Result<Vec<Timesheet>, Thrown> {
        let sql = "SELECT timesheet_id FROM kimai_kanban_task_timesheets \
                   WHERE task_id = ? ORDER BY timesheet_id";
        let mut records = Vec::new();
        for row in self.database.rows(sql, &php_array![self.task.id])? {
            let id = row.get(&Key::from("timesheet_id")).map_or(0, to_int);
            records.extend(self.record(id)?);
        }
        Ok(records)
    }

    /// Stores a new record of the task, or gives nothing if the board has no
    /// activity.
    fn add(
        &self,
        user: &User,
        begin: &DateTimeImmutable,
        end: Option<&DateTimeImmutable>,
    ) -> Result<Option<i64>, Thrown> {
        let board = Board::with_id(self.database, self.task.board)?;
        let Some((project, activity)) =
            board.and_then(|board| Some((board.project, board.activity?)))
        else {
            return Ok(None);
        };
        let manager = self.database.manager()?;
        let find = |class, id: i64| {
            run_now(manager.find(class, id.into()))?
                .ok_or_else(|| Thrown::new("LogicException", "The board has no project.", 0))
        };
        let account = load(self.database, user)?;
        let account = account.ok_or_else(|| Thrown::new("LogicException", "No user.", 0))?;
        let record = Timesheet::new(&account)?;
        record.set_activity(&find(ACTIVITY, activity)?)?;
        record.set_project(&find(PROJECT, project)?)?;
        record.set_begin(begin)?;
        if let Some(end) = end {
            record.set_end(Some(end))?;
            record.set_duration(Some(end.get_timestamp() - begin.get_timestamp()))?;
        }
        record.set_description(Some(&self.task.title))?;
        self.database.store(record.object())?;
        let id = record.id()?;
        if let Some(id) = id {
            let sql =
                "INSERT INTO kimai_kanban_task_timesheets (task_id, timesheet_id) VALUES (?, ?)";
            self.database.execute(sql, &php_array![self.task.id, id])?;
        }
        Ok(id)
    }

    fn set_running(&self, record: Option<i64>) -> Result<(), Thrown> {
        let sql = "UPDATE kimai_kanban_tasks SET active_timesheet_id = ? WHERE id = ?";
        let record = or_null(record);
        self.database
            .execute(sql, &php_array![record, self.task.id])?;
        Ok(())
    }

    /// Does a change with all its parts, or with none.
    fn at_once(&self, change: impl FnOnce() -> Outcome) -> Outcome {
        let manager = self.database.manager()?;
        run_now(manager.begin_transaction())?;
        let result = change();
        if matches!(result, Ok(Ok(()))) {
            run_now(manager.commit())?;
        } else {
            run_now(manager.rollback())?;
        }
        result
    }

    /// `start($task, $user)`.
    pub(crate) fn start(&self, user: &User) -> Outcome {
        if self.task.running.is_some() {
            return Ok(Err(RUNS));
        }
        let board = Board::with_id(self.database, self.task.board)?;
        if board.is_none_or(|board| board.activity.is_none()) {
            return Ok(Err(NO_ACTIVITY));
        }
        let sql = "SELECT id FROM kimai2_timesheet WHERE user = ? AND end_time IS NULL LIMIT 1";
        if !self.database.rows(sql, &php_array![user.id()])?.is_empty() {
            return Ok(Err(OTHER_RUNS));
        }
        self.at_once(|| {
            let id = self.add(user, &DateTimeImmutable::now(), None)?;
            self.set_running(id)?;
            Ok(Ok(()))
        })
    }

    /// `pause($task)`.
    pub(crate) fn pause(&self) -> Outcome {
        let running = self.task.running.map(|id| self.record(id)).transpose()?;
        let Some(record) = running.flatten() else {
            return Ok(Ok(()));
        };
        let end = DateTimeImmutable::now();
        record.set_end(Some(&end))?;
        let begin = record.begin()?.map(|begin| begin.get_timestamp());
        record.set_duration(begin.map(|begin| end.get_timestamp() - begin))?;
        self.at_once(|| {
            self.database.store(record.object())?;
            self.set_running(None)?;
            Ok(Ok(()))
        })
    }

    /// `logManual($task, $user, $begin, $end)`.
    pub(crate) fn log(
        &self,
        user: &User,
        begin: &DateTimeImmutable,
        end: &DateTimeImmutable,
    ) -> Outcome {
        self.at_once(|| {
            let id = self.add(user, begin, Some(end))?;
            Ok(id.map(|_| ()).ok_or(NO_ACTIVITY))
        })
    }

    /// `deleteLog($task, $timesheet)`.
    pub(crate) fn delete(&self, record: &Timesheet) -> Outcome {
        if self.task.running.is_some() && self.task.running == record.id()? {
            return Ok(Err(IS_RUNNING));
        }
        self.database.remove(record.object())?;
        Ok(Ok(()))
    }

    /// `timeLog`: the records, the newest one first.
    pub(crate) fn value(&self) -> Result<PhpArray, Thrown> {
        let format = |date: Option<DateTimeImmutable>| date.map(|date| date.format("Y-m-d\\TH:i"));
        let mut logs = Vec::new();
        for record in self.records()? {
            let end = format(record.end()?);
            let duration = if end.is_some() {
                record.duration()?.unwrap_or_default().into()
            } else {
                Value::Null
            };
            let begin = format(record.begin()?);
            let is_running = end.is_none();
            let log = php_array![
                "id" => or_null(record.id()?),
                "begin" => or_null(begin.clone()),
                "end" => or_null(end),
                "running" => is_running,
                "duration" => duration,
            ];
            logs.push((begin, log));
        }
        logs.sort_by(|(first, _), (second, _)| second.cmp(first));
        Ok(PhpArray::list(
            logs.into_iter().map(|(_, log)| Value::from(log)),
        ))
    }
}
