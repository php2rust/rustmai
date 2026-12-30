//! `src/Widget/Type/UserTeams.php` and `UserTeamProjects.php`.

use php2rs_compatibility_tools::value::ops::{to_float, to_int};
use php2rs_compatibility_tools::value::{PhpArray, Thrown, Value};

use super::{Context, Widget};
use crate::budget::{Budget, Owner, Statistic};
use crate::doctrine::entity::{id, items, read};
use crate::doctrine::getters::is_monthly_budget;
use crate::project::is_visible_at;
use crate::repository::team;

/// `UserTeams`: the teams of the user.
pub(super) struct Teams;

impl Widget for Teams {
    fn id(&self) -> &'static str {
        "UserTeams"
    }

    fn title(&self) -> &'static str {
        "my_teams"
    }

    fn height(&self) -> i64 {
        5
    }

    fn permissions(&self) -> &'static [&'static str] {
        &["view_team_member", "view_team"]
    }

    fn template(&self) -> &'static str {
        "widget/widget-userteams.html.twig"
    }

    fn options(&self, _: &Context<'_>, options: &PhpArray) -> Result<PhpArray, Thrown> {
        Ok(options.clone())
    }

    fn data(&self, context: &Context<'_>, _: &PhpArray) -> Result<Value, Thrown> {
        let manager = context.manager()?;
        let teams = team::with_ids(&manager, &context.viewer.team_ids())?;
        Ok(PhpArray::list(teams.into_iter().map(Value::Object)).into())
    }
}

/// `UserTeamProjects`: the budgets of the projects of these teams.
pub(super) struct Projects;

impl Widget for Projects {
    fn id(&self) -> &'static str {
        "UserTeamProjects"
    }

    fn title(&self) -> &'static str {
        "my_team_projects"
    }

    fn height(&self) -> i64 {
        5
    }

    fn permissions(&self) -> &'static [&'static str] {
        &[
            "budget_team_project",
            "budget_teamlead_project",
            "budget_project",
            "time_team_project",
            "time_teamlead_project",
            "time_project",
        ]
    }

    fn template(&self) -> &'static str {
        "widget/widget-userteamprojects.html.twig"
    }

    fn options(&self, _: &Context<'_>, options: &PhpArray) -> Result<PhpArray, Thrown> {
        Ok(options.clone())
    }

    fn data(&self, context: &Context<'_>, _: &PhpArray) -> Result<Value, Thrown> {
        let manager = context.manager()?;
        let now = context.dates.date("now")?;
        let mut budgets = PhpArray::new();
        for team in team::with_ids(&manager, &context.viewer.team_ids())? {
            for project in items(&team, "projects")? {
                let amount = to_float(&read(&project, "budget")?);
                let time = to_int(&read(&project, "timeBudget")?);
                if amount <= 0.0 && time <= 0 || !is_visible_at(&project, &now)? {
                    continue;
                }
                let id = id(&project)?;
                let month = is_monthly_budget(&project)?.then_some(&now);
                let used = Statistic::load(context.database, Owner::Project, id, month)?;
                let budget = Budget {
                    entity: project,
                    period: Some(used),
                    total: Some(used),
                };
                budgets.insert(id, budget.value()?);
            }
        }
        Ok(budgets.into())
    }
}
