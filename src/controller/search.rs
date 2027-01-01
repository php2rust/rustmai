//! `handleSearch()` of `src/Controller/AbstractController.php`: the search
//! form of a list, and the search that a user stored as the default one.

use php2rs_compatibility_tools::value::json::encode;
use php2rs_compatibility_tools::value::{Key, PhpArray, Value};
use symfony_form::form_interface::FormRef;
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_kernel::exception::Throwable;
use symfony_security_csrf::csrf_token::CsrfToken;

use super::form_page::flash_error;
use crate::bookmark::{self, Bookmark, Kind};
use crate::error::{message, throwable};
use crate::repository::query::BaseQuery;
use crate::services::Services;
use crate::twig::object::view_object;
use crate::user::User;

/// The parameters that delete or store the default search.
const REMOVE: &str = "removeDefaultQuery";
const STORE: &str = "setDefaultQuery";
/// The parameter of a search that the user started.
const PERFORM: &str = "performSearch";
/// The fields that are never stored.
const NOT_STORED: [&str; 5] = [STORE, REMOVE, PERFORM, "page", "invoiceDate"];
/// The depth that `json_encode()` permits.
const JSON_DEPTH: usize = 512;

/// The search that gives the list.
#[derive(Debug, Default)]
pub struct Search {
    /// The default search of the user, which the page can delete.
    pub bookmark: Option<Bookmark>,
    /// The list is that of the default search.
    pub is_bookmark: bool,
}

/// The query as the templates read it. `filters` is the number of filters
/// (`countFilter()`).
pub fn query_object(
    class: &'static str,
    query: &BaseQuery,
    filters: i64,
    search: &Search,
) -> Value {
    query_object_with(class, query, filters, search, [])
}

/// The same for a template that reads more of the query. `more` has the
/// methods with their results.
pub fn query_object_with<const N: usize>(
    class: &'static str,
    query: &BaseQuery,
    filters: i64,
    search: &Search,
    more: [(&'static str, Value); N],
) -> Value {
    let bookmark = search.bookmark.as_ref().map_or(Value::Null, |bookmark| {
        let name = Value::from(bookmark.name.as_str());
        view_object("App\\Entity\\Bookmark", [("getName", name)])
    });
    let usual = [
        ("getOrderBy", Value::from(query.order_by.as_str())),
        ("getOrder", Value::from(query.order.keyword())),
        ("countFilter", Value::Int(filters)),
        ("getBookmark", bookmark),
        ("isBookmarkSearch", Value::Bool(search.is_bookmark)),
    ];
    view_object(class, usual.into_iter().chain(more))
}

/// Removes the values that are no field of the form.
fn known_fields(form: &FormRef, values: &PhpArray) -> PhpArray {
    let known = values
        .iter()
        .filter(|(name, _)| form.has(&String::from_utf8_lossy(&name.bytes())));
    known
        .map(|(name, value)| (name.clone(), value.clone()))
        .collect()
}

/// The values of the form as JSON.
fn content(form: &FormRef, hidden: &[&str]) -> Result<String, Throwable> {
    let mut values = PhpArray::new();
    for (name, field) in form.all() {
        if !NOT_STORED.contains(&name.as_str()) && !hidden.contains(&name.as_str()) {
            values.insert(name.as_str(), field.get_view_data().map_err(throwable)?);
        }
    }
    let encoded = encode(&Value::Array(values), 0, JSON_DEPTH);
    let encoded = encoded.map_err(|error| message(format!("{error:?}")))?;
    encoded
        .json
        .ok_or_else(|| message("the search cannot be stored as JSON"))
}

/// Submits the form with the data of the request, or with the default
/// search of the user. `name` is the name of the list. The answer is `None`
/// when the default search changed: the browser must load the list again.
///
/// # Errors
///
/// A parameter is not valid, or what the form and the database report.
pub fn handle_search(
    services: &Services,
    request: &RequestHandle,
    user: &User,
    form: &FormRef,
    name: &str,
) -> Result<Option<Search>, Throwable> {
    handle_search_without(services, request, user, form, name, &[])
}

/// The same, with the names of fields that the default search does not store.
///
/// # Errors
///
/// See [`handle_search`].
pub fn handle_search_without(
    services: &Services,
    request: &RequestHandle,
    user: &User,
    form: &FormRef,
    name: &str,
    hidden: &[&str],
) -> Result<Option<Search>, Throwable> {
    let parameters = request.with(|request| request.query().all().clone());
    let has = |name: &str| parameters.contains_key(&Key::from(name));
    if has(REMOVE) || has(STORE) {
        let token = request.with(|request| request.query().get("_token", Value::Null));
        let token = token.map_err(throwable)?.to_php_string();
        let token = token.map(|token| token.to_string_lossy().into_owned());
        let token = CsrfToken::new("search", token.as_deref());
        if !services
            .csrf_tokens
            .is_token_valid(&token)
            .map_err(throwable)?
        {
            flash_error(request, "", "action.csrf.error")?;
            return Ok(Some(Search::default()));
        }
    }

    let find = || bookmark::find(&services.database, user.id(), Kind::Search, name);
    if has(REMOVE) {
        if let Some(bookmark) = find().map_err(throwable)? {
            bookmark::delete(&services.database, &bookmark).map_err(throwable)?;
        }
        return Ok(None);
    }

    let mut search = Search::default();
    let is_post = request.with_mut(|request| request.is_method("POST"));
    let submitted = if is_post.map_err(throwable)? {
        request.with(|request| request.request().all().clone())
    } else {
        parameters.clone()
    };
    let mut values = known_fields(form, &submitted);
    if values.is_empty() {
        search.bookmark = find().map_err(throwable)?;
        if let Some(bookmark) = &search.bookmark
            && !has(PERFORM)
            && !has(STORE)
        {
            search.is_bookmark = true;
            values = known_fields(form, &bookmark.content);
        }
    }
    form.submit(Value::Array(values), false)
        .map_err(throwable)?;

    if has(STORE) && form.is_valid().map_err(throwable)? {
        let content = content(form, hidden)?;
        bookmark::save(&services.database, user.id(), Kind::Search, name, &content)
            .map_err(throwable)?;
        return Ok(None);
    }
    Ok(Some(search))
}
