//! `src/Validator/Constraints/HexColor*.php`: a color such as `#ff0000`.

use php2rs_compatibility_tools::value::{PhpArray, Value};
use symfony_validator::constraint::{Constraint, ConstraintBase};
use symfony_validator::constraint_validator::{ConstraintValidatorInterface, Format, format_value};
use symfony_validator::context::execution_context::ExecutionContext;
use symfony_validator::exception::Error;

use crate::doctrine::entity::text;

/// `HexColor`.
#[derive(Debug, Clone, PartialEq)]
pub struct HexColor {
    base: ConstraintBase,
}

impl Default for HexColor {
    fn default() -> Self {
        Self::new()
    }
}

impl HexColor {
    pub(super) const CLASS: &str = "App\\Validator\\Constraints\\HexColor";

    /// The constraint without options.
    pub fn new() -> Self {
        Self {
            base: ConstraintBase::new(None, Value::Null),
        }
    }

    fn php_properties(&self) -> PhpArray {
        let mut properties = PhpArray::new();
        self.base.properties(&mut properties);
        properties
    }
}

symfony_validator::constraint!(HexColor {});

/// `HexColorValidator`.
pub(super) struct HexColorValidator;

/// Three or six digits after a `#`. PHP's `$` also permits a line feed at the
/// end.
fn is_color(color: &str) -> bool {
    let color = color.strip_suffix('\n').unwrap_or(color);
    color.strip_prefix('#').is_some_and(|digits| {
        matches!(digits.len(), 3 | 6) && digits.bytes().all(|digit| digit.is_ascii_hexdigit())
    })
}

impl ConstraintValidatorInterface for HexColorValidator {
    fn validate(
        &self,
        value: &Value,
        _: &dyn Constraint,
        context: &mut ExecutionContext,
    ) -> Result<(), Error> {
        let color = text(value).unwrap_or_default();
        if color.is_empty() || is_color(&color) {
            return Ok(());
        }
        context
            .build_violation("The given value is not a valid hexadecimal color.")?
            .set_parameter("{{ value }}", format_value(value, Format::NONE))
            .add_violation()
    }
}
