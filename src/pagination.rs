//! `src/Utils/Pagination.php`, `src/Utils/PaginationView.php` and
//! `src/Utils/PaginationTemplate.php`: the pages of a list and the links to
//! them.

use php2rs_compatibility_tools::value::{Object, PhpArray, PhpObject, Thrown, Value};

/// The number of pages before and after the current page that have a link.
const PROXIMITY: i64 = 2;
const PREVIOUS: &str = "<i class=\"fas fa-chevron-left\"></i>";
const NEXT: &str = "<i class=\"fas fa-chevron-right\"></i>";

/// The position in a list with pages.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Pagination {
    /// The number of records on all pages.
    pub total: i64,
    /// The number of records on a page.
    pub size: i64,
    /// The current page, from 1.
    pub page: i64,
}

impl Pagination {
    /// The pages of a list. The last page replaces a page after it.
    pub fn new(total: i64, size: i64, page: i64) -> Self {
        let size = size.max(1);
        let mut pagination = Self {
            total,
            size,
            page: 1,
        };
        pagination.page = page.clamp(1, pagination.pages());
        pagination
    }

    /// `getNbPages()`: an empty list has one page.
    pub const fn pages(&self) -> i64 {
        let pages = (self.total + self.size - 1) / self.size;
        if pages < 1 { 1 } else { pages }
    }

    /// The number of records before the page.
    pub const fn offset(&self) -> i64 {
        (self.page - 1) * self.size
    }

    /// `getCurrentPageOffsetStart()`: the number of the first record.
    pub const fn first_record(&self) -> i64 {
        if self.total == 0 {
            0
        } else {
            self.offset() + 1
        }
    }

    /// `getCurrentPageOffsetEnd()`: the number of the last record.
    pub fn last_record(&self) -> i64 {
        self.total.min(self.page * self.size)
    }

    /// The first and the last page with a link around the current page.
    fn window(&self) -> (i64, i64) {
        let last = self.pages();
        let (mut start, mut end) = (self.page - PROXIMITY, self.page + PROXIMITY);
        if start < 1 {
            end = (end + 1 - start).min(last);
            start = 1;
        }
        if end > last {
            start = (start - (end - last)).max(1);
            end = last;
        }
        (start, end)
    }

    /// `PaginationView::render()`: the list of links. `url` gives the path of
    /// a page, `class` is that of the list. Both are written as they are.
    ///
    /// # Errors
    ///
    /// What `url` reports.
    pub fn render<E>(
        &self,
        class: &str,
        url: impl Fn(i64) -> Result<String, E>,
    ) -> Result<String, E> {
        let link = |page: i64, class: &str, rel: &str, text: &str| -> Result<String, E> {
            let url = url(page)?;
            Ok(format!(
                "<li class=\"page-item{class}\"><a class=\"page-link pagination-link\" \
                 href=\"{url}\"{rel}>{text}</a></li>"
            ))
        };
        let page = |page: i64| link(page, "", "", &page.to_string());
        let text = |class: &str, text: &str| {
            format!(
                "<li class=\"page-item{class}\"><span class=\"page-link \
                 pagination-link\">{text}</span></li>"
            )
        };
        let last = self.pages();
        let (start, end) = self.window();

        let mut items = Vec::new();
        items.push(if self.page > 1 {
            link(self.page - 1, "", " rel=\"prev\"", PREVIOUS)?
        } else {
            // Kimai has two spaces here: one for the empty class.
            text("  disabled", PREVIOUS)
        });
        if start > 1 {
            items.push(page(1)?);
        }
        if start == 3 {
            items.push(page(2)?);
        }
        if start > 3 {
            items.push(text(" disabled", "&hellip;"));
        }
        for number in start..=end {
            items.push(if number == self.page {
                link(number, " active", "", &number.to_string())?
            } else {
                page(number)?
            });
        }
        if end < last - 2 {
            items.push(text(" disabled", "&hellip;"));
        }
        if end == last - 2 {
            items.push(page(last - 1)?);
        }
        if last > end {
            items.push(page(last)?);
        }
        items.push(if self.page < last {
            link(self.page + 1, "", " rel=\"next\"", NEXT)?
        } else {
            text("  disabled", NEXT)
        });
        Ok(format!("<ul class=\"{class}\">{}</ul>", items.concat()))
    }
}

impl PhpObject for Pagination {
    fn class(&self) -> &'static str {
        "App\\Utils\\Pagination"
    }

    fn properties(&self) -> PhpArray {
        PhpArray::new()
    }

    fn methods(&self) -> Vec<String> {
        [
            "getNbResults",
            "getCurrentPageOffsetStart",
            "getCurrentPageOffsetEnd",
        ]
        .map(str::to_owned)
        .into()
    }

    fn call_method(&self, name: &str, _: &[Value]) -> Option<Result<Value, Thrown>> {
        let number = match name.to_ascii_lowercase().as_str() {
            "getnbresults" => self.total,
            "getcurrentpageoffsetstart" => self.first_record(),
            "getcurrentpageoffsetend" => self.last_record(),
            _ => return None,
        };
        Some(Ok(Value::Int(number)))
    }
}

/// The records of one page, with the position of the page.
#[derive(Debug, Clone)]
pub struct Page {
    pub pagination: Pagination,
    pub records: Vec<Object>,
}

impl PhpObject for Page {
    fn class(&self) -> &str {
        self.pagination.class()
    }

    fn properties(&self) -> PhpArray {
        PhpArray::new()
    }

    fn instance_of(&self, class: &str) -> bool {
        ["Countable", "IteratorAggregate", "Traversable"].contains(&class)
    }

    fn traverse(&self) -> Option<Result<Vec<(Value, Value)>, Thrown>> {
        let records = self.records.iter().cloned().map(Value::Object);
        Some(Ok((0..).map(Value::Int).zip(records).collect()))
    }

    /// `count()`: the records of all pages.
    fn php_count(&self) -> Option<Result<i64, Thrown>> {
        Some(Ok(self.pagination.total))
    }

    fn methods(&self) -> Vec<String> {
        self.pagination.methods()
    }

    fn call_method(&self, name: &str, arguments: &[Value]) -> Option<Result<Value, Thrown>> {
        self.pagination.call_method(name, arguments)
    }
}
