//! `Domain/RulesetFormMapper.php`: the rules as the user edits them, in hours
//! and percent.

use kimai_rs::doctrine::entity::text;
use php2rs_compatibility_tools::value::numeric::round;
use php2rs_compatibility_tools::value::ops::{to_float, to_int};
use php2rs_compatibility_tools::value::{Key, PhpArray, Thrown, Value, php_array};

use super::names::{BreakRule, DayCategory, RoundingMode, ShortDays, SurchargeBasis, TravelDays};
use super::rounding::{Rounding, Tier};
use super::rules::{CategorySurcharge, Night, Ruleset};
use super::units::{MINUTES_PER_HOUR, basis_points, float, hm, invalid_argument, percent, rounded};

/// The levels of a day and of a week, with the number of their fields.
pub(crate) const TIER_KINDS: [(&str, usize); 2] = [("dailyTier", 4), ("weeklyTier", 3)];
pub(crate) const CATEGORIES: [DayCategory; 3] = [
    DayCategory::Saturday,
    DayCategory::Sunday,
    DayCategory::Holiday,
];
const DEFAULT_MIN_DAY_HOURS: f64 = 8.0;

fn hours(minutes: i64) -> f64 {
    round(float(minutes) / float(MINUTES_PER_HOUR), 2)
}

fn shown_percent(basis_points: i64) -> f64 {
    round(percent(basis_points), 2)
}

fn or_null(number: Option<f64>) -> Value {
    number.map_or(Value::Null, Value::from)
}

/// `toForm($rules)`.
pub(crate) fn to_form(rules: &Ruleset) -> PhpArray {
    let mut data = php_array![
        "name" => rules.name.as_str(),
        "defaultBreakMinutes" => rules.default_break,
        "breakRule" => rules.break_rule.name(),
        "freeBreakMinutes" => rules.free_break,
        "workRoundingUnit" => rules.work_rounding.unit,
        "workRoundingMode" => rules.work_rounding.mode.name(),
        "surchargeRoundingUnit" => rules.surcharge_rounding.unit,
        "surchargeRoundingMode" => rules.surcharge_rounding.mode.name(),
        "weeklyGageHours" => rules.weekly_gage_hours,
        "dailyGageHours" => rules.daily_gage_hours,
        "minDayHours" => hours(rules.min_day),
        "nightFrom" => hm(rules.night.from),
        "nightTo" => hm(rules.night.to),
        "nightPercent" => shown_percent(rules.night.basis_points),
        "sixthDayPercent" => or_null(rules.sixth_day.map(shown_percent)),
        "seventhDayPercent" => or_null(rules.seventh_day.map(shown_percent)),
        "travelDays" => rules.travel_days.name(),
        "shortDays" => rules.short_days.name(),
    ];
    for ((prefix, slots), tiers) in TIER_KINDS
        .iter()
        .zip([&rules.daily_tiers, &rules.weekly_tiers])
    {
        for slot in 0..*slots {
            let tier = tiers.get(slot);
            let number = slot + 1;
            let after = or_null(tier.map(|tier| hours(tier.after)));
            let percent = or_null(tier.map(|tier| shown_percent(tier.basis_points)));
            data.insert(format!("{prefix}{number}After"), after);
            data.insert(format!("{prefix}{number}Percent"), percent);
        }
    }
    for category in CATEGORIES {
        let surcharge = rules.surcharge_for(category);
        let percent = surcharge.map(|surcharge| shown_percent(surcharge.basis_points));
        let basis = surcharge.map_or(SurchargeBasis::Hourly, |surcharge| surcharge.basis);
        let name = category.name();
        data.insert(format!("{name}Percent"), or_null(percent));
        data.insert(format!("{name}Basis"), basis.name().into());
    }
    data
}

/// The data of a sent form.
struct Sent<'a>(&'a PhpArray);

impl Sent<'_> {
    /// A value that is not empty.
    fn value(&self, name: &str) -> Option<&Value> {
        let value = self.0.get(&Key::from(name));
        value.filter(|value| text(value).is_some_and(|text| !text.is_empty()))
    }

    fn text(&self, name: &str) -> String {
        self.value(name).and_then(text).unwrap_or_default()
    }

    fn int(&self, name: &str) -> i64 {
        self.value(name).map_or(0, to_int)
    }

    fn basis_points(&self, name: &str) -> Option<i64> {
        self.value(name).map(|value| basis_points(to_float(value)))
    }

    fn minutes(&self, name: &str) -> Option<i64> {
        let minutes = |value| rounded(to_float(value) * float(MINUTES_PER_HOUR));
        self.value(name).map(minutes)
    }

    fn case<T>(&self, name: &str, of: fn(&str) -> Option<T>) -> Result<T, Thrown> {
        of(&self.text(name)).ok_or_else(|| invalid_argument(format!("wrong '{name}'")))
    }

    fn rounding(&self, prefix: &str) -> Result<Rounding, Thrown> {
        let mode = self.case(&format!("{prefix}RoundingMode"), RoundingMode::of)?;
        Ok(Rounding::new(
            self.int(&format!("{prefix}RoundingUnit")),
            mode,
        ))
    }

    /// The levels. The form refuses levels that are not in their order.
    fn tiers(&self, (prefix, slots): (&str, usize)) -> Vec<Tier> {
        let tier = |slot: usize| {
            let after = self.minutes(&format!("{prefix}{slot}After"))?;
            let percent = self.basis_points(&format!("{prefix}{slot}Percent"))?;
            Some(Tier::new(after, percent))
        };
        (1..=slots).filter_map(tier).collect()
    }

    /// The minute of the day of a time.
    fn clock(&self, name: &str) -> i64 {
        let time = self.text(name);
        let mut parts = time.split(':').map(|part| part.parse().unwrap_or(0));
        let hour: i64 = parts.next().unwrap_or_default();
        hour * MINUTES_PER_HOUR + parts.next().unwrap_or_default()
    }
}

/// `fromForm($data)`.
pub(crate) fn from_form(data: &PhpArray) -> Result<Ruleset, Thrown> {
    let sent = Sent(data);
    let mut categories = Vec::new();
    for category in CATEGORIES {
        let name = category.name();
        if let Some(basis_points) = sent.basis_points(&format!("{name}Percent")) {
            let basis = sent.case(&format!("{name}Basis"), SurchargeBasis::of)?;
            let surcharge = CategorySurcharge {
                basis_points,
                basis,
            };
            categories.push((category, surcharge));
        }
    }
    let min_day = sent.minutes("minDayHours");
    Ok(Ruleset {
        name: sent.text("name"),
        default_break: sent.int("defaultBreakMinutes"),
        break_rule: sent.case("breakRule", BreakRule::of)?,
        free_break: sent.int("freeBreakMinutes"),
        work_rounding: sent.rounding("work")?,
        surcharge_rounding: sent.rounding("surcharge")?,
        daily_tiers: sent.tiers(TIER_KINDS[0]),
        weekly_tiers: sent.tiers(TIER_KINDS[1]),
        weekly_gage_hours: sent.int("weeklyGageHours"),
        daily_gage_hours: sent.int("dailyGageHours"),
        night: Night {
            from: sent.clock("nightFrom"),
            to: sent.clock("nightTo"),
            basis_points: sent.basis_points("nightPercent").unwrap_or_default(),
        },
        categories,
        sixth_day: sent.basis_points("sixthDayPercent"),
        seventh_day: sent.basis_points("seventhDayPercent"),
        min_day: min_day
            .unwrap_or_else(|| rounded(DEFAULT_MIN_DAY_HOURS * float(MINUTES_PER_HOUR))),
        travel_days: sent.case("travelDays", TravelDays::of)?,
        short_days: sent.case("shortDays", ShortDays::of)?,
    })
}
