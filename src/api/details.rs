//! The entities that have a route of their own, as the serializer writes
//! them: the groups `GROUPS_ENTITY`, `GROUPS_COLLECTION` and `GROUPS_RATE` of
//! the controllers in `src/API/*.php`.

use php2rs_compatibility_tools::value::{Object, PhpArray, Thrown, Value};

use super::entity::{
    add, add_activity, add_project, before, expanded, finished, meta_fields, reference, safe_color,
    team, user,
};
use crate::doctrine::entity::{items, read, read_text, related};
use crate::user::entity::visible_preferences;

/// The properties of an entity for the budget that the user can see
/// (`BudgetExclusionStrategy`).
#[derive(Debug, Clone, Copy)]
pub enum Budget {
    Hidden,
    /// The permission `budget`.
    Money,
    /// The permission `time`.
    Time,
    All,
}

impl Budget {
    const fn properties(self) -> &'static [&'static str] {
        match self {
            Self::All => &["budget", "timeBudget", "budgetType"],
            Self::Money => &["budget", "budgetType"],
            Self::Time => &["timeBudget", "budgetType"],
            Self::Hidden => &[],
        }
    }
}

/// How much of a customer an answer has.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CustomerDetails {
    /// The groups of a list.
    Basic,
    /// Also the group `Customer_Details`.
    Address,
    /// The group `Customer_Entity`.
    All,
}

/// The teams of an entity.
fn teams(entity: &Object) -> Result<Value, Thrown> {
    let teams = items(entity, "teams")?;
    let teams: Vec<_> = teams.iter().map(team).collect::<Result<_, _>>()?;
    Ok(Value::Array(PhpArray::list(teams)))
}

/// The end of a customer, a project and an activity.
fn add_end(fields: &mut PhpArray, entity: &Object, budget: Budget) -> Result<(), Thrown> {
    add(fields, entity, budget.properties())?;
    add(fields, entity, &["color"])
}

/// One customer.
///
/// # Errors
///
/// What the database reports.
pub fn one_customer(
    entity: &Object,
    details: CustomerDetails,
    budget: Budget,
) -> Result<Value, Thrown> {
    let has_address = details != CustomerDetails::Basic;
    let has_all = details == CustomerDetails::All;
    let mut fields = PhpArray::new();
    let color = safe_color(entity, &read_text(entity, "name")?)?;
    fields.insert("color-safe", color);
    let names = [
        "id", "name", "number", "comment", "visible", "billable", "company",
    ];
    add(&mut fields, entity, &names)?;
    if has_address {
        add(&mut fields, entity, &["vatId"])?;
    }
    if has_all {
        add(&mut fields, entity, &["contact", "address"])?;
    }
    let names = ["country", "language", "currency", "phone", "fax", "mobile"];
    add(&mut fields, entity, &names)?;
    if has_all {
        add(&mut fields, entity, &["email"])?;
    }
    add(&mut fields, entity, &["homepage", "timezone"])?;
    fields.insert("metaFields", meta_fields(entity)?);
    fields.insert("teams", teams(entity)?);
    if has_address {
        let names = [
            "addressLine1",
            "addressLine2",
            "addressLine3",
            "postCode",
            "city",
        ];
        add(&mut fields, entity, &names)?;
    }
    if has_all {
        add(&mut fields, entity, &["invoiceEmail", "buyerReference"])?;
    }
    add_end(&mut fields, entity, budget)?;
    Ok(Value::Array(fields))
}

/// The start of an entity that has an owner: the name and the id of the owner,
/// the color and the id.
fn child(entity: &Object, owner_name: &'static str) -> Result<PhpArray, Thrown> {
    let mut fields = PhpArray::new();
    let owner = related(entity, owner_name)?;
    let title = owner.as_ref().map(|owner| read(owner, "name"));
    fields.insert("parentTitle", title.transpose()?.unwrap_or_default());
    fields.insert(owner_name, reference(owner.as_ref())?);
    let color = safe_color(entity, &read_text(entity, "name")?)?;
    fields.insert("color-safe", color);
    add(&mut fields, entity, &["id"])?;
    Ok(fields)
}

/// One project.
///
/// # Errors
///
/// What the database reports.
pub fn one_project(entity: &Object, budget: Budget) -> Result<Value, Thrown> {
    let mut fields = child(entity, "customer")?;
    add_project(&mut fields, entity)?;
    fields.insert("teams", teams(entity)?);
    add(&mut fields, entity, &["globalActivities", "number"])?;
    add_end(&mut fields, entity, budget)?;
    Ok(Value::Array(fields))
}

/// One activity.
///
/// # Errors
///
/// What the database reports.
pub fn one_activity(entity: &Object, budget: Budget) -> Result<Value, Thrown> {
    let mut fields = child(entity, "project")?;
    add_activity(&mut fields, entity)?;
    fields.insert("teams", teams(entity)?);
    add(&mut fields, entity, &["number"])?;
    add_end(&mut fields, entity, budget)?;
    Ok(Value::Array(fields))
}

/// A rate of a customer, a project or an activity.
///
/// # Errors
///
/// What the database reports.
pub fn rate(entity: &Object) -> Result<Value, Thrown> {
    let mut fields = PhpArray::new();
    add(&mut fields, entity, &["id"])?;
    fields.insert("user", expanded(related(entity, "user")?, user)?);
    add(&mut fields, entity, &["rate", "internalRate", "isFixed"])?;
    Ok(Value::Array(fields))
}

/// One tag.
///
/// # Errors
///
/// What the database reports.
pub fn one_tag(entity: &Object) -> Result<Value, Thrown> {
    let mut fields = PhpArray::new();
    let color = safe_color(entity, &read_text(entity, "name")?)?;
    fields.insert("color-safe", color);
    add(&mut fields, entity, &["id", "name", "visible", "color"])?;
    Ok(Value::Array(fields))
}

/// One user, without the group `User_Entity`.
///
/// # Errors
///
/// What the database reports.
pub fn user_of_list(entity: &Object) -> Result<Value, Thrown> {
    user(entity).map(Value::Array)
}

/// One user with the group `User_Entity`: the visible preferences, the teams,
/// the roles and the supervisor.
///
/// # Errors
///
/// What the database reports.
pub fn one_user(entity: &Object) -> Result<Value, Thrown> {
    before(entity)?;
    let mut preferences = Vec::new();
    for preference in visible_preferences(entity)? {
        let mut fields = PhpArray::new();
        add(&mut fields, &preference, &["name", "value"])?;
        preferences.push(Value::Array(fields));
    }
    let (mut memberships, mut teams) = (Vec::new(), Vec::new());
    for member in items(entity, "memberships")? {
        let Some(of) = related(&member, "team")? else {
            continue;
        };
        // The user of the membership is the user of this answer, which the
        // serializer does not write again.
        let mut fields = PhpArray::new();
        fields.insert("team", team(&of)?);
        add(&mut fields, &member, &["teamlead"])?;
        memberships.push(Value::Array(fields));
        teams.push(team(&of)?);
    }
    let roles = match read(entity, "roles")? {
        Value::Array(roles) => PhpArray::list(roles.values().cloned()),
        _ => PhpArray::new(),
    };
    let supervisor = expanded(related(entity, "supervisor")?, user)?;

    let mut fields = PhpArray::new();
    for (name, value) in user(entity)?.iter() {
        fields.insert(name.clone(), value.clone());
        // The properties of the group are between the others.
        let name = Value::from(name.clone()).to_php_string();
        let name = name.unwrap_or_default();
        let next = match &*name.to_string_lossy() {
            "apiToken" => ("preferences", &preferences),
            "language" => ("teams", &teams),
            "avatar" => ("memberships", &memberships),
            "enabled" => {
                fields.insert("roles", Value::Array(roles.clone()));
                continue;
            }
            "systemAccount" => {
                fields.insert("supervisor", supervisor.clone());
                continue;
            }
            _ => continue,
        };
        fields.insert(next.0, Value::Array(PhpArray::list(next.1.iter().cloned())));
    }
    finished(entity, fields).map(Value::Array)
}
