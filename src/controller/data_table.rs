//! `src/Utils/DataTable.php`: a list as the templates show it.

use std::borrow::Cow;
use std::fmt;

use php2rs_compatibility_tools::value::{
    Key, Object, PhpArray, PhpObject, Thrown, Value, php_array,
};
use symfony_form::form_interface::FormRef;
use symfony_form::form_view::view_object;

use crate::doctrine::entity::text;
use crate::pagination::Pagination;

/// The methods that the templates call.
const METHODS: [&str; 13] = [
    "hasResults",
    "getPagination",
    "getTableName",
    "getQuery",
    "getSearchForm",
    "getBatchForm",
    "hasBatchForm",
    "getSortedColumnNames",
    "getColumns",
    "hasConfiguration",
    "getPaginationRoute",
    "getOptions",
    "getReloadEvents",
];

/// `orderBy` of a column.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SortBy {
    /// The name of the column is that of the field.
    Name,
    Field(&'static str),
    /// The user cannot sort the list by this column.
    Nothing,
}

/// `DataTable`.
pub struct DataTable {
    pub name: Cow<'static, str>,
    /// The object with the query, for the templates.
    pub query: Value,
    pub records: Vec<Object>,
    pub pagination: Pagination,
    pub pagination_route: Option<&'static str>,
    pub reload_events: &'static str,
    pub search_form: Option<FormRef>,
    /// The actions for the selected rows.
    pub batch_form: Option<FormRef>,
    pub columns: Columns,
}

/// The columns with their settings, in their order.
#[derive(Debug, Clone, Default)]
pub struct Columns {
    all: PhpArray,
    /// The user cannot choose the columns.
    is_fixed: bool,
    titles: Titles,
}

/// What the titles do when the rows move.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
enum Titles {
    #[default]
    Sticky,
    Loose,
}

/// The result of a method that has no arguments.
fn result(object: &Object, method: &str) -> Result<Value, Thrown> {
    object.call_method(method, &[]).unwrap_or(Ok(Value::Null))
}

impl Columns {
    /// The columns of a list whose rows the user can select.
    pub fn with_selection() -> Self {
        let select = php_array![
            "class" => "alwaysVisible multiCheckbox",
            "orderBy" => false,
            "title" => false,
            "batchUpdate" => true,
        ];
        Self {
            all: php_array!["id" => select],
            ..Self::default()
        }
    }

    /// `deactivateConfiguration()`: the user cannot choose the columns.
    #[must_use]
    pub fn fixed(mut self) -> Self {
        self.is_fixed = true;
        self
    }

    /// `setSticky(false)`: the titles do not stay at the top.
    #[must_use]
    pub fn with_loose_titles(mut self) -> Self {
        self.titles = Titles::Loose;
        self
    }

    /// `addColumn($name, ['class' => $class, 'orderBy' => $sort])`.
    pub fn add(&mut self, name: &str, class: &str, sort: SortBy) {
        self.insert(name, php_array!["class" => class], sort);
    }

    /// `addColumn()` for a column whose title is not its name.
    pub fn add_with_title(&mut self, name: &str, class: &str, title: &str) {
        let column = php_array!["class" => class, "title" => title];
        self.insert(name, column, SortBy::Name);
    }

    /// `addColumn($name, $column)`.
    pub fn add_column(&mut self, name: &str, column: PhpArray) {
        self.all.insert(name, column.into());
    }

    /// Adds a hidden column for each field or preference of a plugin.
    ///
    /// # Errors
    ///
    /// A field has no name.
    pub fn add_fields(&mut self, fields: &[Object]) -> Result<(), Thrown> {
        for field in fields {
            let column = php_array![
                "title" => result(field, "getLabel")?,
                "class" => "d-none",
                "orderBy" => false,
                "data" => Value::Object(field.clone()),
            ];
            let name = text(&result(field, "getName")?).unwrap_or_default();
            self.all
                .insert(format!("mf_{name}").as_str(), column.into());
        }
        Ok(())
    }

    fn insert(&mut self, name: &str, mut column: PhpArray, sort: SortBy) {
        match sort {
            SortBy::Name => {}
            SortBy::Field(field) => column.insert("orderBy", field.into()),
            SortBy::Nothing => column.insert("orderBy", false.into()),
        }
        self.all.insert(name, column.into());
    }
}

impl fmt::Debug for DataTable {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("DataTable")
            .field("name", &self.name)
            .field("pagination", &self.pagination)
            .finish_non_exhaustive()
    }
}

impl DataTable {
    /// `createView()` of the search form. The templates read the query as the
    /// data of the form.
    fn search_form(&self) -> Result<Value, Thrown> {
        let Some(form) = &self.search_form else {
            return Ok(Value::Null);
        };
        let view = form.create_view(None);
        let view = view.map_err(|error| error.to_thrown())?;
        view.set_var("data", self.query.clone());
        Ok(view_object(&view))
    }

    fn batch_form(&self) -> Result<Value, Thrown> {
        let Some(form) = &self.batch_form else {
            return Ok(Value::Null);
        };
        let view = form.create_view(None);
        view.map(|view| view_object(&view))
            .map_err(|error| error.to_thrown())
    }

    /// `getSortedColumnNames()`: the names with the data of the columns that
    /// plugins add.
    fn sorted_column_names(&self) -> PhpArray {
        let columns = self.columns.all.iter().map(|(name, column)| {
            let column = column.as_array();
            let data = column.and_then(|column| column.get(&Key::from("data")).cloned());
            (name.clone(), data.unwrap_or_else(|| PhpArray::new().into()))
        });
        columns.collect()
    }
}

impl PhpObject for DataTable {
    fn class(&self) -> &'static str {
        "App\\Utils\\DataTable"
    }

    fn properties(&self) -> PhpArray {
        PhpArray::new()
    }

    fn instance_of(&self, class: &str) -> bool {
        ["Countable", "IteratorAggregate", "Traversable"].contains(&class)
    }

    fn traverse(&self) -> Option<Result<Vec<(Value, Value)>, Thrown>> {
        let records = self.records.iter().cloned().map(Value::Object);
        let rows = (0..).map(Value::Int).zip(records);
        Some(Ok(rows.collect()))
    }

    fn methods(&self) -> Vec<String> {
        METHODS.map(str::to_owned).into()
    }

    fn call_method(&self, name: &str, _: &[Value]) -> Option<Result<Value, Thrown>> {
        let known = METHODS
            .iter()
            .find(|known| known.eq_ignore_ascii_case(name));
        Some(Ok(match *known? {
            "hasResults" => Value::Bool(!self.records.is_empty()),
            "getPagination" => Value::new_object(self.pagination),
            "getTableName" => self.name.as_ref().into(),
            "getQuery" => self.query.clone(),
            "getSearchForm" => return Some(self.search_form()),
            "getBatchForm" => return Some(self.batch_form()),
            "hasBatchForm" => Value::Bool(self.batch_form.is_some()),
            "getSortedColumnNames" => self.sorted_column_names().into(),
            "getColumns" => self.columns.all.clone().into(),
            // A page that shows the rows itself gives no columns.
            "hasConfiguration" => {
                Value::Bool(!self.columns.all.is_empty() && !self.columns.is_fixed)
            }
            "getPaginationRoute" => self.pagination_route.map_or(Value::Null, Value::from),
            "getOptions" => {
                let mut options = php_array![
                    "columnConfig" => false,
                    "sticky" => self.columns.titles == Titles::Sticky,
                ];
                if !self.reload_events.is_empty() {
                    options.insert("reload", self.reload_events.into());
                }
                options.into()
            }
            "getReloadEvents" => self.reload_events.into(),
            _ => return None,
        }))
    }
}
