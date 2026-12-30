//! `src/Timesheet/FavoriteRecordService.php`: the records that a user starts
//! again and again.

use php2rs_compatibility_tools::value::Thrown;

use super::record::Timesheet;
use crate::bookmark::{self, Kind};
use crate::doctrine::RequestDatabase;
use crate::repository::query::Viewer;
use crate::repository::timesheet::{find_by_ids, recent_activity_ids};

/// The name of the bookmark.
const NAME: &str = "recent";
/// `MAX_FAVORITES`: the most records that a user can select.
const MAX_FAVORITES: usize = 5;

/// `FavoriteTimesheet`.
pub struct Favorite {
    pub record: Timesheet,
    /// The user selected the record. Else it is only a recent one.
    pub is_favorite: bool,
}

/// `favoriteEntries($user, $limit)`: the records that the user selected, and
/// then the recent ones. Without a limit, the result has only the selected
/// ones.
///
/// # Errors
///
/// What the database reports.
pub fn favorites(
    database: &RequestDatabase,
    owner: &Viewer,
    limit: usize,
) -> Result<Vec<Favorite>, Thrown> {
    let mut selected = bookmark::ids(database, owner.id, Kind::Favorite, NAME)?;
    let mut ids = selected.clone();
    if selected.len() < limit {
        let count = i64::try_from(limit).unwrap_or(i64::MAX);
        ids.extend(recent_activity_ids(database, owner.id, None, count, owner)?);
    }
    let mut unique = Vec::new();
    for id in ids {
        if !unique.contains(&id) {
            unique.push(id);
        }
    }

    let mut records = Vec::new();
    for record in find_by_ids(database, owner, &unique)? {
        let record = Timesheet::from_object(record);
        records.push((record.id()?, record));
    }
    let mut favorites = Vec::new();
    for id in unique {
        let is_favorite = selected.contains(&id);
        if let Some((_, record)) = records.iter().find(|(other, _)| *other == Some(id)) {
            favorites.push(Favorite {
                record: record.clone(),
                is_favorite,
            });
        } else if is_favorite {
            // Somebody deleted the record.
            selected.retain(|other| *other != id);
            bookmark::save_ids(database, owner.id, Kind::Favorite, NAME, &selected)?;
        }
    }
    if limit > 0 {
        favorites.truncate(limit);
    }
    Ok(favorites)
}

/// `addFavorite($timesheet)`: puts a record of the user first. The last one
/// goes away if there are too many.
///
/// # Errors
///
/// What the database reports.
pub fn add(database: &RequestDatabase, owner: i64, id: i64) -> Result<(), Thrown> {
    let mut ids = bookmark::ids(database, owner, Kind::Favorite, NAME)?;
    if ids.contains(&id) {
        return Ok(());
    }
    if ids.len() >= MAX_FAVORITES {
        ids.pop();
    }
    ids.insert(0, id);
    bookmark::save_ids(database, owner, Kind::Favorite, NAME, &ids)
}

/// `removeFavorite($timesheet)`.
///
/// # Errors
///
/// What the database reports.
pub fn remove(database: &RequestDatabase, owner: i64, id: i64) -> Result<(), Thrown> {
    let mut ids = bookmark::ids(database, owner, Kind::Favorite, NAME)?;
    if !ids.contains(&id) {
        return Ok(());
    }
    ids.retain(|other| *other != id);
    bookmark::save_ids(database, owner, Kind::Favorite, NAME, &ids)
}
