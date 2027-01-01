//! `Domain/` and `Enum/`: the rules for times and pay. Nothing here reads the
//! database.

pub(crate) mod account;
pub(crate) mod azv;
pub(crate) mod compliance;
pub(crate) mod day;
pub(crate) mod fields;
pub(crate) mod mail;
pub(crate) mod names;
pub(crate) mod night;
pub(crate) mod note;
pub(crate) mod patch;
pub(crate) mod pdf_options;
pub(crate) mod period;
pub(crate) mod rounding;
pub(crate) mod rules;
pub(crate) mod rules_form;
mod staggered;
pub(crate) mod sums;
pub(crate) mod units;
pub(crate) mod week;
