//! `src/Form/QuickEntryForm.php`, `src/Form/Type/QuickEntryWeekType.php`,
//! `src/Form/Type/QuickEntryTimesheetType.php`, `src/Form/WeekByUserForm.php`
//! and `src/Form/Type/WeekPickerType.php`: the times of a week in one table.

use std::any::Any;
use std::sync::Arc;

use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::date::object::{DateTime, date_of, thrown};
use php2rs_compatibility_tools::value::object::StdClass;
use php2rs_compatibility_tools::value::ops::to_int;
use php2rs_compatibility_tools::value::{Object, PhpArray, Thrown, Value, php_array};
use symfony_form::callable::Callable;
use symfony_form::callback_transformer::CallbackTransformer;
use symfony_form::exception::Error;
use symfony_form::extension::core::types::{collection_type, date_type};
use symfony_form::form_builder_interface::FormBuilderInterface;
use symfony_form::form_error::FormError;
use symfony_form::form_event::{self, FormEvent};
use symfony_form::form_events;
use symfony_form::form_interface::FormRef;
use symfony_form::form_type_interface::{FormTypeInterface, FormTypeRef};
use symfony_form::form_view::FormViewRef;
use symfony_options_resolver::OptionsResolver;
use symfony_validator::constraint::ConstraintRef;
use symfony_validator::constraints::Common;
use symfony_validator::constraints::all::All;
use symfony_validator::constraints::valid::Valid;
use symfony_validator::validator::ConstraintObject;

use super::fields::{DURATION_TYPE, META_FIELDS_TYPE};
use super::select::{ACTIVITY_TYPE, PROJECT_TYPE};
use super::timesheet::{ids, projects_of_day, submitted_id};
use super::user::USER_TYPE;
use super::{FormContext, define, option, query, set_defaults};
use crate::date_time_factory::modify;
use crate::doctrine::mapping::TIMESHEET;
use crate::quick_entry::{self, Row};
use crate::repository::choices;
use crate::security::teams;
use crate::timesheet::record::Timesheet;
use crate::validator::quick_entry::{RecordRules, RowRules};

/// `QuickEntryForm::class`.
pub const QUICK_ENTRY_FORM: &str = "App\\Form\\QuickEntryForm";
/// `WeekByUserForm::class`.
pub const WEEK_BY_USER_FORM: &str = "App\\Form\\WeekByUserForm";
/// `QuickEntryWeekType::class`.
const QUICK_ENTRY_WEEK_TYPE: &str = "App\\Form\\Type\\QuickEntryWeekType";
/// `QuickEntryTimesheetType::class`.
const QUICK_ENTRY_TIMESHEET_TYPE: &str = "App\\Form\\Type\\QuickEntryTimesheetType";
/// `WeekPickerType::class`.
const WEEK_PICKER_TYPE: &str = "App\\Form\\Type\\WeekPickerType";

/// The hours in the menu of a duration.
const PRESET_HOURS: i64 = 10;
/// The longest menu of the select box with the weeks.
const MOST_WEEKS: usize = 105;

/// The types of this file.
pub fn types(context: &Arc<FormContext>) -> Vec<FormTypeRef> {
    vec![
        Arc::new(QuickEntryForm(Arc::clone(context))),
        Arc::new(QuickEntryWeekType(Arc::clone(context))),
        Arc::new(QuickEntryTimesheetType(Arc::clone(context))),
        Arc::new(WeekByUserForm(Arc::clone(context))),
        Arc::new(WeekPickerType(Arc::clone(context))),
    ]
}

/// The constraint `All` with one rule for each element.
fn each(rule: ConstraintRef) -> Result<ConstraintRef, Error> {
    let all = All::new(vec![rule.into()], Common::default());
    Ok(Arc::new(
        all.map_err(|error| Error::php(error.to_thrown()))?,
    ))
}

/// Gives the records of a row the project and the activity of the row.
fn set_work(records: &[Timesheet], project: &Object, activity: &Object) -> Result<(), Thrown> {
    for record in records {
        record.set_project(project)?;
        record.set_activity(activity)?;
    }
    Ok(())
}

/// `QuickEntryForm`.
struct QuickEntryForm(Arc<FormContext>);

impl FormTypeInterface for QuickEntryForm {
    fn class(&self) -> &'static str {
        QUICK_ENTRY_FORM
    }

    fn build_form(
        &self,
        builder: &dyn FormBuilderInterface,
        options: &PhpArray,
    ) -> Result<(), Error> {
        let transformer = CallbackTransformer::new(
            |value: &Value| Ok(value.clone()),
            |value: &Value| {
                for row in quick_entry::rows(value) {
                    if let (Some(project), Some(activity)) = (row.project(), row.activity()) {
                        set_work(&row.records(), &project, &activity)?;
                    }
                }
                Ok(value.clone())
            },
        );
        builder.add_model_transformer(Arc::new(transformer), false)?;

        let prototype = option(options, "prototype_data");
        let mut entry = php_array![
            "label" => false,
            "duration_minutes" => self.0.configuration.duration_increment_minutes(),
            // With the first day, a project that ends in this week would not
            // be in the select box. The rules refuse the days after its end.
            "day" => option(options, "end_date"),
        ];
        let rules: [ConstraintRef; 2] = [
            Arc::new(Valid::new(Common::default(), None)),
            each(Arc::new(RowRules::new()))?,
        ];
        let mut rows = php_array![
            "label" => false,
            "entry_type" => QUICK_ENTRY_WEEK_TYPE,
            "prototype_data" => prototype.clone(),
            "constraints" => ConstraintObject::list(&rules),
        ];
        if let Some(row) = Row::of(&prototype) {
            entry.insert("prototype_data", row.duplicate()?);
            let copy = Callable::new(move |_| Ok(row.duplicate()?));
            entry.insert("empty_data", copy.to_value());
            rows.insert("allow_add", true.into());
        }
        rows.insert("entry_options", entry.into());
        builder.add("rows".into(), Some(collection_type::CLASS), rows)?;
        Ok(())
    }

    /// The rows with stored records are first.
    fn finish_view(&self, view: &FormViewRef, _: &FormRef, _: &PhpArray) -> Result<(), Error> {
        let children = view.children();
        let Some((_, rows)) = children.iter().find(|(name, _)| name == "rows") else {
            return Ok(());
        };
        let (mut stored, mut empty) = (Vec::new(), Vec::new());
        for (name, child) in rows.children() {
            let row = Row::of(&child.var("data"));
            if row.map_or(Ok(false), |row| row.has_existing_record())? {
                stored.push((name, child));
            } else {
                empty.push((name, child));
            }
        }
        stored.append(&mut empty);
        rows.set_children(stored);
        Ok(())
    }

    fn configure_options(&self, resolver: &OptionsResolver) -> Result<(), Error> {
        set_defaults(
            resolver,
            [
                ("csrf_protection", true.into()),
                ("csrf_field_name", "_token".into()),
                ("csrf_token_id", "timesheet_quick_edit".into()),
                ("data_class", StdClass::CLASS.into()),
                ("end_date", Value::Null.into()),
                ("prototype_data", Value::Null.into()),
            ],
        )
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// `QuickEntryWeekType`: a row, with a project, an activity and a field for
/// each day.
struct QuickEntryWeekType(Arc<FormContext>);

/// `isLockedRow($data, $user)`: a user can have records of a project or of an
/// activity to which the user has no access now, such as after leaving a
/// team. The select boxes do not have them, so the row does not change.
fn is_locked(context: &FormContext, row: &Row) -> Result<bool, Thrown> {
    let (Some(project), Some(activity)) = (row.project(), row.activity()) else {
        return Ok(false);
    };
    if !row.has_existing_record()? {
        return Ok(false);
    }
    let viewer = &context.viewer;
    Ok(!teams::check_project(viewer, &project)? || !teams::check_activity(viewer, &activity)?)
}

/// The options of a select box that has only its value.
fn locked_options(mut options: PhpArray, entity: Object) -> PhpArray {
    options.insert("choices", PhpArray::list([Value::Object(entity)]).into());
    options.insert("disabled", true.into());
    options
}

/// The options of the field for the project, which has the projects of a day
/// and a selected one.
fn project_options(
    context: &Arc<FormContext>,
    day: &DateTimeImmutable,
    selected: Vec<i64>,
) -> PhpArray {
    php_array![
        "label" => false,
        "required" => false,
        "placeholder" => "",
        "activity_enabled" => "project",
        "query_builder" => projects_of_day(context, day.clone(), selected, Vec::new()),
    ]
}

/// The options of the field for the activity, which has the activities of the
/// projects and a selected one.
fn activity_options(
    context: &Arc<FormContext>,
    selected: Vec<i64>,
    projects: Vec<i64>,
) -> PhpArray {
    let activities = query(context, move |context| {
        choices::activities_of(&context.database, &context.viewer, &selected, &projects)
    });
    php_array![
        "label" => false,
        "required" => false,
        "placeholder" => "",
        "query_builder" => activities,
    ]
}

/// The id of a submitted field that is not empty for PHP.
fn sent_ids(event: &FormEvent, name: &str) -> Vec<i64> {
    let id = submitted_id(event, name).filter(|id| *id != 0);
    id.into_iter().collect()
}

impl QuickEntryWeekType {
    /// The select boxes show the project and the activity of the row, also
    /// when the user cannot select them for another one.
    fn add_work(
        &self,
        builder: &dyn FormBuilderInterface,
        day: &DateTimeImmutable,
    ) -> Result<(), Error> {
        let context = &self.0;
        let options = project_options(context, day, Vec::new());
        builder.add("project".into(), Some(PROJECT_TYPE), options)?;
        let show = {
            let (context, day) = (Arc::clone(context), day.clone());
            form_event::listener(move |event| {
                let Some(row) = Row::of(event.get_data()) else {
                    return Ok(());
                };
                let Some(project) = row.project() else {
                    return Ok(());
                };
                let options = if is_locked(&context, &row)? {
                    locked_options(project_options(&context, &day, Vec::new()), project)
                } else {
                    project_options(&context, &day, ids(Some(&project))?)
                };
                let form = event.get_form();
                form.add("project".into(), Some(PROJECT_TYPE), &options)
            })
        };
        builder.add_event_listener(form_events::PRE_SET_DATA, show, 0)?;

        let options = activity_options(context, Vec::new(), Vec::new());
        builder.add("activity".into(), Some(ACTIVITY_TYPE), options)?;
        let show = {
            let context = Arc::clone(context);
            form_event::listener(move |event| {
                let Some(row) = Row::of(event.get_data()) else {
                    return Ok(());
                };
                let Some(activity) = row.activity() else {
                    return Ok(());
                };
                let options = if is_locked(&context, &row)? {
                    let options = activity_options(&context, Vec::new(), Vec::new());
                    locked_options(options, activity)
                } else {
                    let projects = ids(row.project().as_ref())?;
                    activity_options(&context, ids(Some(&activity))?, projects)
                };
                let form = event.get_form();
                form.add("activity".into(), Some(ACTIVITY_TYPE), &options)
            })
        };
        builder.add_event_listener(form_events::PRE_SET_DATA, show, 0)?;

        // The user can select another project, which has other activities.
        let context = Arc::clone(context);
        let read = form_event::listener(move |event| {
            let form = event.get_form();
            if let Some(row) = Row::of(&form.get_data()?)
                && is_locked(&context, &row)?
            {
                return Ok(());
            }
            let (activities, projects) = (sent_ids(event, "activity"), sent_ids(event, "project"));
            let mut options = activity_options(&context, activities, projects);
            // An exported record does not permit another activity.
            let is_disabled = form.get("activity")?.is_disabled();
            options.insert("disabled", is_disabled.into());
            form.add("activity".into(), Some(ACTIVITY_TYPE), &options)
        });
        builder.add_event_listener(form_events::PRE_SUBMIT, read, 0)
    }
}

impl FormTypeInterface for QuickEntryWeekType {
    fn class(&self) -> &'static str {
        QUICK_ENTRY_WEEK_TYPE
    }

    fn build_form(
        &self,
        builder: &dyn FormBuilderInterface,
        options: &PhpArray,
    ) -> Result<(), Error> {
        let day = date_of(&option(options, "day")).unwrap_or_else(DateTimeImmutable::now);
        self.add_work(builder, &day)?;
        builder.add("metaFields".into(), Some(META_FIELDS_TYPE), PhpArray::new())?;
        // `Valid` would refuse the empty rows, which have no project.
        let rules = ConstraintObject::list(&[each(Arc::new(RecordRules::new()))?]);
        let records = php_array![
            "entry_type" => QUICK_ENTRY_TIMESHEET_TYPE,
            "label" => false,
            "entry_options" => php_array![
                "label" => false,
                "compound" => true,
                "duration_minutes" => option(options, "duration_minutes"),
            ],
            "allow_add" => true,
            "constraints" => rules,
        ];
        builder.add("timesheets".into(), Some(collection_type::CLASS), records)?;

        let prototype = Row::of(&option(options, "prototype_data"));
        let fill = form_event::listener(move |event| match &prototype {
            Some(row) if event.get_data().is_null() => event.set_data(row.duplicate()?),
            _ => Ok(()),
        });
        builder.add_event_listener(form_events::PRE_SET_DATA, fill, 0)?;

        let transformer = CallbackTransformer::new(
            |value: &Value| {
                if let Some(row) = Row::of(value).filter(|row| !row.is_prototype())
                    && let (Some(project), Some(activity)) = (row.project(), row.activity())
                {
                    set_work(&row.records(), &project, &activity)?;
                }
                Ok(value.clone())
            },
            |value: &Value| Ok(value.clone()),
        );
        builder.add_model_transformer(Arc::new(transformer), false)?;

        let complete = form_event::listener(|event| {
            let Some(row) = Row::of(event.get_data()) else {
                return Ok(());
            };
            for record in row.new_records()? {
                if let Some(user) = row.user() {
                    record.set_user(&user)?;
                }
                if let Some(project) = row.project() {
                    record.set_project(&project)?;
                }
                if let Some(activity) = row.activity() {
                    record.set_activity(&activity)?;
                }
            }
            Ok(())
        });
        builder.add_event_listener(form_events::SUBMIT, complete, 0)
    }

    fn configure_options(&self, resolver: &OptionsResolver) -> Result<(), Error> {
        set_defaults(
            resolver,
            [
                ("data_class", StdClass::CLASS.into()),
                ("duration_minutes", Value::Null.into()),
                ("day", Value::Null.into()),
                ("prototype_data", Value::Null.into()),
            ],
        )
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// `QuickEntryTimesheetType`: the duration of the record of one day.
struct QuickEntryTimesheetType(Arc<FormContext>);

/// The user cannot change a record, so the other fields of its row do not
/// change too.
fn disable_row(record_form: &FormRef) -> Result<(), Error> {
    let row = record_form.get_parent().and_then(|form| form.get_parent());
    let Some(row) = row else {
        return Ok(());
    };
    for (name, child) in row.all() {
        if name == "timesheets" || child.is_disabled() {
            continue;
        }
        let config = child.get_config();
        let class = config.get_type()?.get_inner_type().class();
        let mut options = config.get_options();
        options.insert("disabled", true.into());
        row.add(name.as_str().into(), Some(class), &options)?;
    }
    Ok(())
}

/// The end of a record: the begin, the break and the duration.
fn end_of(record: &Timesheet, duration: i64) -> Result<DateTimeImmutable, Thrown> {
    let begin = record.begin()?;
    let begin = begin.ok_or_else(|| Thrown::new("Error", "The record has no begin.", 0))?;
    let seconds = (duration + record.pause()?).abs();
    modify(&begin, &format!("+ {seconds} seconds"))
}

impl FormTypeInterface for QuickEntryTimesheetType {
    fn class(&self) -> &'static str {
        QUICK_ENTRY_TIMESHEET_TYPE
    }

    fn build_form(
        &self,
        builder: &dyn FormBuilderInterface,
        options: &PhpArray,
    ) -> Result<(), Error> {
        let mut duration = php_array![
            "label" => false,
            "required" => false,
            "attr" => php_array!["placeholder" => "0:00"],
            "icon" => Value::Null,
            "parse_mode" => "integer_minutes",
        ];
        for (name, preset) in [
            ("duration_minutes", "preset_minutes"),
            ("duration_hours", "preset_hours"),
        ] {
            let value = option(options, name);
            if to_int(&value) > 0 {
                duration.insert(preset, value);
            }
        }
        builder.add("duration".into(), Some(DURATION_TYPE), duration.clone())?;

        let rules = Arc::clone(&self.0.rules);
        let show = form_event::listener(move |event| {
            let form = event.get_form();
            let record = Timesheet::of(event.get_data());
            if record.as_ref().map_or(Ok(true), Timesheet::is_running)? {
                form.get("duration")?.set_data(Value::Null)?;
            }
            let Some(record) = record else {
                return Ok(());
            };
            let is_new = record.id()?.is_none();
            let value = record.value();
            if rules.is_granted("edit", &value)?
                && (!is_new || rules.is_granted("create", &value)?)
            {
                return Ok(());
            }
            let mut options = duration.clone();
            options.insert("disabled", true.into());
            form.add("duration".into(), Some(DURATION_TYPE), &options)?;
            if is_new { Ok(()) } else { disable_row(form) }
        });
        builder.add_event_listener(form_events::POST_SET_DATA, show, 0)?;

        let apply = form_event::listener(|event| {
            let Some(record) = Timesheet::of(event.get_data()) else {
                return Ok(());
            };
            let Some(duration) = record.stored_duration()? else {
                return Ok(());
            };
            match end_of(&record, duration) {
                Ok(end) => {
                    record.set_end(Some(&end))?;
                    // Doctrine ORM 2 takes each new date object as a change,
                    // so Kimai also calculates the rate again when the end is
                    // the same. ORM 3 compares the times.
                    Ok(record.mark_as_modified()?)
                }
                Err(error) => {
                    let message = error.message.to_string_lossy().into_owned();
                    let error = FormError::new(&message, None, PhpArray::new(), None, Value::Null);
                    event.get_form().add_error(error)
                }
            }
        });
        builder.add_event_listener(form_events::SUBMIT, apply, 0)
    }

    fn configure_options(&self, resolver: &OptionsResolver) -> Result<(), Error> {
        set_defaults(
            resolver,
            [
                ("data_class", TIMESHEET.into()),
                ("duration_minutes", Value::Null.into()),
                ("duration_hours", PRESET_HOURS.into()),
            ],
        )
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// `WeekByUserForm`: the week and the user of the page.
struct WeekByUserForm(Arc<FormContext>);

impl FormTypeInterface for WeekByUserForm {
    fn class(&self) -> &'static str {
        WEEK_BY_USER_FORM
    }

    fn build_form(
        &self,
        builder: &dyn FormBuilderInterface,
        options: &PhpArray,
    ) -> Result<(), Error> {
        let timezone = self.0.timezone.as_str();
        let week = php_array![
            "model_timezone" => timezone,
            "view_timezone" => timezone,
            "start_date" => option(options, "start_date"),
        ];
        builder.add("date".into(), Some(WEEK_PICKER_TYPE), week)?;
        if option(options, "include_user").is_truthy() {
            // The original also adds the signed-in user if that is a system
            // account.
            let user = php_array!["width" => false];
            builder.add("user".into(), Some(USER_TYPE), user)?;
        }
        Ok(())
    }

    fn configure_options(&self, resolver: &OptionsResolver) -> Result<(), Error> {
        define(resolver, "include_user", &["bool"], false)?;
        set_defaults(
            resolver,
            [
                ("start_date", Value::Null.into()),
                ("csrf_protection", false.into()),
                ("method", "GET".into()),
            ],
        )
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// `WeekPickerType`: a week, with buttons for the one before and after it.
struct WeekPickerType(Arc<FormContext>);

/// The day, or for a Sunday the next day: a week of ISO 8601 starts on a
/// Monday.
fn in_week(date: DateTimeImmutable) -> Result<DateTimeImmutable, Thrown> {
    if date.format("N") == "7" {
        modify(&date, "+1 day")
    } else {
        Ok(date)
    }
}

/// The weeks in the menu: back to the first day of the year before.
fn weeks(start: DateTimeImmutable) -> Result<Vec<DateTimeImmutable>, Thrown> {
    let year = modify(&start, "-1 year")?;
    let year = year.format("Y").parse().unwrap_or_default();
    let first = modify(&start, "-1 year")?.set_date(year, 1, 1);
    let first = first.map_err(|error| thrown(&error))?;
    let mut weeks = Vec::new();
    let mut week = start;
    while weeks.len() < MOST_WEEKS && first <= week {
        let before = modify(&week, "- 1 week")?;
        weeks.push(week);
        week = before;
    }
    Ok(weeks)
}

impl FormTypeInterface for WeekPickerType {
    fn class(&self) -> &'static str {
        WEEK_PICKER_TYPE
    }

    fn get_parent(&self) -> Option<String> {
        Some(date_type::CLASS.to_owned())
    }

    fn get_block_prefix(&self) -> String {
        "weekpicker".to_owned()
    }

    fn configure_options(&self, resolver: &OptionsResolver) -> Result<(), Error> {
        let now = DateTime::object(self.0.dates.date("now")?);
        set_defaults(
            resolver,
            [
                ("widget", "single_text".into()),
                ("html5", false.into()),
                ("format", date_type::HTML5_FORMAT.into()),
                ("start_date", now.into()),
            ],
        )
    }

    fn build_view(
        &self,
        view: &FormViewRef,
        form: &FormRef,
        options: &PhpArray,
    ) -> Result<(), Error> {
        let start = date_of(&option(options, "start_date"));
        let start = start.ok_or_else(|| {
            let message = "Start date needs to be a DateTime object";
            Thrown::new("InvalidArgumentException", message, 0)
        })?;
        let date = date_of(&form.get_data()?).unwrap_or_else(|| start.clone());
        let week = in_week(date)?;
        let range = weeks(in_week(start)?)?;
        let range = PhpArray::list(range.into_iter().map(DateTime::object));
        let object = |change| Ok::<_, Thrown>(DateTime::object(modify(&week, change)?));
        view.set_var("range", range.into());
        view.set_var("weekNumber", week.format("W").into());
        view.set_var("previousWeek", object("-1 week")?);
        view.set_var("nextWeek", object("+1 week")?);
        view.set_var("week", DateTime::object(week));
        Ok(())
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}
