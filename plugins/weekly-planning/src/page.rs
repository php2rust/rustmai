//! What the controllers have in common.

use kimai_rs::controller::locale;
use kimai_rs::doctrine::entity::text;
use kimai_rs::error::throwable;
use kimai_rs::twig::translator::RequestTranslator;
use php2rs_compatibility_tools::value::{PhpArray, Thrown, Value};
use symfony_http_foundation::header_bag::ResponseHeaderBag;
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::exception::Throwable;
use symfony_translation::php::csv::fputcsv;
use symfony_translation_contracts::TranslatorInterface as _;

/// The texts in the language of the request.
pub(crate) struct Texts(RequestTranslator);

impl Texts {
    pub(crate) fn of(request: &RequestHandle) -> Self {
        Self(RequestTranslator::new(locale(request)))
    }

    /// `trans($key)`.
    pub(crate) fn text(&self, key: &str) -> Result<String, Thrown> {
        self.text_with(key, &PhpArray::new())
    }

    /// `trans($key, $values)`, also for a `TranslatableMessage`.
    pub(crate) fn text_with(&self, key: &str, values: &PhpArray) -> Result<String, Thrown> {
        let text = self.0.trans(Some(key.as_bytes()), values, None, None)?;
        Ok(text.to_string_lossy().into_owned())
    }
}

/// `(string) $request->query->get($name)`: it refuses a list.
pub(crate) fn query(request: &RequestHandle, name: &str) -> Result<String, Throwable> {
    let value = request.with(|request| request.query().get(name, Value::Null));
    Ok(text(&value.map_err(throwable)?).unwrap_or_default())
}

/// `(string) $request->request->get($name)`.
pub(crate) fn sent(request: &RequestHandle, name: &str) -> Result<String, Throwable> {
    let value = request.with(|request| request.request().get(name, Value::Null));
    Ok(text(&value.map_err(throwable)?).unwrap_or_default())
}

/// `Csv::response($filename, $header, $rows)`: the titles are translation keys.
pub(crate) fn csv(
    name: &str,
    titles: &[&str],
    rows: impl Iterator<Item = Vec<String>>,
    texts: &Texts,
) -> Result<Response, Throwable> {
    let titles = titles.iter().map(|key| texts.text(key));
    let titles: Result<Vec<_>, _> = titles.collect();
    let mut file = Vec::new();
    for row in std::iter::once(titles.map_err(throwable)?).chain(rows) {
        let cells: Vec<_> = row.into_iter().map(String::into_bytes).collect();
        file.extend(fputcsv(&cells, b',', b'"', b"\n"));
    }
    let name = format!("attachment; filename=\"{name}\"");
    let headers = [
        ("Content-Type", "text/csv; charset=utf-8"),
        ("Content-Disposition", name.as_str()),
    ];
    let headers = ResponseHeaderBag::new(headers).map_err(throwable)?;
    Response::new(Some(file), 200, headers).map_err(throwable)
}

/// The parameter `views` of a template.
pub(crate) fn views(views: &[(&'static str, &'static str)]) -> PhpArray {
    let views = views.iter();
    views
        .map(|(name, label)| (*name, Value::from(*label)))
        .collect()
}

/// The view of the address, or the first one.
pub(crate) fn selected_view(
    request: &RequestHandle,
    views: &[(&'static str, &'static str)],
) -> Result<&'static str, Throwable> {
    let wanted = query(request, "view")?;
    let found = views.iter().find(|(name, _)| *name == wanted);
    let view = found.or_else(|| views.first());
    Ok(view.map_or("", |(name, _)| *name))
}
