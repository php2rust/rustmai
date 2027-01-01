//! `Import/PlannerCapabilities.php` and `Import/ReservationCatalogue.php`: the
//! reserved time of the planner.

use std::cell::OnceCell;

use kimai_rs::doctrine::RequestDatabase;
use kimai_rs::doctrine::entity::{id, read_text};
use kimai_rs::plugin::plugins;
use php2rs_compatibility_tools::value::{Object, Thrown};
use planner::entity::{is_on, trim};
use symfony_string::slugger::{AsciiSlugger, SluggerInterface as _};

/// The plugin that has the plans.
const PLANNER: &str = "PlannerBundle";
const LONGEST_KEY: usize = 64;

/// `isPlannerInstalled()`. The planner of this program always has time off,
/// tentative plans and reserved time.
pub(crate) fn has_planner() -> bool {
    let mut plugins = plugins().iter();
    plugins.any(|plugin| plugin.metadata().id == PLANNER)
}

struct Reservation {
    id: i64,
    name: String,
    is_archived: bool,
    entity: Object,
}

/// The reservations of the planner, or none without the planner.
pub(crate) struct Reservations<'a> {
    database: &'a RequestDatabase,
    all: OnceCell<Vec<Reservation>>,
}

impl<'a> Reservations<'a> {
    pub(crate) const fn new(database: &'a RequestDatabase) -> Self {
        Self {
            database,
            all: OnceCell::new(),
        }
    }

    fn all(&self) -> Result<&[Reservation], Thrown> {
        if let Some(all) = self.all.get() {
            return Ok(all);
        }
        let found = if has_planner() {
            planner::repository::reservations(self.database, true)?
        } else {
            Vec::new()
        };
        let all = found.into_iter().map(|entity| {
            Ok(Reservation {
                id: id(&entity)?,
                name: read_text(&entity, "name")?,
                is_archived: is_on(&entity, "archived")?,
                entity,
            })
        });
        let all = all.collect::<Result<Vec<_>, Thrown>>()?;
        Ok(self.all.get_or_init(|| all))
    }

    fn get(&self, id: i64) -> Result<Option<&Reservation>, Thrown> {
        Ok(self.all()?.iter().find(|one| one.id == id))
    }

    /// `selectable()`: the ids and the names of those that are not in the
    /// archive.
    pub(crate) fn selectable(&self) -> Result<Vec<(i64, &str)>, Thrown> {
        let active = self.all()?.iter().filter(|one| !one.is_archived);
        Ok(active.map(|one| (one.id, one.name.as_str())).collect())
    }

    /// `find($key)`, also in the archive.
    pub(crate) fn find(&self, id: i64) -> Result<Option<&Object>, Thrown> {
        Ok(self.get(id)?.map(|one| &one.entity))
    }

    /// `name($key)`: the id if there is no such reservation.
    pub(crate) fn name(&self, id: i64) -> Result<String, Thrown> {
        let found = self.get(id)?;
        Ok(found.map_or_else(|| id.to_string(), |one| one.name.clone()))
    }

    /// `fingerprintKey($key)`: the name in the form of an address, which is the
    /// same in each installation.
    pub(crate) fn fingerprint_key(&self, id: i64) -> Result<String, Thrown> {
        let Some(found) = self.get(id)?.filter(|one| !one.name.is_empty()) else {
            return Ok(id.to_string());
        };
        let slug = AsciiSlugger::new(None, None).slug(&found.name, "-", None);
        let slug = slug.map_err(|error| Thrown::new("RuntimeException", error.to_string(), 0))?;
        let mut slug = slug.to_string().to_lowercase();
        // The text has only characters of one byte.
        slug.truncate(LONGEST_KEY);
        Ok(if slug.is_empty() {
            id.to_string()
        } else {
            slug
        })
    }

    /// `keyByName($name)`.
    pub(crate) fn by_name(&self, name: &str) -> Result<Option<i64>, Thrown> {
        let clean = |name: &str| trim(name).to_lowercase();
        let wanted = clean(name);
        let selectable = self.selectable()?;
        let mut same = selectable.iter().filter(|(_, name)| clean(name) == wanted);
        Ok(same.next().map(|(id, _)| *id))
    }
}
