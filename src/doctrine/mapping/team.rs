//! `src/Entity/Team.php` and `src/Entity/TeamMember.php`.

use super::property::{self, Property, class_attributes, join_column, unique};
use super::{ACTIVITY, CUSTOMER, PROJECT, TEAM, TEAM_MEMBER, USER};

/// Declares `Team` and `TeamMember`.
pub fn declare() {
    property::declare(
        TEAM,
        class_attributes(TEAM, "kimai2_teams").class(unique(&["name"])),
        vec![
            Property::id(),
            Property::text("name", "name", 100, false),
            Property::owned_by("members", TEAM_MEMBER, "team"),
            Property::many_to_many_inverse("customers", CUSTOMER, "teams"),
            Property::many_to_many_inverse("projects", PROJECT, "teams"),
            Property::many_to_many_inverse("activities", ACTIVITY, "teams"),
            Property::color(),
        ],
    );
    property::declare(
        TEAM_MEMBER,
        class_attributes(TEAM_MEMBER, "kimai2_users_teams").class(unique(&["user_id", "team_id"])),
        vec![
            Property::id(),
            Property::many_to_one(
                "user",
                USER,
                Some("memberships"),
                join_column(false, "CASCADE"),
            ),
            Property::many_to_one("team", TEAM, Some("members"), join_column(false, "CASCADE")),
            Property::flag("teamlead", "teamlead", false),
        ],
    );
}
