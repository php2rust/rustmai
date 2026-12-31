//! A port of [`ResizableColumnsBundle`](https://github.com/6801318d8d/ResizableColumnsBundle).
//!
//! A user can change the widths of the columns of a table with the mouse. The
//! browser keeps them.

use kimai_rs::plugin::{Metadata, PageView, Place, Plugin};
use twig::Error;

/// The plugin.
pub struct ResizableColumns;

impl Plugin for ResizableColumns {
    fn metadata(&self) -> Metadata {
        Metadata {
            id: "ResizableColumnsBundle",
            name: "Resizable columns",
            description: env!("CARGO_PKG_DESCRIPTION"),
            version: env!("CARGO_PKG_VERSION"),
            homepage: env!("CARGO_PKG_HOMEPAGE"),
        }
    }

    fn content(&self, place: Place, page: &PageView<'_>) -> Result<String, Error> {
        if page.user.is_none() {
            return Ok(String::new());
        }
        Ok(match place {
            Place::Stylesheet => {
                format!("<style>\n{}</style>", include_str!("style.css"))
            }
            Place::Javascript => {
                format!("<script>\n{}</script>", include_str!("script.js"))
            }
            _ => String::new(),
        })
    }
}
