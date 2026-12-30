//! PHP objects that the templates only read.

use php2rs_compatibility_tools::value::{Key, PhpArray, PhpObject, Thrown, Value};

/// An object of a PHP class with the results of its getters.
#[derive(Debug)]
pub struct ViewObject {
    class: &'static str,
    /// The results by the names of the methods.
    results: PhpArray,
}

/// The object, as a value for a template.
pub fn view_object<const N: usize>(
    class: &'static str,
    results: [(&'static str, Value); N],
) -> Value {
    Value::new_object(ViewObject {
        class,
        results: PhpArray::from_iter(results),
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
        names
            .map(|name| String::from_utf8_lossy(&name.bytes()).into_owned())
            .collect()
    }

    fn call_method(&self, name: &str, _: &[Value]) -> Option<Result<Value, Thrown>> {
        self.results.get(&Key::from(name)).cloned().map(Ok)
    }
}
