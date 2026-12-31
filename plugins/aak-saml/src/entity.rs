//! `Entity/AakSamlTeamMeta.php` and `Entity/AakSamlClaimsLog.php`.

use kimai_rs::date_time_factory::utc_date;
use kimai_rs::doctrine::entity::write;
use kimai_rs::doctrine::mapping::TEAM;
use kimai_rs::doctrine::mapping::property::{
    Property, class_attributes, column, declare, join_column, unique,
};
use kimai_rs::plugin::EntityClass;
use php2rs_compatibility_tools::hash::{Output, hash};
use php2rs_compatibility_tools::value::serialize::serialize;
use php2rs_compatibility_tools::value::{Object, PhpArray, Thrown, Value};
use php2rs_doctrine_orm::object::construct;

use crate::claims::Claims;

/// `AakSamlTeamMeta::class`.
pub(crate) const TEAM_META: &str = "KimaiPlugin\\AakSamlBundle\\Entity\\AakSamlTeamMeta";
/// `AakSamlClaimsLog::class`.
pub(crate) const CLAIMS_LOG: &str = "KimaiPlugin\\AakSamlBundle\\Entity\\AakSamlClaimsLog";

/// The length of the texts in both tables.
const LENGTH: i64 = 255;
const DATE: &str = "datetime_immutable";

/// The properties and columns for the id and the name of a unit, from the top
/// to the bottom.
const UNITS: [[(&str, &str); 2]; 5] = [
    [("companyId", "company_id"), ("companyName", "company_name")],
    [
        ("divisionId", "division_id"),
        ("divisionName", "division_name"),
    ],
    [("departmentId", "dept_id"), ("departmentName", "dept_name")],
    [
        ("subDepartmentId", "sub_dept_id"),
        ("subDepartmentName", "sub_dept_name"),
    ],
    [("officeId", "office_id"), ("officeName", "office_name")],
];

const fn no_methods() {}

pub(crate) static ENTITIES: [EntityClass; 2] = [
    EntityClass {
        class: TEAM_META,
        mapping: map_team_meta,
        methods: no_methods,
        rules: |_| Ok(()),
    },
    EntityClass {
        class: CLAIMS_LOG,
        mapping: map_claims_log,
        methods: no_methods,
        rules: |_| Ok(()),
    },
];

fn map_team_meta() {
    let attributes = class_attributes(TEAM_META, "kimai2_aak_saml_team_meta")
        .class(unique(&["org_unit_id", "manager_email"]));
    let mut properties = vec![
        Property::id(),
        Property::many_to_one("team", TEAM, None, join_column(false, "")),
        Property::with_default(
            "orgUnitId",
            "int",
            0.into(),
            column("org_unit_id", "integer"),
        ),
        Property::text("managerEmail", "manager_email", LENGTH, false),
        Property::text("managerName", "manager_name", LENGTH, false),
    ];
    for [(id, id_column), (name, name_column)] in UNITS {
        properties.push(Property::optional(id, "int", id_column, "integer"));
        properties.push(Property::text(name, name_column, LENGTH, true));
    }
    let none = Value::Array(PhpArray::new());
    let ids = column("dept_ids", "json");
    properties.push(Property::with_default("departmentIds", "array", none, ids));
    declare(TEAM_META, attributes, properties);
}

fn map_claims_log() {
    let date = |name, column_name| Property::optional(name, "DateTimeImmutable", column_name, DATE);
    let none = Value::Array(PhpArray::new());
    let properties = vec![
        Property::id(),
        Property::text("samlUserEmail", "saml_user_email", LENGTH, false),
        Property::flag("loginSuccess", "login_success", false),
        date("loggedAt", "logged_at"),
        date("lastSamlLoginAt", "last_saml_login_at"),
        Property::text("claimsHash", "claims_hash", LENGTH, false),
        Property::with_default("claims", "array", none, column("claims", "json")),
        Property::text("exceptionMessage", "exceptionMessage", LENGTH, true),
    ];
    let attributes = class_attributes(CLAIMS_LOG, "kimai2_aak_saml_claims_log");
    declare(CLAIMS_LOG, attributes, properties);
}

/// The unit of a team, and who leads it.
pub(crate) struct Unit<'a> {
    pub id: i64,
    pub name: &'a str,
    pub manager_email: &'a str,
    pub manager_name: &'a str,
}

/// `AakSamlTeamMeta::setValues(…)`.
pub(crate) fn set_values(meta: &Object, claims: &Claims, unit: &Unit<'_>) -> Result<(), Thrown> {
    write(meta, "orgUnitId", unit.id.into())?;
    let ids = claims.ids.iter().map(|&id| Value::from(id));
    write(meta, "departmentIds", Value::Array(PhpArray::list(ids)))?;
    write(meta, "managerEmail", unit.manager_email.into())?;
    write(meta, "managerName", unit.manager_name.into())?;
    // The team of someone who leads a unit has one level less than the claims.
    // An id that is not in the list counts as the top level.
    let depth = claims.ids.iter().position(|&id| id == unit.id);
    let depth = depth.unwrap_or_default();
    for (level, [(id, _), (name, _)]) in UNITS.into_iter().enumerate() {
        let is_known = level <= depth;
        let unit_id = claims.ids.get(level).filter(|_| is_known);
        let unit_name = claims.names.get(level).filter(|_| is_known);
        write(meta, id, unit_id.map_or(Value::Null, |&id| id.into()))?;
        let unit_name = unit_name.map_or(Value::Null, |name| name.as_str().into());
        write(meta, name, unit_name)?;
    }
    Ok(())
}

/// `new AakSamlClaimsLog($samlUserEmail, $succes, $claims, $exception)`.
pub(crate) fn new_log(
    username: &str,
    claims: PhpArray,
    error: Option<&Thrown>,
) -> Result<Object, Thrown> {
    let log = construct(CLAIMS_LOG, &[])?;
    write(&log, "samlUserEmail", username.into())?;
    write(&log, "loginSuccess", error.is_none().into())?;
    let claims = Value::Array(claims);
    let hash = hash(b"sha256", serialize(&claims).as_bytes(), Output::Hex)?;
    write(&log, "claimsHash", hash.into())?;
    write(&log, "claims", claims)?;
    if let Some(error) = error {
        let message = error.message.to_string_lossy();
        let message: String = message.chars().take(255).collect();
        write(&log, "exceptionMessage", message.into())?;
    }
    let now = Value::new_object(utc_date("now")?);
    write(&log, "loggedAt", now.clone())?;
    write(&log, "lastSamlLoginAt", now)?;
    Ok(log)
}
