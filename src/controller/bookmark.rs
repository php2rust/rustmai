//! `src/Controller/BookmarkController.php`: the columns of a table that a
//! user selected.

use std::sync::Arc;

use php2rs_compatibility_tools::value::{Key, PhpArray, Value};
use symfony_http_foundation::header_bag::ResponseHeaderBag;
use symfony_http_foundation::request::Request;
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::controller_resolver::Class;
use symfony_http_kernel::exception::{HttpArgs, HttpException, Throwable};
use symfony_security_core::exception::Error as SecurityError;
use symfony_security_csrf::CsrfToken;

use super::entity_pages::signed_in;
use super::{action, deny_access_unless_granted};
use crate::bookmark::{self, Kind};
use crate::constants::{DATATABLE_TOKEN, PROFILE_DESKTOP, PROFILE_MOBILE, SESSION_PROFILE};
use crate::error::{message, throwable};
use crate::json;
use crate::services::Services;

const CLASS: &str = "App\\Controller\\BookmarkController";
/// The parameters of a request.
const TOKEN: &str = "datatable_token";
const TABLE: &str = "datatable_name";
const PROFILE: &str = "datatable_profile";
/// The longest name of a table.
const MAX_NAME: usize = 50;
/// The longest name of a column. A longer one is ignored.
const MAX_COLUMN: usize = 30;
/// The most columns of a table.
const MAX_COLUMNS: usize = 50;

pub(super) fn class(services: &Arc<Services>) -> Class {
    Class::new(CLASS)
        .with_method(action(services, CLASS, "datatableProfile", vec![], profile))
        .with_method(action(services, CLASS, "datatableSave", vec![], save))
        .with_method(action(services, CLASS, "datatableDelete", vec![], delete))
}

fn not_found(message: &str) -> Throwable {
    throwable(HttpException::not_found(HttpArgs::message(message)))
}

/// A field of the request as text.
fn field(request: &RequestHandle, name: &str) -> Result<String, Throwable> {
    let value = request.with(|request| request.request().get(name, Value::Null));
    let value = value.map_err(throwable)?.to_php_string();
    Ok(value.map_or_default(|value| value.to_string_lossy().into_owned()))
}

/// What a request of the script is about.
struct Selection {
    /// The display: the desktop or a mobile telephone.
    profile: String,
    /// The name of the table for this display.
    table: String,
}

impl Selection {
    /// Checks the token and the display. `needs_table` is true if the request
    /// must have a table.
    fn read(
        services: &Services,
        request: &RequestHandle,
        needs_table: bool,
    ) -> Result<Self, Throwable> {
        deny_access_unless_granted(services, "IS_AUTHENTICATED_REMEMBERED")?;
        let has = |name: &str| request.with(|request| request.request().has(name));
        if !has(TOKEN) || !has(PROFILE) || (needs_table && !has(TABLE)) {
            return Err(not_found(
                "Missing data: csrf token, datatable name or profile",
            ));
        }
        let token = CsrfToken::new(DATATABLE_TOKEN, Some(&field(request, TOKEN)?));
        if !services
            .csrf_tokens
            .is_token_valid(&token)
            .map_err(throwable)?
        {
            return Err(throwable(SecurityError::access_denied(
                "Invalid CSRF Token",
            )));
        }
        let profile = field(request, PROFILE)?;
        let table = match profile.as_str() {
            _ if !needs_table => String::new(),
            PROFILE_DESKTOP => field(request, TABLE)?,
            // `getDatatableName($dataTable, $profile)`
            _ => {
                let name = format!("{}_{profile}", field(request, TABLE)?);
                name.trim().to_owned()
            }
        };
        if ![PROFILE_DESKTOP, PROFILE_MOBILE].contains(&profile.as_str()) {
            return Err(not_found("Invalid profile given"));
        }
        Ok(Self { profile, table })
    }

    /// `setProfile($session, $profile)`.
    fn store_profile(&self, request: &RequestHandle) -> Result<(), Throwable> {
        let session = request.with_mut(Request::get_session).map_err(throwable)?;
        if self.profile == PROFILE_MOBILE {
            let profile = Value::from(self.profile.as_str());
            session.set(SESSION_PROFILE, profile).map_err(throwable)
        } else {
            session.remove(SESSION_PROFILE).map(drop).map_err(throwable)
        }
    }
}

/// The empty answer. The next request needs a new token.
fn answer(services: &Services) -> Result<Response, Throwable> {
    let token = services.csrf_tokens.refresh_token(DATATABLE_TOKEN);
    token.map_err(throwable)?;
    let headers = ResponseHeaderBag::new(Vec::<(&str, &str)>::new()).map_err(throwable)?;
    Response::new(None::<Vec<u8>>, 200, headers).map_err(throwable)
}

/// `datatableProfile()`: selects the display.
fn profile(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    let selection = Selection::read(services, request, false)?;
    selection.store_profile(request)?;
    answer(services)
}

/// The columns that the request selects.
fn columns(request: &RequestHandle) -> Result<PhpArray, Throwable> {
    let fields = request.with(|request| request.request().all().clone());
    let is_column = |(name, value): &(&Key, &Value)| {
        **value == Value::from("on")
            && String::from_utf8_lossy(&name.bytes()).chars().count() <= MAX_COLUMN
    };
    let columns: PhpArray = fields
        .iter()
        .filter(is_column)
        .map(|(name, _)| (name.clone(), Value::Bool(true)))
        .collect();
    if columns.len() > MAX_COLUMNS {
        return Err(message(format!(
            "Too many columns provided, expected maximum {MAX_COLUMNS}, received {}.",
            columns.len()
        )));
    }
    Ok(columns)
}

/// `datatableSave()`: stores the columns.
fn save(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    let selection = Selection::read(services, request, true)?;
    let table = selection.table.as_str();
    // PHP also takes "0" for an empty text.
    if ["", "0"].contains(&table) || table.chars().count() > MAX_NAME {
        return Err(message("Invalid datatable name"));
    }
    let content = json::encode(&Value::Array(columns(request)?));
    let user = signed_in(services)?.id();
    bookmark::save(&services.database, user, Kind::Columns, table, &content).map_err(throwable)?;
    selection.store_profile(request)?;
    answer(services)
}

/// `datatableDelete()`: the table has its usual columns again.
fn delete(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    let selection = Selection::read(services, request, true)?;
    let user = signed_in(services)?.id();
    let database = &services.database;
    let bookmark = bookmark::find(database, user, Kind::Columns, &selection.table);
    if let Some(bookmark) = bookmark.map_err(throwable)? {
        bookmark::delete(database, &bookmark).map_err(throwable)?;
    }
    answer(services)
}
