//! `Form/PeriodInsertForm.php` and `Form/PeriodInsertPreCreateForm.php`.

use std::any::Any;
use std::sync::Arc;

use kimai_rs::date_time_factory::modify;
use kimai_rs::doctrine::entity::{read, related};
use kimai_rs::form::date_range::{DATE_RANGE_TYPE, DateRange};
use kimai_rs::form::fields::{
    DESCRIPTION_TYPE, DURATION_TYPE, FIXED_RATE_TYPE, HOURLY_RATE_TYPE, META_FIELDS_TYPE,
    TAGS_INPUT_TYPE, TIME_PICKER_TYPE, TIMESHEET_BILLABLE_TYPE, YES_NO_TYPE,
};
use kimai_rs::form::select::TAGS_TYPE;
use kimai_rs::form::timesheet::{Selection, add_activity, add_customer, add_new_work, add_project};
use kimai_rs::form::user::USER_TYPE;
use kimai_rs::form::{FormContext, define, is_on, option, set_defaults};
use kimai_rs::timesheet::calculators::calculate_billable;
use kimai_rs::user::User;
use kimai_rs::working_time::mode::calculator_for;
use kimai_rs::working_time::year::Year;
use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::value::ops::to_int;
use php2rs_compatibility_tools::value::{PhpArray, Thrown, Value, php_array};
use symfony_form::exception::Error;
use symfony_form::form_builder_interface::FormBuilderInterface;
use symfony_form::form_type_interface::FormTypeInterface;
use symfony_form::{form_event, form_events};
use symfony_options_resolver::OptionsResolver;
use symfony_validator::constraints::not_blank::{NotBlank, NotBlankOptions};
use symfony_validator::validator::ConstraintObject;

use crate::period::{DAYS, PERIOD, Period};

/// `PeriodInsertForm::class`.
pub(crate) const PERIOD_FORM: &str = "KimaiPlugin\\PeriodInsertBundle\\Form\\PeriodInsertForm";
/// `PeriodInsertPreCreateForm::class`.
pub(crate) const FIRST_FORM: &str =
    "KimaiPlugin\\PeriodInsertBundle\\Form\\PeriodInsertPreCreateForm";

/// The settings of the plugin.
pub(crate) const WITH_ABSENCES: &str = "periodinsert.include_absences";
pub(crate) const WITH_FREE_DAYS: &str = "periodinsert.include_nonworkdays";

/// The hours in the menu of the duration when no setting limits a record.
const PRESET_HOURS: i64 = 10;

/// A field for each day of the week, from Monday.
fn add_days(builder: &dyn FormBuilderInterface) -> Result<(), Error> {
    for day in DAYS.iter().cycle().skip(1).take(DAYS.len()) {
        builder.add((*day).into(), Some(YES_NO_TYPE), PhpArray::new())?;
    }
    Ok(())
}

/// `PeriodInsertPreCreateForm`: the values that a link can have.
pub(crate) struct FirstForm(pub(crate) Arc<FormContext>);

impl FormTypeInterface for FirstForm {
    fn class(&self) -> &'static str {
        FIRST_FORM
    }

    fn build_form(
        &self,
        builder: &dyn FormBuilderInterface,
        options: &PhpArray,
    ) -> Result<(), Error> {
        let optional = php_array!["required" => false];
        if is_on(options, "include_user") {
            builder.add("user".into(), Some(USER_TYPE), optional.clone())?;
        }
        add_new_work(&self.0, builder, None, &optional)?;
        builder.add(
            "description".into(),
            Some(DESCRIPTION_TYPE),
            optional.clone(),
        )?;
        builder.add("tags".into(), Some(TAGS_INPUT_TYPE), optional)?;
        add_days(builder)
    }

    fn configure_options(&self, resolver: &OptionsResolver) -> Result<(), Error> {
        define(resolver, "include_user", &["bool"], false)?;
        // This group has no rules: the period is not complete yet.
        let groups = PhpArray::list([Value::from("none")]);
        set_defaults(
            resolver,
            [
                ("csrf_protection", false.into()),
                ("method", "GET".into()),
                ("validation_groups", groups.into()),
            ],
        )
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// `PeriodInsertForm`.
pub(crate) struct PeriodForm(pub(crate) Arc<FormContext>);

/// The date with the hour and the minute of another one.
fn at_time(
    date: &DateTimeImmutable,
    time: &DateTimeImmutable,
) -> Result<DateTimeImmutable, Thrown> {
    modify(date, &time.format("H:i:00"))
}

/// The days of the month of a date on which the user is absent, such as
/// holidays.
fn absences(
    context: &FormContext,
    user: &User,
    date: &DateTimeImmutable,
    until: &DateTimeImmutable,
) -> Result<Vec<String>, Thrown> {
    let year = Year::load(&context.database, user, date, until)?;
    let days = year.months.iter().flat_map(|month| &month.days);
    let days = days.filter(|day| day.has_addons());
    Ok(days.map(|day| day.date.format("Y-m-d")).collect())
}

/// The listeners of the original for the event `SUBMIT`: they find the begin
/// of each new record, and if the records are billable. Without a complete
/// period, only the rules of the period apply.
fn find_dates(context: &FormContext, period: &Period) -> Result<(), Thrown> {
    calculate_billable(&period.record()?)?;
    let Some(DateRange {
        begin: Some(begin),
        end: Some(end),
    }) = DateRange::of(&period.range()?)
    else {
        return Ok(());
    };
    let (Some(time), Some(user)) = (period.begin_time()?, period.user()?) else {
        return Ok(());
    };
    let user = User::from_entity(&user)?;
    let begin = at_time(&begin, &time)?;
    let duration = period.duration()?.unwrap_or_default();
    let end = modify(&at_time(&end, &time)?, &format!("+{duration} seconds"))?;

    let is_on = |name| context.configuration.find(name).is_truthy();
    let (with_absences, with_free_days) = (is_on(WITH_ABSENCES), is_on(WITH_FREE_DAYS));
    let calculator = calculator_for(&user);
    let mut year = String::new();
    let mut absent = Vec::new();
    let mut valid = Vec::new();
    let mut date = begin.clone();
    while date <= end {
        if !with_absences && year != date.format("Y") {
            year = date.format("Y");
            absent = absences(context, &user, &date, &end)?;
        }
        if period.is_selected(&date)?
            && !absent.contains(&date.format("Y-m-d"))
            && (with_free_days || calculator.is_work_day(&date))
        {
            valid.push(date.clone());
        }
        date = modify(&date, "+1 day")?;
    }
    period.set_dates(begin, valid)
}

impl PeriodForm {
    /// `addDateRange()`, `addBeginTime()` and `addDuration()`.
    fn add_times(
        &self,
        builder: &dyn FormBuilderInterface,
        options: &PhpArray,
    ) -> Result<(), Error> {
        let range = php_array!["required" => true, "allow_empty" => false];
        builder.add("daterange".into(), Some(DATE_RANGE_TYPE), range)?;
        if is_on(options, "allow_begin_datetime") {
            let filled = NotBlank::new(NotBlankOptions::default());
            let timezone = option(options, "timezone");
            let time = php_array![
                "label" => "Begin",
                "constraints" => ConstraintObject::list(&[Arc::new(filled)]),
                "model_timezone" => timezone.clone(),
                "view_timezone" => timezone,
            ];
            builder.add("begin_time".into(), Some(TIME_PICKER_TYPE), time)?;
        }
        let mut duration = php_array![
            "required" => true,
            "attr" => php_array!["placeholder" => "0:00", "autofocus" => "autofocus"],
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
        builder.add("duration".into(), Some(DURATION_TYPE), duration)?;
        if self.0.configuration.is_break_time_enabled() {
            let pause = php_array!["label" => "break", "required" => false, "icon" => "break"];
            builder.add("break".into(), Some(DURATION_TYPE), pause)?;
        }
        Ok(())
    }

    /// `addRates()`, `addBillable()` and `addExported()`.
    fn add_money(
        builder: &dyn FormBuilderInterface,
        options: &PhpArray,
        currency: Value,
    ) -> Result<(), Error> {
        if is_on(options, "include_rate") {
            let rate = php_array!["currency" => currency];
            builder.add("fixedRate".into(), Some(FIXED_RATE_TYPE), rate.clone())?;
            builder.add("hourlyRate".into(), Some(HOURLY_RATE_TYPE), rate)?;
        }
        if is_on(options, "include_billable") {
            let class = Some(TIMESHEET_BILLABLE_TYPE);
            builder.add("billableMode".into(), class, PhpArray::new())?;
        }
        if is_on(options, "include_exported") {
            let exported = php_array!["label" => "exported"];
            builder.add("exported".into(), Some(YES_NO_TYPE), exported)?;
        }
        Ok(())
    }
}

/// The project, the activity and the customer that a link selected.
fn selection(options: &PhpArray) -> Result<Selection, Thrown> {
    let record = Period::of(&option(options, "data"));
    let record = record.map(|period| period.record()).transpose()?;
    let Some(record) = record else {
        return Ok(Selection {
            is_new: true,
            ..Selection::default()
        });
    };
    let activity = record.activity()?;
    let project = match (record.project()?, &activity) {
        (None, Some(activity)) => related(activity, "project")?,
        (project, _) => project,
    };
    Ok(Selection {
        is_new: true,
        customer: record.customer()?,
        project,
        activity,
    })
}

impl FormTypeInterface for PeriodForm {
    fn class(&self) -> &'static str {
        PERIOD_FORM
    }

    fn build_form(
        &self,
        builder: &dyn FormBuilderInterface,
        options: &PhpArray,
    ) -> Result<(), Error> {
        let selection = selection(options)?;
        let customer = selection.customer.as_ref();
        let currency = customer.map(|customer| read(customer, "currency"));
        let currency = currency.transpose()?.unwrap_or(Value::Bool(false));

        if is_on(options, "include_user") {
            let users = php_array!["include_users" => PhpArray::new()];
            builder.add("user".into(), Some(USER_TYPE), users)?;
        }
        self.add_times(builder, options)?;
        if is_on(options, "customer") {
            add_customer(&self.0, builder, customer, false, true.into())?;
        }
        add_project(&self.0, builder, &selection, &PhpArray::new())?;
        add_activity(&self.0, builder, &selection, &PhpArray::new())?;
        let optional = php_array!["required" => false];
        builder.add(
            "description".into(),
            Some(DESCRIPTION_TYPE),
            optional.clone(),
        )?;
        builder.add("tags".into(), Some(TAGS_TYPE), optional)?;
        builder.add("metaFields".into(), Some(META_FIELDS_TYPE), PhpArray::new())?;
        add_days(builder)?;
        Self::add_money(builder, options, currency)?;

        let context = Arc::clone(&self.0);
        let listener = form_event::listener(move |event| {
            if let Some(period) = Period::of(event.get_data()) {
                find_dates(&context, &period)?;
            }
            Ok(())
        });
        builder.add_event_listener(form_events::SUBMIT, listener, 0)
    }

    fn configure_options(&self, resolver: &OptionsResolver) -> Result<(), Error> {
        let setting = "timesheet.rules.long_running_duration";
        let longest = to_int(&self.0.configuration.find(setting));
        let hours = if longest > 0 {
            longest / 60
        } else {
            PRESET_HOURS
        };
        for (name, default) in [
            ("include_user", false),
            ("include_rate", true),
            ("include_billable", true),
            ("include_exported", false),
            ("customer", true),
            ("allow_begin_datetime", true),
        ] {
            define(resolver, name, &["bool"], default)?;
        }
        define(resolver, "duration_minutes", &["int", "null"], Value::Null)?;
        define(resolver, "duration_hours", &["int"], hours)?;
        define(resolver, "timezone", &["string"], self.0.timezone.as_str())?;
        let attributes = php_array![
            "data-form-event" => "kimai.periodInsertUpdate",
            "data-msg-success" => "action.update.success",
            "data-msg-error" => "action.update.error",
        ];
        set_defaults(
            resolver,
            [
                ("data_class", PERIOD.into()),
                ("csrf_protection", true.into()),
                ("csrf_field_name", "_token".into()),
                ("csrf_token_id", "period_insert".into()),
                ("method", "POST".into()),
                ("attr", attributes.into()),
            ],
        )
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}
