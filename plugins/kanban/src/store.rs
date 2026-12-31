//! `Entity/` and `Repository/`: the tables of the plugin.

use kimai_rs::doctrine::RequestDatabase;
use kimai_rs::doctrine::entity::text;
use php2rs_compatibility_tools::value::ops::to_int;
use php2rs_compatibility_tools::value::{Key, PhpArray, Thrown, Value, php_array};

/// All values of the tasks.
const TASKS: &str = include_str!("tasks.sql");
/// The order of the lists on a board, and of the tasks in a list.
const ORDER: &str = "ORDER BY list.position, task.position";

fn column(row: &PhpArray, name: &str) -> Value {
    row.get(&Key::from(name)).cloned().unwrap_or_default()
}

fn column_text(row: &PhpArray, name: &str) -> String {
    text(&column(row, name)).unwrap_or_default()
}

fn column_id(row: &PhpArray, name: &str) -> Option<i64> {
    let id = column(row, name);
    (!id.is_null()).then(|| to_int(&id))
}

/// A value that can be missing.
pub(crate) fn or_null(value: Option<impl Into<Value>>) -> Value {
    value.map_or(Value::Null, Into::into)
}

/// Adds a row, and gives its number.
pub(crate) fn insert(
    database: &RequestDatabase,
    sql: &str,
    parameters: &PhpArray,
) -> Result<i64, Thrown> {
    database.execute(sql, parameters)?;
    let rows = database.rows("SELECT LAST_INSERT_ID() AS id", &PhpArray::new())?;
    Ok(rows.first().map_or(0, |row| to_int(&column(row, "id"))))
}

/// The place after the last row, of which the query gives the place.
pub(crate) fn next_position(
    database: &RequestDatabase,
    sql: &str,
    parent: i64,
) -> Result<i64, Thrown> {
    let rows = database.rows(sql, &php_array![parent])?;
    let last = rows.first().and_then(|row| column_id(row, "position"));
    Ok(last.map_or(0, |last| last + 1))
}

/// Moves a row to a place among the others, and gives each its number.
/// `sql` changes the place of one row.
pub(crate) fn reorder(
    database: &RequestDatabase,
    sql: &str,
    mut others: Vec<i64>,
    (id, position): (i64, i64),
) -> Result<(), Thrown> {
    let position = usize::try_from(position).unwrap_or_default();
    others.insert(position.min(others.len()), id);
    for (position, id) in (0_i64..).zip(others) {
        database.execute(sql, &php_array![position, id])?;
    }
    Ok(())
}

/// `Board`: the board of a project.
pub(crate) struct Board {
    pub(crate) id: i64,
    pub(crate) title: String,
    pub(crate) activity: Option<i64>,
    pub(crate) project: i64,
}

impl Board {
    fn find(database: &RequestDatabase, name: &str, id: i64) -> Result<Option<Self>, Thrown> {
        let sql = format!("SELECT * FROM kimai_kanban_boards WHERE {name} = ?");
        let rows = database.rows(&sql, &php_array![id])?;
        Ok(rows.first().map(|row| Self {
            id: to_int(&column(row, "id")),
            title: column_text(row, "title"),
            activity: column_id(row, "activity_id"),
            project: to_int(&column(row, "project_id")),
        }))
    }

    pub(crate) fn with_id(database: &RequestDatabase, id: i64) -> Result<Option<Self>, Thrown> {
        Self::find(database, "id", id)
    }

    /// `findByProject($project)`.
    pub(crate) fn of_project(
        database: &RequestDatabase,
        project: i64,
    ) -> Result<Option<Self>, Thrown> {
        Self::find(database, "project_id", project)
    }
}

/// `TaskList`: a column of a board.
pub(crate) struct List {
    pub(crate) id: i64,
    pub(crate) board: i64,
    pub(crate) title: String,
    pub(crate) color: Option<String>,
}

impl List {
    fn of(row: &PhpArray) -> Self {
        Self {
            id: to_int(&column(row, "id")),
            board: to_int(&column(row, "board_id")),
            title: column_text(row, "title"),
            color: text(&column(row, "color")),
        }
    }

    pub(crate) fn with_id(database: &RequestDatabase, id: i64) -> Result<Option<Self>, Thrown> {
        let sql = "SELECT * FROM kimai_kanban_lists WHERE id = ?";
        Ok(database.rows(sql, &php_array![id])?.first().map(Self::of))
    }

    /// `Board::getLists()`.
    pub(crate) fn all(database: &RequestDatabase, board: i64) -> Result<Vec<Self>, Thrown> {
        let sql = "SELECT * FROM kimai_kanban_lists WHERE board_id = ? ORDER BY position";
        let rows = database.rows(sql, &php_array![board])?;
        Ok(rows.iter().map(Self::of).collect())
    }

    /// `Board::addList($list)`.
    pub(crate) fn add(
        database: &RequestDatabase,
        board: i64,
        title: &str,
        position: i64,
    ) -> Result<i64, Thrown> {
        let sql = "INSERT INTO kimai_kanban_lists (board_id, title, position) VALUES (?, ?, ?)";
        insert(database, sql, &php_array![board, title, position])
    }
}

/// `Task`: a card.
pub(crate) struct Task {
    pub(crate) id: i64,
    pub(crate) list: i64,
    pub(crate) list_title: String,
    pub(crate) board: i64,
    pub(crate) title: String,
    pub(crate) description: Option<String>,
    pub(crate) position: i64,
    /// The first day, the day when it must be ready, and the last day.
    pub(crate) dates: [Option<String>; 3],
    pub(crate) is_done: bool,
    /// The record that runs.
    pub(crate) running: Option<i64>,
    /// The number of ready items of the checklist, and of all.
    pub(crate) progress: (i64, i64),
    /// The seconds of all records.
    pub(crate) worked: i64,
}

impl Task {
    fn of(row: &PhpArray) -> Self {
        let number = |name| to_int(&column(row, name));
        Self {
            id: number("id"),
            list: number("list_id"),
            list_title: column_text(row, "list_title"),
            board: number("board_id"),
            title: column_text(row, "title"),
            description: text(&column(row, "description")),
            position: number("position"),
            dates: ["start_date", "due_date", "end_date"].map(|name| text(&column(row, name))),
            is_done: column(row, "is_done").is_truthy(),
            running: column_id(row, "active_timesheet_id"),
            progress: (number("done"), number("total")),
            worked: number("worked"),
        }
    }

    pub(crate) fn with_id(database: &RequestDatabase, id: i64) -> Result<Option<Self>, Thrown> {
        let sql = format!("{TASKS} WHERE task.id = ?");
        Ok(database.rows(&sql, &php_array![id])?.first().map(Self::of))
    }

    /// `findByBoard($board)`.
    pub(crate) fn of_board(database: &RequestDatabase, board: i64) -> Result<Vec<Self>, Thrown> {
        let sql = format!("{TASKS} WHERE list.board_id = ? {ORDER}");
        let rows = database.rows(&sql, &php_array![board])?;
        Ok(rows.iter().map(Self::of).collect())
    }

    /// `getChecklistProgress()`.
    pub(crate) fn progress_value(&self) -> PhpArray {
        let (done, total) = self.progress;
        php_array!["done" => done, "total" => total]
    }
}

/// `ChecklistItem`: a line of the checklist.
pub(crate) struct Item {
    pub(crate) id: i64,
    pub(crate) task: i64,
    pub(crate) text: String,
    pub(crate) is_checked: bool,
    pub(crate) parent: Option<i64>,
}

impl Item {
    fn of(row: &PhpArray) -> Self {
        Self {
            id: to_int(&column(row, "id")),
            task: to_int(&column(row, "task_id")),
            text: column_text(row, "text"),
            is_checked: column(row, "is_checked").is_truthy(),
            parent: column_id(row, "parent_id"),
        }
    }

    pub(crate) fn with_id(database: &RequestDatabase, id: i64) -> Result<Option<Self>, Thrown> {
        let sql = "SELECT * FROM kimai_kanban_checklist_items WHERE id = ?";
        Ok(database.rows(sql, &php_array![id])?.first().map(Self::of))
    }

    /// `Task::getChecklistItems()`.
    pub(crate) fn all(database: &RequestDatabase, task: i64) -> Result<Vec<Self>, Thrown> {
        let sql = "SELECT * FROM kimai_kanban_checklist_items WHERE task_id = ? ORDER BY position";
        let rows = database.rows(sql, &php_array![task])?;
        Ok(rows.iter().map(Self::of).collect())
    }

    /// The values for the script.
    pub(crate) fn value(&self) -> PhpArray {
        php_array![
            "id" => self.id,
            "text" => self.text.as_str(),
            "checked" => self.is_checked,
        ]
    }
}

/// `TaskAttachment`: a picture.
pub(crate) struct Attachment {
    pub(crate) id: i64,
    pub(crate) file: String,
    pub(crate) name: String,
    pub(crate) mime_type: String,
    pub(crate) size: i64,
}

impl Attachment {
    fn of(row: &PhpArray) -> Self {
        Self {
            id: to_int(&column(row, "id")),
            file: column_text(row, "filename"),
            name: column_text(row, "original_name"),
            mime_type: column_text(row, "mime_type"),
            size: to_int(&column(row, "size")),
        }
    }

    pub(crate) fn with_id(database: &RequestDatabase, id: i64) -> Result<Option<Self>, Thrown> {
        let sql = "SELECT * FROM kimai_kanban_task_attachments WHERE id = ?";
        Ok(database.rows(sql, &php_array![id])?.first().map(Self::of))
    }

    /// `Task::getAttachments()`: the newest one first.
    pub(crate) fn all(database: &RequestDatabase, task: i64) -> Result<Vec<Self>, Thrown> {
        let sql = "SELECT * FROM kimai_kanban_task_attachments \
                   WHERE task_id = ? ORDER BY created_at DESC";
        let rows = database.rows(sql, &php_array![task])?;
        Ok(rows.iter().map(Self::of).collect())
    }
}
