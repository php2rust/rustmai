//! PHP objects that the templates only read.

use std::collections::BTreeMap;

use php2rs_compatibility_tools::value::ops::to_int;
use php2rs_compatibility_tools::value::{Key, PhpArray, PhpObject, Thrown, Value};

/// An object of a PHP class with the results of its getters.
#[derive(Debug)]
pub struct ViewObject {
    class: &'static str,
    /// The results by the names of the methods.
    results: PhpArray,
    /// The methods that find something by a number.
    finders: Vec<Finder>,
}

/// A method of an object that finds something by a number.
#[derive(Debug)]
pub struct Finder {
    pub method: &'static str,
    pub found: BTreeMap<i64, Value>,
    /// The result for each other number.
    pub missing: Value,
}

/// The object, as a value for a template.
pub fn view_object(
    class: &'static str,
    results: impl IntoIterator<Item = (&'static str, Value)>,
) -> Value {
    view_object_with(class, results, Vec::new())
}

/// The same with methods that have a number as their argument.
pub fn view_object_with(
    class: &'static str,
    results: impl IntoIterator<Item = (&'static str, Value)>,
    finders: Vec<Finder>,
) -> Value {
    Value::new_object(ViewObject {
        class,
        results: PhpArray::from_iter(results),
        finders,
    })
}

impl PhpObject for ViewObject {
    fn class(&self) -> &str {
        self.class
    }

    fn properties(&self) -> PhpArray {
        PhpArray::default()
    }

    fn methods(&self) -> Vec<String> {
        let names = self.results.iter().map(|(name, _)| name);
        let names = names.map(|name| String::from_utf8_lossy(&name.bytes()).into_owned());
        let finders = self.finders.iter();
        names
            .chain(finders.map(|finder| finder.method.to_owned()))
            .collect()
    }

    fn call_method(&self, name: &str, arguments: &[Value]) -> Option<Result<Value, Thrown>> {
        if let Some(finder) = self.finders.iter().find(|finder| finder.method == name) {
            let number = arguments.first().map_or(0, to_int);
            let found = finder.found.get(&number);
            return Some(Ok(found.unwrap_or(&finder.missing).clone()));
        }
        self.results.get(&Key::from(name)).cloned().map(Ok)
    }
}
