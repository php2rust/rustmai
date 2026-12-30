//! `src/Entity/Bookmark.php` and `src/Repository/BookmarkRepository.php`:
//! what a user stored for a list.

use php2rs_compatibility_tools::value::{Key, PhpArray, Thrown, Value, php_array};

use crate::doctrine::RequestDatabase;
use crate::json;

/// The kind of a bookmark.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// `Bookmark::SEARCH_DEFAULT`: the values of a search form.
    Search,
    /// `Bookmark::COLUMN_VISIBILITY`: the columns of a table.
    Columns,
}

impl Kind {
    const fn name(self) -> &'static str {
        match self {
            Self::Search => "search-default",
            Self::Columns => "columns",
        }
    }
}

/// `Bookmark`.
#[derive(Debug, Clone)]
pub struct Bookmark {
    pub id: i64,
    pub name: String,
    pub content: PhpArray,
}

/// The part of a name that the column can have.
fn short(name: &str) -> String {
    name.chars().take(50).collect()
}

/// `findBookmark($user, $type, $name)`.
///
/// # Errors
///
/// What the database reports.
pub fn find(
    database: &RequestDatabase,
    user: i64,
    kind: Kind,
    name: &str,
) -> Result<Option<Bookmark>, Thrown> {
    let rows = database.rows(
        "SELECT id, name, content FROM kimai2_bookmarks WHERE user_id = ? AND type = ? \
         AND name = ? ORDER BY id DESC LIMIT 1",
        &php_array![user, kind.name(), short(name)],
    )?;
    let Some(row) = rows.first() else {
        return Ok(None);
    };
    let text = |name: &str| {
        let text = row.get(&Key::from(name)).and_then(Value::to_php_string);
        text.map_or_default(|text| text.to_string_lossy().into_owned())
    };
    // An empty selection is stored as a JSON list.
    let content = json::object(&text("content")).unwrap_or_default();
    Ok(Some(Bookmark {
        id: text("id").parse().unwrap_or_default(),
        name: text("name"),
        content: json::php_array(&content),
    }))
}

/// `saveBookmark($bookmark)`: replaces the content, or adds the bookmark.
///
/// # Errors
///
/// What the database reports.
pub fn save(
    database: &RequestDatabase,
    user: i64,
    kind: Kind,
    name: &str,
    content: &str,
) -> Result<(), Thrown> {
    if let Some(bookmark) = find(database, user, kind, name)? {
        let sql = "UPDATE kimai2_bookmarks SET content = ? WHERE id = ?";
        return database
            .execute(sql, &php_array![content, bookmark.id])
            .map(drop);
    }
    let sql = "INSERT INTO kimai2_bookmarks (user_id, type, name, content) VALUES (?, ?, ?, ?)";
    let parameters = php_array![user, kind.name(), short(name), content];
    database.execute(sql, &parameters).map(drop)
}

/// `deleteBookmark($bookmark)`.
///
/// # Errors
///
/// What the database reports.
pub fn delete(database: &RequestDatabase, bookmark: &Bookmark) -> Result<(), Thrown> {
    let sql = "DELETE FROM kimai2_bookmarks WHERE id = ?";
    database.execute(sql, &php_array![bookmark.id]).map(drop)
}
