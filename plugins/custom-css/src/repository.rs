//! `Repository/CustomCssRepository.php`: the file with the CSS rules, and the
//! rules that the plugin has.

use std::path::Path;
use std::{fs, io};

use php2rs_compatibility_tools::value::{PhpArray, PhpString, Value};

/// The name of the file in the data directory.
const FILE: &str = "custom-css.css";

/// The rules of a group, each with its name.
type Group = (&'static str, &'static [(&'static str, &'static str)]);

macro_rules! rules {
    ($group:literal: $($name:literal),+) => {
        ($group, &[$(($name, include_str!(concat!("../ruleset/", $group, "/", $name, ".css")))),+])
    };
}

/// `asort()` sets the groups in the order of their sizes.
static GROUPS: [Group; 3] = [
    rules!("login": "no-title", "plain-black-bg"),
    rules!("timesheet": "hide-overlapping-records", "highlight-active-records"),
    rules!("general": "hide-menu-calendar", "hide-nav-icons", "remove-color-dots"),
];

/// `getPredefinedStyles()`.
pub(crate) fn predefined_styles() -> Value {
    let mut groups = PhpArray::new();
    for (group, rules) in GROUPS {
        let mut texts = PhpArray::new();
        for (name, text) in rules {
            texts.insert(*name, (*text).into());
        }
        groups.insert(group, texts.into());
    }
    groups.into()
}

/// `getCustomCss()`: empty when there is no file.
pub(crate) fn read(data: &Path) -> PhpString {
    fs::read(data.join(FILE)).unwrap_or_default().into()
}

/// `saveCustomCss($entity)`.
pub(crate) fn save(data: &Path, css: &[u8]) -> io::Result<()> {
    fs::write(data.join(FILE), css)
}
