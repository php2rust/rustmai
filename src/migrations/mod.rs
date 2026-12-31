//! `migrations/`: makes the tables of an empty database, and changes the
//! tables of an older version.
//!
//! The statements of the files `migrations/Version*.sql` are the ones that
//! Kimai executes. The table `migration_versions` keeps the names that Kimai
//! uses, so the two programs can work with the same database.

pub mod data;
mod list;

use std::time::Instant;

use php2rs_compatibility_tools::value::{Key, PhpArray, Thrown, Value, php_array};
use php2rs_doctrine_dbal::driver::poll_now;
use php2rs_doctrine_dbal::{Connection, ParameterTypes};

pub use self::list::MIGRATIONS;
use crate::doctrine::{exception, rows};

/// The namespace of the migrations of Kimai.
const NAMESPACE: &str = "DoctrineMigrations\\";
/// The table with the executed migrations.
const VERSIONS_TABLE: &str = include_str!("../../migrations/migration_versions.sql");
/// The length of the column with the version.
const VERSION_LENGTH: i64 = 191;

/// A statement with its parameters.
#[derive(Debug)]
pub struct Statement {
    sql: String,
    parameters: PhpArray,
}

impl Statement {
    fn new(sql: impl Into<String>, parameters: impl IntoIterator<Item = Value>) -> Self {
        Self {
            sql: sql.into(),
            parameters: PhpArray::list(parameters),
        }
    }

    fn execute(&self, connection: &Connection) -> Result<(), Thrown> {
        let types = ParameterTypes::default();
        poll_now(connection.execute_statement(&self.sql, &self.parameters, &types))
            .ok_or_else(|| exception("the connection is not synchronous"))?
            .map_err(exception)?;
        Ok(())
    }
}

/// What a migration does with the rows that are in the tables.
#[derive(Debug, Default)]
pub struct Changes {
    /// The statements before the ones of the file.
    before: Vec<Statement>,
    /// The statements after the ones of the file.
    after: Vec<Statement>,
    /// What the administrator must know.
    warnings: Vec<String>,
}

/// Reads the tables and gives the statements for their rows.
type ReadChanges = fn(&Connection) -> Result<Changes, Thrown>;

/// One migration.
pub struct Migration {
    /// The time at which it was written.
    pub version: &'static str,
    /// The statements, one on each line.
    mariadb: &'static str,
    /// The statements for MySQL, where they are different.
    mysql: Option<&'static str>,
    /// The changes of the rows, if there are some.
    data: Option<ReadChanges>,
}

impl Migration {
    /// The name in the table with the executed migrations.
    pub fn name(&self) -> String {
        format!("{NAMESPACE}Version{}", self.version)
    }

    /// The statements that are the same for each database.
    pub fn statements(&self, is_mariadb: bool) -> impl Iterator<Item = &'static str> {
        let sql = self.mysql.filter(|_| !is_mariadb).unwrap_or(self.mariadb);
        sql.lines()
            .filter(|line| !line.is_empty() && !line.starts_with("--"))
    }

    /// Executes the migration, and gives its warnings and the number of its
    /// statements.
    fn execute(
        &self,
        connection: &Connection,
        is_mariadb: bool,
    ) -> Result<(Vec<String>, usize), Thrown> {
        let start = Instant::now();
        let changes = match self.data {
            Some(read) => read(connection)?,
            None => Changes::default(),
        };
        let statements = self
            .statements(is_mariadb)
            .map(|sql| Statement::new(sql, []));
        let mut count = 0;
        for statement in changes
            .before
            .into_iter()
            .chain(statements)
            .chain(changes.after)
        {
            statement.execute(connection)?;
            count += 1;
        }
        let milliseconds = i64::try_from(start.elapsed().as_millis()).unwrap_or(i64::MAX);
        Statement::new(
            "INSERT INTO migration_versions (version, executed_at, execution_time) \
             VALUES (?, UTC_TIMESTAMP(), ?)",
            [Value::from(self.name()), Value::from(milliseconds)],
        )
        .execute(connection)?;
        Ok((changes.warnings, count))
    }
}

/// What the program tells about a run.
pub enum Event<'a> {
    /// The migrations start. The last one is this one.
    Start(&'a str),
    /// The database has migrations that this program does not know.
    Unknown(&'a [String]),
    /// A warning of a migration.
    Warning(&'a str),
}

/// The result of a run.
#[derive(Debug, PartialEq, Eq)]
pub struct Summary {
    /// The number of executed migrations.
    pub migrations: usize,
    /// The number of executed statements.
    pub statements: usize,
}

/// The migrations of one database.
pub struct Migrator<'a> {
    connection: &'a Connection,
}

impl<'a> Migrator<'a> {
    /// The migrations of the database of this connection.
    pub const fn new(connection: &'a Connection) -> Self {
        Self { connection }
    }

    /// `ensureInitialized()`: makes the table with the executed migrations.
    /// Older versions of Doctrine made it with less columns, and kept only
    /// the time in the name of a version.
    fn prepare_table(&self) -> Result<(), Thrown> {
        let columns = rows(
            self.connection,
            "SELECT LOWER(COLUMN_NAME) AS name, CHARACTER_MAXIMUM_LENGTH AS size, \
             IS_NULLABLE AS nullable \
             FROM information_schema.COLUMNS \
             WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'migration_versions'",
            &PhpArray::new(),
        )?;
        let execute = |sql: &str| Statement::new(sql, []).execute(self.connection);
        if columns.is_empty() {
            return execute(VERSIONS_TABLE);
        }
        let find = |name: &str| {
            let is_column = |row: &&PhpArray| text(row, "name") == name;
            columns.iter().find(is_column)
        };
        if find("version").and_then(|row| text(row, "size").parse().ok()) != Some(VERSION_LENGTH) {
            execute("ALTER TABLE migration_versions MODIFY version VARCHAR(191) NOT NULL")?;
        }
        match find("executed_at") {
            None => {
                execute("ALTER TABLE migration_versions ADD executed_at DATETIME DEFAULT NULL")?;
            }
            Some(row) if text(row, "nullable") == "NO" => {
                execute("ALTER TABLE migration_versions MODIFY executed_at DATETIME DEFAULT NULL")?;
            }
            Some(_) => {}
        }
        if find("execution_time").is_none() {
            execute("ALTER TABLE migration_versions ADD execution_time INT DEFAULT NULL")?;
        }
        for migration in &MIGRATIONS {
            Statement::new(
                "UPDATE migration_versions SET version = ? WHERE version = ?",
                [
                    Value::from(migration.name()),
                    Value::from(migration.version),
                ],
            )
            .execute(self.connection)?;
        }
        Ok(())
    }

    /// The names of the executed migrations.
    fn executed(&self) -> Result<Vec<String>, Thrown> {
        let rows = rows(
            self.connection,
            "SELECT version FROM migration_versions ORDER BY version",
            &PhpArray::new(),
        )?;
        Ok(rows.iter().map(|row| text(row, "version")).collect())
    }

    /// The server is MariaDB, and not MySQL.
    fn is_mariadb(&self) -> Result<bool, Thrown> {
        let rows = rows(
            self.connection,
            "SELECT VERSION() AS version",
            &php_array![],
        )?;
        let version = rows.first().map(|row| text(row, "version"));
        Ok(version.is_some_and(|version| version.to_lowercase().contains("mariadb")))
    }

    /// Executes each migration that the database does not have. `listener`
    /// gets the messages at once.
    ///
    /// A server cannot undo a change of a table, so a run that stops leaves
    /// the migrations before the error, and the next run goes on from there.
    ///
    /// # Errors
    ///
    /// The database refuses a statement, or `listener` fails.
    pub fn migrate(
        &self,
        mut listener: impl FnMut(Event<'_>) -> Result<(), Thrown>,
    ) -> Result<Summary, Thrown> {
        self.prepare_table()?;
        let executed = self.executed()?;
        let is_known = |name: &String| MIGRATIONS.iter().any(|known| known.name() == *name);
        let unknown: Vec<String> = executed
            .iter()
            .filter(|name| !is_known(name))
            .cloned()
            .collect();
        if !unknown.is_empty() {
            listener(Event::Unknown(&unknown))?;
        }
        let mut summary = Summary {
            migrations: 0,
            statements: 0,
        };
        let open: Vec<&Migration> = MIGRATIONS
            .iter()
            .filter(|migration| !executed.contains(&migration.name()))
            .collect();
        let Some(last) = open.last() else {
            return Ok(summary);
        };
        listener(Event::Start(&last.name()))?;
        let is_mariadb = self.is_mariadb()?;
        for migration in open {
            let (warnings, count) =
                migration
                    .execute(self.connection, is_mariadb)
                    .map_err(|error| {
                        let message = format!("{}: {}", migration.name(), error.message);
                        Thrown::new(&error.class, message, 0)
                    })?;
            for warning in &warnings {
                listener(Event::Warning(warning))?;
            }
            summary.migrations += 1;
            summary.statements += count;
        }
        Ok(summary)
    }
}

/// A column of a row, as text.
fn text(row: &PhpArray, name: &str) -> String {
    let value = row.get(&Key::from(name)).and_then(Value::to_php_string);
    value.unwrap_or_default().to_string_lossy().into_owned()
}
