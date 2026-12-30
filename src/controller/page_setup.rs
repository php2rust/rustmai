//! `src/Utils/PageSetup.php`.

use php2rs_compatibility_tools::value::Value;

use crate::twig::object::view_object;

/// The title of a page, which the layout shows. The help page, the buttons
/// and the search form come with the first page that has them.
pub(super) struct PageSetup {
    title: &'static str,
}

impl PageSetup {
    /// `new PageSetup($title)`.
    pub(super) const fn new(title: &'static str) -> Self {
        Self { title }
    }

    /// The object for a template.
    pub(super) fn value(&self) -> Value {
        view_object(
            "App\\Utils\\PageSetup",
            [
                ("getTitle", Value::from(self.title)),
                ("getTranslationDomain", Value::from("messages")),
                ("getHelp", Value::Null),
                ("getActionName", Value::Null),
                ("hasSearchForm", Value::Bool(false)),
            ],
        )
    }
}
