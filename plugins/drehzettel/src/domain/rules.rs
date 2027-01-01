//! `Domain/Ruleset.php`, `Domain/RulesetCodec.php`, `Domain/Rulesets.php`.

use php2rs_compatibility_tools::value::{Key, PhpArray, Thrown, Value, php_array};

use super::names::{
    BreakRule, DayCategory, DayType, PayKind, RoundingMode, ShortDays, SurchargeBasis, TravelDays,
};
use super::rounding::{ROUNDING_UNITS, Rounding, Tier};
use super::units::invalid_argument;

/// The class of the error for rules that cannot be used for a calculation.
pub(crate) const INVALID_RULES: &str = "DrehzettelBundle\\Domain\\InvalidRules";

const HOUR: i64 = 60;
/// The shortest day of rules that do not name one.
const MIN_DAY: i64 = 480;

const REQUIRED_KEYS: [&str; 14] = [
    "name",
    "defaultBreakMinutes",
    "breakRule",
    "freeBreakMinutes",
    "workRounding",
    "surchargeRounding",
    "dailyTiers",
    "weeklyTiers",
    "weeklyGageHours",
    "dailyGageHours",
    "night",
    "categories",
    "sixthDayBp",
    "seventhDayBp",
];

/// `CategorySurcharge`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct CategorySurcharge {
    pub(crate) basis_points: i64,
    pub(crate) basis: SurchargeBasis,
}

/// The night: its first and last minute of the day, and its surcharge.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Night {
    pub(crate) from: i64,
    pub(crate) to: i64,
    pub(crate) basis_points: i64,
}

/// `Ruleset`.
#[derive(Debug, Clone)]
pub(crate) struct Ruleset {
    pub(crate) name: String,
    pub(crate) default_break: i64,
    pub(crate) break_rule: BreakRule,
    pub(crate) free_break: i64,
    pub(crate) work_rounding: Rounding,
    pub(crate) surcharge_rounding: Rounding,
    /// Sorted by their start.
    pub(crate) daily_tiers: Vec<Tier>,
    /// Sorted by their start.
    pub(crate) weekly_tiers: Vec<Tier>,
    pub(crate) weekly_gage_hours: i64,
    pub(crate) daily_gage_hours: i64,
    pub(crate) night: Night,
    pub(crate) categories: Vec<(DayCategory, CategorySurcharge)>,
    pub(crate) sixth_day: Option<i64>,
    pub(crate) seventh_day: Option<i64>,
    pub(crate) min_day: i64,
    pub(crate) travel_days: TravelDays,
    pub(crate) short_days: ShortDays,
}

/// `Rulesets::isTvFfs($name)`.
pub(crate) fn is_tv_ffs(name: &str) -> bool {
    matches!(name, "TV FFS 2024" | "TV FFS 2024 (80 %)")
}

const fn hourly(hours: i64, basis_points: i64) -> Tier {
    Tier::new(hours * HOUR, basis_points)
}

fn preset_categories() -> Vec<(DayCategory, CategorySurcharge)> {
    [
        (DayCategory::Saturday, 2500, SurchargeBasis::Hourly),
        (DayCategory::Sunday, 7500, SurchargeBasis::DayRate),
        (DayCategory::Holiday, 10_000, SurchargeBasis::DayRate),
    ]
    .map(|(category, basis_points, basis)| {
        let surcharge = CategorySurcharge {
            basis_points,
            basis,
        };
        (category, surcharge)
    })
    .to_vec()
}

impl Ruleset {
    /// `tvFfs2024()`.
    pub(crate) fn tv_ffs_2024() -> Self {
        Self {
            name: "TV FFS 2024".to_owned(),
            default_break: 45,
            break_rule: BreakRule::ExcessCountsAsWork,
            free_break: 45,
            work_rounding: Rounding::new(1, RoundingMode::Nearest),
            surcharge_rounding: Rounding::new(60, RoundingMode::Up),
            daily_tiers: vec![hourly(10, 2500), hourly(11, 5000)],
            weekly_tiers: vec![hourly(50, 2500), hourly(55, 5000)],
            weekly_gage_hours: 50,
            daily_gage_hours: 10,
            night: Night {
                from: 22 * HOUR,
                to: 6 * HOUR,
                basis_points: 2500,
            },
            categories: preset_categories(),
            sixth_day: None,
            seventh_day: None,
            min_day: MIN_DAY,
            travel_days: TravelDays::Excluded,
            short_days: ShortDays::Minimum,
        }
    }

    /// `tvFfs2024Reduced()`.
    pub(crate) fn tv_ffs_2024_reduced() -> Self {
        Self {
            name: "TV FFS 2024 (80 %)".to_owned(),
            daily_tiers: vec![hourly(8, 2500), hourly(11, 5000)],
            weekly_tiers: vec![hourly(40, 2500)],
            weekly_gage_hours: 40,
            daily_gage_hours: 8,
            ..Self::tv_ffs_2024()
        }
    }

    /// `quarterHour()`.
    pub(crate) fn quarter_hour() -> Self {
        Self {
            name: "Quarter-Hour Ruleset".to_owned(),
            break_rule: BreakRule::DeductAll,
            free_break: 0,
            work_rounding: Rounding::new(15, RoundingMode::Nearest),
            surcharge_rounding: Rounding::new(1, RoundingMode::Nearest),
            daily_tiers: vec![hourly(10, 2500), hourly(11, 5000), hourly(13, 10_000)],
            sixth_day: Some(2500),
            seventh_day: Some(5000),
            short_days: ShortDays::Worked,
            ..Self::tv_ffs_2024()
        }
    }

    /// `countsAsDay($type)`.
    pub(crate) fn counts_as_day(&self, kind: DayType) -> bool {
        kind == DayType::Workday || self.travel_days == TravelDays::Counted
    }

    /// `gageHours($kind)`.
    pub(crate) fn gage_hours(&self, kind: PayKind) -> Result<i64, Thrown> {
        let hours = match kind {
            PayKind::Weekly => self.weekly_gage_hours,
            PayKind::Daily => self.daily_gage_hours,
        };
        if hours < 1 {
            let message = "The rules name a gage for 0 hours.";
            return Err(Thrown::new(INVALID_RULES, message, 0));
        }
        Ok(hours)
    }

    /// `paidMinutes($type, $workMinutes)`.
    pub(crate) fn paid_minutes(&self, kind: DayType, work: i64) -> i64 {
        if kind != DayType::Workday || self.short_days == ShortDays::Worked {
            return work;
        }
        work.max(self.min_day)
    }

    /// `surchargeFor($category)`.
    pub(crate) fn surcharge_for(&self, category: DayCategory) -> Option<CategorySurcharge> {
        let mut all = self.categories.iter();
        all.find(|(known, _)| *known == category)
            .map(|(_, surcharge)| *surcharge)
    }

    /// Brings the levels into their order.
    pub(crate) fn sort_tiers(mut self) -> Self {
        self.daily_tiers.sort_by_key(|tier| tier.after);
        self.weekly_tiers.sort_by_key(|tier| tier.after);
        self
    }

    /// `RulesetCodec::toArray($rules)`.
    pub(crate) fn to_array(&self) -> PhpArray {
        let rounding = |rounding: Rounding| php_array!["unit" => rounding.unit, "mode" => rounding.mode.name()];
        let tiers = |tiers: &[Tier]| {
            let tiers = tiers.iter();
            let tiers =
                tiers.map(|tier| php_array!["after" => tier.after, "bp" => tier.basis_points]);
            PhpArray::list(tiers.map(Value::from))
        };
        let mut categories = PhpArray::new();
        for (category, surcharge) in &self.categories {
            let value = php_array![
                "bp" => surcharge.basis_points,
                "basis" => surcharge.basis.name(),
            ];
            categories.insert(category.name(), value.into());
        }
        let or_null = |number: Option<i64>| number.map_or(Value::Null, Value::from);
        php_array![
            "name" => self.name.as_str(),
            "defaultBreakMinutes" => self.default_break,
            "breakRule" => self.break_rule.name(),
            "freeBreakMinutes" => self.free_break,
            "workRounding" => rounding(self.work_rounding),
            "surchargeRounding" => rounding(self.surcharge_rounding),
            "dailyTiers" => tiers(&self.daily_tiers),
            "weeklyTiers" => tiers(&self.weekly_tiers),
            "weeklyGageHours" => self.weekly_gage_hours,
            "dailyGageHours" => self.daily_gage_hours,
            "night" => php_array![
                "from" => self.night.from,
                "to" => self.night.to,
                "bp" => self.night.basis_points,
            ],
            "categories" => categories,
            "sixthDayBp" => or_null(self.sixth_day),
            "seventhDayBp" => or_null(self.seventh_day),
            "minDayMinutes" => self.min_day,
            "travelDays" => self.travel_days.name(),
            "shortDays" => self.short_days.name(),
        ]
    }

    /// `RulesetCodec::fromArray($data)`.
    pub(crate) fn from_array(data: &PhpArray) -> Result<Self, Thrown> {
        for key in REQUIRED_KEYS {
            if !data.contains_key(&Key::from(key)) {
                let message = format!("Invalid ruleset data: missing '{key}'");
                return Err(invalid_argument(message));
            }
        }
        Reader(data).ruleset()
    }
}

/// An array of a stored ruleset.
struct Reader<'a>(&'a PhpArray);

/// The error for a value of another type.
fn wrong(name: &str) -> Thrown {
    invalid_argument(format!("Invalid ruleset data: wrong '{name}'"))
}

impl<'a> Reader<'a> {
    fn value(&self, name: &str) -> &'a Value {
        self.0.get(&Key::from(name)).unwrap_or(&Value::Null)
    }

    fn int(&self, name: &str) -> Result<i64, Thrown> {
        self.optional_int(name)?.ok_or_else(|| wrong(name))
    }

    fn optional_int(&self, name: &str) -> Result<Option<i64>, Thrown> {
        match self.value(name) {
            Value::Null => Ok(None),
            Value::Int(number) => Ok(Some(*number)),
            _ => Err(wrong(name)),
        }
    }

    fn text(&self, name: &str) -> Result<String, Thrown> {
        self.optional_text(name).ok_or_else(|| wrong(name))
    }

    fn optional_text(&self, name: &str) -> Option<String> {
        kimai_rs::doctrine::entity::text(self.value(name))
    }

    /// An enum case from its name.
    fn case<T>(&self, name: &str, of: fn(&str) -> Option<T>) -> Result<T, Thrown> {
        of(&self.text(name)?).ok_or_else(|| wrong(name))
    }

    fn array(&self, name: &str) -> Result<&'a PhpArray, Thrown> {
        match self.value(name) {
            Value::Array(array) => Ok(array),
            _ => Err(wrong(name)),
        }
    }

    fn rounding(&self, name: &str) -> Result<Rounding, Thrown> {
        let data = Reader(self.array(name)?);
        let unit = data.int("unit")?;
        if !ROUNDING_UNITS.contains(&unit) {
            return Err(wrong("unit"));
        }
        Ok(Rounding::new(unit, data.case("mode", RoundingMode::of)?))
    }

    fn tiers(&self, name: &str) -> Result<Vec<Tier>, Thrown> {
        let items = self.array(name)?.values();
        items
            .map(|item| {
                let Value::Array(item) = item else {
                    return Err(wrong(name));
                };
                let item = Reader(item);
                Ok(Tier::new(item.int("after")?, item.int("bp")?))
            })
            .collect()
    }

    fn categories(&self) -> Result<Vec<(DayCategory, CategorySurcharge)>, Thrown> {
        let mut categories = Vec::new();
        for (key, item) in self.array("categories")?.iter() {
            let Value::Array(item) = item else {
                return Err(wrong("categories"));
            };
            let item = Reader(item);
            let surcharge = CategorySurcharge {
                basis_points: item.int("bp")?,
                basis: item.case("basis", SurchargeBasis::of)?,
            };
            // Nothing reads the surcharge of a category that does not exist.
            if let Some(category) = DayCategory::of(&String::from_utf8_lossy(&key.bytes())) {
                categories.push((category, surcharge));
            }
        }
        Ok(categories)
    }

    fn ruleset(&self) -> Result<Ruleset, Thrown> {
        let name = self.text("name")?;
        let night = Reader(self.array("night")?);
        let short_days = self.optional_text("shortDays");
        let short_days = short_days.and_then(|days| ShortDays::of(&days));
        let travel_days = match self.optional_text("travelDays") {
            Some(days) => TravelDays::of(&days).ok_or_else(|| wrong("travelDays"))?,
            None => TravelDays::Excluded,
        };
        let rules = Ruleset {
            default_break: self.int("defaultBreakMinutes")?,
            break_rule: self.case("breakRule", BreakRule::of)?,
            free_break: self.int("freeBreakMinutes")?,
            work_rounding: self.rounding("workRounding")?,
            surcharge_rounding: self.rounding("surchargeRounding")?,
            daily_tiers: self.tiers("dailyTiers")?,
            weekly_tiers: self.tiers("weeklyTiers")?,
            weekly_gage_hours: self.int("weeklyGageHours")?,
            daily_gage_hours: self.int("dailyGageHours")?,
            night: Night {
                from: night.int("from")?,
                to: night.int("to")?,
                basis_points: night.int("bp")?,
            },
            categories: self.categories()?,
            sixth_day: self.optional_int("sixthDayBp")?,
            seventh_day: self.optional_int("seventhDayBp")?,
            min_day: self.optional_int("minDayMinutes")?.unwrap_or(MIN_DAY),
            travel_days,
            short_days: short_days.unwrap_or_else(|| {
                if is_tv_ffs(&name) {
                    ShortDays::Minimum
                } else {
                    ShortDays::Worked
                }
            }),
            name,
        };
        Ok(rules.sort_tiers())
    }
}
