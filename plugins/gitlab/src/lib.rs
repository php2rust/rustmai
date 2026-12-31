//! A port of [`GitLabBundle`](https://github.com/LibreCodeCoop/GitLabBundle).
//!
//! Sends the time of an issue to `GitLab` when a time record for it changes.
//!
//! In Kimai, a change of a record ends with an error page when the server
//! refuses the time, although the record is stored. Here the log has a warning.

use kimai_rs::configuration::SystemConfiguration;
use kimai_rs::doctrine::RequestDatabase;
use kimai_rs::doctrine::entity::{related, text};
use kimai_rs::own_field::{self, OwnField, Owner};
use kimai_rs::plugin::{Event, Kind, Metadata, Moment, Plugin};
use kimai_rs::system_setting::{Section, Setting};
use kimai_rs::twig::translator::Messages;
use php2rs_compatibility_tools::value::ops::to_int;
use php2rs_compatibility_tools::value::{Object, PhpArray, Thrown, Value, php_array};
use symfony_form::extension::core::types::{integer_type, text_type, url_type};
use symfony_http_client::contracts::HttpClientInterface as _;
use symfony_http_client::http_client::HttpClient;
use symfony_validator::exception::Error as ValidatorError;

kimai_rs::plugin_translations!();

/// The settings.
const TOKEN: &str = "gitlab_private_token";
const ADDRESS: &str = "gitlab_instance_base_url";
/// The own fields.
const ISSUE: &str = "gitlab_issue_id";
const PROJECT: &str = "gitlab_project_id";
/// The defaults of Symfony for the connections of the HTTP client.
const MAX_CONNECTIONS: i64 = 6;
const MAX_PUSHES: i64 = 50;
const MINUTE: i64 = 60;
const HOUR: i64 = 3600;

/// The value of an own field.
fn own_value(entity: &Object, name: &str) -> Result<Option<Value>, Thrown> {
    let field = own_field::field(entity, name)?;
    field.as_ref().map(own_field::value).transpose()
}

/// `sumDuration($projectId, $issueId)`.
fn seconds(database: &RequestDatabase, project: &Value, issue: &Value) -> Result<i64, Thrown> {
    let rows = database.rows(
        "SELECT COALESCE(SUM(t.duration), 0) AS duration FROM kimai2_timesheet t \
         INNER JOIN kimai2_timesheet_meta tm ON tm.timesheet_id = t.id \
         INNER JOIN kimai2_projects_meta pm ON pm.project_id = t.project_id \
         WHERE tm.name = ? AND tm.value = ? AND pm.name = ? AND pm.value = ?",
        &php_array![
            ISSUE,
            text(issue).unwrap_or_default(),
            PROJECT,
            text(project).unwrap_or_default(),
        ],
    )?;
    let sum = rows.first().and_then(|row| row.values().next());
    Ok(sum.map_or(0, to_int))
}

/// `secondsToHuman($totalDuration)`, such as `2h30m`.
fn duration(seconds: i64) -> String {
    let (hours, minutes) = (seconds / HOUR, seconds % HOUR / MINUTE);
    let mut text = String::new();
    if hours > 0 {
        text.push_str(&hours.to_string());
        text.push('h');
    }
    if minutes > 0 {
        text.push_str(&minutes.to_string());
        text.push('m');
    }
    text
}

/// `updateSpend($projectId, $issueId, $totalDuration)`: removes the time of the
/// issue and adds the sum.
fn send(address: &str, token: &str, seconds: i64) -> Result<(), String> {
    let client = HttpClient::create(PhpArray::new(), MAX_CONNECTIONS, MAX_PUSHES);
    let client = client.map_err(|error| error.to_string())?;
    let duration = duration(seconds);
    for action in [
        "reset_spent_time",
        &format!("add_spent_time?duration={duration}"),
    ] {
        let options = php_array!["headers" => php_array!["PRIVATE-TOKEN" => token]];
        let address = format!("{address}/{action}");
        let status = client
            .request("POST", address.as_bytes(), options)
            .and_then(|response| response.get_status_code())
            .map_err(|error| error.to_string())?;
        if status >= 300 {
            return Err(format!("the server answered with the status {status}"));
        }
    }
    Ok(())
}

/// Sends the time of the issue of a record.
fn update(
    configuration: &SystemConfiguration,
    database: &RequestDatabase,
    record: &Object,
) -> Result<(), Thrown> {
    let Some(token) = text(&configuration.find(TOKEN)).filter(|token| !token.is_empty()) else {
        return Ok(());
    };
    let Some(issue) = own_value(record, ISSUE)?.filter(|issue| to_int(issue) > 0) else {
        return Ok(());
    };
    let Some(project) = related(record, "project")? else {
        return Ok(());
    };
    let Some(project) = own_value(&project, PROJECT)? else {
        return Ok(());
    };
    let seconds = seconds(database, &project, &issue)?;
    if seconds > 0 {
        let server = text(&configuration.find(ADDRESS)).unwrap_or_default();
        let (project, issue) = (to_int(&project), to_int(&issue));
        let address = format!("{server}/api/v4/projects/{project}/issues/{issue}");
        if let Err(error) = send(&address, &token, seconds) {
            tracing::warn!("the time for the issue {issue} is not in GitLab: {error}");
        }
    }
    Ok(())
}

/// The plugin.
pub struct GitLab;

impl Plugin for GitLab {
    fn metadata(&self) -> Metadata {
        Metadata {
            id: "GitLabBundle",
            name: "GitLab integration",
            description: env!("CARGO_PKG_DESCRIPTION"),
            version: env!("CARGO_PKG_VERSION"),
            homepage: env!("CARGO_PKG_HOMEPAGE"),
        }
    }

    fn translations(&self) -> &'static [Messages] {
        TRANSLATIONS
    }

    fn change_system_settings(&self, sections: &mut Vec<Section>) -> Result<(), ValidatorError> {
        let token = Setting::new(TOKEN, text_type::CLASS)
            .label("gitlab.private_token")
            .option("help", "help.gitlab.private_token");
        // Symfony 6.4 completes an address without a protocol.
        let address = Setting::new(ADDRESS, url_type::CLASS)
            .label("gitlab.instance_base_url")
            .option("default_protocol", "http");
        sections.push(Section::new("gitlab", vec![token, address]));
        Ok(())
    }

    fn own_fields(
        &self,
        configuration: &SystemConfiguration,
        owner: Owner,
        _: &Object,
    ) -> Result<Vec<OwnField>, Thrown> {
        let (name, label) = match owner {
            Owner::Project => (PROJECT, "GitLab project ID"),
            Owner::Timesheet => (ISSUE, "GitLab issue ID"),
            _ => return Ok(Vec::new()),
        };
        if !configuration.find(TOKEN).is_truthy() {
            return Ok(Vec::new());
        }
        Ok(vec![OwnField {
            label: Some(label.to_owned()),
            ..OwnField::new(name, integer_type::CLASS)
        }])
    }

    fn on_event(&self, event: &Event<'_>) -> Result<(), Thrown> {
        let is_change = matches!(
            event.moment,
            Moment::CreatePost
                | Moment::UpdatePost
                | Moment::DuplicatePost
                | Moment::StopPost
                | Moment::Delete
        );
        if event.kind != Kind::Timesheet || !is_change {
            return Ok(());
        }
        let Some(services) = event.services() else {
            return Ok(());
        };
        let mut records = event.records.iter();
        records.try_for_each(|record| update(&services.configuration, event.database, record))
    }
}
