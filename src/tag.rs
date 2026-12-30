//! `src/Entity/Tag.php`: the methods that change a tag. The getters are in
//! [`crate::doctrine::getters`].

use php2rs_compatibility_tools::value::Value;
use php2rs_doctrine_orm::object::{register_method, void_method};

use crate::doctrine::entity::{text, write};
use crate::doctrine::mapping::TAG;
use crate::doctrine::methods::setter;

/// The characters that `trim()` removes.
const SPACES: [char; 6] = [' ', '\t', '\n', '\r', '\0', '\u{b}'];

/// Declares the setters.
pub fn register() {
    setter(TAG, "setColor", "color");
    setter(TAG, "setVisible", "visible");
    let set_name = void_method(|this, call| {
        let name = text(&call.argument(0));
        let name = name.map(|name| Value::from(name.trim_matches(SPACES)));
        write(this, "name", name.unwrap_or_default())
    });
    register_method(TAG, "setName", set_name);
}
