//! `Form/CustomCssType.php` and `Validator/Constraints/CustomCss*.php`.

use std::any::Any;
use std::sync::Arc;

use kimai_rs::form::set_defaults;
use php2rs_compatibility_tools::value::object::StdClass;
use php2rs_compatibility_tools::value::strip_tags::strip_tags;
use php2rs_compatibility_tools::value::{PhpArray, Value, php_array};
use symfony_form::exception::Error;
use symfony_form::extension::core::types::textarea_type;
use symfony_form::form_builder_interface::FormBuilderInterface;
use symfony_form::form_type_interface::FormTypeInterface;
use symfony_options_resolver::OptionsResolver;
use symfony_validator::constraints::Common;
use symfony_validator::constraints::callback::{Callback, CallbackTarget};
use symfony_validator::validator::ConstraintObject;

/// `CustomCssType::class`.
pub(crate) const CUSTOM_CSS_TYPE: &str = "KimaiPlugin\\CustomCSSBundle\\Form\\CustomCssType";
/// The field with the rules.
pub(crate) const CSS: &str = "customCss";
/// `CustomCss::TAGS_DISALLOWED`.
const TAGS_DISALLOWED: &str = "kimai-custom-css-01";

/// If the text has something that could end the element `style`.
fn has_tags(css: &[u8]) -> bool {
    let css = css.to_ascii_lowercase();
    let contains = |tag: &[u8]| css.windows(tag.len()).any(|part| part == tag);
    contains(b"</style>") || contains(b"<script") || strip_tags(&css, b"") != css
}

/// `CustomCssValidator`.
fn without_tags() -> Callback {
    let target = CallbackTarget::closure(|value, context, _| {
        if let Value::String(css) = value
            && has_tags(css.as_bytes())
        {
            context
                .build_violation("HTML_TAGS")?
                .at_path(CSS)
                .set_translation_domain("validators")
                .set_code(TAGS_DISALLOWED)
                .add_violation()?;
        }
        Ok(())
    });
    Callback::new(target, Common::default())
}

/// `CustomCssType`.
pub(crate) struct CustomCssType;

impl FormTypeInterface for CustomCssType {
    fn class(&self) -> &'static str {
        CUSTOM_CSS_TYPE
    }

    fn build_form(&self, builder: &dyn FormBuilderInterface, _: &PhpArray) -> Result<(), Error> {
        let options = php_array![
            "label" => false,
            "required" => false,
            "attr" => php_array!["rows" => "20"],
            "constraints" => ConstraintObject::list(&[Arc::new(without_tags())]),
        ];
        builder.add(CSS.into(), Some(textarea_type::CLASS), options)?;
        Ok(())
    }

    fn configure_options(&self, resolver: &OptionsResolver) -> Result<(), Error> {
        set_defaults(
            resolver,
            [
                ("data_class", StdClass::CLASS.into()),
                ("csrf_protection", true.into()),
                ("csrf_field_name", "_token".into()),
                ("csrf_token_id", "edit_custom_css".into()),
                ("method", "POST".into()),
            ],
        )
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

#[cfg(test)]
mod tests {
    use rstest::rstest;

    use super::has_tags;

    #[rstest]
    #[case::rules("a > b { color: red }", false)]
    #[case::end("a {} </STYLE>", true)]
    #[case::script("<ScRiPt", true)]
    #[case::tag("a <b>x</b>", true)]
    #[case::comment("/* < */ a {}", false)]
    fn finds_tags(#[case] css: &str, #[case] expected: bool) {
        assert_eq!(has_tags(css.as_bytes()), expected);
    }
}
