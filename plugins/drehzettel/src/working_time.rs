//! `EventSubscriber/ContractSubscriber.php`: marks the shooting days in the
//! working times.

use std::collections::HashSet;

use kimai_rs::controller::locale;
use kimai_rs::date_time_factory::modify;
use kimai_rs::doctrine::RequestDatabase;
use kimai_rs::twig::translator::RequestTranslator;
use kimai_rs::user::User;
use kimai_rs::working_time::year::{DayAddon, Year};
use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::date::object::thrown;
use php2rs_compatibility_tools::value::{PhpArray, Thrown};
use symfony_translation_contracts::TranslatorInterface as _;

use crate::domain::units::{DAY, number};
use crate::film::{Drafts, Film};

/// `ADDON_TYPE`.
pub(crate) const ICON: &str = "drehzettel";

pub(crate) fn change(
    database: &RequestDatabase,
    user: &User,
    year: &mut Year,
) -> Result<(), Thrown> {
    let film = Film::new(database);
    let engagements = film.store.engagements_of(user.id())?;
    if engagements.is_empty() {
        return Ok(());
    }
    let first = format!("{}-01-01", number(&year.date, "Y"));
    let first = DateTimeImmutable::new(&first, Some(&year.date.get_timezone()));
    let first = first.map_err(|error| thrown(&error))?;
    let end = modify(&first, "+1 year")?;
    let request = database
        .services()
        .and_then(|services| services.request_stack.get_current_request());
    let locale = request.map_or_else(|| user.locale().to_owned(), |request| locale(&request));
    let title = RequestTranslator::new(locale).trans(
        Some(b"drehzettel.contract.day"),
        &PhpArray::new(),
        None,
        None,
    )?;
    let title = title.to_string_lossy();
    for engagement in &engagements {
        let days = film.shooting_days(engagement, (&first, &end), &Drafts::new())?;
        let days: HashSet<String> = days.into_iter().collect();
        for day in year.months.iter_mut().flat_map(|month| &mut month.days) {
            if days.contains(&day.date.format(DAY)) {
                day.add_addon(DayAddon {
                    title: title.clone().into_owned(),
                    duration: 0,
                    visible_duration: 0,
                    kind: Some(ICON.to_owned()),
                    billable: true,
                });
            }
        }
    }
    Ok(())
}
