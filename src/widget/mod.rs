//! `src/Widget/WidgetInterface.php` and `src/Widget/WidgetService.php`: the
//! boxes that a dashboard shows.
//!
//! A plugin gives its boxes with [`crate::plugin::Plugin::widgets`].

mod counter;
pub mod dashboard;
mod team;
mod working_time;

use std::fmt;
use std::sync::{Arc, LazyLock};

use php2rs_compatibility_tools::value::{PhpArray, PhpObject, Thrown, Value};
use php2rs_doctrine_orm::entity_manager::EntityManager;

use crate::date_time_factory::DateTimeFactory;
use crate::doctrine::RequestDatabase;
use crate::plugin::plugins;
use crate::repository::query::Viewer;
use crate::user::User;

/// What a box reads.
pub struct Context<'a> {
    pub database: &'a RequestDatabase,
    /// The user who is signed in.
    pub user: &'a User,
    /// The same user with the teams.
    pub viewer: Viewer,
    /// The dates of the user.
    pub dates: DateTimeFactory,
}

impl Context<'_> {
    /// The entity manager.
    ///
    /// # Errors
    ///
    /// The database does not answer.
    pub fn manager(&self) -> Result<Arc<EntityManager>, Thrown> {
        self.database.manager().map(Arc::clone)
    }
}

/// `WidgetInterface`. The unit of the size is a cell of a table with four
/// columns.
pub trait Widget: Send + Sync {
    /// `getId()`: a name that no other box has.
    fn id(&self) -> &'static str;

    /// `getTitle()`: the key of the text.
    fn title(&self) -> &'static str;

    /// `getTranslationDomain()`: the messages with the title.
    fn domain(&self) -> &'static str {
        "messages"
    }

    /// `getWidth()`.
    fn width(&self) -> i64 {
        2
    }

    /// `getHeight()`.
    fn height(&self) -> i64 {
        1
    }

    /// `isInternal()`: a user cannot select it.
    fn is_internal(&self) -> bool {
        false
    }

    /// `getPermissions()`: the user needs one of them, if there are any.
    fn permissions(&self) -> &'static [&'static str];

    /// `getTemplateName()`.
    fn template(&self) -> &'static str;

    /// `getOptions($options)`: the options with their defaults.
    ///
    /// # Errors
    ///
    /// An option is not valid.
    fn options(&self, context: &Context<'_>, options: &PhpArray) -> Result<PhpArray, Thrown>;

    /// `getData($options)`: what the template shows.
    ///
    /// # Errors
    ///
    /// An option is not valid, or what the database reports.
    fn data(&self, context: &Context<'_>, options: &PhpArray) -> Result<Value, Thrown>;
}

/// All boxes, in the order in which Kimai finds their classes.
static WIDGETS: LazyLock<Vec<Arc<dyn Widget>>> = LazyLock::new(|| {
    let mut widgets: Vec<Arc<dyn Widget>> = vec![
        Arc::new(working_time::DailyChart),
        Arc::new(working_time::PaginatedChart),
        Arc::new(team::Projects),
        Arc::new(team::Teams),
    ];
    for counter in counter::COUNTERS {
        widgets.push(Arc::new(counter));
    }
    widgets.sort_by_key(|widget| widget.id().to_lowercase());
    // Those of the plugins come last.
    widgets.extend(plugins().iter().flat_map(|plugin| plugin.widgets()));
    widgets
});

/// `getAllWidgets()`.
pub fn widgets() -> impl Iterator<Item = &'static Arc<dyn Widget>> {
    WIDGETS.iter()
}

/// The first map with the values of the second one, and its other values
/// (`array_merge()`).
fn merged(mut first: PhpArray, second: &PhpArray) -> PhpArray {
    for (name, value) in second {
        first.insert(name.clone(), value.clone());
    }
    first
}

/// A box with the options that the user stored, as a value for a template.
pub struct WidgetObject {
    widget: Arc<dyn Widget>,
    /// `setOption()`.
    options: PhpArray,
}

impl WidgetObject {
    /// The box of a value.
    pub fn of(value: &Value) -> Option<&Self> {
        value.as_object()?.downcast_ref::<Self>()
    }

    /// `getWidget($id)`.
    pub fn named(id: &str) -> Option<Self> {
        let widget = widgets().find(|widget| widget.id() == id)?;
        Some(Self::with_options(widget, PhpArray::new()))
    }

    fn with_options(widget: &Arc<dyn Widget>, options: PhpArray) -> Self {
        Self {
            widget: Arc::clone(widget),
            options,
        }
    }

    /// The box itself.
    pub fn widget(&self) -> &dyn Widget {
        self.widget.as_ref()
    }

    /// The variables of the template (`renderWidget()`).
    ///
    /// # Errors
    ///
    /// See [`Widget::data`].
    pub fn variables(&self, context: &Context<'_>, options: &PhpArray) -> Result<PhpArray, Thrown> {
        let mut first = PhpArray::new();
        for plugin in plugins() {
            first = merged(first, &plugin.widget_options(context, self.widget.id())?);
        }
        let options = merged(merged(first, &self.options), options);
        let options = self.widget.options(context, &options)?;
        let mut variables = PhpArray::new();
        variables.insert("data", self.widget.data(context, &options)?);
        variables.insert("options", options.into());
        variables.insert("title", self.widget.title().into());
        Ok(variables)
    }
}

impl fmt::Debug for WidgetObject {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut object = formatter.debug_struct("WidgetObject");
        object.field("id", &self.widget.id());
        object.field("options", &self.options).finish()
    }
}

impl From<WidgetObject> for Value {
    fn from(widget: WidgetObject) -> Self {
        Self::new_object(widget)
    }
}

impl PhpObject for WidgetObject {
    fn class(&self) -> &'static str {
        "App\\Widget\\WidgetInterface"
    }

    fn properties(&self) -> PhpArray {
        PhpArray::new()
    }

    fn methods(&self) -> Vec<String> {
        METHODS.map(ToOwned::to_owned).into()
    }

    fn call_method(&self, name: &str, _: &[Value]) -> Option<Result<Value, Thrown>> {
        Some(Ok(match name {
            "getId" => self.widget.id().into(),
            "getTitle" => self.widget.title().into(),
            "getTranslationDomain" => self.widget.domain().into(),
            "getWidth" => self.widget.width().into(),
            "getHeight" => self.widget.height().into(),
            // No box of Kimai has a form for its options.
            "hasForm" => false.into(),
            "isInternal" => self.widget.is_internal().into(),
            _ => return None,
        }))
    }
}

const METHODS: [&str; 7] = [
    "getId",
    "getTitle",
    "getTranslationDomain",
    "getWidth",
    "getHeight",
    "hasForm",
    "isInternal",
];
