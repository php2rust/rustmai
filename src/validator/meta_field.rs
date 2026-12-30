//! `src/Validator/MetaFieldValidator.php`: checks the value of an own field or
//! of a preference that does not come from a form.

use std::sync::Arc;

use php2rs_compatibility_tools::value::{Object, Value};
use symfony_validator::constraints::type_constraint::Type;
use symfony_validator::constraints::{Common, Names};
use symfony_validator::exception::Error;
use symfony_validator::validator::recursive_validator::RecursiveValidator;
use symfony_validator::validator::{Constraints, ValidatorInterface as _};

use super::SaveError;

/// `MetaFieldValidator`.
pub struct MetaFieldValidator(Arc<RecursiveValidator>);

impl MetaFieldValidator {
    pub(crate) const fn new(validator: Arc<RecursiveValidator>) -> Self {
        Self(validator)
    }

    /// `validateValue($root, $name, $constraints, $value)`. `constraints` is a
    /// list of constraints.
    ///
    /// # Errors
    ///
    /// The value breaks a rule, or a rule cannot be checked.
    pub fn check(
        &self,
        root: &Object,
        name: &str,
        constraints: &Value,
        value: &Value,
    ) -> Result<(), SaveError> {
        let violations = || {
            // As in a form, an empty text is no value.
            let is_empty = matches!(value, Value::String(text) if text.is_empty());
            let value = if is_empty { &Value::Null } else { value };
            // The rules are for one value, and nothing else can be stored.
            let constraints = if matches!(value, Value::Array(_) | Value::Object(_)) {
                let scalar = Some(Names::One("scalar".to_owned()));
                let scalar = Type::new(scalar, None, Common::default())?;
                Some(Constraints::from(vec![Arc::new(scalar) as _]))
            } else {
                // A value without constraints is always valid.
                let constraints = Constraints::from_value(constraints)?;
                Some(constraints.unwrap_or_else(|| Constraints::from(Vec::new())))
            };
            let mut context = self.0.start_context(Value::Object(root.clone()));
            context.at_path(name)?;
            context.validate(value, constraints, None)?;
            Ok::<_, Error>(context.get_violations())
        };
        let violations = violations().map_err(|error| error.to_thrown())?;
        if violations.is_empty() {
            return Ok(());
        }
        Err(SaveError::Invalid(violations))
    }
}
