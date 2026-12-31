//! `src/Utils/PageSetup.php`.

use php2rs_compatibility_tools::value::{PhpArray, Value};

use crate::twig::object::view_object;

/// The title of a page, its page in the manual and its buttons, which the
/// layout shows.
pub struct PageSetup {
    title: &'static str,
    domain: &'static str,
    help: Option<&'static str>,
    actions: Option<&'static str>,
    view: &'static str,
    payload: PhpArray,
    pagination_form: Value,
}

impl PageSetup {
    /// `new PageSetup($title)`.
    pub fn new(title: &'static str) -> Self {
        Self {
            title,
            domain: "messages",
            help: None,
            actions: None,
            view: "index",
            payload: PhpArray::new(),
            pagination_form: Value::Null,
        }
    }

    /// `setTranslationDomain($domain)`: the domain of the title.
    #[must_use]
    pub fn with_domain(self, domain: &'static str) -> Self {
        Self { domain, ..self }
    }

    /// `setHelp($help)`: the page of the manual.
    #[must_use]
    pub fn with_help(mut self, help: &'static str) -> Self {
        self.help = Some(help);
        self
    }

    /// `setPaginationForm($form)`: the form for the period and the user, as a
    /// view.
    #[must_use]
    pub fn with_pagination_form(self, form: Value) -> Self {
        Self {
            pagination_form: form,
            ..self
        }
    }

    /// `setActionName($actionName)`: the name of the buttons.
    #[must_use]
    pub fn with_actions(mut self, name: &'static str) -> Self {
        self.actions = Some(name);
        self
    }

    /// `setActionName()`, `setActionView()` and `setActionPayload()`: the
    /// buttons of one entity.
    #[must_use]
    pub fn with_entity_actions(
        self,
        name: &'static str,
        view: &'static str,
        payload: PhpArray,
    ) -> Self {
        Self {
            view,
            payload,
            ..self.with_actions(name)
        }
    }

    /// The object for a template.
    pub fn value(&self) -> Value {
        view_object(
            "App\\Utils\\PageSetup",
            [
                ("getTitle", Value::from(self.title)),
                ("getTranslationDomain", Value::from(self.domain)),
                ("getHelp", self.help.map_or(Value::Null, Value::from)),
                (
                    "getActionName",
                    self.actions.map_or(Value::Null, Value::from),
                ),
                ("getActionView", Value::from(self.view)),
                ("getActionPayload", Value::Array(self.payload.clone())),
                ("isTableAction", Value::Bool(false)),
                ("hasSearchForm", Value::Bool(false)),
                (
                    "hasPaginationForm",
                    Value::Bool(!self.pagination_form.is_null()),
                ),
                ("getPaginationForm", self.pagination_form.clone()),
            ],
        )
    }
}
