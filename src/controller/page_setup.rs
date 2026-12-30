//! `src/Utils/PageSetup.php`.

use php2rs_compatibility_tools::value::{PhpArray, Value};

use crate::twig::object::view_object;

/// The title of a page, its page in the manual and its buttons, which the
/// layout shows.
pub(super) struct PageSetup {
    title: &'static str,
    help: Option<&'static str>,
    actions: Option<&'static str>,
}

impl PageSetup {
    /// `new PageSetup($title)`.
    pub(super) const fn new(title: &'static str) -> Self {
        Self {
            title,
            help: None,
            actions: None,
        }
    }

    /// `setHelp($help)`: the page of the manual.
    pub(super) const fn with_help(mut self, help: &'static str) -> Self {
        self.help = Some(help);
        self
    }

    /// `setActionName($actionName)`: the name of the buttons.
    pub(super) const fn with_actions(mut self, name: &'static str) -> Self {
        self.actions = Some(name);
        self
    }

    /// The object for a template.
    pub(super) fn value(&self) -> Value {
        view_object(
            "App\\Utils\\PageSetup",
            [
                ("getTitle", Value::from(self.title)),
                ("getTranslationDomain", Value::from("messages")),
                ("getHelp", self.help.map_or(Value::Null, Value::from)),
                (
                    "getActionName",
                    self.actions.map_or(Value::Null, Value::from),
                ),
                ("getActionView", Value::from("index")),
                ("getActionPayload", Value::Array(PhpArray::new())),
                ("isTableAction", Value::Bool(false)),
                ("hasSearchForm", Value::Bool(false)),
            ],
        )
    }
}
