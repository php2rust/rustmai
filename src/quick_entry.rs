//! `src/Model/QuickEntryWeek.php` and `src/Model/QuickEntryModel.php`: the
//! rows of the page with the times of a week.

use std::cmp::Ordering;

use php2rs_compatibility_tools::intl::zend_sort::zend_sort;
use php2rs_compatibility_tools::value::object::StdClass;
use php2rs_compatibility_tools::value::{Key, Object, PhpArray, Thrown, Value, php_array};
use php2rs_doctrine_orm::object::clone_object;

use crate::doctrine::entity::read_text;
use crate::own_field;
use crate::timesheet::record::Timesheet;

/// `QuickEntryModel`: the records of a week with one project and one
/// activity.
#[derive(Clone)]
pub struct Row(Object);

/// An entity or `null`.
fn nullable(entity: Option<Object>) -> Value {
    entity.map_or(Value::Null, Value::Object)
}

/// Copies of own fields.
fn copies(fields: &[Object]) -> Result<PhpArray, Thrown> {
    let copies = fields
        .iter()
        .map(|field| clone_object(field).map(Value::Object));
    Ok(PhpArray::list(copies.collect::<Result<Vec<_>, _>>()?))
}

impl Row {
    /// A row with a record for each day. The page also has a hidden
    /// `prototype`, from which a script makes more rows.
    pub fn value_of(
        user: &Object,
        project: Option<Object>,
        activity: Option<Object>,
        records: &[Timesheet],
        fields: &[Object],
        is_prototype: bool,
    ) -> Result<Value, Thrown> {
        Ok(StdClass::object(php_array![
            "user" => Value::Object(user.clone()),
            "project" => nullable(project),
            "activity" => nullable(activity),
            "metaFields" => copies(fields)?,
            "timesheets" => PhpArray::list(records.iter().map(Timesheet::value)),
            "prototype" => is_prototype,
        ]))
    }

    /// The row in the data of a form.
    pub fn of(value: &Value) -> Option<Self> {
        let object = value.as_object()?;
        (object.class() == StdClass::CLASS).then(|| Self(object.clone()))
    }

    /// The row as a value of PHP.
    pub fn value(&self) -> Value {
        Value::Object(self.0.clone())
    }

    fn get(&self, name: &str) -> Value {
        let values = self.0.properties();
        values.get(&Key::from(name)).cloned().unwrap_or_default()
    }

    fn entity(&self, name: &str) -> Option<Object> {
        self.get(name).as_object().cloned()
    }

    /// `getUser()`.
    pub fn user(&self) -> Option<Object> {
        self.entity("user")
    }

    /// `getProject()`.
    pub fn project(&self) -> Option<Object> {
        self.entity("project")
    }

    /// `getActivity()`.
    pub fn activity(&self) -> Option<Object> {
        self.entity("activity")
    }

    /// `isPrototype()`. Also a copy of the prototype is one.
    pub fn is_prototype(&self) -> bool {
        self.get("prototype").is_truthy()
    }

    /// `getMetaFields()`: the own fields that the page shows for the row.
    pub fn fields(&self) -> Vec<Object> {
        match self.get("metaFields") {
            Value::Array(fields) => fields
                .values()
                .filter_map(Value::as_object)
                .cloned()
                .collect(),
            _ => Vec::new(),
        }
    }

    /// Gives the own fields the values that the records have.
    ///
    /// # Errors
    ///
    /// The database does not answer.
    pub fn read_fields(&self) -> Result<(), Thrown> {
        for field in self.fields() {
            let name = own_field::name(&field)?;
            for record in self.records() {
                let Some(stored) = own_field::field(record.object(), &name)? else {
                    continue;
                };
                let value = own_field::value(&stored)?;
                if !value.is_null() {
                    own_field::set_value(&field, value)?;
                }
            }
        }
        Ok(())
    }

    /// Gives all records the values of the own fields.
    ///
    /// # Errors
    ///
    /// The database does not answer.
    pub fn write_fields(&self) -> Result<(), Thrown> {
        for field in self.fields() {
            let (name, value) = (own_field::name(&field)?, own_field::value(&field)?);
            for record in self.records() {
                let Some(stored) = own_field::field(record.object(), &name)? else {
                    own_field::set_field(record.object(), &clone_object(&field)?)?;
                    continue;
                };
                if !own_field::value(&stored)?.identical(&value) {
                    own_field::set_value(&stored, value.clone())?;
                    record.mark_as_modified()?;
                }
            }
        }
        Ok(())
    }

    /// `getTimesheets()`.
    pub fn records(&self) -> Vec<Timesheet> {
        match self.get("timesheets") {
            Value::Array(records) => records.values().filter_map(Timesheet::of).collect(),
            _ => Vec::new(),
        }
    }

    /// `hasExistingTimesheet()`.
    ///
    /// # Errors
    ///
    /// The row has an object that is no record.
    pub fn has_existing_record(&self) -> Result<bool, Thrown> {
        for record in self.records() {
            if record.id()?.is_some() {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// `getNewTimesheet()`: the records for which the user typed a duration.
    ///
    /// # Errors
    ///
    /// The row has an object that is no record.
    pub fn new_records(&self) -> Result<Vec<Timesheet>, Thrown> {
        let mut records = Vec::new();
        for record in self.records() {
            if record.id()?.is_none() && record.stored_duration()?.is_some() {
                records.push(record);
            }
        }
        Ok(records)
    }

    /// `clone $model`: the copy has own records. In Kimai it does not have own
    /// fields, so that all new rows get the values of the last one.
    ///
    /// # Errors
    ///
    /// A record cannot be copied.
    pub fn duplicate(&self) -> Result<Value, Thrown> {
        let mut values = self.0.properties();
        let records: Vec<_> = self
            .records()
            .iter()
            .map(|record| record.duplicate().map(|copy| copy.value()))
            .collect::<Result<_, _>>()?;
        values.insert("timesheets", PhpArray::list(records).into());
        values.insert("metaFields", copies(&self.fields())?.into());
        Ok(StdClass::object(values))
    }

    fn project_name(&self) -> Result<Option<String>, Thrown> {
        self.project()
            .map(|project| read_text(&project, "name"))
            .transpose()
    }
}

/// `sortByProjectName($a, $b)`: rows without a project are last. It never
/// tells that two rows are equal.
fn compare(left: Option<&String>, right: Option<&String>) -> Ordering {
    let is_less = match (left, right) {
        (Some(left), Some(right)) => left < right,
        (left, right) => left.is_some() && right.is_none(),
    };
    if is_less {
        Ordering::Less
    } else {
        Ordering::Greater
    }
}

/// `getRows()`: the rows by the names of their projects. Each row keeps its
/// key, which the names of the form fields have.
///
/// # Errors
///
/// A project has no name.
pub fn in_order(rows: &PhpArray) -> Result<PhpArray, Thrown> {
    let mut sorted = Vec::new();
    for (key, value) in rows {
        let name = Row::of(value).map_or(Ok(None), |row| row.project_name())?;
        sorted.push((name, key.clone(), value.clone()));
    }
    zend_sort(&mut sorted, |left, right| {
        compare(left.0.as_ref(), right.0.as_ref())
    });
    let sorted = sorted.into_iter().map(|(_, key, value)| (key, value));
    Ok(sorted.collect())
}

/// `new QuickEntryWeek()` with rows, for the form.
///
/// # Errors
///
/// A project has no name.
pub fn week(rows: &PhpArray) -> Result<Value, Thrown> {
    Ok(StdClass::object(php_array!["rows" => in_order(rows)?]))
}

/// The value of a property of the data of the form.
fn rows_of(week: &Value) -> PhpArray {
    let values = week.as_object().map_or_default(|week| week.properties());
    match values.get(&Key::from("rows")) {
        Some(Value::Array(rows)) => rows.clone(),
        _ => PhpArray::new(),
    }
}

/// The rows of the data of the form.
pub fn rows(week: &Value) -> Vec<Row> {
    rows_of(week).values().filter_map(Row::of).collect()
}

/// `getRows()` after the user sent the form, whose first data had the rows of
/// `first`. The form replaces the rows only when they are not the same, and
/// the order of rows with one project depends on that.
///
/// # Errors
///
/// A project has no name.
pub fn sent_rows(week: &Value, first: &PhpArray) -> Result<Vec<Row>, Thrown> {
    let (sent, unchanged) = (rows_of(week), in_order(first)?);
    let rows = if Value::from(sent.clone()).identical(&Value::from(unchanged.clone())) {
        unchanged
    } else {
        in_order(&sent)?
    };
    Ok(rows.values().filter_map(Row::of).collect())
}
