//! A port of [`TimerNotesBundle`](https://github.com/6801318d8d/TimerNotesBundle).
//!
//! Buttons beside the clock of the running record: add a line to its
//! description, edit it, or stop it and start the next one.

use kimai_rs::doctrine::entity::id_of;
use kimai_rs::plugin::{Event, Kind, Metadata, Moment, PageView, Place, Plugin};
use kimai_rs::repository::timesheet::active_entries;
use kimai_rs::timesheet::record::Timesheet;
use kimai_rs::twig::translator::{Messages, RequestTranslator};
use php2rs_compatibility_tools::value::json::{
    self, JSON_HEX_AMP, JSON_HEX_APOS, JSON_HEX_QUOT, JSON_HEX_TAG, JSON_UNESCAPED_UNICODE,
};
use php2rs_compatibility_tools::value::ops::to_int;
use php2rs_compatibility_tools::value::{Key, PhpArray, Thrown, Value, php_array};
use symfony_translation_contracts::TranslatorInterface as _;
use twig::Error;

kimai_rs::plugin_translations!();

const LIMIT: &str = "timesheet.active_entries.hard_limit";
/// The place of the settings in the script.
const SETTINGS: &str = "__TIMER_NOTES_CONFIG__";
/// The names of the texts in the script.
const LABELS: [(&str, &str); 9] = [
    ("add", "timer_notes.add"),
    ("edit", "timer_notes.edit"),
    ("switch", "timer_notes.switch"),
    ("elapsed", "timer_notes.elapsed"),
    ("since", "timer_notes.since"),
    ("hint", "timer_notes.hint"),
    ("save", "action.save"),
    ("cancel", "cancel"),
    ("close", "action.close"),
];

/// `isEnabled($event)`.
fn is_enabled(page: &PageView<'_>) -> Result<bool, Error> {
    Ok(page.user.is_some() && (page.is_granted)("edit_own_timesheet", &Value::Null)?)
}

/// `onJavascript($event)`.
fn script(page: &PageView<'_>) -> Result<String, Error> {
    let translator = RequestTranslator::new(page.locale.to_owned());
    let mut labels = PhpArray::new();
    for (name, message) in LABELS {
        let text = translator.trans(Some(message.as_bytes()), &PhpArray::new(), None, None)?;
        labels.insert(Key::from(name), text.into());
    }
    // The script puts the number of the record here.
    let any = || php_array!["id" => "000"];
    // Only then, a new record stops the one that runs.
    let can_switch = to_int(&page.configuration.find(LIMIT)) == 1
        && (page.is_granted)("create_own_timesheet", &Value::Null)?;
    let create = can_switch.then(|| page.path("timesheet_create", PhpArray::new()));
    let settings = php_array![
        "active" => page.path("active_timesheet", PhpArray::new())?,
        "patch" => page.path("patch_timesheet", any())?,
        "edit" => page.path("timesheet_edit", any())?,
        "create" => create.transpose()?.map_or(Value::Null, Value::from),
        "labels" => labels,
    ];
    let flags =
        JSON_HEX_TAG | JSON_HEX_AMP | JSON_HEX_APOS | JSON_HEX_QUOT | JSON_UNESCAPED_UNICODE;
    let settings = json::encode(&settings.into(), flags, 512).ok();
    let settings = settings.and_then(|text| text.json).unwrap_or_default();
    let script = include_str!("script.html").trim_end();
    let (start, end) = script.split_once(SETTINGS).unwrap_or_default();
    Ok([start, &settings, end].concat())
}

/// `SwitchSubscriber`: a record that a newer one stops ends when the newer one
/// begins, so that the two do not overlap.
fn end_at_next(event: &Event<'_>, record: &Timesheet) -> Result<(), Thrown> {
    let services = event.services();
    let limit = services.map(|services| to_int(&services.configuration.find(LIMIT)));
    if limit != Some(1) {
        return Ok(());
    }
    let (Some(begin), Some(end), Some(user)) = (record.begin()?, record.end()?, record.user()?)
    else {
        return Ok(());
    };
    let mut next = None;
    for other in active_entries(event.database.manager()?, id_of(&user)?)? {
        let other = Timesheet::from_object(other);
        let Some(start) = other.begin()? else {
            continue;
        };
        let time = start.get_timestamp();
        let is_between = begin.get_timestamp() < time && time < end.get_timestamp();
        if other.id()? != record.id()? && is_between && next.is_none_or(|next| time < next) {
            next = Some(time);
        }
    }
    match next {
        Some(next) => record.set_end(Some(&end.set_timestamp(next))),
        None => Ok(()),
    }
}

/// The plugin.
pub struct TimerNotes;

impl Plugin for TimerNotes {
    fn metadata(&self) -> Metadata {
        Metadata {
            id: "TimerNotesBundle",
            name: "Timer notes",
            description: env!("CARGO_PKG_DESCRIPTION"),
            version: env!("CARGO_PKG_VERSION"),
            homepage: env!("CARGO_PKG_HOMEPAGE"),
        }
    }

    fn translations(&self) -> &'static [Messages] {
        TRANSLATIONS
    }

    fn content(&self, place: Place, page: &PageView<'_>) -> Result<String, Error> {
        match place {
            Place::Stylesheet if is_enabled(page)? => Ok(include_str!("style.html").to_owned()),
            Place::Javascript if is_enabled(page)? => script(page),
            _ => Ok(String::new()),
        }
    }

    fn on_event(&self, event: &Event<'_>) -> Result<(), Thrown> {
        if event.kind == Kind::Timesheet && event.moment == Moment::StopPre {
            for record in event.records {
                end_at_next(event, &Timesheet::from_object(record.clone()))?;
            }
        }
        Ok(())
    }
}
