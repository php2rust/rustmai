//! What the lists of `src/API/*.php` have in common:
//! `src/API/BaseApiController.php`.

use std::sync::Arc;

use php2rs_compatibility_tools::value::{Object, PhpArray, Thrown, Value};
use php2rs_doctrine_orm::entity_manager::EntityManager;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::exception::{HttpArgs, HttpException, Throwable};

use crate::api::parameters::{Parameters, Rule};
use crate::api::{add_pages, response};
use crate::constants::MAX_PAGE_SIZE;
use crate::error::throwable;
use crate::pagination::{Page, Pagination};
use crate::repository::query::{BaseQuery, DEFAULT_PAGE_SIZE, Order, Visibility};
use crate::search_term::SearchTerm;
use crate::services::Services;

/// The page of a list.
///
/// # Errors
///
/// A parameter is not valid.
pub fn page_of_query(parameters: &Parameters, query: &mut BaseQuery) -> Result<(), Throwable> {
    if let Some(page) = parameters.number("page")?.filter(|page| *page > 0) {
        query.page = page;
    }
    if let Some(size) = parameters.number("size")? {
        query.page_size = if size < 1 {
            DEFAULT_PAGE_SIZE
        } else {
            size.min(MAX_PAGE_SIZE)
        };
    }
    Ok(())
}

/// The page, the order and the search of a list (`prepareQuery()`). A client
/// can order by each of the `columns`.
///
/// # Errors
///
/// A parameter is not valid.
pub fn base_query(
    parameters: &Parameters,
    query: &mut BaseQuery,
    columns: &'static [&'static str],
) -> Result<(), Throwable> {
    page_of_query(parameters, query)?;
    match parameters.filled("order", Rule::OneOf(&["ASC", "DESC"]))? {
        Some(order) if order.starts_with("ASC") => query.order = Order::Ascending,
        Some(_) => query.order = Order::Descending,
        None => {}
    }
    if let Some(column) = parameters.filled("orderBy", Rule::OneOf(columns))? {
        column.trim_end().clone_into(&mut query.order_by);
    }
    let term = parameters.filled("term", Rule::Any)?;
    query.search_term = term.as_deref().map(SearchTerm::new);
    Ok(())
}

/// The parameter `visible`.
///
/// # Errors
///
/// A parameter is not valid.
pub fn visibility(parameters: &Parameters) -> Result<Visibility, Throwable> {
    let value = parameters.filled("visible", Rule::OneOf(&["1", "2", "3"]))?;
    let value = value.and_then(|value| value.trim_end().parse().ok());
    Ok(value.and_then(Visibility::from_value).unwrap_or_default())
}

/// The entities of an answer.
pub struct Listed {
    pub entities: Vec<Object>,
    /// The position in the list, if the client wants pages
    /// (`isPaginatedRequest()`).
    pages: Option<Pagination>,
}

impl Listed {
    /// All entities, or those of one page if the client asks for a page.
    ///
    /// # Errors
    ///
    /// What the database reports, or the page does not exist.
    pub fn find(
        services: &Services,
        parameters: &Parameters,
        page: i64,
        find_all: impl FnOnce(&Arc<EntityManager>) -> Result<Vec<Object>, Thrown>,
        find: impl FnOnce(&Arc<EntityManager>) -> Result<Page, Thrown>,
    ) -> Result<Self, Throwable> {
        let manager = services.database.manager().map_err(throwable)?;
        if !parameters.has("page") && !parameters.has("size") {
            let entities = find_all(manager).map_err(throwable)?;
            return Ok(Self {
                entities,
                pages: None,
            });
        }
        Self::of_page(find(manager).map_err(throwable)?, page)
    }

    /// The entities of a page, if this is the page that the client wants.
    ///
    /// # Errors
    ///
    /// The page does not exist.
    pub fn of_page(found: Page, page: i64) -> Result<Self, Throwable> {
        if found.pagination.page != page {
            // Pagerfanta has an exception for a page that does not exist.
            let arguments = HttpArgs::message("The page does not exist.");
            return Err(HttpException::not_found(arguments).throwable());
        }
        Ok(Self {
            entities: found.records,
            pages: Some(found.pagination),
        })
    }

    /// The answer with the entities as `write` gives them.
    ///
    /// # Errors
    ///
    /// What `write` reports.
    pub fn render(
        &self,
        write: impl Fn(&Object) -> Result<Value, Throwable>,
    ) -> Result<Response, Throwable> {
        let mut response = render_all(&self.entities, write)?;
        if let Some(pages) = &self.pages {
            add_pages(&mut response, pages)?;
        }
        Ok(response)
    }
}

/// The answer with these entities as `write` gives them.
///
/// # Errors
///
/// What `write` reports.
pub fn render_all(
    entities: &[Object],
    write: impl Fn(&Object) -> Result<Value, Throwable>,
) -> Result<Response, Throwable> {
    let entities: Vec<_> = entities.iter().map(write).collect::<Result<_, _>>()?;
    response(&Value::Array(PhpArray::list(entities)))
}
