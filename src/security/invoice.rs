//! `src/Voter/InvoiceVoter.php`: what a user can do with an invoice.

use std::sync::Arc;

use php2rs_compatibility_tools::value::{Object, Thrown, Value};

use super::permissions::RolePermissionManager;
use super::teams;
use super::voter::Rule;
use crate::doctrine::entity::related;
use crate::doctrine::mapping::{CUSTOMER, INVOICE};
use crate::user::User;

/// `InvoiceVoter`.
pub(super) struct InvoiceAccess(pub(super) Arc<RolePermissionManager>);

/// The attributes, each one with the permission that it needs.
const ATTRIBUTES: [(&str, &str); 3] = [
    ("view_invoice", "view_invoice"),
    // There is no permission to change an invoice.
    ("edit_invoice", "create_invoice"),
    ("delete_invoice", "delete_invoice"),
];

/// The permission for an attribute.
fn permission(attribute: &str) -> Option<&'static str> {
    let mut attributes = ATTRIBUTES.into_iter();
    let found = attributes.find(|(name, _)| *name == attribute);
    found.map(|(_, permission)| permission)
}

/// The customer of an invoice, or the customer itself.
fn customer_of(subject: &Object) -> Result<Option<Object>, Thrown> {
    if subject.class() == INVOICE {
        related(subject, "customer")
    } else {
        Ok(Some(subject.clone()))
    }
}

impl Rule for InvoiceAccess {
    const CLASS: &str = "App\\Voter\\InvoiceVoter";

    fn supports(&self, attribute: &str, subject: &Value) -> bool {
        let object = subject.as_object();
        let is_supported = |object: &Object| [CUSTOMER, INVOICE].contains(&object.class());
        permission(attribute).is_some() && object.is_some_and(is_supported)
    }

    fn vote(&self, attribute: &str, subject: &Value, user: &User) -> Result<bool, Thrown> {
        let customer = subject.as_object().map(customer_of).transpose()?.flatten();
        let (Some(customer), Some(permission)) = (customer, permission(attribute)) else {
            return Ok(false);
        };
        Ok(self.0.has(user, "view_invoice")?
            && teams::check_customer(&*self.0.viewer(user)?, &customer)?
            && self.0.has(user, permission)?)
    }
}
