//! `Constants.php`, `Model/RemoteWorkType.php` with its two types and
//! `RemoteWorkTypeFactory.php`.

use kimai_rs::twig::object::view_object;
use php2rs_compatibility_tools::value::Value;

pub(crate) const HOME_OFFICE: &str = "homeoffice";
pub(crate) const BUSINESS_TRIP: &str = "business_trip";

/// `RemoteWorkType`.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Kind {
    /// The name, which is also the title.
    pub(crate) name: &'static str,
    intro: &'static str,
    button: &'static str,
    icon: &'static str,
    color: &'static str,
}

/// `all()`.
pub(crate) const KINDS: [Kind; 2] = [
    Kind {
        name: HOME_OFFICE,
        intro: "homeoffice.intro",
        button: "homeoffice.button",
        icon: "fas fa-home",
        color: "#228be6",
    },
    Kind {
        name: BUSINESS_TRIP,
        intro: "business_trip.intro",
        button: "business_trip.button",
        icon: "fas fa-car",
        color: "#f76707",
    },
];

impl Kind {
    /// `create($name)`.
    pub(crate) fn named(name: &str) -> Option<Self> {
        KINDS.into_iter().find(|kind| kind.name == name)
    }

    /// The type for a template.
    pub(crate) fn value(self) -> Value {
        view_object(
            "KimaiPlugin\\RemoteWorkBundle\\Model\\RemoteWorkType",
            [
                ("type", self.name.into()),
                ("title", self.name.into()),
                ("intro", self.intro.into()),
                ("button", self.button.into()),
                ("icon", self.icon.into()),
                ("color", self.color.into()),
            ],
        )
    }
}
