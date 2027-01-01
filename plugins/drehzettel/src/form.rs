//! `Form/`: the forms of the pages.

use std::any::Any;
use std::sync::Arc;

use kimai_rs::doctrine::entity::text;
use kimai_rs::form::fields::{DATE_PICKER_TYPE, TIME_PICKER_TYPE};
use kimai_rs::form::select::PROJECT_TYPE;
use kimai_rs::form::user::USER_TYPE;
use kimai_rs::form::{FormContext, is_on, option};
use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::date::object::{DateTime, date_of};
use php2rs_compatibility_tools::value::object::StdClass;
use php2rs_compatibility_tools::value::ops::to_float;
use php2rs_compatibility_tools::value::{Key, PhpArray, Value, php_array};
use symfony_form::callback_transformer::CallbackTransformer;
use symfony_form::exception::Error;
use symfony_form::extension::core::types::{
    checkbox_type, choice_type, email_type, file_type, integer_type, money_type, number_type,
    text_type, textarea_type,
};
use symfony_form::form_builder_interface::FormBuilderInterface;
use symfony_form::form_error::FormError;
use symfony_form::form_interface::FormRef;
use symfony_form::form_type_interface::FormTypeInterface;
use symfony_form::{form_event, form_events};
use symfony_options_resolver::OptionsResolver;
use symfony_translation_contracts::TranslatorInterface as _;
use symfony_validator::constraint::Constraint;
use symfony_validator::constraints::Common;
use symfony_validator::constraints::abstract_comparison::ZeroComparisonOptions;
use symfony_validator::constraints::callback::{Callback, CallbackTarget};
use symfony_validator::constraints::comparisons::PositiveOrZero;
use symfony_validator::constraints::email::{Email, EmailOptions};
use symfony_validator::constraints::file::{File, FileOptions};
use symfony_validator::constraints::length::{Length, LengthOptions};
use symfony_validator::constraints::not_blank::{NotBlank, NotBlankOptions};
use symfony_validator::constraints::not_null::NotNull;
use symfony_validator::constraints::range::{Range, RangeOptions};
use symfony_validator::exception::Error as ValidatorError;
use symfony_validator::validator::ConstraintObject;

use crate::domain::fields::MAX_BREAK;
use crate::domain::mail::{MAX_BODY_LENGTH, MAX_HOUR, MAX_SUBJECT_LENGTH, placeholder_list};
use crate::domain::names::{
    BreakRule, MailRhythm, PayKind, RoundingMode, ShortDays, SurchargeBasis, TravelDays,
};
use crate::domain::rules_form::{CATEGORIES, TIER_KINDS};
use crate::domain::units::key;

pub(crate) const ENGAGEMENT_FORM: &str = "KimaiPlugin\\DrehzettelBundle\\Form\\EngagementType";
pub(crate) const MAIL_FORM: &str = "KimaiPlugin\\DrehzettelBundle\\Form\\MailType";
pub(crate) const MAIL_SETTINGS_FORM: &str = "KimaiPlugin\\DrehzettelBundle\\Form\\MailSettingsType";
pub(crate) const RULES_FORM: &str = "KimaiPlugin\\DrehzettelBundle\\Form\\RulesetType";
pub(crate) const SIGNATURE_FORM: &str = "KimaiPlugin\\DrehzettelBundle\\Form\\SignatureType";

/// The token of the forms of an engagement.
pub(crate) const ENGAGEMENT_TOKEN: &str = "drehzettel_engagement";
pub(crate) const RULES_TOKEN: &str = "drehzettel_ruleset";
pub(crate) const SIGNATURE_TOKEN: &str = "drehzettel_signature";
pub(crate) const WEEK_TOKEN: &str = "drehzettel_week";
const MAIL_SETTINGS_TOKEN: &str = "drehzettel_mail_settings";

const LIST_PERCENT: &str = "dz-presets-percent";
const LIST_BREAK: &str = "dz-presets-break";
const MAX_PERCENT: i64 = 1000;
const MAX_DAY_HOURS: i64 = 24;
const MAX_WEEK_HOURS: i64 = 168;
const DAILY_STEP: f64 = 0.25;
const WEEKLY_STEP: f64 = 0.5;
const PERCENT_STEP: f64 = 0.01;
const CLOCK: &str = "H:i";
const BODY_ROWS: i64 = 10;
/// `RoundingUnit`.
const ROUNDING_UNITS: [i64; 4] = [1, 15, 30, 60];
const WEEKDAYS: [&str; 7] = [
    "Monday",
    "Tuesday",
    "Wednesday",
    "Thursday",
    "Friday",
    "Saturday",
    "Sunday",
];
const PICTURES: [&str; 2] = ["image/png", "image/jpeg"];

/// The fields of a form: the name, the class and the options.
type Fields = Vec<(String, &'static str, PhpArray)>;
type Constraints = Vec<Arc<dyn Constraint>>;

/// A form with its fields.
struct Form {
    class: &'static str,
    /// The names of the options with their first values.
    options: fn() -> Vec<(&'static str, Value)>,
    fields: fn(&PhpArray) -> Result<Fields, Error>,
}

/// The form types of the plugin.
pub(crate) fn all(context: &Arc<FormContext>) -> Vec<Arc<dyn FormTypeInterface>> {
    vec![
        Arc::new(Form {
            class: ENGAGEMENT_FORM,
            options: engagement_options,
            fields: engagement,
        }),
        Arc::new(Form {
            class: MAIL_FORM,
            options: || vec![("csrf_token_id", WEEK_TOKEN.into())],
            fields: mail,
        }),
        Arc::new(Form {
            class: MAIL_SETTINGS_FORM,
            options: || {
                vec![
                    ("csrf_token_id", MAIL_SETTINGS_TOKEN.into()),
                    ("default_subject", "".into()),
                    ("default_body", "".into()),
                ]
            },
            fields: mail_settings,
        }),
        Arc::new(Form {
            class: SIGNATURE_FORM,
            options: || vec![("csrf_token_id", SIGNATURE_TOKEN.into())],
            fields: signature,
        }),
        Arc::new(RulesForm(Arc::clone(context))),
    ]
}

fn add_all(builder: &dyn FormBuilderInterface, fields: Fields) -> Result<(), Error> {
    for (name, class, options) in fields {
        builder.add(name.as_str().into(), Some(class), options)?;
    }
    Ok(())
}

impl FormTypeInterface for Form {
    fn class(&self) -> &'static str {
        self.class
    }

    fn build_form(
        &self,
        builder: &dyn FormBuilderInterface,
        options: &PhpArray,
    ) -> Result<(), Error> {
        add_all(builder, (self.fields)(options)?)
    }

    fn configure_options(&self, resolver: &OptionsResolver) -> Result<(), Error> {
        for (name, value) in (self.options)() {
            resolver.set_default(name, value)?;
        }
        Ok(())
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

fn refused(error: &ValidatorError) -> Error {
    Error::php(error.to_thrown())
}

fn filled() -> Arc<dyn Constraint> {
    Arc::new(NotBlank::new(NotBlankOptions::default()))
}

fn given() -> Arc<dyn Constraint> {
    Arc::new(NotNull::new(None, Common::default()))
}

fn at_most(length: usize) -> Result<Arc<dyn Constraint>, Error> {
    let length = Length::new(LengthOptions {
        max: i64::try_from(length).ok(),
        ..LengthOptions::default()
    });
    Ok(Arc::new(length.map_err(|error| refused(&error))?))
}

pub(crate) fn range(
    min: i64,
    max: i64,
    message: Option<&str>,
) -> Result<Arc<dyn Constraint>, Error> {
    let range = Range::new(RangeOptions {
        not_in_range_message: message.map(str::to_owned),
        min: min.into(),
        max: max.into(),
        ..RangeOptions::default()
    });
    Ok(Arc::new(range.map_err(|error| refused(&error))?))
}

fn address() -> Result<Arc<dyn Constraint>, Error> {
    let email = Email::new(EmailOptions::default());
    Ok(Arc::new(email.map_err(|error| refused(&error))?))
}

/// The same field with rules.
pub(crate) fn with(mut options: PhpArray, rules: &[Arc<dyn Constraint>]) -> PhpArray {
    options.insert("constraints", ConstraintObject::list(rules).into());
    options
}

fn label(label: &str) -> PhpArray {
    php_array!["label" => label]
}

/// A field that the user can leave empty.
fn optional(label: &str) -> PhpArray {
    php_array!["label" => label, "required" => false]
}

fn with_help(mut options: PhpArray, help: &str) -> PhpArray {
    options.insert("help", help.into());
    options
}

/// A value of the data of a form.
pub(crate) fn property(values: &Value, name: &str) -> Value {
    let value = match values {
        Value::Object(values) => values.properties().get(&Key::from(name)).cloned(),
        Value::Array(values) => values.get(&Key::from(name)).cloned(),
        _ => None,
    };
    value.unwrap_or_default()
}

/// The day (`Y-m-d`) in a field.
pub(crate) fn day(values: &Value, name: &str) -> Option<String> {
    date_of(&property(values, name)).as_ref().map(key)
}

/// The list of values with labels that begin with the prefix.
fn named(prefix: &str, names: impl IntoIterator<Item = &'static str>) -> PhpArray {
    let names = names.into_iter();
    PhpArray::from_iter(names.map(|name| (format!("{prefix}{name}"), Value::from(name))))
}

fn engagement_options() -> Vec<(&'static str, Value)> {
    vec![
        ("data_class", StdClass::CLASS.into()),
        ("rulesets", Value::Null),
        ("currency", Value::Null),
        ("csrf_token_id", ENGAGEMENT_TOKEN.into()),
        (
            "constraints",
            ConstraintObject::list(&[Arc::new(ends_after_start())]).into(),
        ),
    ]
}

/// The last day is not before the first one.
fn ends_after_start() -> Callback {
    let target = CallbackTarget::closure(|values, context, _| {
        if let (Some(from), Some(to)) = (day(values, "validFrom"), day(values, "validTo"))
            && to < from
        {
            context
                .build_violation("drehzettel.engagement.ends_before_start")?
                .at_path("validTo")
                .add_violation()?;
        }
        Ok(())
    });
    Callback::new(target, Common::default())
}

/// `EngagementType` with the rules of `EngagementData`.
fn engagement(options: &PhpArray) -> Result<Fields, Error> {
    let mut fields: Vec<(&str, &'static str, PhpArray)> = Vec::new();
    let rulesets = option(options, "rulesets");
    let is_new = !rulesets.is_null();
    if is_new {
        let ruleset = php_array![
            "label" => "drehzettel.ruleset",
            "choices" => rulesets,
            "choice_translation_domain" => false,
        ];
        fields.extend([
            (
                "user",
                USER_TYPE,
                with(label("drehzettel.user"), &[given()]),
            ),
            (
                "project",
                PROJECT_TYPE,
                with(label("drehzettel.project"), &[given()]),
            ),
            ("ruleset", choice_type::CLASS, with(ruleset, &[filled()])),
        ]);
    }
    let role = php_array![
        "label" => "drehzettel.role",
        "help" => "drehzettel.role_help",
        "attr" => php_array!["maxlength" => 100],
    ];
    let kinds = PayKind::ALL.iter().map(|kind| kind.name());
    let pay_kind = php_array![
        "label" => "drehzettel.pay_kind",
        "choices" => named("drehzettel.pay_kind.", kinds),
    ];
    let currency = match option(options, "currency") {
        Value::Null => false.into(),
        currency => currency,
    };
    let money = |label: &str| {
        let positive = PositiveOrZero::new(ZeroComparisonOptions::default());
        let mut options = optional(label);
        options.insert("currency", currency.clone());
        Ok::<_, Error>(with(options, &[Arc::new(positive)]))
    };
    let mut date = label("drehzettel.valid_from");
    date.insert("input", "datetime_immutable".into());
    let mut last = with_help(optional("drehzettel.valid_to"), "drehzettel.valid_to_help");
    last.insert("input", "datetime_immutable".into());
    fields.extend([
        (
            "role",
            text_type::CLASS,
            with(role, &[filled(), at_most(100)?]),
        ),
        ("payKind", choice_type::CLASS, pay_kind),
        ("gage", money_type::CLASS, money("drehzettel.gage")?),
        (
            "cateringDeduction",
            money_type::CLASS,
            money("drehzettel.catering_deduction")?,
        ),
        (
            "cateringDefault",
            checkbox_type::CLASS,
            with_help(
                optional("drehzettel.catering_default"),
                "drehzettel.catering_default_help",
            ),
        ),
        ("validFrom", DATE_PICKER_TYPE, with(date, &[given()])),
        ("validTo", DATE_PICKER_TYPE, last),
    ]);
    if !is_new {
        let eligible = "drehzettel.azv.eligible";
        let help = "drehzettel.azv.eligible_help";
        let azv = with_help(optional(eligible), help);
        fields.push(("azv", checkbox_type::CLASS, azv));
    }
    Ok(owned(fields))
}

fn owned(fields: Vec<(&str, &'static str, PhpArray)>) -> Fields {
    let fields = fields.into_iter();
    fields
        .map(|(name, class, options)| (name.to_owned(), class, options))
        .collect()
}

/// `MailType`.
fn mail(_: &PhpArray) -> Result<Fields, Error> {
    let to = with(label("drehzettel.mail.to"), &[filled(), address()?]);
    let subject = label("drehzettel.mail.subject");
    let subject = with(subject, &[filled(), at_most(MAX_SUBJECT_LENGTH)?]);
    let body = php_array![
        "label" => "drehzettel.mail.body",
        "help" => "drehzettel.mail.dialog_help",
        "attr" => php_array!["rows" => BODY_ROWS],
    ];
    let body = with(body, &[filled(), at_most(MAX_BODY_LENGTH)?]);
    Ok(owned(vec![
        ("to", email_type::CLASS, to),
        ("subject", text_type::CLASS, subject),
        ("body", textarea_type::CLASS, body),
    ]))
}

/// `MailSettingsType`.
fn mail_settings(options: &PhpArray) -> Result<Fields, Error> {
    let rhythms = MailRhythm::ALL.iter().map(|rhythm| rhythm.name());
    let rhythm = php_array![
        "label" => "drehzettel.mail.rhythm",
        "choices" => named("drehzettel.mail.rhythm.", rhythms),
        "help" => "drehzettel.mail.rhythm_help",
    ];
    let weekdays = WEEKDAYS.iter().zip(1_i64..);
    let weekday = php_array![
        "label" => "drehzettel.mail.weekday",
        "choices" => PhpArray::from_iter(weekdays.map(|(name, day)| (*name, Value::from(day)))),
        "choice_translation_domain" => "system-configuration",
    ];
    let hours = (0..=MAX_HOUR).map(|hour| (format!("{hour:02}:00"), Value::from(hour)));
    let hour = php_array![
        "label" => "drehzettel.mail.hour",
        "choices" => PhpArray::from_iter(hours),
        "choice_translation_domain" => false,
    ];
    let mut subject = optional("drehzettel.mail.subject");
    let shown = php_array!["placeholder" => option(options, "default_subject")];
    subject.insert("attr", shown.into());
    let shown = php_array![
        "rows" => BODY_ROWS,
        "placeholder" => option(options, "default_body"),
    ];
    let body = php_array![
        "label" => "drehzettel.mail.body",
        "required" => false,
        "help" => "drehzettel.mail.template_help",
        "help_translation_parameters" => php_array!["%placeholders%" => placeholder_list()],
        "attr" => shown,
    ];
    Ok(owned(vec![
        (
            "to",
            email_type::CLASS,
            with(optional("drehzettel.mail.to"), &[address()?]),
        ),
        ("rhythm", choice_type::CLASS, rhythm),
        ("weekday", choice_type::CLASS, weekday),
        ("hour", choice_type::CLASS, hour),
        (
            "subject",
            text_type::CLASS,
            with(subject, &[at_most(MAX_SUBJECT_LENGTH)?]),
        ),
        (
            "body",
            textarea_type::CLASS,
            with(body, &[at_most(MAX_BODY_LENGTH)?]),
        ),
    ]))
}

/// `SignatureType`.
fn signature(_: &PhpArray) -> Result<Fields, Error> {
    let file = File::new(FileOptions {
        max_size: Some("512k".into()),
        mime_types: Some(PhpArray::list(PICTURES.map(Value::from)).into()),
        max_size_message: Some("drehzettel.signature.too_large".to_owned()),
        mime_types_message: Some("drehzettel.signature.invalid".to_owned()),
        ..FileOptions::default()
    });
    let file = file.map_err(|error| refused(&error))?;
    let field = php_array![
        "label" => "drehzettel.signature.file",
        "help" => "drehzettel.signature.file_help",
        "attr" => php_array!["accept" => PICTURES.join(",")],
    ];
    let field = with(field, &[given(), Arc::new(file)]);
    Ok(owned(vec![("signature", file_type::CLASS, field)]))
}

/// `RulesetType`.
struct RulesForm(Arc<FormContext>);

/// A field with a number between two limits.
fn number(
    label: &str,
    [min, max]: [i64; 2],
    step: f64,
    is_required: bool,
) -> Result<PhpArray, Error> {
    let mut rules: Constraints = vec![range(min, max, None)?];
    if is_required {
        rules.push(filled());
    }
    let field = php_array![
        "label" => label,
        "required" => is_required,
        "html5" => true,
        "attr" => php_array!["min" => min, "max" => max, "step" => step],
    ];
    Ok(with(field, &rules))
}

fn percent(label: &str, is_required: bool) -> Result<PhpArray, Error> {
    let mut field = number(label, [0, MAX_PERCENT], PERCENT_STEP, is_required)?;
    let shown = php_array![
        "min" => 0,
        "max" => MAX_PERCENT,
        "step" => PERCENT_STEP,
        "list" => LIST_PERCENT,
    ];
    field.insert("attr", shown.into());
    if !is_required {
        field.insert("help", "drehzettel.rules.empty_unused".into());
    }
    Ok(field)
}

fn minutes(label: &str) -> Result<PhpArray, Error> {
    let shown = php_array!["min" => 0, "max" => MAX_BREAK, "list" => LIST_BREAK];
    let field = php_array!["label" => label, "attr" => shown];
    Ok(with(field, &[filled(), range(0, MAX_BREAK, None)?]))
}

fn choice(label: &str, choices: PhpArray) -> PhpArray {
    php_array!["label" => label, "choices" => choices]
}

/// The levels of a day and of a week.
fn tiers() -> Result<Fields, Error> {
    let mut fields = Fields::new();
    for (prefix, slots) in TIER_KINDS {
        let (step, max) = if prefix == "dailyTier" {
            (DAILY_STEP, MAX_DAY_HOURS)
        } else {
            (WEEKLY_STEP, MAX_WEEK_HOURS)
        };
        for slot in 1..=slots {
            let mut after = number("drehzettel.rules.after_hours", [0, max], step, false)?;
            let number = i64::try_from(slot).unwrap_or(i64::MAX);
            let values = php_array!["%tier%" => number];
            after.insert("label_translation_parameters", values.into());
            fields.push((format!("{prefix}{slot}After"), number_type::CLASS, after));
            let surcharge = percent("drehzettel.rules.surcharge", false)?;
            let name = format!("{prefix}{slot}Percent");
            fields.push((name, number_type::CLASS, surcharge));
        }
    }
    Ok(fields)
}

/// How the minutes are rounded.
fn roundings() -> Fields {
    let units = ROUNDING_UNITS.map(|unit| {
        let label = format!("drehzettel.rounding.unit.{unit}");
        (label, Value::from(unit))
    });
    let units = PhpArray::from_iter(units);
    let modes = named(
        "drehzettel.rounding.mode.",
        RoundingMode::ALL.iter().map(|mode| mode.name()),
    );
    let mut fields = Fields::new();
    for prefix in ["work", "surcharge"] {
        let unit = format!("drehzettel.rules.{prefix}_rounding");
        fields.push((
            format!("{prefix}RoundingUnit"),
            choice_type::CLASS,
            choice(&unit, units.clone()),
        ));
        fields.push((
            format!("{prefix}RoundingMode"),
            choice_type::CLASS,
            choice("drehzettel.rules.rounding_mode", modes.clone()),
        ));
    }
    fields
}

/// The fields before the times of the night.
fn rules_before_night(has_name: bool) -> Result<Fields, Error> {
    let mut fields = Fields::new();
    if has_name {
        let name = php_array![
            "label" => "drehzettel.ruleset.name",
            "attr" => php_array!["maxlength" => 100],
        ];
        let name = with(name, &[filled()]);
        fields.push(("name".to_owned(), text_type::CLASS, name));
    }
    let breaks = BreakRule::ALL.iter().map(|rule| rule.name());
    let breaks = named("drehzettel.rules.break_rule.", breaks);
    fields.extend(owned(vec![
        (
            "defaultBreakMinutes",
            integer_type::CLASS,
            minutes("drehzettel.rules.default_break")?,
        ),
        (
            "breakRule",
            choice_type::CLASS,
            choice("drehzettel.rules.break_rule", breaks),
        ),
        (
            "freeBreakMinutes",
            integer_type::CLASS,
            minutes("drehzettel.rules.free_break")?,
        ),
    ]));
    fields.extend(roundings());
    fields.extend(tiers()?);
    let short_days = ShortDays::ALL.iter().map(|days| days.name());
    let short_days = choice(
        "drehzettel.rules.short_days",
        named("drehzettel.rules.short_days.", short_days),
    );
    let (week, day) = ([1, MAX_WEEK_HOURS], [1, MAX_DAY_HOURS]);
    fields.extend(owned(vec![
        (
            "weeklyGageHours",
            number_type::CLASS,
            number("drehzettel.rules.weekly_gage_hours", week, 1.0, true)?,
        ),
        (
            "dailyGageHours",
            number_type::CLASS,
            number("drehzettel.rules.daily_gage_hours", day, 1.0, true)?,
        ),
        (
            "minDayHours",
            number_type::CLASS,
            number(
                "drehzettel.rules.min_day_hours",
                [0, MAX_DAY_HOURS],
                DAILY_STEP,
                true,
            )?,
        ),
        (
            "shortDays",
            choice_type::CLASS,
            with_help(short_days, "drehzettel.rules.short_days_help"),
        ),
    ]));
    Ok(fields)
}

/// The fields after the times of the night.
fn rules_after_night() -> Result<Fields, Error> {
    let night = percent("drehzettel.rules.night_percent", true)?;
    let mut fields = owned(vec![("nightPercent", number_type::CLASS, night)]);
    let bases = named(
        "drehzettel.rules.basis.",
        SurchargeBasis::ALL.iter().map(|basis| basis.name()),
    );
    for category in CATEGORIES {
        let name = category.name();
        let surcharge = percent(&format!("drehzettel.category.{name}"), false)?;
        fields.push((format!("{name}Percent"), number_type::CLASS, surcharge));
        let basis = choice("drehzettel.rules.basis", bases.clone());
        fields.push((format!("{name}Basis"), choice_type::CLASS, basis));
    }
    let travel_days = TravelDays::ALL.iter().map(|days| days.name());
    let travel_days = choice(
        "drehzettel.rules.travel_days",
        named("drehzettel.rules.travel_days.", travel_days),
    );
    fields.extend(owned(vec![
        (
            "sixthDayPercent",
            number_type::CLASS,
            percent("drehzettel.rules.sixth_day", false)?,
        ),
        (
            "seventhDayPercent",
            number_type::CLASS,
            percent("drehzettel.rules.seventh_day", false)?,
        ),
        (
            "travelDays",
            choice_type::CLASS,
            with_help(travel_days, "drehzettel.rules.travel_days_help"),
        ),
    ]));
    Ok(fields)
}

/// `clockTransformer()`.
fn clock_transformer() -> CallbackTransformer {
    CallbackTransformer::new(
        |clock: &Value| {
            let clock = text(clock).filter(|clock| !clock.is_empty());
            let time = clock
                .and_then(|clock| DateTimeImmutable::create_from_format(CLOCK, &clock, None).ok());
            Ok(time.map_or(Value::Null, DateTime::object))
        },
        |time: &Value| {
            let time = date_of(time).map(|time| time.format(CLOCK));
            Ok(time.map_or(Value::Null, Value::from))
        },
    )
}

/// `checkTierOrder($form)`.
fn check_tiers(context: &FormContext, form: &FormRef) -> Result<(), Error> {
    for (prefix, slots) in TIER_KINDS {
        let mut previous: Option<(i64, Value)> = None;
        for (slot, number) in (1..=slots).zip(1_i64..) {
            let field = form.get(&format!("{prefix}{slot}After"))?;
            let after = field.get_data()?;
            let percent = form.get(&format!("{prefix}{slot}Percent"))?.get_data()?;
            if after.is_null() || percent.is_null() {
                continue;
            }
            if let Some((tier, before)) = &previous
                && to_float(&after) <= to_float(before)
            {
                let values = php_array!["%tier%" => *tier, "%after%" => before.clone()];
                let key = b"drehzettel.rules.tier_order";
                let translator = &context.translator;
                let text = translator.trans(Some(key), &values, Some("validators"), None)?;
                field.add_error(FormError::message(text.to_string_lossy().into_owned()))?;
            }
            previous = Some((number, after));
        }
    }
    Ok(())
}

impl FormTypeInterface for RulesForm {
    fn class(&self) -> &'static str {
        RULES_FORM
    }

    fn build_form(
        &self,
        builder: &dyn FormBuilderInterface,
        options: &PhpArray,
    ) -> Result<(), Error> {
        add_all(builder, rules_before_night(is_on(options, "with_name"))?)?;
        for (name, text) in [
            ("nightFrom", "drehzettel.rules.night_from"),
            ("nightTo", "drehzettel.rules.night_to"),
        ] {
            let field = with(label(text), &[filled()]);
            builder.add(name.into(), Some(TIME_PICKER_TYPE), field)?;
            let field = builder.get(name)?;
            field.add_model_transformer(Arc::new(clock_transformer()), false)?;
        }
        add_all(builder, rules_after_night()?)?;
        let context = Arc::clone(&self.0);
        let check = form_event::listener(move |event| check_tiers(&context, &event.get_form()));
        builder.add_event_listener(form_events::POST_SUBMIT, check, 0)
    }

    fn configure_options(&self, resolver: &OptionsResolver) -> Result<(), Error> {
        resolver.set_default("with_name", Value::from(false))?;
        resolver.set_default("csrf_token_id", Value::from(RULES_TOKEN))?;
        Ok(())
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}
