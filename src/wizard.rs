//! `src/Wizard/WizardManager.php` and `WizardStep.php`: the pages that a new
//! user sees before any other page.

use php2rs_compatibility_tools::value::{Object, PhpArray, Thrown, Value, php_array};

use crate::plugin::plugins;
use crate::user::entity::set_preference;
use crate::user::{User, preference_of};

/// The page after the last step.
pub const FINISH: &str = "wizard_finish";
/// The preference with the steps that the user has seen.
const SEEN: &str = "__wizards__";

/// `WizardStep`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Step {
    /// The name in the list of the steps that a user has seen.
    pub id: &'static str,
    pub route: &'static str,
    /// The step with the smallest number is the first.
    pub order: i64,
}

/// The first step.
pub const INTRO: &str = "intro";
/// The step with the language, the time zone and the skin.
pub const PROFILE: &str = "profile";

/// The steps of Kimai.
const STEPS: [Step; 2] = [
    Step {
        id: INTRO,
        route: "wizard_intro",
        order: 100,
    },
    Step {
        id: PROFILE,
        route: "wizard_profile",
        order: 200,
    },
];

/// `getSteps($user)`, in their order.
pub fn steps() -> Vec<Step> {
    let plugins = plugins().iter().flat_map(|plugin| plugin.wizard_steps());
    let mut steps: Vec<_> = STEPS.iter().chain(plugins).copied().collect();
    steps.sort_by_key(|step| step.order);
    steps
}

/// `getFirstUnseenStep($user)`; `None` when the user has seen all steps.
pub fn first_unseen(user: &User) -> Option<Step> {
    steps()
        .into_iter()
        .find(|step| !user.has_seen_wizard(step.id))
}

fn position(steps: &[Step], id: &str) -> Option<usize> {
    steps.iter().position(|step| step.id == id)
}

/// `getPreviousStep($user, $currentStepId)`; `None` for the first step and
/// for one that does not exist.
pub fn previous(id: &str) -> Option<Step> {
    let steps = steps();
    steps.get(position(&steps, id)?.checked_sub(1)?).copied()
}

/// `getNextStep($user, $currentStepId)`; `None` for the last step and for one
/// that does not exist.
pub fn next(id: &str) -> Option<Step> {
    let steps = steps();
    steps.get(position(&steps, id)? + 1).copied()
}

/// `getNavigation($user, $currentStepId)`: the routes of the buttons.
pub fn navigation(id: &str) -> PhpArray {
    php_array![
        "previous" => previous(id).map_or(Value::Null, |step| step.route.into()),
        "next" => next(id).map_or(FINISH, |step| step.route),
    ]
}

/// `setWizardAsSeen($wizard)`, for a step that the user has not seen.
///
/// # Errors
///
/// What the database reports.
pub fn see(user: &Object, id: &str) -> Result<(), Thrown> {
    let seen = preference_of(user, SEEN)?.unwrap_or_default();
    let known = seen.split(',').filter(|name| !matches!(*name, "" | "0"));
    let seen: Vec<_> = known.chain([id]).collect();
    set_preference(user, SEEN, Some(&seen.join(",")))
}
