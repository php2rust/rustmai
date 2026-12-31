//! A port of [`TimerSecondsBundle`](https://github.com/6801318d8d/TimerSecondsBundle).
//!
//! Shows the seconds of times and durations. The clock of a running record goes on
//! every second, and a new record starts at the second at which the user opened
//! the form.

use std::any::Any;
use std::sync::{Arc, Mutex, PoisonError};

use kimai_rs::form::FormContext;
use kimai_rs::form::timesheet::{
    TIMESHEET_ADMIN_EDIT_FORM, TIMESHEET_EDIT_FORM, TIMESHEET_MULTI_USER_EDIT_FORM,
};
use kimai_rs::plugin::{Metadata, PageView, Place, Plugin};
use kimai_rs::timesheet::record::Timesheet;
use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::value::{PhpArray, Thrown};
use serde_json::{Map, Value as Json};
use symfony_form::exception::Error as FormError;
use symfony_form::form_builder_interface::FormBuilderInterface;
use symfony_form::form_type_extension_interface::{
    FormTypeExtensionInterface, FormTypeExtensionRef,
};
use symfony_form::{form_event, form_events};
use twig::Error;

/// `UNTOUCHED`: the script sends this field if the user did not change the
/// begin.
const UNTOUCHED: &str = "timer_seconds_begin_untouched";
/// The seconds after which a form is too old to start a record now.
const FRESH: i64 = 120;
const MINUTE: i64 = 60;
const HOUR: i64 = 3600;

/// `StartSecondsExtension`: keeps the seconds of the time at which the form
/// was opened.
struct StartSecondsExtension(Arc<FormContext>);

/// The begin of a new record, before the user changes it.
fn first_begin(record: &Timesheet) -> Result<Option<DateTimeImmutable>, Thrown> {
    if record.id()?.is_some() {
        return Ok(None);
    }
    record.begin()
}

/// Gives a new record its first begin with the seconds, if the user did not
/// select another minute.
fn keep_seconds(
    record: &Timesheet,
    first: &DateTimeImmutable,
    is_marked: bool,
) -> Result<(), Thrown> {
    let Some(begin) = first_begin(record)? else {
        return Ok(());
    };
    let first = first.get_timestamp();
    let age = DateTimeImmutable::now().get_timestamp() - first;
    let is_untouched = is_marked && record.end()?.is_none() && age.abs() < FRESH;
    if !is_untouched && begin.get_timestamp() / MINUTE != first / MINUTE {
        return Ok(());
    }
    record.set_begin(&begin.set_timestamp(first))
}

impl FormTypeExtensionInterface for StartSecondsExtension {
    fn get_extended_types(&self) -> Vec<String> {
        let forms = [
            TIMESHEET_EDIT_FORM,
            TIMESHEET_ADMIN_EDIT_FORM,
            TIMESHEET_MULTI_USER_EDIT_FORM,
        ];
        forms.map(str::to_owned).into()
    }

    fn build_form(
        &self,
        builder: &dyn FormBuilderInterface,
        _: &PhpArray,
    ) -> Result<(), FormError> {
        if !builder.has("begin_time")? {
            return Ok(());
        }
        let first = Arc::new(Mutex::new(None));
        let shown = Arc::clone(&first);
        let remember = form_event::listener(move |event| {
            let record = Timesheet::of(event.get_data());
            let begin = record.as_ref().map(first_begin).transpose()?.flatten();
            *shown.lock().unwrap_or_else(PoisonError::into_inner) = begin;
            Ok(())
        });
        builder.add_event_listener(form_events::PRE_SET_DATA, remember, 0)?;

        let context = Arc::clone(&self.0);
        let apply = form_event::listener(move |event| {
            let first = first.lock().unwrap_or_else(PoisonError::into_inner).clone();
            let (Some(first), Some(record)) = (first, Timesheet::of(event.get_data())) else {
                return Ok(());
            };
            let services = context.database.services();
            let request =
                services.and_then(|services| services.request_stack.get_current_request());
            let is_marked = request
                .is_some_and(|request| request.with(|request| request.request().has(UNTOUCHED)));
            Ok(keep_seconds(&record, &first, is_marked)?)
        });
        builder.add_event_listener(form_events::SUBMIT, apply, -10)
    }

    fn class(&self) -> &'static str {
        "KimaiPlugin\\TimerSecondsBundle\\Form\\StartSecondsExtension"
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// The plugin.
pub struct TimerSeconds;

impl Plugin for TimerSeconds {
    fn metadata(&self) -> Metadata {
        Metadata {
            id: "TimerSecondsBundle",
            name: "Timer seconds",
            description: env!("CARGO_PKG_DESCRIPTION"),
            version: env!("CARGO_PKG_VERSION"),
            homepage: env!("CARGO_PKG_HOMEPAGE"),
        }
    }

    /// `TimeFormatPass`: the time of each language has seconds.
    fn change_locale(&self, settings: &mut Map<String, Json>) {
        if let Some(Json::String(time)) = settings.get_mut("time")
            && !time.contains('s')
            && let Some((start, end)) = time.split_once("mm")
        {
            *time = format!("{start}mm:ss{end}");
        }
    }

    /// `DurationSecondsExtension`.
    fn duration(&self, seconds: i64) -> Option<String> {
        let sign = if seconds < 0 { "-" } else { "" };
        let seconds = seconds.abs();
        let (hours, minutes) = (seconds / HOUR, seconds / MINUTE % MINUTE);
        Some(format!(
            "{sign}{hours:02}:{minutes:02}:{:02}",
            seconds % MINUTE
        ))
    }

    fn form_extensions(&self, context: &Arc<FormContext>) -> Vec<FormTypeExtensionRef> {
        vec![Arc::new(StartSecondsExtension(Arc::clone(context)))]
    }

    fn content(&self, place: Place, page: &PageView<'_>) -> Result<String, Error> {
        match place {
            Place::Javascript if page.user.is_some() => Ok(include_str!("script.html").to_owned()),
            _ => Ok(String::new()),
        }
    }
}
