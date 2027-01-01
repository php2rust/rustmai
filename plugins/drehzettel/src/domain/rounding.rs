//! `Domain/Rounding.php`, `Domain/Tiers.php`: rounded minutes and the minutes
//! of each overtime level.

use kimai_rs::date_time_factory::modify;
use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::value::Thrown;

use super::names::RoundingMode;
use super::units::{midnight, number};

/// The minutes of `RoundingUnit`.
pub(crate) const ROUNDING_UNITS: [i64; 4] = [1, 15, 30, 60];

/// `Rounding`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Rounding {
    /// One of [`ROUNDING_UNITS`].
    pub(crate) unit: i64,
    pub(crate) mode: RoundingMode,
}

impl Rounding {
    pub(crate) const fn new(unit: i64, mode: RoundingMode) -> Self {
        Self { unit, mode }
    }

    /// `apply($minutes)`.
    pub(crate) const fn apply(self, minutes: i64) -> i64 {
        let rest = minutes % self.unit;
        if rest == 0 {
            return minutes;
        }
        let down = minutes - rest;
        match self.mode {
            RoundingMode::Nearest if rest * 2 < self.unit => down,
            RoundingMode::Up | RoundingMode::Nearest => down + self.unit,
            RoundingMode::Down => down,
        }
    }

    /// `clock($time, $isBegin)`: the rounded time of a clock. A begin that is
    /// rounded for more work time becomes earlier.
    pub(crate) fn clock(
        self,
        time: &DateTimeImmutable,
        is_begin: bool,
    ) -> Result<DateTimeImmutable, Thrown> {
        let mode = match self.mode {
            RoundingMode::Up if is_begin => RoundingMode::Down,
            RoundingMode::Down if is_begin => RoundingMode::Up,
            mode => mode,
        };
        let minute = number(time, "G") * 60 + number(time, "i");
        let rounded = Self::new(self.unit, mode).apply(minute);
        modify(&midnight(time)?, &format!("+{rounded} minutes"))
    }
}

/// `Tier`: the surcharge after a number of minutes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Tier {
    pub(crate) after: i64,
    pub(crate) basis_points: i64,
}

impl Tier {
    pub(crate) const fn new(after: i64, basis_points: i64) -> Self {
        Self {
            after,
            basis_points,
        }
    }
}

/// `Share`: minutes with a surcharge.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Share {
    pub(crate) basis_points: i64,
    pub(crate) minutes: i64,
}

/// `Tiers::split()`: the minutes between `from` and `to` for each level.
pub(crate) fn split(tiers: &[Tier], from: i64, to: i64, rounding: Rounding) -> Vec<Share> {
    let ends = tiers
        .iter()
        .skip(1)
        .map(|tier| tier.after)
        .chain([i64::MAX]);
    tiers
        .iter()
        .zip(ends)
        .map(|(tier, end)| Share {
            basis_points: tier.basis_points,
            minutes: rounding.apply((to.min(end) - from.max(tier.after)).max(0)),
        })
        .collect()
}
