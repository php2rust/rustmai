//! `Controller/McpController.php`: the records as an agent reads them.

use kimai_rs::doctrine::entity::{read, related};
use kimai_rs::pagination::Pagination;
use kimai_rs::timesheet::record::Timesheet;
use kimai_rs::user::display_name_of;
use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::date::object::date_of;
use php2rs_compatibility_tools::value::{Object, PhpArray, Thrown, Value, php_array};

/// `DateTimeInterface::ATOM`.
const ATOM: &str = "Y-m-d\\TH:i:sP";

fn time(date: Option<DateTimeImmutable>) -> Value {
    date.map_or(Value::Null, |date| date.format(ATOM).into())
}

/// The date that a method of an entity gives.
fn date_by(entity: &Object, method: &str) -> Result<Value, Thrown> {
    let date = entity.call_method(method, &[]).transpose()?;
    Ok(time(date.as_ref().and_then(date_of)))
}

fn add(fields: &mut PhpArray, entity: &Object, names: &[(&str, &str)]) -> Result<(), Thrown> {
    for (name, property) in names {
        fields.insert(*name, read(entity, property)?);
    }
    Ok(())
}

/// The id and the name of another record.
pub(super) fn reference(entity: Option<&Object>) -> Result<Value, Thrown> {
    let Some(entity) = entity else {
        return Ok(Value::Null);
    };
    Ok(php_array!["id" => read(entity, "id")?, "name" => read(entity, "name")?].into())
}

/// What a search gives for a record.
pub(super) fn found(entity: &Object, owner: Option<&'static str>) -> Result<Value, Thrown> {
    let mut fields = PhpArray::new();
    for name in ["id", "name", "number", "visible"] {
        fields.insert(name, read(entity, name)?);
    }
    if let Some(owner) = owner {
        fields.insert(owner, reference(related(entity, owner)?.as_ref())?);
    }
    Ok(fields.into())
}

/// `normalizeCustomer($customer)`.
pub(super) fn customer(entity: &Object) -> Result<Value, Thrown> {
    let mut fields = PhpArray::new();
    let names = [
        ("id", "id"),
        ("name", "name"),
        ("number", "number"),
        ("description", "comment"),
        ("visible", "visible"),
        ("company", "company"),
        ("contact", "contact"),
        ("country", "country"),
        ("currency", "currency"),
    ];
    add(&mut fields, entity, &names)?;
    fields.insert("created_at", time(date_of(&read(entity, "createdAt")?)));
    Ok(fields.into())
}

/// `normalizeProject($project)`.
pub(super) fn project(entity: &Object) -> Result<Value, Thrown> {
    let mut fields = PhpArray::new();
    let names = [
        ("id", "id"),
        ("name", "name"),
        ("number", "number"),
        ("description", "comment"),
        ("visible", "visible"),
        ("order_number", "orderNumber"),
    ];
    add(&mut fields, entity, &names)?;
    for (name, method) in [
        ("order_date", "getOrderDate"),
        ("project_start", "getStart"),
        ("project_end", "getEnd"),
    ] {
        fields.insert(name, date_by(entity, method)?);
    }
    let owner = related(entity, "customer")?;
    fields.insert("customer", reference(owner.as_ref())?);
    fields.insert("created_at", time(date_of(&read(entity, "createdAt")?)));
    Ok(fields.into())
}

/// `normalizeActivity($activity)`.
pub(super) fn activity(entity: &Object) -> Result<Value, Thrown> {
    let mut fields = PhpArray::new();
    let names = [
        ("id", "id"),
        ("name", "name"),
        ("number", "number"),
        ("description", "comment"),
        ("visible", "visible"),
    ];
    add(&mut fields, entity, &names)?;
    let project = related(entity, "project")?;
    let customer = match &project {
        Some(project) => related(project, "customer")?,
        None => None,
    };
    fields.insert("project", reference(project.as_ref())?);
    fields.insert("customer", reference(customer.as_ref())?);
    fields.insert("created_at", time(date_of(&read(entity, "createdAt")?)));
    Ok(fields.into())
}

/// `normalizeTag($tag)`.
pub(super) fn tag(entity: &Object) -> Result<Value, Thrown> {
    let mut fields = PhpArray::new();
    for name in ["id", "name", "color", "visible"] {
        fields.insert(name, read(entity, name)?);
    }
    Ok(fields.into())
}

/// `normalizeTimesheet($timesheet)`.
fn fields(record: &Timesheet) -> Result<PhpArray, Thrown> {
    let tags = record.tags()?;
    let tags = tags.iter().map(|tag| reference(Some(tag)));
    let tags = tags.collect::<Result<Vec<_>, _>>()?;
    let duration = record.duration()?;
    Ok(php_array![
        "id" => read(record.object(), "id")?,
        "begin" => time(record.begin()?),
        "end" => time(record.end()?),
        "duration" => duration.map_or(Value::Null, Value::Int),
        "description" => read(record.object(), "description")?,
        "billable" => record.is_billable()?,
        "exported" => record.is_exported()?,
        "activity" => reference(record.activity()?.as_ref())?,
        "project" => reference(record.project()?.as_ref())?,
        "customer" => reference(record.customer()?.as_ref())?,
        "tags" => PhpArray::list(tags),
    ])
}

/// `normalizeTimesheet($timesheet)`.
pub(super) fn timesheet(record: &Timesheet) -> Result<Value, Thrown> {
    fields(record).map(Value::Array)
}

/// `normalizeTimesheet($timesheet, true)`.
pub(super) fn timesheet_of_user(record: &Timesheet) -> Result<Value, Thrown> {
    let mut fields = fields(record)?;
    let user = if let Some(user) = record.user()? {
        php_array![
            "id" => read(&user, "id")?,
            "username" => read(&user, "username")?,
            "display_name" => display_name_of(&user)?,
        ]
    } else {
        php_array![
            "id" => Value::Null,
            "username" => Value::Null,
            "display_name" => Value::Null,
        ]
    };
    fields.insert("user", user.into());
    Ok(fields.into())
}

/// `paginationPayload($pagination, $key, $items)`.
pub(super) fn page(pagination: &Pagination, name: &str, items: Vec<Value>) -> PhpArray {
    let mut page = php_array![
        "count" => php_len(&items),
        "total" => pagination.total,
        "page" => pagination.page,
        "pages" => pagination.pages(),
        "size" => pagination.size,
    ];
    page.insert(name, PhpArray::list(items).into());
    page
}

/// The items with their number.
pub(super) fn counted(name: &str, items: Vec<Value>) -> PhpArray {
    let mut counted = php_array!["count" => php_len(&items)];
    counted.insert(name, PhpArray::list(items).into());
    counted
}

fn php_len(items: &[Value]) -> i64 {
    i64::try_from(items.len()).unwrap_or(i64::MAX)
}
