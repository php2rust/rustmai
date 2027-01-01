//! `Report/Branding.php`: the name and the logo of the company that sends the
//! reports. The PHP plugin has those of its author in the code. Here they
//! come from the settings file:
//!
//! ```yaml
//! client_report:
//!     company: 'My Company'
//!     logo: '/etc/rustmai/logo.png'
//! ```

use std::fs;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use kimai_rs::doctrine::entity::text;
use kimai_rs::settings;
use kimai_rs::twig::object::view_object;
use php2rs_compatibility_tools::value::{Key, Value};

/// The name of the part in the settings file.
pub(crate) const PART: &str = "client_report";
const COMPANY: &str = "company";
const LOGO: &str = "logo";

/// Refuses settings that are not valid.
pub(crate) fn check(part: &Value) -> Result<(), String> {
    if part.is_null() {
        return Ok(());
    }
    let Some(part) = part.as_array() else {
        return Err("The part must have names and values.".to_owned());
    };
    for (name, value) in part.iter() {
        let name = String::from_utf8_lossy(&name.bytes()).into_owned();
        if ![COMPANY, LOGO].contains(&name.as_str()) {
            return Err(format!("There is no option \"{name}\"."));
        }
        if !matches!(value, Value::String(_)) {
            return Err(format!("\"{name}\" must be a text."));
        }
    }
    Ok(())
}

fn setting(name: &str) -> Option<String> {
    let settings = settings::current().ok()?;
    let value = settings.parts.get(PART)?.as_array()?.get(&Key::from(name));
    value.and_then(text).filter(|value| !value.is_empty())
}

/// The logo as an address with the data of the picture, because the page is
/// also for persons who are not signed in.
fn logo() -> Option<String> {
    let file = setting(LOGO)?;
    match fs::read(&file) {
        Ok(picture) => Some(format!(
            "data:image/png;base64,{}",
            STANDARD.encode(picture)
        )),
        Err(error) => {
            tracing::warn!("client_report: the logo {file} is not readable: {error}");
            None
        }
    }
}

/// `branding` of the templates.
pub(crate) fn view() -> Value {
    view_object(
        "KimaiPlugin\\ClientReportBundle\\Report\\Branding",
        [
            ("getCompany", setting(COMPANY).unwrap_or_default().into()),
            ("getLogoDataUri", logo().map_or(Value::Null, Value::from)),
        ],
    )
}
