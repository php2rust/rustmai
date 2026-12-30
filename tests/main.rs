//! The tests of the application, with answers that Kimai gave
//! (`tests/recorded/record.php`).

mod configuration;
mod locales;
mod routing;
mod view;

use std::sync::LazyLock;

use serde_json::Value as Json;

/// What Kimai answered.
static RECORDED: LazyLock<Json> =
    LazyLock::new(|| serde_json::from_str(include_str!("recorded/kimai.json")).unwrap());
