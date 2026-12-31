//! `Service/SamlDTO.php`: what the identity provider tells about a user.

use kimai_rs::doctrine::entity::text;
use php2rs_compatibility_tools::value::ops::to_int;
use php2rs_compatibility_tools::value::{Key, PhpArray, Thrown, Value};

const EXCEPTION: &str = "KimaiPlugin\\AakSamlBundle\\Exception\\AakSamlException";

const AZ_IDENT: &str = "http://schemas.microsoft.com/ws/2008/06/identity/claims/windowsaccountname";
const NAME: &str = "http://schemas.xmlsoap.org/ws/2005/05/identity/claims/name";
const EMAIL: &str = "http://schemas.xmlsoap.org/ws/2005/05/identity/claims/emailaddress";
pub(crate) const MANAGER_EMAIL: &str = "personaleLederUPN";
const MANAGER_NAME: &str = "personaleLederDisplayName";
const IDS: &str = "extensionAttribute7";
const EMPLOYEES: &str = "employeeList";
/// The claims with the names of the units, from the top to the bottom.
const UNITS: [&str; LEVELS] = [
    "companyname",
    "division",
    "department",
    "extensionAttribute12",
    "Office",
];
/// The number of levels with a known name.
pub(crate) const LEVELS: usize = 5;

/// `new AakSamlException($message)`.
pub(crate) fn refused(message: impl Into<String>) -> Thrown {
    Thrown::new(EXCEPTION, message.into(), 0)
}

/// `SamlDTO`.
#[derive(Debug)]
pub(crate) struct Claims {
    pub az_ident: String,
    pub display_name: String,
    pub email: String,
    pub manager_email: String,
    pub manager_name: String,
    /// `$departmentIds`, from the top to the bottom. There is always one.
    pub ids: Vec<i64>,
    /// The names for the first levels.
    pub names: [String; LEVELS],
    /// The addresses of those that the user leads.
    employees: Vec<String>,
}

/// `getAttributeValue($attributeName, $samlAttributes)`.
fn value(claims: &PhpArray, name: &str) -> Result<String, Thrown> {
    let Some(values) = claims.get(&Key::from(name)) else {
        return Err(refused(format!("Missing SAML attribute: {name}")));
    };
    let wrong_type = |expected: &str| {
        let message = format!("The SAML attribute {name} is not {expected}");
        Thrown::new("TypeError", message, 0)
    };
    let Value::Array(values) = values else {
        return Err(wrong_type("a list"));
    };
    if values.len() != 1 {
        return Err(refused(format!(
            "Unexpected number of values for SAML attribute: {name} Expected 1, {} given.",
            values.len()
        )));
    }
    let value = values.values().next().and_then(text);
    value.ok_or_else(|| wrong_type("a text"))
}

/// An id in the list of a claim.
fn id(part: &str) -> Result<i64, Thrown> {
    let id = to_int(&Value::from(part));
    match id {
        ..0 => Err(refused(format!(
            "Invalid id value \"{id}\" - Expected a positive integer."
        ))),
        0 => Err(refused(format!(
            "Invalid id value \"{id}\" - Cannot convert to integer."
        ))),
        1.. => Ok(id),
    }
}

impl Claims {
    /// `new SamlDTO($samlAttributes)`.
    ///
    /// # Errors
    ///
    /// A claim is missing, or its value is not valid.
    pub(crate) fn new(claims: &PhpArray) -> Result<Self, Thrown> {
        let [az_ident, display_name, email, manager_email, manager_name] =
            [AZ_IDENT, NAME, EMAIL, MANAGER_EMAIL, MANAGER_NAME].map(|name| value(claims, name));
        let (az_ident, display_name, email) = (az_ident?, display_name?, email?);
        let (manager_email, manager_name) = (manager_email?, manager_name?);
        let mut names = <[String; LEVELS]>::default();
        for (name, claim) in names.iter_mut().zip(UNITS) {
            *name = value(claims, claim)?;
        }
        let ids = value(claims, IDS)?;
        let ids = ids.split(';').map(id).collect::<Result<_, _>>()?;
        let employees = value(claims, EMPLOYEES)?;
        let employees = employees.split(';').filter(|email| !email.is_empty());
        Ok(Self {
            az_ident,
            display_name,
            email,
            manager_email,
            manager_name,
            ids,
            names,
            employees: employees.map(str::to_owned).collect(),
        })
    }

    /// `isTeamLead()`.
    pub(crate) const fn is_teamlead(&self) -> bool {
        !self.employees.is_empty()
    }

    /// `hasEmployee($email)`.
    pub(crate) fn has_employee(&self, email: &str) -> bool {
        self.employees.iter().any(|employee| employee == email)
    }

    /// `getOrganizationUnitId()` and `getOrganizationUnitName()`: the lowest
    /// unit, which a user leads or works in.
    pub(crate) fn unit(&self) -> (i64, &str) {
        let id = self.ids.last().copied().unwrap_or_default();
        (id, self.name_at(self.ids.len()))
    }

    /// `getMemberOrganizationUnitId()` and `getMemberOrganizationUnitName()`:
    /// the unit of the team with the user as a member. Someone who leads a unit
    /// is a member of the one above.
    pub(crate) fn member_unit(&self) -> (i64, &str) {
        if !self.is_teamlead() {
            return self.unit();
        }
        let above = self.ids.len() - 1;
        // Without a unit above, the original takes the only one.
        let id = self.ids.get(above.saturating_sub(1)).copied();
        (id.unwrap_or_default(), self.name_at(above))
    }

    /// `getOrgUnitName($depth)`: no claim has the names of deeper levels, so
    /// they get the name of the lowest one.
    fn name_at(&self, depth: usize) -> &str {
        let last = &self.names[LEVELS - 1];
        let name = depth.checked_sub(1).and_then(|level| self.names.get(level));
        name.unwrap_or(last)
    }
}

#[cfg(test)]
mod tests {
    use php2rs_compatibility_tools::value::{PhpArray, php_array};
    use rstest::rstest;

    use super::{
        AZ_IDENT, Claims, EMAIL, EMPLOYEES, IDS, Key, MANAGER_EMAIL, MANAGER_NAME, NAME, UNITS,
        Value,
    };

    fn list(value: &str) -> Value {
        Value::Array(PhpArray::list([Value::from(value)]))
    }

    fn claims(ids: &str, employees: &str) -> PhpArray {
        let mut claims = php_array![
            AZ_IDENT => list("az1"),
            NAME => list("Ada"),
            EMAIL => list("ada@example.com"),
            MANAGER_EMAIL => list("boss@example.com"),
            MANAGER_NAME => list("Boss"),
            IDS => list(ids),
            EMPLOYEES => list(employees),
        ];
        for (level, name) in UNITS.into_iter().enumerate() {
            claims.insert(Key::from(name), list(&format!("unit {}", level + 1)));
        }
        claims
    }

    #[rstest]
    #[case::employee("1;2;3;4;5", "", (5, "unit 5"), (5, "unit 5"))]
    #[case::high_employee("1;2", ";", (2, "unit 2"), (2, "unit 2"))]
    #[case::deep_employee("1;2;3;4;5;6", "", (6, "unit 5"), (6, "unit 5"))]
    #[case::lead("1;2;3", "a;b", (3, "unit 3"), (2, "unit 2"))]
    #[case::lead_of_all("1", "a", (1, "unit 1"), (1, "unit 5"))]
    #[case::text_after_the_number("1;2x", "", (2, "unit 2"), (2, "unit 2"))]
    fn units(
        #[case] ids: &str,
        #[case] employees: &str,
        #[case] unit: (i64, &str),
        #[case] member_unit: (i64, &str),
    ) {
        let claims = Claims::new(&claims(ids, employees)).expect("valid claims");
        assert_eq!((claims.unit(), claims.member_unit()), (unit, member_unit));
    }

    #[rstest]
    #[case::nothing("", "Invalid id value \"0\" - Cannot convert to integer.")]
    #[case::negative("1;-2", "Invalid id value \"-2\" - Expected a positive integer.")]
    #[case::end("1;2;", "Invalid id value \"0\" - Cannot convert to integer.")]
    fn wrong_ids(#[case] ids: &str, #[case] expected: &str) {
        let error = Claims::new(&claims(ids, "")).expect_err("wrong ids");
        assert_eq!(error.message.to_string_lossy(), expected);
    }
}
