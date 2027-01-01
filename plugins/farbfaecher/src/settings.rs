//! `Configuration/FarbfaecherConfiguration.php` and
//! `EventSubscriber/SystemConfigurationSubscriber.php`.

use kimai_rs::configuration::SystemConfiguration;
use kimai_rs::system_setting::{Section, Setting};
use php2rs_compatibility_tools::value::ops::{to_float, to_int};
use php2rs_compatibility_tools::value::{PhpArray, Value};
use symfony_form::extension::core::types::{checkbox_type, choice_type, integer_type};
use symfony_validator::constraints::range::{Range, RangeOptions};
use symfony_validator::exception::Error as ValidatorError;

use crate::oklab::Hex;
use crate::style::ColorStyle;

const THRESHOLD: &str = "farbfaecher.threshold";
const DAYS: &str = "farbfaecher.window_days";
const STRATEGY: &str = "farbfaecher.strategy";
const PALETTE: &str = "farbfaecher.palette";
const PALETTE_SIZE: &str = "farbfaecher.palette_size";
const FREE_COLORS: &str = "farbfaecher.free_colors";
const AUTO_ASSIGN: &str = "farbfaecher.auto_assign";
const INCLUDE_HIDDEN: &str = "farbfaecher.include_hidden";
const COLOR_BLIND: &str = "farbfaecher.color_blind";
const UPDATE_CHECK: &str = "farbfaecher.update_check";

const PALETTE_THEME: &str = "theme";
const PALETTE_FREE: &str = "free";
const MAX_PALETTE_SIZE: i64 = 300;

/// How the plugin selects colors.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Strategy {
    /// The colors of projects and activities are near that of the customer.
    Hierarchical,
    Distinct,
}

impl Strategy {
    pub(crate) const ALL: [Self; 2] = [Self::Hierarchical, Self::Distinct];

    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::Hierarchical => "hierarchical",
            Self::Distinct => "distinct",
        }
    }

    pub(crate) fn of(name: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|strategy| strategy.name() == name)
    }
}

/// `FarbfaecherConfiguration`.
#[derive(Clone, Copy)]
pub(crate) struct Settings<'a>(pub(crate) &'a SystemConfiguration);

impl Settings<'_> {
    fn get(self, name: &str, default: impl Into<Value>) -> Value {
        let value = self.0.find(name);
        if value.is_null() {
            default.into()
        } else {
            value
        }
    }

    fn is_on(self, name: &str, default: bool) -> bool {
        self.get(name, default).is_truthy()
    }

    /// `getThreshold()`: colors with a smaller distance are a clash.
    pub(crate) fn threshold(self) -> f64 {
        to_float(&self.get(THRESHOLD, 12)).clamp(2.0, 50.0)
    }

    /// `getWindowDays()`.
    pub(crate) fn days(self) -> i64 {
        to_int(&self.get(DAYS, 90)).clamp(7, 730)
    }

    pub(crate) fn strategy(self) -> Strategy {
        let name = self.0.find(STRATEGY).to_php_string().unwrap_or_default();
        Strategy::of(&name.to_string_lossy()).unwrap_or(Strategy::Hierarchical)
    }

    /// `ColorEngine::getStyle()`.
    pub(crate) fn style(self) -> ColorStyle {
        let palette = self.0.find(PALETTE).to_php_string().unwrap_or_default();
        let style = if palette.as_bytes() == PALETTE_FREE.as_bytes() {
            ColorStyle::free()
        } else {
            let colors = self.0.theme_colors();
            ColorStyle::from_palette(colors.iter().filter_map(|(_, color)| Hex::parse(color)))
        };
        let size = to_int(&self.get(PALETTE_SIZE, 0)).clamp(0, MAX_PALETTE_SIZE);
        style.with_size(usize::try_from(size).unwrap_or_default())
    }

    /// `isFreeColors()`: the forms take each color.
    pub(crate) fn has_free_colors(self) -> bool {
        self.is_on(FREE_COLORS, true)
    }

    /// `isAutoAssign()`: a new entity gets a color.
    pub(crate) fn assigns_colors(self) -> bool {
        self.is_on(AUTO_ASSIGN, true)
    }

    pub(crate) fn includes_hidden(self) -> bool {
        self.is_on(INCLUDE_HIDDEN, false)
    }

    pub(crate) fn is_color_blind(self) -> bool {
        self.is_on(COLOR_BLIND, false)
    }

    pub(crate) fn checks_updates(self) -> bool {
        self.is_on(UPDATE_CHECK, true)
    }
}

/// `onSystemConfiguration($event)`.
pub(crate) fn section() -> Result<Section, ValidatorError> {
    let number = |name, default: i64, min: i64, max: i64| {
        let range = Range::new(RangeOptions {
            min: min.into(),
            max: max.into(),
            ..RangeOptions::default()
        })?;
        let setting = Setting::new(name, integer_type::CLASS)
            .default(default)
            .rule(range);
        Ok::<_, ValidatorError>(setting.option("help", format!("{name}.help")))
    };
    let choice = |name: &'static str, values: [&'static str; 2]| {
        let choices = values.map(|value| (format!("{name}.{value}"), Value::from(value)));
        Setting::new(name, choice_type::CLASS)
            .default(values[0])
            .option("choices", PhpArray::from_iter(choices))
            .option("help", format!("{name}.help"))
    };
    let check = |name, default: bool| Setting::new(name, checkbox_type::CLASS).default(default);
    let explained =
        |name: &'static str, default| check(name, default).option("help", format!("{name}.help"));
    let settings = vec![
        number(THRESHOLD, 12, 2, 50)?,
        number(DAYS, 90, 7, 730)?,
        choice(STRATEGY, Strategy::ALL.map(Strategy::name)),
        choice(PALETTE, [PALETTE_THEME, PALETTE_FREE]),
        number(PALETTE_SIZE, 0, 0, MAX_PALETTE_SIZE)?,
        explained(FREE_COLORS, true),
        explained(AUTO_ASSIGN, true),
        check(INCLUDE_HIDDEN, false),
        explained(COLOR_BLIND, false),
        explained(UPDATE_CHECK, true),
    ];
    Ok(Section::new("farbfaecher", settings))
}
