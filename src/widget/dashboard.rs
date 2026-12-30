//! `src/Widget/DashboardService.php`: the boxes that a user selected.

use std::sync::Arc;

use php2rs_compatibility_tools::value::{Key, PhpArray, Thrown, Value, php_array};

use super::{Widget, WidgetObject, widgets};
use crate::bookmark::{self, Kind};
use crate::doctrine::RequestDatabase;
use crate::json;

/// The name of the bookmark.
const NAME: &str = "default";

/// The boxes of a user who selected none.
const DEFAULT: [&str; 5] = [
    "PaginatedWorkingTimeChart",
    "DurationToday",
    "DurationWeek",
    "DurationMonth",
    "DurationYear",
];

/// A box of a dashboard with its options.
#[derive(Debug, Clone)]
pub struct Selected {
    pub id: String,
    pub options: PhpArray,
}

impl Selected {
    fn new(id: &str) -> Self {
        Self {
            id: id.to_owned(),
            options: PhpArray::new(),
        }
    }

    fn value(&self) -> Value {
        php_array!["id" => self.id.as_str(), "options" => self.options.clone()].into()
    }

    /// An entry of the bookmark.
    fn of(entry: &Value) -> Option<Self> {
        let Value::Array(entry) = entry else {
            return None;
        };
        let id = entry.get(&Key::from("id"))?.to_php_string()?;
        let options = match entry.get(&Key::from("options")) {
            Some(Value::Array(options)) => options.clone(),
            _ => PhpArray::new(),
        };
        Some(Self {
            id: id.to_string_lossy().into_owned(),
            options,
        })
    }
}

/// The boxes for which the user has a permission (`getAvailableWidgets()`).
pub struct Available(Vec<&'static Arc<dyn Widget>>);

impl Available {
    /// Asks `is_granted` for the permissions.
    ///
    /// # Errors
    ///
    /// What `is_granted` reports.
    pub fn new<E>(mut is_granted: impl FnMut(&str) -> Result<bool, E>) -> Result<Self, E> {
        let mut available = Vec::new();
        for widget in widgets() {
            let permissions = widget.permissions();
            let mut is_available = permissions.is_empty();
            for permission in permissions {
                is_available = is_available || is_granted(permission)?;
            }
            if is_available {
                available.push(widget);
            }
        }
        Ok(Self(available))
    }

    /// The names of the boxes, which are the choices of the form.
    pub fn ids(&self) -> impl Iterator<Item = &'static str> {
        self.0.iter().map(|widget| widget.id())
    }

    /// `findSelectableWidget($id)`: an internal box is only a part of another
    /// one.
    pub fn is_selectable(&self, id: &str) -> bool {
        let mut widgets = self.0.iter();
        widgets.any(|widget| widget.id() == id && !widget.is_internal())
    }

    /// The boxes for the templates.
    pub fn values(&self) -> PhpArray {
        let objects = self.0.iter();
        let objects =
            objects.map(|widget| WidgetObject::with_options(widget, PhpArray::new()).into());
        PhpArray::list(objects)
    }

    /// `filterWidgets($widgets)`: the selected boxes with their options. A
    /// box for which the user has no permission any more is left out.
    pub fn selected(&self, selected: &[Selected]) -> PhpArray {
        let boxes = selected.iter().filter_map(|entry| {
            let widget = self.0.iter().find(|widget| widget.id() == entry.id)?;
            Some(WidgetObject::with_options(widget, entry.options.clone()).into())
        });
        PhpArray::list(boxes)
    }
}

/// `getUserWidgets($user)`: what the user selected, or the usual boxes. In the
/// original a plugin can change the usual ones (`DashboardEvent`).
///
/// # Errors
///
/// What the database reports.
pub fn selected(database: &RequestDatabase, user: i64) -> Result<Vec<Selected>, Thrown> {
    let content = bookmark::content(database, user, Kind::Dashboard, NAME)?;
    Ok(match content {
        None => DEFAULT.map(Selected::new).into(),
        Some(Value::Array(entries)) => entries.values().filter_map(Selected::of).collect(),
        Some(_) => Vec::new(),
    })
}

/// `saveUserWidgets($user, $widgets)`. A box that was there keeps its options.
///
/// # Errors
///
/// What the database reports.
pub fn save(database: &RequestDatabase, user: i64, ids: &[String]) -> Result<(), Thrown> {
    let known = selected(database, user)?;
    let widgets = ids.iter().map(|id| {
        let known = known.iter().rfind(|entry| entry.id == *id);
        known.map_or_else(|| Selected::new(id).value(), Selected::value)
    });
    let content = json::encode(&PhpArray::list(widgets).into());
    bookmark::save(database, user, Kind::Dashboard, NAME, &content)
}

/// `addUserWidget($user, $widget)`: a box is there only one time.
///
/// # Errors
///
/// What the database reports.
pub fn add(database: &RequestDatabase, user: i64, id: &str) -> Result<(), Thrown> {
    let selected = selected(database, user)?;
    let mut ids: Vec<_> = selected.into_iter().map(|entry| entry.id).collect();
    if ids.iter().any(|known| known == id) {
        return Ok(());
    }
    ids.push(id.to_owned());
    save(database, user, &ids)
}

/// `resetUserWidgets($user)`: the user gets the usual boxes again.
///
/// # Errors
///
/// What the database reports.
pub fn reset(database: &RequestDatabase, user: i64) -> Result<(), Thrown> {
    match bookmark::find(database, user, Kind::Dashboard, NAME)? {
        Some(bookmark) => bookmark::delete(database, &bookmark),
        None => Ok(()),
    }
}
