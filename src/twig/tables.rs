//! `src/Twig/DatatableExtensions.php` and `src/Twig/PaginationExtension.php`,
//! as the compiled templates call them.

#![expect(
    clippy::needless_pass_by_value,
    reason = "the signature that a Twig callable has"
)]

use std::collections::HashMap;

use php2rs_compatibility_tools::value::{Key, PhpArray, Value, php_array};
use symfony_routing::url_generator::ReferenceType;
use twig::Error;
use twig::runtime::{Call, R};

use super::functions::{text, with_extension};
use crate::bookmark::{self, Kind};
use crate::constants;
use crate::pagination::{Page, Pagination};
use crate::user::User;

/// A column of a table.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Column {
    name: String,
    is_visible: bool,
    class: String,
}

/// The tables of a page by their names.
#[derive(Debug, Default)]
pub struct Tables {
    /// The user has the display of a mobile telephone.
    is_mobile: bool,
    tables: HashMap<String, Vec<Column>>,
}

impl Tables {
    /// `getDatatableName($dataTable)`: each display has its own columns.
    fn full_name(&self, name: &str) -> String {
        if self.is_mobile {
            format!("{name}_{}", constants::PROFILE_MOBILE)
        } else {
            name.to_owned()
        }
    }
}

/// The classes for which a rule is true, with one space between them.
fn classes(all: &str, keep: impl Fn(&str) -> bool) -> String {
    let kept: Vec<&str> = all.split(' ').filter(|class| keep(class)).collect();
    kept.join(" ")
}

impl Column {
    /// The column as the controller defines it: its class, or its settings.
    fn new(name: &str, settings: &Value) -> Self {
        let class = match settings {
            Value::Array(settings) => settings.get(&Key::from("class")),
            class => Some(class),
        };
        let class = match class {
            Some(Value::String(class)) => class.to_string_lossy().into_owned(),
            _ => String::new(),
        };
        let is_visible = class.contains("alwaysVisible")
            || class.contains("-table-cell")
            || !class.to_ascii_lowercase().contains("d-none");
        Self {
            name: name.to_owned(),
            is_visible,
            class: format!("{class} col_{name}").trim().to_owned(),
        }
    }

    /// Uses the columns that the user selected.
    fn select(&mut self, selection: &PhpArray) {
        if let Some(is_visible) = selection.get(&Key::from_bytes(self.name.as_bytes())) {
            self.is_visible = is_visible.is_truthy();
        } else if !self.class.contains("alwaysVisible") {
            self.is_visible = false;
        }
        if self.is_visible {
            self.class = classes(&self.class, |class| !class.contains("-none"));
            return;
        }
        self.class = classes(&self.class, |class| !class.contains("-table-cell"));
        if !self.class.contains("-none") {
            self.class.push_str(" d-none");
        }
    }

    fn value(&self) -> Value {
        Value::Array(php_array![
            "visible" => self.is_visible,
            "class" => self.class.as_str(),
        ])
    }
}

/// `initialize_datatable($user, $session, $dataTable, $defaultColumns)`.
pub fn initialize_datatable(call: &Call<'_>, arguments: Vec<Value>) -> R {
    let [user, session, _, Value::Array(defaults), ..] = arguments.as_slice() else {
        return Err(Error::logic("initialize_datatable() needs the columns."));
    };
    let user = user
        .as_object()
        .and_then(|user| user.downcast_ref::<User>());
    let user = user.ok_or_else(|| Error::logic("initialize_datatable() needs a user."))?;
    let profile = session
        .as_object()
        .and_then(|session| session.call_method("get", &[Value::from(constants::SESSION_PROFILE)]));
    let profile = profile.transpose()?.unwrap_or_default();
    let is_mobile = profile == Value::from(constants::PROFILE_MOBILE);

    with_extension(call, |extension| {
        let mut tables = extension.tables.borrow_mut();
        tables.is_mobile = is_mobile;
        let name = tables.full_name(&text(&arguments, 2));
        if !tables.tables.contains_key(&name) {
            let mut columns: Vec<Column> = defaults
                .iter()
                .map(|(name, settings)| {
                    Column::new(&String::from_utf8_lossy(&name.bytes()), settings)
                })
                .collect();
            let selection = bookmark::find(&extension.database, user.id(), Kind::Columns, &name)?;
            if let Some(selection) = selection {
                for column in &mut columns {
                    column.select(&selection.content);
                }
            }
            tables.tables.insert(name.clone(), columns);
        }
        let columns = tables.tables.get(&name).into_iter().flatten();
        Ok(Value::Array(PhpArray::from_iter(columns.map(|column| {
            (Key::from_bytes(column.name.as_bytes()), column.value())
        }))))
    })
}

/// `datatable_column_class($dataTable, $column)`.
pub fn datatable_column_class(call: &Call<'_>, arguments: Vec<Value>) -> R {
    let (name, column) = (text(&arguments, 0), text(&arguments, 1));
    with_extension(call, |extension| {
        let tables = extension.tables.borrow();
        let columns = tables.tables.get(&tables.full_name(&name));
        let found = columns
            .into_iter()
            .flatten()
            .find(|found| found.name == column);
        Ok(Value::from(
            found.map_or("", |column| column.class.as_str()),
        ))
    })
}

/// Sets a value in the arrays with these keys.
fn insert_at(values: &mut PhpArray, place: &[Key], value: Value) {
    match place {
        [] => {}
        [name] => {
            values.insert(name.clone(), value);
        }
        [name, rest @ ..] => {
            let inner = values.get(name).and_then(Value::as_array);
            let mut inner = inner.cloned().unwrap_or_default();
            insert_at(&mut inner, rest, value);
            values.insert(name.clone(), inner.into());
        }
    }
}

/// `pagination($pager, $options)`: the links to the pages of a list.
pub fn pagination(call: &Call<'_>, arguments: Vec<Value>) -> R {
    let pager = arguments.first().and_then(Value::as_object);
    let pager = pager.and_then(|pager| {
        let page = pager.downcast_ref::<Page>().map(|page| &page.pagination);
        page.or_else(|| pager.downcast_ref::<Pagination>())
    });
    let pager = pager.ok_or_else(|| Error::logic("pagination() needs an object of its class."))?;
    let empty = PhpArray::new();
    let options = match arguments.get(1) {
        Some(Value::Array(options)) => options,
        _ => &empty,
    };
    let option = |name: &str| options.get(&Key::from(name)).and_then(Value::to_php_string);
    let route = option("routeName").ok_or_else(|| {
        Error::exception(
            "Exception",
            "Pagination is missing the \"routeName\" option",
        )
    })?;
    let class = option("css_container_class").map_or_else(
        || "pagination".to_owned(),
        |class| class.to_string_lossy().into_owned(),
    );
    let parameters = match options.get(&Key::from("routeParams")) {
        Some(Value::Array(parameters)) => parameters,
        _ => &empty,
    };
    let place = option("pageParameter").map_or_else(
        || "[page]".to_owned(),
        |place| place.to_string_lossy().into_owned(),
    );
    let place: Vec<Key> = place
        .split(['[', ']'])
        .filter(|name| !name.is_empty())
        .map(Key::from)
        .collect();
    with_extension(call, |extension| {
        let html = pager.render(&class, |page| {
            let mut parameters = parameters.clone();
            insert_at(&mut parameters, &place, page.into());
            let url = extension
                .router
                .generate(route.as_bytes(), parameters, ReferenceType::AbsolutePath)
                .map_err(|error| Error::exception("RuntimeException", error.to_string()))?;
            Ok::<_, Error>(url.to_string_lossy().into_owned())
        })?;
        Ok(Value::from(html))
    })
}
