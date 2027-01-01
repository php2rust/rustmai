//! `Form/`: the forms of the pages, and the fields of the contract.

use std::any::Any;
use std::sync::Arc;

use kimai_rs::doctrine::entity::text;
use kimai_rs::form::contract::USER_CONTRACT_TYPE;
use kimai_rs::form::fields::DATE_PICKER_TYPE;
use kimai_rs::form::{FormContext, set_defaults};
use php2rs_compatibility_tools::value::object::StdClass;
use php2rs_compatibility_tools::value::{Key, PhpArray, Value, php_array};
use symfony_form::callable::Callable;
use symfony_form::exception::Error;
use symfony_form::extension::core::types::{
    checkbox_type, choice_type, integer_type, number_type, text_type, textarea_type,
};
use symfony_form::form_builder_interface::FormBuilderInterface;
use symfony_form::form_type_extension_interface::{
    FormTypeExtensionInterface, FormTypeExtensionRef,
};
use symfony_form::form_type_interface::FormTypeInterface;
use symfony_options_resolver::OptionsResolver;
use symfony_validator::constraint::Constraint;
use symfony_validator::constraints::Common;
use symfony_validator::constraints::callback::{Callback, CallbackTarget};
use symfony_validator::constraints::length::{Length, LengthOptions};
use symfony_validator::constraints::not_blank::{NotBlank, NotBlankOptions};
use symfony_validator::constraints::range::{Range, RangeOptions};
use symfony_validator::exception::Error as ValidatorError;
use symfony_validator::validator::ConstraintObject;

use crate::importer::{self, CUSTOM};
use crate::model::{BOOKING_HOLIDAY, BOOKING_TIME, Kind, current_year};
use crate::store::Store;

pub(crate) const ABSENCE_FORM: &str = "KimaiPlugin\\HolidayBundle\\Form\\AbsenceTypeForm";
pub(crate) const BOOKING_FORM: &str = "KimaiPlugin\\HolidayBundle\\Form\\ManualBookingType";
pub(crate) const GROUP_FORM: &str = "KimaiPlugin\\HolidayBundle\\Form\\PublicHolidayGroupType";
pub(crate) const IMPORT_FORM: &str = "KimaiPlugin\\HolidayBundle\\Form\\PublicHolidayImportType";
pub(crate) const HOLIDAY_FORM: &str = "KimaiPlugin\\HolidayBundle\\Form\\PublicHolidayType";
const CONTRACT_EXTENSION: &str =
    "KimaiPlugin\\HolidayBundle\\Form\\Extension\\UserContractTypeExtension";

const FIRST_DAY: &str = "1900-01-01";
const LAST_DAY: &str = "2099-12-31";

/// The fields of a form: the name, the class and the options.
type Fields = Vec<(&'static str, &'static str, PhpArray)>;

/// A form with its fields.
struct Form {
    class: &'static str,
    fields: fn() -> Result<Fields, Error>,
    /// The rules for all data.
    rules: fn() -> Vec<Arc<dyn Constraint>>,
}

/// The data of a form that starts empty.
pub(crate) fn empty(names: &[&str]) -> Value {
    let fields = names.iter().map(|name| (*name, Value::Null));
    StdClass::object(fields.collect())
}

/// The form types of the plugin.
pub(crate) fn all() -> Vec<Arc<dyn FormTypeInterface>> {
    let form = |class, fields| -> Arc<dyn FormTypeInterface> {
        Arc::new(Form {
            class,
            fields,
            rules: Vec::new,
        })
    };
    vec![
        form(ABSENCE_FORM, absence),
        form(BOOKING_FORM, booking),
        form(GROUP_FORM, group),
        form(HOLIDAY_FORM, holiday),
        Arc::new(Form {
            class: IMPORT_FORM,
            fields: import,
            rules: || vec![Arc::new(needs_address())],
        }),
    ]
}

impl FormTypeInterface for Form {
    fn class(&self) -> &'static str {
        self.class
    }

    fn build_form(&self, builder: &dyn FormBuilderInterface, _: &PhpArray) -> Result<(), Error> {
        for (name, class, options) in (self.fields)()? {
            builder.add(name.into(), Some(class), options)?;
        }
        Ok(())
    }

    fn configure_options(&self, resolver: &OptionsResolver) -> Result<(), Error> {
        let defaults = [
            ("data_class", StdClass::CLASS.into()),
            ("translation_domain", "messages".into()),
            (
                "constraints",
                ConstraintObject::list(&(self.rules)()).into(),
            ),
        ];
        set_defaults(resolver, defaults)
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

fn refused(error: &ValidatorError) -> Error {
    Error::php(error.to_thrown())
}

/// The same field, which the user must fill. The original stops with an error
/// if a date is missing.
fn required(mut options: PhpArray) -> PhpArray {
    options.insert("constraints", ConstraintObject::list(&[filled()]).into());
    options
}

/// The value of an option for the kind of an absence.
fn by_kind(value: fn(Kind) -> Value) -> Value {
    Callable::new(move |arguments| {
        let kind = arguments.first().and_then(text);
        let kind = kind.and_then(|name| Kind::of(&name));
        Ok(kind.map_or(Value::Null, value))
    })
    .to_value()
}

fn day(label: &str) -> PhpArray {
    php_array!["label" => label, "input" => "datetime_immutable"]
}

fn half_day(label: &str) -> PhpArray {
    php_array!["label" => label, "required" => false]
}

/// `AbsenceTypeForm`. The duration is a number of hours.
fn absence() -> Result<Fields, Error> {
    let kinds = php_array![
        "label" => "holiday.absence.type",
        "choices" => PhpArray::list(Kind::ALL.map(|kind| kind.name().into())),
        "choice_label" => by_kind(|kind| kind.label().into()),
        "choice_attr" => by_kind(|kind| php_array!["data-icon" => kind.icon()].into()),
        "choice_translation_domain" => "messages",
        "expanded" => true,
        "multiple" => false,
    ];
    let duration = php_array![
        "label" => "holiday.absence.duration",
        "required" => false,
        "help" => "holiday.absence.duration_help",
        "scale" => 2,
        "html5" => true,
        "attr" => php_array!["min" => 0, "step" => 0.25],
    ];
    let comment = php_array!["label" => "holiday.absence.comment", "required" => false];
    Ok(vec![
        ("type", choice_type::CLASS, required(kinds)),
        (
            "startDate",
            DATE_PICKER_TYPE,
            required(day("holiday.absence.start")),
        ),
        (
            "endDate",
            DATE_PICKER_TYPE,
            required(day("holiday.absence.end")),
        ),
        (
            "halfDay",
            checkbox_type::CLASS,
            half_day("holiday.absence.half_day"),
        ),
        ("duration", number_type::CLASS, duration),
        ("comment", textarea_type::CLASS, comment),
    ])
}

/// `ManualBookingType`.
fn booking() -> Result<Fields, Error> {
    let kinds = [BOOKING_TIME, BOOKING_HOLIDAY];
    let kinds = kinds.map(|kind| (format!("holiday.booking.kind.{kind}"), Value::from(kind)));
    let kind = php_array![
        "label" => "holiday.booking.kind",
        "choices" => PhpArray::from_iter(kinds),
        "choice_translation_domain" => "messages",
    ];
    let amount = php_array![
        "label" => "holiday.booking.amount",
        "help" => "holiday.booking.amount_help",
    ];
    let comment = php_array![
        "label" => "holiday.booking.comment",
        "help" => "holiday.booking.immutable_hint",
    ];
    Ok(vec![
        ("kind", choice_type::CLASS, kind),
        ("amount", number_type::CLASS, amount),
        (
            "bookingDate",
            DATE_PICKER_TYPE,
            required(day("holiday.booking.date")),
        ),
        ("comment", textarea_type::CLASS, comment),
    ])
}

fn filled() -> Arc<dyn Constraint> {
    Arc::new(NotBlank::new(NotBlankOptions::default()))
}

fn at_most(length: i64) -> Result<Arc<dyn Constraint>, Error> {
    let options = LengthOptions {
        max: Some(length),
        ..LengthOptions::default()
    };
    let length = Length::new(options).map_err(|error| refused(&error))?;
    Ok(Arc::new(length))
}

/// A name that the user must give.
fn name(label: &str, length: i64) -> Result<PhpArray, Error> {
    Ok(php_array![
        "label" => label,
        "empty_data" => "",
        "constraints" => ConstraintObject::list(&[filled(), at_most(length)?]),
    ])
}

/// `PublicHolidayGroupType`.
fn group() -> Result<Fields, Error> {
    let area = |name: &str| -> Result<PhpArray, Error> {
        Ok(php_array![
            "label" => format!("holiday.public_holiday.{name}"),
            "required" => false,
            "help" => format!("holiday.public_holiday.{name}_help"),
            "constraints" => ConstraintObject::list(&[at_most(64)?]),
        ])
    };
    let label = "holiday.public_holiday.group_name";
    Ok(vec![
        ("name", text_type::CLASS, name(label, 100)?),
        ("country", text_type::CLASS, area("country")?),
        ("region", text_type::CLASS, area("region")?),
    ])
}

/// `PublicHolidayType`.
fn holiday() -> Result<Fields, Error> {
    let range = Range::new(RangeOptions {
        min: FIRST_DAY.into(),
        max: LAST_DAY.into(),
        ..RangeOptions::default()
    });
    let range = range.map_err(|error| refused(&error))?;
    let mut date = day("holiday.public_holiday.date");
    let rules: [Arc<dyn Constraint>; 2] = [filled(), Arc::new(range)];
    date.insert("constraints", ConstraintObject::list(&rules).into());
    let label = "holiday.public_holiday.name";
    Ok(vec![
        ("date", DATE_PICKER_TYPE, date),
        ("name", text_type::CLASS, name(label, 255)?),
        (
            "halfDay",
            checkbox_type::CLASS,
            half_day("holiday.public_holiday.half_day"),
        ),
    ])
}

/// `PublicHolidayImportType`.
fn import() -> Result<Fields, Error> {
    let source = php_array![
        "label" => "holiday.public_holiday.ics_source",
        "choices" => importer::choices()?,
        "choice_translation_domain" => "messages",
        "help" => "holiday.public_holiday.ics_source_help",
    ];
    let address = php_array![
        "label" => "holiday.public_holiday.ics_url",
        "required" => false,
        "help" => "holiday.public_holiday.ics_url_help",
        "attr" => php_array!["placeholder" => "https://example.com/holidays.ics"],
    ];
    let year = php_array![
        "label" => "holiday.public_holiday.year",
        "help" => "holiday.public_holiday.year_help",
        "data" => current_year(),
    ];
    Ok(vec![
        ("source", choice_type::CLASS, source),
        ("customUrl", text_type::CLASS, address),
        ("year", integer_type::CLASS, year),
    ])
}

/// A value of the data of a form.
pub(crate) fn property(values: &Value, name: &str) -> Value {
    let values = values.as_object().map(|values| values.properties());
    let value = values.and_then(|values| values.get(&Key::from(name)).cloned());
    value.unwrap_or_default()
}

/// The user must give the address of a calendar that is not in the catalog.
fn needs_address() -> Callback {
    let target = CallbackTarget::closure(|values, context, _| {
        let source = text(&property(values, "source"));
        let address = text(&property(values, "customUrl")).unwrap_or_default();
        if source.as_deref() == Some(CUSTOM) && address.trim().is_empty() {
            context
                .build_violation("holiday.error.ics_url_required")?
                .at_path("customUrl")
                .add_violation()?;
        }
        Ok(())
    });
    Callback::new(target, Common::default())
}

/// `UserContractTypeExtension`.
struct ContractFields(Arc<FormContext>);

impl FormTypeExtensionInterface for ContractFields {
    fn get_extended_types(&self) -> Vec<String> {
        vec![USER_CONTRACT_TYPE.to_owned()]
    }

    fn build_form(&self, builder: &dyn FormBuilderInterface, _: &PhpArray) -> Result<(), Error> {
        let field = |label: &str| {
            php_array![
                "label" => format!("holiday.contract.{label}"),
                "required" => false,
                "translation_domain" => "messages",
            ]
        };
        let mut days = field("vacation_days");
        days.insert("help", "holiday.contract.vacation_days_help".into());
        days.insert("scale", 1.into());
        days.insert("html5", true.into());
        days.insert("attr", php_array!["min" => 0, "step" => 0.5].into());

        let groups = Store(&self.0.database).groups()?.into_iter();
        let groups = groups.map(|group| (Key::from(group.name), group.id.to_string().into()));
        let mut group = field("public_holiday_group");
        group.insert("help", "holiday.contract.public_holiday_group_help".into());
        group.insert("placeholder", "".into());
        group.insert("choices", groups.collect::<PhpArray>().into());

        for (name, class, options) in [
            ("holidaysPerYear", number_type::CLASS, days),
            ("publicHolidayGroup", choice_type::CLASS, group),
            ("workStartingDay", DATE_PICKER_TYPE, field("start_date")),
            ("lastWorkingDay", DATE_PICKER_TYPE, field("end_date")),
        ] {
            builder.add(name.into(), Some(class), options)?;
        }
        Ok(())
    }

    fn class(&self) -> &'static str {
        CONTRACT_EXTENSION
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// The extensions of the forms of Kimai.
pub(crate) fn extensions(context: &Arc<FormContext>) -> Vec<FormTypeExtensionRef> {
    vec![Arc::new(ContractFields(Arc::clone(context)))]
}
