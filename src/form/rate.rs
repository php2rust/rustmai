//! `src/Form/AbstractRateForm.php`: the fields for the rate of a customer, a
//! project or an activity.

use std::sync::Arc;

use php2rs_compatibility_tools::value::{Thrown, Value, php_array};
use symfony_form::callable::Callable;
use symfony_form::exception::Error;
use symfony_form::extension::core::types::money_type;
use symfony_form::form_builder_interface::FormBuilderInterface;
use symfony_form::{form_event, form_events};
use symfony_validator::constraints::not_null::NotNull;
use symfony_validator::validator::ConstraintObject;

use super::fields::YES_NO_TYPE;
use super::user::USER_TYPE;

/// The option `setter` of the rate. The rule for the field refuses an empty
/// value, but the setter does not take it.
fn set_rate() -> Value {
    let setter = Callable::new(|arguments| {
        let [Value::Object(rate), value, ..] = arguments else {
            let message = "The setter needs a rate and a value.";
            return Err(Error::php(Thrown::new("TypeError", message, 0)));
        };
        if !value.is_null()
            && let Some(result) = rate.call_method("setRate", std::slice::from_ref(value))
        {
            result?;
        }
        Ok(Value::Null)
    });
    setter.to_value()
}

/// `addFields($builder, $currency)`.
pub(super) fn add_rate_fields(
    builder: &dyn FormBuilderInterface,
    currency: &Value,
) -> Result<(), Error> {
    let user = php_array!["required" => false];
    builder.add("user".into(), Some(USER_TYPE), user)?;
    let not_null = ConstraintObject::list(&[Arc::new(NotNull::default_constraint())]);
    let rate = php_array![
        "label" => "rate",
        "attr" => php_array!["autofocus" => "autofocus"],
        "currency" => currency.clone(),
        "help" => "help.rate",
        "constraints" => not_null,
        "setter" => set_rate(),
    ];
    builder.add("rate".into(), Some(money_type::CLASS), rate)?;
    let internal_rate = php_array![
        "label" => "internalRate",
        "currency" => currency.clone(),
        "required" => false,
        "help" => "help.internalRate",
    ];
    builder.add(
        "internalRate".into(),
        Some(money_type::CLASS),
        internal_rate,
    )?;
    let is_fixed = php_array!["label" => "fixedRate", "help" => "help.fixedRate"];
    builder.add("isFixed".into(), Some(YES_NO_TYPE), is_fixed)?;

    // A field that is missing would keep the old rate.
    let listener = form_event::listener(|event| {
        let mut data = event.get_data().clone();
        if let Value::Array(fields) = &mut data
            && !fields.contains_key(&"rate".into())
        {
            fields.insert("rate", Value::Null);
            event.set_data(data)?;
        }
        Ok(())
    });
    builder.add_event_listener(form_events::PRE_SUBMIT, listener, 0)
}
