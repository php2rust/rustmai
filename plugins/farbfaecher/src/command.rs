//! `Command/AnalyzeCommand.php`: shows the clashes, and a plan that it does not
//! store.

use std::time::Instant;

use kimai_rs::command::environment::Environment;
use kimai_rs::command::{ConsoleCommand, Definition, Result, SUCCESS, cells, option};
use php2rs_compatibility_tools::value::Value;
use php2rs_compatibility_tools::value::numeric::round;
use php2rs_compatibility_tools::value::ops::to_int;
use symfony_console::ConsoleError;
use symfony_console::command::command::Command;
use symfony_console::helper::table_cell::Cell;
use symfony_console::input::SuggestedValues;
use symfony_console::input::input::Input;
use symfony_console::input::input_option::{Shortcut, VALUE_REQUIRED};
use symfony_console::output::output::OutputInterface;
use symfony_console::style::symfony_style::SymfonyStyle;

use crate::engine::{Clash, Engine, Level};
use crate::graph::{Colors, Graph, Node};
use crate::loader;
use crate::oklab::Hex;
use crate::planner::{self, Scope};
use crate::settings::{Settings, Strategy};

const LIMIT: &str = "limit";
const PLAN: &str = "plan";
const STRATEGY: &str = "strategy";
const CLASH_COLUMNS: [&str; 6] = ["level", "type", "A", "B", "ΔE", "weeks"];

/// `kimai:farbfaecher:analyze`.
pub(crate) struct Analyze;

fn header<const N: usize>(names: [&str; N]) -> Vec<Cell> {
    names.map(|name| Cell::from(name.to_owned())).into()
}

/// The part of a list that `array_slice($list, 0, $limit)` gives.
fn first<T>(list: &[T], limit: i64) -> &[T] {
    let size = limit.unsigned_abs();
    let size = usize::try_from(size).unwrap_or(usize::MAX).min(list.len());
    let end = if limit < 0 { list.len() - size } else { size };
    &list[..end]
}

/// The table of clashes. `name` gives the text for an entity.
fn table(
    style: &mut SymfonyStyle<'_>,
    clashes: &[Clash<'_>],
    name: impl Fn(&Node) -> String,
) -> Result<()> {
    let rows = clashes.iter().map(|clash| {
        let text = |index: usize| {
            let color: Hex = clash.colors[index];
            format!("{} {color}", name(clash.entities[index]))
        };
        cells([
            clash.level().name().to_owned(),
            clash.entities[0].key.kind.name().to_owned(),
            text(0),
            text(1),
            format!("{:.1}", round(clash.distance, 1)),
            clash.weeks.to_string(),
        ])
    });
    style.table(header(CLASH_COLUMNS), rows.collect())
}

/// The numbers of the clashes of each level.
fn counts(clashes: &[Clash<'_>]) -> String {
    Level::count(clashes)
        .map(|count| count.to_string())
        .join("/")
}

fn show_plan(
    style: &mut SymfonyStyle<'_>,
    engine: &Engine<'_>,
    graph: &Graph,
    name: &str,
    strategy: Strategy,
    limit: i64,
) -> Result<()> {
    let started = Instant::now();
    // Kimai does not check the names.
    let scope = Scope::of(name).unwrap_or(Scope::Missing);
    let plan = planner::plan(engine, graph, scope, strategy);
    style.section(&format!(
        "Plan \"{name}\": {} changes, clashes ({}) {} → {} ({:.2}s)",
        plan.changes.len(),
        Level::ALL.map(Level::name).join("/"),
        counts(&plan.before),
        counts(&plan.after),
        started.elapsed().as_secs_f64(),
    ))?;
    let rows = plan.changes.iter().map(|change| {
        let (color, source) = change.old;
        cells([
            change.node.key.kind.name().to_owned(),
            graph.path(change.node),
            format!("{color} ({})", source.name()),
            change.new.to_string(),
            change.reason.name().to_owned(),
        ])
    });
    let columns = header(["type", "entity", "old", "new", "reason"]);
    style.table(columns, rows.collect())?;
    style.section("Remaining clashes")?;
    table(style, first(&plan.after, limit), |node| node.name.clone())
}

impl ConsoleCommand for Analyze {
    fn definition(&self) -> Definition {
        Definition::new(
            "kimai:farbfaecher:analyze",
            "Lists color clashes and optionally previews a recoloring (read-only)",
        )
    }

    fn configure(&self, command: &mut Command) -> Result<()> {
        let clashes = "Number of clashes to show";
        let plan = "Preview a plan: missing, clashes or all";
        let strategy = "hierarchical or distinct (default: system setting)";
        for (name, text, default) in [
            (LIMIT, clashes, Value::from("25")),
            (PLAN, plan, Value::Null),
            (STRATEGY, strategy, Value::Null),
        ] {
            let (mode, values) = (Some(VALUE_REQUIRED), SuggestedValues::default());
            command.add_option(name, Shortcut::None, mode, text, default, values)?;
        }
        Ok(())
    }

    fn execute(&self, input: &Input, output: &mut dyn OutputInterface) -> Result<i64> {
        let mut style = SymfonyStyle::new(input, output)?;
        let services = Environment::new()?.services;
        let engine = Engine::new(Settings(&services.configuration));
        let graph = loader::load(&services.database, engine.settings.days());
        let graph = graph.map_err(ConsoleError::Thrown)?;
        let clashes = engine.analyze(&graph, &Colors::new());
        style.title(&format!(
            "{} entities, {} clashes below ΔE {}",
            graph.all().len(),
            clashes.len(),
            engine.threshold,
        ))?;
        let limit = option(input, LIMIT)?.unwrap_or_default();
        let limit = to_int(&limit.into());
        table(&mut style, first(&clashes, limit), |node| graph.path(node))?;
        if let Some(scope) = option(input, PLAN)? {
            let strategy = option(input, STRATEGY)?;
            let strategy = strategy.map(|name| Strategy::of(&name).unwrap_or(Strategy::Distinct));
            let strategy = strategy.unwrap_or_else(|| engine.settings.strategy());
            show_plan(&mut style, &engine, &graph, &scope, strategy, limit)?;
        }
        Ok(SUCCESS)
    }
}
