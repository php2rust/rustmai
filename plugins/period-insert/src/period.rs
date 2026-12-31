//! `Entity/PeriodInsert.php`: the values of the form, which become a record
//! for each day.

use kimai_rs::doctrine::entity::{read, related, write};
use kimai_rs::doctrine::mapping::property::{Property, declare_info};
use kimai_rs::doctrine::methods::{getter, setter};
use kimai_rs::plugin::EntityClass;
use kimai_rs::timesheet::record::{Timesheet, elements};
use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::date::object::{DateTime, date_of};
use php2rs_compatibility_tools::value::ops::to_int;
use php2rs_compatibility_tools::value::{Object, PhpArray, Thrown, Value};
use php2rs_doctrine_orm::collection_object::ArrayCollectionObject;
use php2rs_doctrine_orm::mapping::attributes::ClassAttributes;
use php2rs_doctrine_orm::object::{construct, method, register_method, void_method};
use php2rs_doctrine_persistence::php_reflection::ClassInfo;

use crate::rules::add_constraints;

/// `PeriodInsert::class`.
pub(crate) const PERIOD: &str = "KimaiPlugin\\PeriodInsertBundle\\Entity\\PeriodInsert";

/// The days of the week from Sunday, as `format('w')` counts them.
pub(crate) const DAYS: [&str; 7] = [
    "sunday",
    "monday",
    "tuesday",
    "wednesday",
    "thursday",
    "friday",
    "saturday",
];

/// The class is not in the database, but the forms and the rules find it in
/// the same way as an entity.
pub(crate) static CLASSES: [EntityClass; 1] = [EntityClass {
    class: PERIOD,
    mapping,
    methods,
    rules: add_constraints,
}];

fn mapping() {
    let values = [
        // The record that has all values which are the same for each day.
        ("record", "object"),
        ("user", "object"),
        ("daterange", "object"),
        ("beginTime", "DateTime"),
        ("duration", "int"),
        ("break", "int"),
        // The first moment, and the begin of each new record.
        ("begin", "DateTimeImmutable"),
        ("validDates", "array"),
    ];
    let values = values.map(|(name, php_type)| Property::nullable(name, php_type, Vec::new()));
    let days = DAYS.map(|day| Property::unmapped(day, "bool", true.into()));
    let info = ClassInfo::class(PERIOD);
    let properties = values.into_iter().chain(days).collect();
    declare_info(PERIOD, info, ClassAttributes::new(PERIOD), properties);
}

/// `$day` in the name of a method.
fn capitalized(day: &str) -> String {
    let (first, rest) = day.split_at(1);
    format!("{}{rest}", first.to_uppercase())
}

fn record_object(period: &Object) -> Result<Object, Thrown> {
    let error = || Thrown::new("LogicException", "The period has no time record.", 0);
    related(period, "record")?.ok_or_else(error)
}

fn methods() {
    for (name, property) in [
        ("User", "user"),
        ("Daterange", "daterange"),
        ("BeginTime", "beginTime"),
        ("Duration", "duration"),
    ] {
        getter(PERIOD, &format!("get{name}"), property);
        setter(PERIOD, &format!("set{name}"), property);
    }
    setter(PERIOD, "setBreak", "break");
    let pause = method(|this, _| Ok(to_int(&read(this, "break")?).into()));
    register_method(PERIOD, "getBreak", pause);
    for day in DAYS {
        let name = capitalized(day);
        getter(PERIOD, &format!("get{name}"), day);
        setter(PERIOD, &format!("set{name}"), day);
    }
    for (name, property) in [
        ("Project", "project"),
        ("Activity", "activity"),
        ("Description", "description"),
        ("FixedRate", "fixedRate"),
        ("HourlyRate", "hourlyRate"),
        ("BillableMode", "billableMode"),
        ("Exported", "exported"),
        ("MetaFields", "meta"),
        ("Tags", "tags"),
    ] {
        let get = method(move |this, _| read(&record_object(this)?, property));
        register_method(PERIOD, &format!("get{name}"), get);
        let set = void_method(move |this, call| {
            let mut value = call.argument(0);
            if property == "tags" {
                let tags = elements(&value)?.into_iter().map(Value::Object);
                value = Value::Object(ArrayCollectionObject::new(PhpArray::list(tags)));
            }
            write(&record_object(this)?, property, value)
        });
        register_method(PERIOD, &format!("set{name}"), set);
    }
}

/// A `PeriodInsert`.
pub(crate) struct Period(Object);

impl Period {
    /// `new PeriodInsert()` with a new record.
    pub(crate) fn new(record: &Timesheet) -> Result<Self, Thrown> {
        let period = construct(PERIOD, &[])?;
        write(&period, "record", record.value())?;
        write(&period, "user", read(record.object(), "user")?)?;
        write(&period, "validDates", PhpArray::new().into())?;
        Ok(Self(period))
    }

    /// The object in a value, if it is one.
    pub(crate) fn of(value: &Value) -> Option<Self> {
        let object = value.as_object()?;
        (object.class() == PERIOD).then(|| Self(object.clone()))
    }

    pub(crate) fn value(&self) -> Value {
        Value::Object(self.0.clone())
    }

    /// The record without the times. The user of the period can be another
    /// one.
    pub(crate) fn record(&self) -> Result<Timesheet, Thrown> {
        record_object(&self.0).map(Timesheet::from_object)
    }

    pub(crate) fn user(&self) -> Result<Option<Object>, Thrown> {
        related(&self.0, "user")
    }

    /// The value of the field for the range.
    pub(crate) fn range(&self) -> Result<Value, Thrown> {
        read(&self.0, "daterange")
    }

    pub(crate) fn begin_time(&self) -> Result<Option<DateTimeImmutable>, Thrown> {
        Ok(date_of(&read(&self.0, "beginTime")?))
    }

    pub(crate) fn set_begin_time(&self, time: Option<DateTimeImmutable>) -> Result<(), Thrown> {
        let time = time.map_or(Value::Null, DateTime::object);
        write(&self.0, "beginTime", time)
    }

    /// `getDuration()`, in seconds.
    pub(crate) fn duration(&self) -> Result<Option<i64>, Thrown> {
        let duration = read(&self.0, "duration")?;
        Ok((!duration.is_null()).then(|| to_int(&duration)))
    }

    /// `getBreak()`, in seconds.
    pub(crate) fn pause(&self) -> Result<i64, Thrown> {
        Ok(to_int(&read(&self.0, "break")?))
    }

    /// `isDaySelected($day)`.
    pub(crate) fn is_selected(&self, date: &DateTimeImmutable) -> Result<bool, Thrown> {
        let day = date.format("w").parse::<usize>().unwrap_or_default();
        Ok(read(&self.0, DAYS[day % DAYS.len()])?.is_truthy())
    }

    /// `getBegin()`.
    pub(crate) fn begin(&self) -> Result<Option<DateTimeImmutable>, Thrown> {
        Ok(date_of(&read(&self.0, "begin")?))
    }

    /// Stores the begin of the period and that of each new record.
    pub(crate) fn set_dates(
        &self,
        begin: DateTimeImmutable,
        valid: Vec<DateTimeImmutable>,
    ) -> Result<(), Thrown> {
        write(&self.0, "begin", Value::new_object(begin))?;
        let valid = PhpArray::list(valid.into_iter().map(Value::new_object));
        write(&self.0, "validDates", valid.into())
    }

    /// `getValidDates()`.
    pub(crate) fn valid_dates(&self) -> Result<Vec<DateTimeImmutable>, Thrown> {
        Ok(match read(&self.0, "validDates")? {
            Value::Array(dates) => dates.values().filter_map(date_of).collect(),
            _ => Vec::new(),
        })
    }

    /// `createTimesheet($periodInsert, $begin)`: the record of a day.
    pub(crate) fn record_at(&self, begin: &DateTimeImmutable) -> Result<Timesheet, Thrown> {
        let duration = self.duration()?.unwrap_or_default();
        let record = self.record()?.create_copy()?;
        if let Some(user) = self.user()? {
            record.set_user(&user)?;
        }
        record.set_begin(begin)?;
        let end = kimai_rs::date_time_factory::modify(begin, &format!("+{duration} seconds"))?;
        record.set_end(Some(&end))?;
        record.set_duration(Some(duration))?;
        record.set_pause(self.pause()?)?;
        Ok(record)
    }
}
