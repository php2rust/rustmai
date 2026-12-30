//! `src/Wizard/WizardManager.php` and `WizardStep.php`: the pages that a new
//! user sees before any other page.

use crate::user::User;

/// `WizardStep`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Step {
    /// The name in the list of the steps that a user has seen.
    pub id: &'static str,
    pub route: &'static str,
}

/// The first step.
pub const INTRO: &str = "intro";
/// The step with the language, the time zone and the skin.
pub const PROFILE: &str = "profile";

/// `getSteps($user)`, in their order. An extension adds its steps here.
pub const STEPS: [Step; 2] = [
    Step {
        id: INTRO,
        route: "wizard_intro",
    },
    Step {
        id: PROFILE,
        route: "wizard_profile",
    },
];

/// `getFirstUnseenStep($user)`; `None` when the user has seen all steps.
pub fn first_unseen(user: &User) -> Option<Step> {
    let mut steps = STEPS.into_iter();
    steps.find(|step| !user.has_seen_wizard(step.id))
}

fn position(id: &str) -> Option<usize> {
    STEPS.iter().position(|step| step.id == id)
}

/// `getPreviousStep($user, $currentStepId)`; `None` for the first step and
/// for one that does not exist.
pub fn previous(id: &str) -> Option<Step> {
    STEPS.get(position(id)?.checked_sub(1)?).copied()
}

/// `getNextStep($user, $currentStepId)`; `None` for the last step and for one
/// that does not exist.
pub fn next(id: &str) -> Option<Step> {
    STEPS.get(position(id)? + 1).copied()
}
