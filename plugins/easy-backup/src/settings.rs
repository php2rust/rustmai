//! `Configuration/EasyBackupConfiguration.php` and
//! `EventSubscriber/SystemConfigurationSubscriber.php`.

use kimai_rs::configuration::SystemConfiguration;
use kimai_rs::doctrine::entity::text;
use kimai_rs::system_setting::{Section, Setting};
use php2rs_compatibility_tools::value::Value;
use php2rs_compatibility_tools::value::ops::to_int;
use symfony_form::extension::core::types::{integer_type, text_type, textarea_type};
use symfony_validator::constraints::abstract_comparison::ComparisonOptions;
use symfony_validator::constraints::comparisons::GreaterThanOrEqual;
use symfony_validator::constraints::not_null::NotNull;
use symfony_validator::exception::Error;

const DUMP: &str = "easy_backup.setting_mysqldump_command";
const RESTORE: &str = "easy_backup.setting_mysql_restore_command";
const DIRECTORY: &str = "easy_backup.setting_backup_dir";
const PATHS: &str = "easy_backup.setting_paths_to_backup";
const AMOUNT: &str = "easy_backup.setting_backup_amount_max";
/// Keeps all backups.
const NO_LIMIT: i64 = -1;

/// `getConfigTreeBuilder()`.
pub(crate) fn usual() -> Vec<(&'static str, Value)> {
    vec![
        (DUMP, include_str!("../commands/dump.txt").trim_end().into()),
        (
            RESTORE,
            include_str!("../commands/restore.txt").trim_end().into(),
        ),
        (DIRECTORY, "var/easy_backup/".into()),
        (
            PATHS,
            include_str!("../commands/paths.txt").trim_end().into(),
        ),
    ]
}

/// `onSystemConfiguration($event)`.
pub(crate) fn section() -> Result<Section, Error> {
    let field = |name, class| Setting::new(name, class).optional();
    let at_least = GreaterThanOrEqual::new(ComparisonOptions {
        value: NO_LIMIT.into(),
        ..ComparisonOptions::default()
    })?;
    let amount = field(AMOUNT, integer_type::CLASS)
        .rule(NotNull::default_constraint())
        .rule(at_least)
        .default(NO_LIMIT)
        .option("help", "help.easy_backup.setting_backup_amount_max");
    let settings = vec![
        field(DUMP, text_type::CLASS),
        field(RESTORE, text_type::CLASS),
        field(DIRECTORY, text_type::CLASS),
        field(PATHS, textarea_type::CLASS),
        amount,
    ];
    Ok(Section::new("easy_backup_config", settings))
}

/// `EasyBackupConfiguration`.
#[derive(Debug, Clone)]
pub(crate) struct Settings {
    pub(crate) dump_command: String,
    pub(crate) restore_command: String,
    /// From the folder of the program.
    pub(crate) directory: String,
    pub(crate) paths: Vec<String>,
    /// How many backups stay, if there is a limit.
    pub(crate) amount: Option<usize>,
}

impl Settings {
    pub(crate) fn new(configuration: &SystemConfiguration) -> Self {
        let find = |name| text(&configuration.find(name)).unwrap_or_default();
        let paths = find(PATHS).replace("\r\n", "\n").replace('\r', "\n");
        let paths = paths.split('\n').map(str::trim);
        Self {
            dump_command: find(DUMP),
            restore_command: find(RESTORE),
            directory: find(DIRECTORY),
            // An empty line is not the complete folder of the program.
            paths: paths
                .filter(|path| !path.is_empty())
                .map(str::to_owned)
                .collect(),
            amount: usize::try_from(to_int(&configuration.find(AMOUNT)))
                .ok()
                .filter(|amount| *amount > 0),
        }
    }
}
