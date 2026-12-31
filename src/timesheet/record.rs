//! `src/Entity/Timesheet.php`: a time record, as an object with methods.

use php2rs_compatibility_tools::date::object::{DateTime, date_of, thrown};
use php2rs_compatibility_tools::date::{DateTimeImmutable, DateTimeZone};
use php2rs_compatibility_tools::value::ops::{to_float, to_int};
use php2rs_compatibility_tools::value::{Object, PhpArray, Thrown, Value};
use php2rs_doctrine_orm::collection_object::{self, ArrayCollectionObject};
use php2rs_doctrine_orm::object::{Call, clone_object, construct, register_method, void_method};
use php2rs_doctrine_orm::run_now::run_now;

use crate::doctrine::entity::{id_of, read, read_text, related, write};
use crate::doctrine::getters::local_date;
use crate::doctrine::mapping::{TIMESHEET, TIMESHEET_META};

/// `Timesheet::BILLABLE_*`: who decides if a customer pays for a record.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BillableMode {
    /// The activity, the project and the customer.
    Automatic,
    Yes,
    No,
    /// The stored value stays.
    Default,
}

impl BillableMode {
    /// The value in the form.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Automatic => "auto",
            Self::Yes => "yes",
            Self::No => "no",
            Self::Default => "default",
        }
    }

    fn of(name: &str) -> Option<Self> {
        [Self::Automatic, Self::Yes, Self::No, Self::Default]
            .into_iter()
            .find(|mode| mode.name() == name)
    }
}

/// A `Timesheet` entity.
#[derive(Clone)]
pub struct Timesheet(Object);

/// The current time in UTC, for `$modifiedAt`.
fn now_in_utc() -> Result<DateTimeImmutable, Thrown> {
    let utc = DateTimeZone::new("UTC").map_err(|error| thrown(&error))?;
    Ok(DateTimeImmutable::now().set_timezone(&utc))
}

/// A `\\DateTime` object.
fn date_object(date: &DateTimeImmutable) -> Value {
    DateTime::object(date.clone())
}

/// `(int) $value` or `null`.
fn optional_int(value: &Value) -> Option<i64> {
    (!value.is_null()).then(|| to_int(value))
}

/// `(float) $value` or `null`.
pub(super) fn optional_float(value: &Value) -> Option<f64> {
    (!value.is_null()).then(|| to_float(value))
}

/// A number or `null` as a value of PHP.
fn nullable<T: Into<Value>>(value: Option<T>) -> Value {
    value.map_or(Value::Null, Into::into)
}

/// The elements of a collection or of an array.
pub fn elements(collection: &Value) -> Result<Vec<Object>, Thrown> {
    let values = match collection {
        Value::Array(values) => values.values().cloned().collect(),
        _ => run_now(collection_object::get_values(collection))?,
    };
    let objects = values.into_iter().filter_map(|value| match value {
        Value::Object(object) => Some(object),
        _ => None,
    });
    Ok(objects.collect())
}

impl Timesheet {
    /// `new Timesheet()` of a user.
    ///
    /// # Errors
    ///
    /// The entities are not declared.
    pub fn new(user: &Object) -> Result<Self, Thrown> {
        let record = Self(construct(TIMESHEET, &[])?);
        record.set("user", Value::Object(user.clone()))?;
        Ok(record)
    }

    /// The record in a value, if it is one.
    pub fn of(value: &Value) -> Option<Self> {
        let object = value.as_object()?;
        (object.class() == TIMESHEET).then(|| Self(object.clone()))
    }

    /// The record of an entity.
    pub const fn from_object(object: Object) -> Self {
        Self(object)
    }

    /// The entity.
    pub const fn object(&self) -> &Object {
        &self.0
    }

    /// The entity as a value of PHP.
    pub fn value(&self) -> Value {
        Value::Object(self.0.clone())
    }

    fn get(&self, property: &str) -> Result<Value, Thrown> {
        read(&self.0, property)
    }

    fn set(&self, property: &str, value: Value) -> Result<(), Thrown> {
        write(&self.0, property, value)
    }

    /// `getId()`.
    pub fn id(&self) -> Result<Option<i64>, Thrown> {
        id_of(&self.0)
    }

    /// `getUser()`.
    pub fn user(&self) -> Result<Option<Object>, Thrown> {
        related(&self.0, "user")
    }

    /// `getProject()`.
    pub fn project(&self) -> Result<Option<Object>, Thrown> {
        related(&self.0, "project")
    }

    /// `getProject()?->getCustomer()`.
    pub fn customer(&self) -> Result<Option<Object>, Thrown> {
        self.project()?
            .map_or(Ok(None), |project| related(&project, "customer"))
    }

    /// `getActivity()`.
    pub fn activity(&self) -> Result<Option<Object>, Thrown> {
        related(&self.0, "activity")
    }

    /// `getBegin()`, in the time zone of the record.
    pub fn begin(&self) -> Result<Option<DateTimeImmutable>, Thrown> {
        local_date(&self.0, "begin")
    }

    /// `getEnd()`, in the time zone of the record.
    pub fn end(&self) -> Result<Option<DateTimeImmutable>, Thrown> {
        local_date(&self.0, "end")
    }

    /// `isRunning()`.
    pub fn is_running(&self) -> Result<bool, Thrown> {
        Ok(self.get("end")?.is_null())
    }

    /// `setBegin($begin)`: the time zone of the date becomes that of the
    /// record.
    pub fn set_begin(&self, begin: &DateTimeImmutable) -> Result<(), Thrown> {
        self.set("begin", date_object(begin))?;
        self.set_timezone(&begin.get_timezone().get_name())?;
        // The day is in UTC, without a conversion.
        let utc = DateTimeZone::new("UTC").map_err(|error| thrown(&error))?;
        let day = DateTimeImmutable::new(&begin.format("Y-m-d 00:00:00"), Some(&utc))
            .map_err(|error| thrown(&error))?;
        self.set("date", Value::new_object(day))
    }

    /// `setEnd($end)`: without an end, the record runs.
    pub fn set_end(&self, end: Option<&DateTimeImmutable>) -> Result<(), Thrown> {
        let Some(end) = end else {
            self.set("end", Value::Null)?;
            self.set_duration(Some(0))?;
            return self.set("rate", Value::Float(0.0));
        };
        self.set("end", date_object(end))?;
        self.set_timezone(&end.get_timezone().get_name())
    }

    /// `getTimezone()`.
    pub fn timezone(&self) -> Result<String, Thrown> {
        read_text(&self.0, "timezone")
    }

    /// `setTimezone($timezone)`.
    pub fn set_timezone(&self, name: &str) -> Result<(), Thrown> {
        self.set("timezone", Value::from(name))
    }

    /// `getBreak()`: the seconds of the break.
    pub fn pause(&self) -> Result<i64, Thrown> {
        Ok(to_int(&self.get("break")?))
    }

    /// `getCalculatedDuration()`: the time from the begin to the end, without
    /// the break.
    pub fn calculated_duration(&self) -> Result<Option<i64>, Thrown> {
        let (Some(begin), Some(end)) = (self.begin()?, self.end()?) else {
            return Ok(None);
        };
        Ok(Some(
            end.get_timestamp() - begin.get_timestamp() - self.pause()?,
        ))
    }

    /// `getDuration()`: the stored duration, or else the calculated one.
    pub fn duration(&self) -> Result<Option<i64>, Thrown> {
        match optional_int(&self.get("duration")?) {
            None => self.calculated_duration(),
            stored => Ok(stored),
        }
    }

    /// `getDuration(false)`: the stored duration.
    pub fn stored_duration(&self) -> Result<Option<i64>, Thrown> {
        Ok(optional_int(&self.get("duration")?))
    }

    /// `setUser($user)`.
    pub fn set_user(&self, user: &Object) -> Result<(), Thrown> {
        self.set("user", Value::Object(user.clone()))
    }

    /// `setDuration($duration)`.
    pub fn set_duration(&self, duration: Option<i64>) -> Result<(), Thrown> {
        self.set("duration", nullable(duration))
    }

    /// `getRate()`.
    pub fn rate(&self) -> Result<f64, Thrown> {
        Ok(to_float(&self.get("rate")?))
    }

    /// `setRate($rate)`.
    pub fn set_rate(&self, rate: f64) -> Result<(), Thrown> {
        self.set("rate", Value::Float(rate))
    }

    /// `getInternalRate()`.
    pub fn internal_rate(&self) -> Result<Option<f64>, Thrown> {
        Ok(optional_float(&self.get("internalRate")?))
    }

    /// `setInternalRate($rate)`.
    pub fn set_internal_rate(&self, rate: Option<f64>) -> Result<(), Thrown> {
        self.set("internalRate", nullable(rate))
    }

    /// `getFixedRate()`.
    pub fn fixed_rate(&self) -> Result<Option<f64>, Thrown> {
        Ok(optional_float(&self.get("fixedRate")?))
    }

    /// `setFixedRate($rate)`.
    pub fn set_fixed_rate(&self, rate: Option<f64>) -> Result<(), Thrown> {
        self.set("fixedRate", nullable(rate))
    }

    /// `getHourlyRate()`.
    pub fn hourly_rate(&self) -> Result<Option<f64>, Thrown> {
        Ok(optional_float(&self.get("hourlyRate")?))
    }

    /// `setHourlyRate($rate)`.
    pub fn set_hourly_rate(&self, rate: Option<f64>) -> Result<(), Thrown> {
        self.set("hourlyRate", nullable(rate))
    }

    /// `isExported()`.
    pub fn is_exported(&self) -> Result<bool, Thrown> {
        Ok(self.get("exported")?.is_truthy())
    }

    /// `setExported($exported)`.
    pub fn set_exported(&self, is_exported: bool) -> Result<(), Thrown> {
        self.set("exported", Value::Bool(is_exported))
    }

    /// `isBillable()`.
    pub fn is_billable(&self) -> Result<bool, Thrown> {
        Ok(self.get("billable")?.is_truthy())
    }

    /// `setBillable($billable)`.
    pub fn set_billable(&self, is_billable: bool) -> Result<(), Thrown> {
        self.set("billable", Value::Bool(is_billable))
    }

    /// `getBillableMode()`; `None` for `null` and for an unknown value.
    pub fn billable_mode(&self) -> Result<Option<BillableMode>, Thrown> {
        Ok(BillableMode::of(&read_text(&self.0, "billableMode")?))
    }

    /// `setBillableMode($mode)`.
    pub fn set_billable_mode(&self, mode: BillableMode) -> Result<(), Thrown> {
        self.set("billableMode", Value::from(mode.name()))
    }

    /// `getDescription()`; empty when there is none.
    pub fn description(&self) -> Result<String, Thrown> {
        read_text(&self.0, "description")
    }

    /// `setDescription($description)`.
    pub fn set_description(&self, description: Option<&str>) -> Result<(), Thrown> {
        self.set("description", description.map_or(Value::Null, Value::from))
    }

    /// `setProject($project)`.
    pub fn set_project(&self, project: &Object) -> Result<(), Thrown> {
        self.set("project", Value::Object(project.clone()))
    }

    /// `setActivity($activity)`.
    pub fn set_activity(&self, activity: &Object) -> Result<(), Thrown> {
        self.set("activity", Value::Object(activity.clone()))
    }

    /// `setBreak($break)`, in seconds.
    pub fn set_pause(&self, pause: i64) -> Result<(), Thrown> {
        self.set("break", Value::Int(pause))
    }

    /// `resetRates()`: the rates are calculated again.
    pub fn reset_rates(&self) -> Result<(), Thrown> {
        self.set_rate(0.0)?;
        self.set_internal_rate(None)?;
        self.set_hourly_rate(None)?;
        self.set_fixed_rate(None)?;
        self.set_billable_mode(BillableMode::Automatic)
    }

    /// `markAsModified()`.
    pub fn mark_as_modified(&self) -> Result<(), Thrown> {
        self.set("modifiedAt", Value::new_object(now_in_utc()?))
    }

    /// `clone $timesheet`: a new record that is not exported.
    pub fn duplicate(&self) -> Result<Self, Thrown> {
        clone_object(&self.0).map(Self)
    }

    /// `createCopy()`: a new record with all values of this one.
    pub fn create_copy(&self) -> Result<Self, Thrown> {
        let copy = self.duplicate()?;
        copy.set_exported(self.is_exported()?)?;
        Ok(copy)
    }

    /// Takes the project and the activity of another record.
    pub fn copy_work(&self, source: &Self) -> Result<(), Thrown> {
        ["activity", "project"]
            .into_iter()
            .try_for_each(|name| self.set(name, source.get(name)?))
    }

    /// Takes the description, the tags and the own fields of another record,
    /// and if it is billable. The rates come from the settings.
    pub fn copy_details(&self, source: &Self) -> Result<(), Thrown> {
        for name in ["description", "billable"] {
            self.set(name, source.get(name)?)?;
        }
        self.add_copies(&elements(&source.get("meta")?)?, &source.tags()?)
    }

    /// `getTags()`.
    pub fn tags(&self) -> Result<Vec<Object>, Thrown> {
        elements(&self.get("tags")?)
    }

    /// `getTagsAsArray()`: the names.
    pub fn tag_names(&self) -> Result<Vec<String>, Thrown> {
        self.tags()?
            .iter()
            .map(|tag| read_text(tag, "name"))
            .collect()
    }

    /// `addTag($tag)`.
    pub fn add_tag(&self, tag: &Object) -> Result<(), Thrown> {
        let (tags, tag) = (self.get("tags")?, Value::Object(tag.clone()));
        if run_now(collection_object::contains(&tags, &tag))? {
            return Ok(());
        }
        collection_object::add(&tags, tag)
    }

    /// `removeTag($tag)`.
    pub fn remove_tag(&self, tag: &Object) -> Result<(), Thrown> {
        let (tags, tag) = (self.get("tags")?, Value::Object(tag.clone()));
        run_now(collection_object::remove_element(&tags, &tag)).map(drop)
    }

    /// `__construct()`.
    fn construct(&self) -> Result<(), Thrown> {
        for property in ["tags", "meta"] {
            let empty = ArrayCollectionObject::new(PhpArray::new());
            self.set(property, Value::Object(empty))?;
        }
        self.mark_as_modified()
    }

    /// `__clone()`: the new record has own collections.
    fn separate(&self) -> Result<(), Thrown> {
        let (meta, tags) = (elements(&self.get("meta")?)?, self.tags()?);
        self.set("id", Value::Null)?;
        self.set("exported", Value::Bool(false))?;
        self.construct()?;
        self.add_copies(&meta, &tags)
    }

    /// Adds copies of own fields, and tags.
    fn add_copies(&self, meta: &[Object], tags: &[Object]) -> Result<(), Thrown> {
        for field in meta {
            let copy = clone_object(field)?;
            write(&copy, "timesheet", self.value())?;
            collection_object::add(&self.get("meta")?, Value::Object(copy))?;
        }
        tags.iter().try_for_each(|tag| self.add_tag(tag))
    }
}

/// The date of an argument.
fn date_argument(call: Call<'_>) -> Result<Option<DateTimeImmutable>, Thrown> {
    let argument = call.argument(0);
    if argument.is_null() {
        return Ok(None);
    }
    let date = date_of(&argument);
    let error = || Thrown::new("TypeError", "The argument is no date.", 0);
    date.ok_or_else(error).map(Some)
}

/// The tag of an argument.
fn tag_argument(call: Call<'_>) -> Result<Object, Thrown> {
    match call.argument(0) {
        Value::Object(tag) => Ok(tag),
        _ => Err(Thrown::new("TypeError", "The argument is no tag.", 0)),
    }
}

/// Declares a method without a result.
fn declare(
    name: &str,
    body: impl Fn(&Timesheet, Call<'_>) -> Result<(), Thrown> + Send + Sync + 'static,
) {
    let body = void_method(move |this, call| body(&Timesheet::from_object(this.clone()), call));
    register_method(TIMESHEET, name, body);
}

/// Declares the methods that change a record, for the forms and for Doctrine.
/// The getters are in [`crate::doctrine::getters`].
pub fn register() {
    declare("__construct", |record, _| record.construct());
    declare("__clone", |record, _| record.separate());
    register_method(
        TIMESHEET_META,
        "__clone",
        void_method(|this, _| write(this, "id", Value::Null)),
    );
    for (name, property) in [
        ("setUser", "user"),
        ("setProject", "project"),
        ("setActivity", "activity"),
        ("setDescription", "description"),
        ("setBillableMode", "billableMode"),
    ] {
        declare(name, move |record, call| {
            record.set(property, call.argument(0))
        });
    }
    for (name, property) in [("setExported", "exported"), ("setBillable", "billable")] {
        declare(name, move |record, call| {
            record.set(property, Value::Bool(call.argument(0).is_truthy()))
        });
    }
    for (name, property) in [
        ("setInternalRate", "internalRate"),
        ("setFixedRate", "fixedRate"),
        ("setHourlyRate", "hourlyRate"),
    ] {
        declare(name, move |record, call| {
            record.set(property, nullable(optional_float(&call.argument(0))))
        });
    }
    declare("setDuration", |record, call| {
        record.set_duration(optional_int(&call.argument(0)))
    });
    declare("setBreak", |record, call| {
        record.set_pause(to_int(&call.argument(0)))
    });
    declare("setBegin", |record, call| match date_argument(call)? {
        Some(begin) => record.set_begin(&begin),
        None => Err(Thrown::new("TypeError", "A record needs a begin.", 0)),
    });
    declare("setEnd", |record, call| {
        record.set_end(date_argument(call)?.as_ref())
    });
    declare("addTag", |record, call| {
        record.add_tag(&tag_argument(call)?)
    });
    declare("removeTag", |record, call| {
        record.remove_tag(&tag_argument(call)?)
    });
}
