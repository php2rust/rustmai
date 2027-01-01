//! `Form/TimesheetFormExtension.php`: the values of a day in the form of a
//! record.

use std::any::Any;
use std::sync::Arc;

use kimai_rs::doctrine::entity::id_of;
use kimai_rs::form::fields::YES_NO_TYPE;
use kimai_rs::form::timesheet::{TIMESHEET_ADMIN_EDIT_FORM, TIMESHEET_EDIT_FORM};
use kimai_rs::form::{FormContext, option};
use kimai_rs::timesheet::record::Timesheet;
use php2rs_compatibility_tools::value::ops::{to_float, to_int};
use php2rs_compatibility_tools::value::{Object, PhpArray, Thrown, Value, php_array};
use symfony_form::exception::Error;
use symfony_form::extension::core::types::{choice_type, integer_type, money_type};
use symfony_form::form_builder_interface::FormBuilderInterface;
use symfony_form::form_interface::FormRef;
use symfony_form::form_type_extension_interface::FormTypeExtensionInterface;
use symfony_form::{form_event, form_events};

use crate::domain::fields::{
    DayFields, MAX_BREAK, MAX_EXTRA_PAY_CENTS, MAX_PRODUCTION_DAY, MAX_SHOOTING_DAY,
};
use crate::domain::names::DayCategory;
use crate::domain::patch::Patch;
use crate::domain::units::{CURRENCY, rounded};
use crate::film_time::{self, is_left_out};
use crate::form::{range, with};
use crate::model::Project;
use crate::pending::keep;
use crate::store::Store;

const CLASS: &str = "KimaiPlugin\\DrehzettelBundle\\Form\\TimesheetFormExtension";
const SWITCH: &str = "drehzettelFilmDay";
const BREAK: &str = "drehzettelBreak";
const CATERING: &str = "drehzettelCatering";
const CATEGORY: &str = "drehzettelCategory";
const PRODUCTION_DAY: &str = "drehzettelProductionDay";
const SHOOTING_DAY: &str = "drehzettelShootingDay";
const EXTRA_PAY: &str = "drehzettelExtraPay";

pub(crate) struct RecordFields(pub(crate) Arc<FormContext>);

/// The record of the form as it is before the user changes it.
#[expect(
    clippy::struct_excessive_bools,
    reason = "each is the state of another field of the form"
)]
struct Shown {
    /// The record has no engagement, so the page hides the fields until the
    /// user selects one.
    is_hidden: bool,
    counts: bool,
    has_catering: bool,
    fields: Option<DayFields>,
    currency: String,
}

fn or_null<T: Into<Value>>(value: Option<T>) -> Value {
    value.map_or(Value::Null, Into::into)
}

impl Shown {
    /// `None` if the plugin has no fields for the record.
    fn of(store: Store<'_>, record: &Timesheet) -> Result<Option<Self>, Thrown> {
        let engagement = store.active_for(record)?;
        if engagement.is_none() && record.id()?.is_some() {
            return Ok(None);
        }
        let fields = match &engagement {
            Some((engagement, day)) => store.film_day(engagement.id, day)?,
            None => None,
        };
        let fields = fields.map(|day| day.fields);
        let default = engagement
            .as_ref()
            .is_some_and(|(engagement, _)| engagement.has_default_catering);
        let project = record.project()?;
        let currency = match project {
            Some(project) => {
                let id = id_of(&project)?.unwrap_or_default();
                Project::from_entity(&project, id)?.currency
            }
            None => CURRENCY.to_owned(),
        };
        Ok(Some(Self {
            is_hidden: engagement.is_none(),
            counts: !is_left_out(record)?,
            has_catering: fields.as_ref().map_or(default, |day| day.has_catering),
            fields,
            currency,
        }))
    }

    /// The options of a field.
    fn field(&self, label: &str, data: Value, class: &str) -> PhpArray {
        let hidden = if self.is_hidden { " dz-hidden" } else { "" };
        let class = format!("dz-form-row {class}{hidden}");
        php_array![
            "mapped" => false,
            "required" => false,
            "label" => format!("drehzettel.{label}"),
            "data" => data,
            "row_attr" => php_array!["class" => class.trim()],
        ]
    }

    /// The same for a number between two limits.
    fn number(
        &self,
        label: &str,
        data: Option<i64>,
        [min, max]: [i64; 2],
    ) -> Result<PhpArray, Error> {
        let mut field = self.field(label, or_null(data), "");
        field.insert("attr", php_array!["min" => min, "max" => max].into());
        Ok(with(field, &[range(min, max, None)?]))
    }

    fn add(&self, builder: &dyn FormBuilderInterface) -> Result<(), Error> {
        let fields = self.fields.as_ref();
        let counts = self.field("form.film_day", self.counts.into(), "dz-form-row-first");
        let pause = fields.and_then(|day| day.break_minutes);
        let pause = self.number("pdf.break", pause, [0, MAX_BREAK])?;
        let catering = self.field("catering.title", self.has_catering.into(), "");

        let category = fields.and_then(|day| day.category);
        let category = or_null(category.map(DayCategory::name));
        let mut category = self.field("category.title", category, "");
        let choices = DayCategory::ALL.iter().map(|category| {
            let name = category.name();
            (format!("drehzettel.category.{name}"), Value::from(name))
        });
        category.insert("placeholder", "drehzettel.category.auto".into());
        category.insert("choices", choices.collect::<PhpArray>().into());
        category.insert("choice_translation_domain", true.into());

        let days = [1, MAX_PRODUCTION_DAY];
        let production_day = fields.and_then(|day| day.production_day);
        let mut production_day = self.number("production_day.title", production_day, days)?;
        let attributes = php_array![
            "min" => 1,
            "max" => MAX_PRODUCTION_DAY,
            "placeholder" => "drehzettel.category.auto_short",
        ];
        production_day.insert("attr", attributes.into());
        let shooting_day = fields.and_then(|day| day.shooting_day);
        let days = [1, MAX_SHOOTING_DAY];
        let shooting_day = self.number("shooting_day.title", shooting_day, days)?;

        let extra_pay = fields
            .map(|day| day.extra_pay_cents)
            .filter(|pay| *pay != 0);
        let class = "dz-form-row-last";
        let mut extra_pay = self.field("extra_pay.title", or_null(extra_pay), class);
        extra_pay.insert("divisor", 100.into());
        extra_pay.insert("currency", self.currency.as_str().into());
        let message = Some("drehzettel.extra_pay.range");
        let extra_pay = with(extra_pay, &[range(0, MAX_EXTRA_PAY_CENTS, message)?]);

        for (name, class, options) in [
            (SWITCH, YES_NO_TYPE, counts),
            (BREAK, integer_type::CLASS, pause),
            (CATERING, YES_NO_TYPE, catering),
            (CATEGORY, choice_type::CLASS, category),
            (PRODUCTION_DAY, integer_type::CLASS, production_day),
            (SHOOTING_DAY, integer_type::CLASS, shooting_day),
            (EXTRA_PAY, money_type::CLASS, extra_pay),
        ] {
            builder.add(name.into(), Some(class), options)?;
        }
        Ok(())
    }
}

/// `onSubmit($event, $switch)`.
fn submitted(form: &FormRef, record: &Object, stored: Option<Object>) -> Result<(), Error> {
    if !form.is_valid()? {
        return Ok(());
    }
    let data = |name: &str| form.get(name)?.get_data();
    let counts = data(SWITCH)?.is_truthy();
    film_time::switch(&Timesheet::from_object(record.clone()), stored, counts)?;
    if !counts {
        return Ok(());
    }
    let number = |name| {
        let value = data(name)?;
        Ok::<_, Error>(if value.is_null() {
            value
        } else {
            to_int(&value).into()
        })
    };
    let patch = Patch::from_array(&php_array![
        "breakMinutes" => number(BREAK)?,
        "catering" => data(CATERING)?.is_truthy(),
        "category" => data(CATEGORY)?,
        "extraPayCents" => rounded(to_float(&data(EXTRA_PAY)?)),
        "shootingDayNumber" => number(SHOOTING_DAY)?,
        "productionDay" => number(PRODUCTION_DAY)?,
    ]);
    // The rule of the field reports a wrong value.
    if let Ok(patch) = patch {
        keep(record, |waiting| waiting.patch = Some(patch));
    }
    Ok(())
}

impl FormTypeExtensionInterface for RecordFields {
    fn get_extended_types(&self) -> Vec<String> {
        [TIMESHEET_EDIT_FORM, TIMESHEET_ADMIN_EDIT_FORM]
            .map(str::to_owned)
            .to_vec()
    }

    fn build_form(
        &self,
        builder: &dyn FormBuilderInterface,
        options: &PhpArray,
    ) -> Result<(), Error> {
        let Value::Object(record) = option(options, "data") else {
            return Ok(());
        };
        let record = Timesheet::from_object(record);
        let Some(shown) = Shown::of(Store(&self.0.database), &record)? else {
            return Ok(());
        };
        if !shown.is_hidden && builder.has("break")? {
            builder.remove("break")?;
        }
        shown.add(builder)?;
        let stored = film_time::stored(&record)?;
        let listener = form_event::listener(move |event| {
            let Value::Object(record) = event.get_data() else {
                return Ok(());
            };
            submitted(event.get_form(), record, stored.clone())
        });
        builder.add_event_listener(form_events::POST_SUBMIT, listener, 0)
    }

    fn class(&self) -> &'static str {
        CLASS
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}
