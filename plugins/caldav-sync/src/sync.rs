//! `Sync/CalendarSync.php`: writes the finished records into the calendar.
//!
//! A record that the calendar does not take waits in a file, and goes with the
//! next change.

use std::collections::BTreeMap;
use std::fmt::Display;
use std::fs;
use std::path::PathBuf;

use kimai_rs::doctrine::entity::{id, read_text, related};
use kimai_rs::doctrine::mapping::TIMESHEET;
use kimai_rs::http_client;
use kimai_rs::repository::{find_by_ids, objects};
use kimai_rs::services::Services;
use php2rs_compatibility_tools::value::url::rawurlencode;
use php2rs_compatibility_tools::value::{Object, PhpArray, Thrown, php_array};
use serde::{Deserialize, Serialize};
use symfony_http_client::contracts::HttpClientInterface as _;

use crate::client::Client;
use crate::event;
use crate::settings::Settings;

const PENDING_FILE: &str = "caldav-sync-pending.json";
/// The letters of an error in an alert.
const ERROR_LENGTH: usize = 300;
/// In seconds.
const ALERT_TIMEOUT: i64 = 3;

/// The records that wait.
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Pending {
    ids: Vec<i64>,
    failing: bool,
    error: Option<String>,
}

/// What a synchronisation did.
#[derive(Default)]
pub(crate) struct Counts {
    pub(crate) written: usize,
    pub(crate) unchanged: usize,
    pub(crate) deleted: usize,
}

/// A message to the administrator through ntfy.
struct Alert {
    title: &'static str,
    text: String,
    tag: &'static str,
    priority: &'static str,
}

/// The service for one request or command.
pub(crate) struct CalendarSync<'a> {
    services: &'a Services,
    settings: &'a Settings,
    client: Client<'a>,
    has_calendar: bool,
}

fn text(error: impl Display) -> String {
    error.to_string()
}

impl<'a> CalendarSync<'a> {
    pub(crate) fn new(services: &'a Services, settings: &'a Settings) -> Result<Self, String> {
        Ok(Self {
            services,
            settings,
            client: Client::new(settings)?,
            has_calendar: false,
        })
    }

    /// `flush()`: writes these records and those that wait.
    pub(crate) fn flush(&mut self, changed: &[i64]) -> Result<(), String> {
        let before = self.pending();
        let mut ids = changed.to_vec();
        for &id in &before.ids {
            if !ids.contains(&id) {
                ids.push(id);
            }
        }
        let mut after = Pending::default();
        for id in ids {
            if let Err(error) = self.sync_one(id) {
                after.ids.push(id);
                after.failing = true;
                after.error = Some(error);
            }
        }
        self.keep(&after, &before)
    }

    /// `syncAll($dryRun)`: the calendar gets all finished records, and loses
    /// the events of records that are not there.
    pub(crate) fn sync_all(&mut self, is_dry_run: bool) -> Result<Counts, String> {
        self.ensure_calendar(is_dry_run)?;
        let mut remote = BTreeMap::new();
        if self.has_calendar {
            let events = self.client.events()?.into_iter();
            let own = events.filter(|(resource, _)| event::is_own(resource));
            remote.extend(own.map(|(resource, data)| (resource, event::normalize(&data))));
        }
        let mut counts = Counts::default();
        for record in self.finished_records().map_err(text)? {
            let (Some(event), id) = self.event(&record).map_err(text)? else {
                continue;
            };
            let resource = event::resource_name(id);
            if remote.remove(&resource) == Some(event::normalize(&event)) {
                counts.unchanged += 1;
            } else {
                if !is_dry_run {
                    self.client.put(&resource, event)?;
                }
                counts.written += 1;
            }
        }
        for resource in remote.keys() {
            if !is_dry_run {
                self.client.delete(resource)?;
            }
            counts.deleted += 1;
        }
        if !is_dry_run {
            self.keep(&Pending::default(), &self.pending())?;
        }
        Ok(counts)
    }

    fn finished_records(&self) -> Result<Vec<Object>, Thrown> {
        let mut builder = self.services.database.manager()?.create_query_builder();
        builder
            .select(vec!["t".into()])?
            .from(TIMESHEET, "t", None)?
            .and_where(vec!["t.end IS NOT NULL".into()])?
            .add_order_by("t.begin", Some("ASC".into()))?;
        objects(&builder)
    }

    /// The event of a finished record of a wanted user, and the id.
    fn event(&self, record: &Object) -> Result<(Option<String>, i64), Thrown> {
        let user = related(record, "user")?;
        let user = user.map(|user| read_text(&user, "username")).transpose()?;
        let is_wanted = self.settings.has_user(&user.unwrap_or_default());
        let event = if is_wanted {
            event::build(self.services, self.settings, record)?
        } else {
            None
        };
        Ok((event, id(record)?))
    }

    /// `syncOne($id)`.
    fn sync_one(&mut self, id: i64) -> Result<(), String> {
        let find = |id| find_by_ids(self.services.database.manager()?, TIMESHEET, &[id], &[]);
        let records = find(id).map_err(text)?;
        let event = records.first().map(|record| self.event(record));
        let event = event.transpose().map_err(text)?;
        let resource = event::resource_name(id);
        if let Some((Some(event), _)) = event {
            self.ensure_calendar(false)?;
            self.client.put(&resource, event)
        } else {
            self.client.delete(&resource)
        }
    }

    /// `ensureCalendar($dryRun)`: makes the calendar when it is not there.
    fn ensure_calendar(&mut self, is_dry_run: bool) -> Result<(), String> {
        if self.has_calendar {
            return Ok(());
        }
        self.has_calendar = self.client.has_calendar()?;
        if !self.has_calendar && !is_dry_run {
            self.client.create_calendar()?;
            tracing::info!("caldav_sync: calendar created at {}", self.settings.url);
            self.has_calendar = true;
        }
        Ok(())
    }

    fn pending_file(&self) -> PathBuf {
        self.services.config().data_dir.join(PENDING_FILE)
    }

    /// `readPending()`.
    fn pending(&self) -> Pending {
        let content = fs::read(self.pending_file()).unwrap_or_default();
        serde_json::from_slice(&content).unwrap_or_default()
    }

    /// `writePending($failed, $error, $before)`.
    fn keep(&self, after: &Pending, before: &Pending) -> Result<(), String> {
        let count = after.ids.len();
        let error = after.error.as_deref().unwrap_or_default();
        if after.failing {
            tracing::warn!(
                "caldav_sync: {count} timesheet(s) not written, retried with the next change: \
                 {error}"
            );
        }
        if after.failing || !before.ids.is_empty() || before.failing {
            let content = serde_json::to_vec(after).map_err(text)?;
            fs::write(self.pending_file(), content).map_err(text)?;
        }
        if after.failing && !before.failing {
            let error: String = error.chars().take(ERROR_LENGTH).collect();
            self.alert(&Alert {
                title: "Kimai: calendar sync failed",
                text: format!(
                    "Timesheets not written: {count}\nError: {error}\nThey are retried with the \
                     next change, or run: bin/console caldav-sync:sync"
                ),
                tag: "x",
                priority: "4",
            });
        } else if !after.failing && before.failing {
            self.alert(&Alert {
                title: "Kimai: calendar sync working again",
                text: "The calendar is up to date with Kimai again.".to_owned(),
                tag: "white_check_mark",
                priority: "3",
            });
        }
        Ok(())
    }

    /// `alert($title, $message, $tag, $priority)`.
    fn alert(&self, alert: &Alert) {
        let Settings {
            ntfy_url: url,
            ntfy_topic: topic,
            ntfy_token: token,
            ntfy_icon: icon,
            ..
        } = self.settings;
        if url.is_empty() {
            return;
        }
        let mut headers = php_array![
            "Title" => alert.title,
            "Tags" => alert.tag,
            "Priority" => alert.priority,
        ];
        if !token.is_empty() {
            headers.insert("Authorization", format!("Bearer {token}").into());
        }
        if !icon.is_empty() {
            headers.insert("Icon", icon.clone().into());
        }
        let options: PhpArray = php_array![
            "headers" => headers,
            "body" => alert.text.clone(),
            "timeout" => ALERT_TIMEOUT,
        ];
        let mut address = format!("{url}/").into_bytes();
        address.extend(rawurlencode(topic.as_bytes()));
        let status = http_client::create()
            .and_then(|client| client.request("POST", &address, options))
            .and_then(|response| response.get_status_code());
        if let Err(error) = status {
            tracing::warn!("caldav_sync: ntfy alert failed: {error}");
        }
    }
}
