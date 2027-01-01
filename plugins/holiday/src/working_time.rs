//! `EventSubscriber/WorkingTimeYearSubscriber.php`: the absences and the
//! public holidays in the working times of Kimai.

use std::collections::HashMap;

use kimai_rs::controller::locale;
use kimai_rs::doctrine::RequestDatabase;
use kimai_rs::twig::translator::RequestTranslator;
use kimai_rs::user::User;
use kimai_rs::working_time::year::{Day, DayAddon, Year};
use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::value::{PhpArray, Thrown};
use symfony_translation_contracts::TranslatorInterface as _;

use crate::contract::Contract;
use crate::model::{Absence, DAY, Holiday, Kind, range_of, year_of};
use crate::records::{Generated, Records};
use crate::settings::{Mode, Settings};
use crate::store::Store;

/// `PUBLIC_HOLIDAY_ICON`.
pub(crate) const PUBLIC_HOLIDAY: &str = "public-holiday";

/// The time of an absence or a holiday on one day.
struct Credit<'a> {
    title: String,
    seconds: i64,
    icon: &'a str,
    mode: Mode,
}

impl Credit<'_> {
    /// `addCredit()`.
    fn add_to(self, day: &mut Day, is_future: bool) {
        if self.seconds <= 0 {
            return;
        }
        if self.mode == Mode::Reduce {
            day.time.expected = (day.time.expected - self.seconds).max(0);
        }
        let is_work = self.mode == Mode::Compensate && !is_future;
        let duration = if is_work { self.seconds } else { 0 };
        add(day, self.title, [duration, self.seconds], self.icon);
    }
}

fn add(day: &mut Day, title: String, [duration, visible]: [i64; 2], icon: &str) {
    day.add_addon(DayAddon {
        title,
        duration,
        visible_duration: visible,
        kind: Some(icon.to_owned()),
        billable: true,
    });
}

/// What the days need.
struct Account<'a> {
    settings: &'a Settings,
    contract: &'a Contract<'a>,
    generated: Generated,
    texts: RequestTranslator,
}

impl Account<'_> {
    fn text(&self, key: &str) -> Result<String, Thrown> {
        let none = PhpArray::new();
        let text = self.texts.trans(Some(key.as_bytes()), &none, None, None)?;
        Ok(text.to_string_lossy().into_owned())
    }

    /// `addDay()`.
    fn change(
        &self,
        day: &mut Day,
        absences: &[&Absence],
        holiday: Option<&Holiday>,
        until: &DateTimeImmutable,
    ) -> Result<(), Thrown> {
        let date = day.date.clone();
        let target = self.contract.expected(&date);
        if target <= 0 {
            return Ok(());
        }
        let is_future = date > *until;
        if is_future && day.time.expected <= 0 {
            day.time.expected = target;
        }
        let worked = day.time.actual;
        for absence in absences {
            let title = self.text(&absence.kind.label())?;
            let icon = absence.kind.icon();
            let generated = absence.id.and_then(|id| self.generated.get(&id));
            let generated = generated.and_then(|days| days.get(&date.format(DAY)));
            if absence.kind == Kind::TimeOff || generated.is_some() {
                let visible = generated.copied().unwrap_or(target);
                add(day, title, [0, visible], icon);
                continue;
            }
            let credit = Credit {
                title,
                seconds: self.contract.absence_seconds(absence, &date, worked)?,
                icon,
                mode: self.settings.mode(absence.kind),
            };
            credit.add_to(day, is_future);
        }
        if let Some(holiday) = holiday {
            let credit = Credit {
                title: holiday.name.clone(),
                seconds: self.contract.holiday_seconds(&date)?,
                icon: PUBLIC_HOLIDAY,
                mode: self.settings.public_holiday_mode(),
            };
            credit.add_to(day, is_future);
        }
        Ok(())
    }
}

/// `onWorkingTimeYear($event)`.
pub(crate) fn change(
    database: &RequestDatabase,
    user: &User,
    year: &mut Year,
    until: &DateTimeImmutable,
) -> Result<(), Thrown> {
    let store = Store(database);
    let settings = Settings::load(database)?;
    let contract = Contract::new(store, user)?;
    let number = year_of(&year.date.format(DAY));
    let [start, end] = range_of(number);
    let absences = store.approved(user.id(), &start, &end)?;
    let holidays = match &contract.group {
        Some(group) => store.holidays_of_year(group.id, number)?,
        None => Vec::new(),
    };
    let holidays: HashMap<String, Holiday> = holidays
        .into_iter()
        .map(|holiday| (holiday.date.clone(), holiday))
        .collect();
    if absences.is_empty() && holidays.is_empty() {
        return Ok(());
    }
    let records = Records {
        database,
        settings: &settings,
    };
    let request = database
        .services()
        .and_then(|services| services.request_stack.get_current_request());
    let locale = request.map_or_else(|| user.locale().to_owned(), |request| locale(&request));
    let account = Account {
        settings: &settings,
        contract: &contract,
        generated: records.generated(user.id(), &start, &end)?,
        texts: RequestTranslator::new(locale),
    };
    for day in year.months.iter_mut().flat_map(|month| &mut month.days) {
        if day.is_locked() {
            continue;
        }
        let key = day.date.format(DAY);
        let holiday = holidays.get(&key);
        let mut own: Vec<&Absence> = Vec::new();
        for absence in absences.iter().filter(|absence| absence.covers(&key)) {
            if contract.is_workday(&day.date)? {
                own.push(absence);
            }
        }
        if !own.is_empty() || holiday.is_some() {
            account.change(day, &own, holiday, until)?;
        }
    }
    Ok(())
}
