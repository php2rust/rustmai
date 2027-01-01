//! `Form/`: the forms of the pages, and the field for a color.

use std::any::Any;
use std::sync::Arc;

use kimai_rs::form::activity::ACTIVITY_EDIT_FORM;
use kimai_rs::form::customer::CUSTOMER_EDIT_FORM;
use kimai_rs::form::project::PROJECT_EDIT_FORM;
use kimai_rs::form::{FormContext, option, set_defaults};
use kimai_rs::json;
use php2rs_compatibility_tools::value::{PhpArray, Thrown, Value, php_array};
use symfony_form::callback_transformer::CallbackTransformer;
use symfony_form::exception::Error;
use symfony_form::extension::core::types::{choice_type, file_type, text_type};
use symfony_form::form_builder_interface::FormBuilderInterface;
use symfony_form::form_interface::FormRef;
use symfony_form::form_type_extension_interface::FormTypeExtensionInterface;
use symfony_form::form_type_interface::FormTypeInterface;
use symfony_form::form_view::FormViewRef;
use symfony_options_resolver::OptionsResolver;
use symfony_routing::url_generator::ReferenceType;
use symfony_translation_contracts::TranslatorInterface as _;

use crate::PERMISSION;
use crate::engine::Level;
use crate::graph::Kind;
use crate::oklab::Hex;
use crate::planner::Scope;
use crate::settings::{Settings, Strategy};

pub(crate) const PLAN_FORM: &str = "KimaiPlugin\\FarbfaecherBundle\\Form\\PlanForm";
pub(crate) const SCHEME_FORM: &str = "KimaiPlugin\\FarbfaecherBundle\\Form\\SchemeForm";
const FREE_COLOR_TYPE: &str = "KimaiPlugin\\FarbfaecherBundle\\Form\\FreeColorType";
const EXTENSION: &str = "KimaiPlugin\\FarbfaecherBundle\\Form\\ColorFieldExtension";

const COLOR: &str = "color";
/// The options of the field: the kind and the id of the entity, and the
/// address that suggests colors.
const ENTITY_KIND: &str = "farbfaecher_type";
const ENTITY_ID: &str = "farbfaecher_id";
const SUGGEST_URL: &str = "farbfaecher_url";

/// `JS_TEXTS`.
const SCRIPT_TEXTS: [&str; 11] = [
    "pick",
    "ok",
    "none",
    "similar",
    "unrelated",
    "suggestions",
    "use",
    "weeks",
    "same_customer",
    "same_project",
    "both_global",
];

/// `PlanForm`.
pub(crate) struct PlanForm;

impl FormTypeInterface for PlanForm {
    fn class(&self) -> &'static str {
        PLAN_FORM
    }

    fn build_form(&self, builder: &dyn FormBuilderInterface, _: &PhpArray) -> Result<(), Error> {
        let scopes = Scope::ALL.map(Scope::name);
        let scopes = scopes.map(|name| (format!("farbfaecher.scope.{name}"), Value::from(name)));
        let scope = php_array![
            "label" => "farbfaecher.plan.scope",
            "choices" => PhpArray::from_iter(scopes),
            "help" => "farbfaecher.plan.help",
            "search" => false,
        ];
        let strategies = Strategy::ALL.map(Strategy::name);
        let strategies =
            strategies.map(|name| (format!("farbfaecher.strategy.{name}"), Value::from(name)));
        let strategy = php_array![
            "label" => "farbfaecher.plan.strategy",
            "choices" => PhpArray::from_iter(strategies),
            "help" => "farbfaecher.plan.strategy_help",
            "search" => false,
        ];
        builder.add("scope".into(), Some(choice_type::CLASS), scope)?;
        builder.add("strategy".into(), Some(choice_type::CLASS), strategy)?;
        Ok(())
    }

    fn configure_options(&self, resolver: &OptionsResolver) -> Result<(), Error> {
        let defaults = [("csrf_protection", false.into()), ("method", "GET".into())];
        set_defaults(resolver, defaults)
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// `SchemeForm`.
pub(crate) struct SchemeForm;

impl FormTypeInterface for SchemeForm {
    fn class(&self) -> &'static str {
        SCHEME_FORM
    }

    fn build_form(&self, builder: &dyn FormBuilderInterface, _: &PhpArray) -> Result<(), Error> {
        let file = php_array![
            "label" => "farbfaecher.import.file",
            "help" => "farbfaecher.import.help",
            "attr" => php_array!["accept" => ".yaml,.yml"],
        ];
        builder.add("file".into(), Some(file_type::CLASS), file)?;
        Ok(())
    }

    fn configure_options(&self, resolver: &OptionsResolver) -> Result<(), Error> {
        set_defaults(resolver, [("csrf_token_id", "farbfaecher_import".into())])
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// `FreeColorType`: a field that takes each color.
pub(crate) struct FreeColorType(pub(crate) Arc<FormContext>);

/// The color of the field as `#rrggbb`. A text that is no color stays, and the
/// validator refuses it.
fn read_color(value: &Value) -> Value {
    let text = value.to_php_string().unwrap_or_default();
    let text = text.to_string_lossy().trim().to_ascii_lowercase();
    if text.is_empty() {
        return Value::Null;
    }
    let text = if text.starts_with('#') {
        text
    } else {
        format!("#{text}")
    };
    Hex::parse(&text)
        .map_or(text, |color| color.to_string())
        .into()
}

impl FreeColorType {
    fn text(&self, id: &str) -> Result<Value, Error> {
        let translator = &self.0.translator;
        let text = translator.trans(Some(id.as_bytes()), &PhpArray::new(), None, None)?;
        Ok(text.into())
    }

    /// `texts()`.
    fn texts(&self) -> Result<PhpArray, Error> {
        let mut texts = PhpArray::new();
        for name in SCRIPT_TEXTS {
            texts.insert(name, self.text(&format!("farbfaecher.field.{name}"))?);
        }
        Ok(texts)
    }

    /// `levels()`.
    fn levels(&self) -> Result<PhpArray, Error> {
        let mut levels = PhpArray::new();
        for level in Level::ALL {
            let value = php_array![
                "text" => self.text(&level.label())?,
                "color" => level.color(),
                "tier" => level.strength(),
            ];
            levels.insert(level.name(), value.into());
        }
        Ok(levels)
    }
}

impl FormTypeInterface for FreeColorType {
    fn class(&self) -> &'static str {
        FREE_COLOR_TYPE
    }

    fn get_parent(&self) -> Option<String> {
        Some(text_type::CLASS.to_owned())
    }

    fn build_form(&self, builder: &dyn FormBuilderInterface, _: &PhpArray) -> Result<(), Error> {
        let transformer =
            CallbackTransformer::new(|value| Ok(value.clone()), |value| Ok(read_color(value)));
        builder.add_model_transformer(Arc::new(transformer), false)
    }

    fn configure_options(&self, resolver: &OptionsResolver) -> Result<(), Error> {
        let documentation = php_array![
            "type" => "string",
            "description" => "Any hexadecimal color code, e.g. #3a7bd5 (Farbfächer plugin)",
        ];
        let defaults = [
            ("label", COLOR.into()),
            ("required", false.into()),
            ("empty_data", Value::Null.into()),
            ("documentation", documentation.into()),
            (ENTITY_KIND, Value::Null.into()),
            (ENTITY_ID, Value::Null.into()),
            (SUGGEST_URL, Value::Null.into()),
        ];
        set_defaults(resolver, defaults)
    }

    fn build_view(&self, view: &FormViewRef, _: &FormRef, options: &PhpArray) -> Result<(), Error> {
        let encode = |value: PhpArray| Value::from(json::encode(&value.into()));
        let mut attributes = view.var("attr").as_array().cloned().unwrap_or_default();
        for (name, value) in [
            ("placeholder", "#rrggbb".into()),
            ("maxlength", 7.into()),
            ("autocomplete", "off".into()),
            ("data-farbfaecher-type", option(options, ENTITY_KIND)),
            ("data-farbfaecher-id", option(options, ENTITY_ID)),
            ("data-farbfaecher-url", option(options, SUGGEST_URL)),
            ("data-farbfaecher-no-color", Hex::NONE.to_string().into()),
            ("data-farbfaecher-i18n", encode(self.texts()?)),
            ("data-farbfaecher-levels", encode(self.levels()?)),
        ] {
            attributes.insert(name, value);
        }
        view.set_var("attr", attributes.into());
        Ok(())
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// `ColorFieldExtension`: the forms of customers, projects and activities have
/// the field above in place of a list of colors.
pub(crate) struct ColorField(pub(crate) Arc<FormContext>);

impl FormTypeExtensionInterface for ColorField {
    fn get_extended_types(&self) -> Vec<String> {
        [CUSTOMER_EDIT_FORM, PROJECT_EDIT_FORM, ACTIVITY_EDIT_FORM]
            .map(str::to_owned)
            .into()
    }

    fn build_form(
        &self,
        builder: &dyn FormBuilderInterface,
        options: &PhpArray,
    ) -> Result<(), Error> {
        let context = &self.0;
        if !builder.has(COLOR)? || !Settings(&context.configuration).has_free_colors() {
            return Ok(());
        }
        let data = option(options, "data");
        let entity = data.as_object();
        let kind = entity.and_then(|entity| {
            let class = entity.class().rsplit('\\').next()?.to_ascii_lowercase();
            Kind::of(&class)
        });
        let id = match entity.filter(|_| kind.is_some()) {
            Some(entity) => kimai_rs::doctrine::entity::id_of(entity)?,
            None => None,
        };
        let can_suggest = kind.is_some() && context.rules.is_granted(PERMISSION, &Value::Null)?;
        let url = if can_suggest {
            let (route, reference) = (b"farbfaecher_suggest", ReferenceType::AbsolutePath);
            let url = context.router.generate(route, PhpArray::new(), reference);
            Value::from(url.map_err(|error| Thrown::new("RuntimeException", error.to_string(), 0))?)
        } else {
            Value::Null
        };
        let help = if can_suggest {
            Value::Null
        } else {
            "farbfaecher.field.help".into()
        };
        let options = php_array![
            ENTITY_KIND => kind.map_or(Value::Null, |kind| kind.name().into()),
            ENTITY_ID => id.map_or(Value::Null, Value::from),
            SUGGEST_URL => url,
            "help" => help,
        ];
        builder.add(COLOR.into(), Some(FREE_COLOR_TYPE), options)?;
        Ok(())
    }

    fn class(&self) -> &'static str {
        EXTENSION
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}
