//! `Service/ColorMap.php` and the values of the models for the templates.

use php2rs_compatibility_tools::value::numeric::round;
use php2rs_compatibility_tools::value::{
    Key as Name, PhpArray, PhpObject, Thrown, Value, php_array,
};

use crate::backup::{Effect, Preview};
use crate::engine::{Clash, Engine, Level};
use crate::graph::{Colors, Graph, Kind, Node, Source};
use crate::oklab::{GRAY_CHROMA, to_lch};
use crate::planner::Change;
use crate::scheme::Import;

/// A count of PHP.
pub(crate) fn number(count: usize) -> Value {
    i64::try_from(count).unwrap_or(i64::MAX).into()
}

fn list(values: impl IntoIterator<Item = PhpArray>) -> Value {
    PhpArray::list(values.into_iter().map(Value::from)).into()
}

/// `ColorNode`.
fn node(node: &Node) -> PhpArray {
    php_array![
        "type" => node.key.kind.name(),
        "id" => node.key.id.map_or(Value::Null, Value::from),
        "key" => node.key.to_string(),
        "name" => node.name.as_str(),
        "parentKey" => node.parent.map_or(Value::Null, |parent| parent.to_string().into()),
        "visible" => node.is_visible,
        "locked" => node.is_locked,
    ]
}

fn level(level: Level) -> PhpArray {
    php_array![
        "value" => level.name(),
        "strength" => level.strength(),
        "color" => level.color(),
        "label" => level.label(),
    ]
}

/// `ClashLevel::cases()`.
pub(crate) fn levels() -> Value {
    list(Level::ALL.map(level))
}

/// `ClashLevel::count($clashes)`.
pub(crate) fn count(clashes: &[Clash<'_>]) -> PhpArray {
    let counts = Level::ALL.into_iter().zip(Level::count(clashes));
    PhpArray::from_iter(counts.map(|(level, count)| (level.name(), number(count))))
}

/// A part of the clashes.
pub(crate) fn clashes(clashes: &[Clash<'_>], limit: usize) -> Value {
    list(clashes.iter().take(limit).map(|clash| {
        let [one, other] = clash.entities;
        let [color, other_color] = clash.colors;
        php_array![
            "a" => node(one),
            "b" => node(other),
            "colorA" => color.to_string(),
            "colorB" => other_color.to_string(),
            "distance" => clash.distance,
            "cooccurrenceWeeks" => i64::from(clash.weeks),
            "siblings" => clash.is_between_siblings(),
            "colorBlindOnly" => clash.is_color_blind_only,
            "level" => level(clash.level()),
        ]
    }))
}

/// `ColorGraph` for the templates: the path and the source of the color of each
/// entity.
#[derive(Debug)]
struct GraphView {
    paths: PhpArray,
    sources: PhpArray,
}

impl PhpObject for GraphView {
    fn class(&self) -> &'static str {
        "KimaiPlugin\\FarbfaecherBundle\\Model\\ColorGraph"
    }

    fn properties(&self) -> PhpArray {
        PhpArray::new()
    }

    fn methods(&self) -> Vec<String> {
        vec!["path".to_owned(), "colorSource".to_owned()]
    }

    fn call_method(&self, name: &str, arguments: &[Value]) -> Option<Result<Value, Thrown>> {
        let values = match name {
            "path" => &self.paths,
            "colorSource" => &self.sources,
            _ => return None,
        };
        let key = arguments.first().and_then(Value::to_php_string);
        let value = values.get(&Name::from(key.unwrap_or_default()));
        Some(Ok(value.cloned().unwrap_or_default()))
    }
}

/// The graph for the template.
pub(crate) fn graph(graph: &Graph) -> Value {
    let none = Colors::new();
    let of_each = |value: &dyn Fn(&Node) -> Value| {
        let values = graph.all().map(|node| (node.key.to_string(), value(node)));
        PhpArray::from_iter(values)
    };
    Value::new_object(GraphView {
        paths: of_each(&|node| graph.path(node).into()),
        sources: of_each(&|node| graph.color(node, &none).1.name().into()),
    })
}

/// `points($graph)`: the place of each color on a map of hue and lightness.
pub(crate) fn points(graph: &Graph, with_hidden: bool) -> PhpArray {
    let none = Colors::new();
    let point = |node: &Node| {
        let (color, source) = graph.color(node, &none);
        let [lightness, chroma, hue] = to_lch(color.lab());
        // A gray has no hue: it is at the left edge.
        let x = if chroma < GRAY_CHROMA {
            2.0
        } else {
            round(4.0 + hue / 360.0 * 96.0, 2)
        };
        php_array![
            "hex" => color.to_string(),
            "name" => graph.path(node),
            "x" => x,
            "y" => round(5.0 + (1.0 - lightness) * 90.0, 2),
            "own" => source == Source::Own,
        ]
    };
    PhpArray::from_iter(Kind::ALL.map(|kind| {
        let points = graph.of_kind(kind, with_hidden).map(point);
        (kind.name(), list(points))
    }))
}

/// `stats($graph)`.
pub(crate) fn stats(graph: &Graph, with_hidden: bool) -> PhpArray {
    let none = Colors::new();
    PhpArray::from_iter(Kind::ALL.map(|kind| {
        let nodes: Vec<_> = graph.of_kind(kind, with_hidden).collect();
        let mut row = php_array!["total" => number(nodes.len())];
        for source in Source::ALL {
            let nodes = nodes.iter();
            let nodes = nodes.filter(|node| graph.color(node, &none).1 == source);
            row.insert(source.name(), number(nodes.count()));
        }
        let locked = nodes.iter().filter(|node| node.is_locked).count();
        row.insert("locked", number(locked));
        (kind.name(), Value::from(row))
    }))
}

/// `tree($graph)`: the customers with their projects and activities.
pub(crate) fn tree(graph: &Graph, with_hidden: bool) -> PhpArray {
    let none = Colors::new();
    let entry = |entity: &Node| {
        let (color, source) = graph.color(entity, &none);
        php_array![
            "node" => node(entity),
            "color" => color.to_string(),
            "source" => source.name(),
        ]
    };
    let sorted = |nodes: &mut dyn Iterator<Item = &'_ Node>| {
        let mut nodes: Vec<_> = nodes
            .filter(|node| with_hidden || node.is_visible)
            .cloned()
            .collect();
        // `strcasecmp()`.
        nodes.sort_by_key(|node| node.name.to_ascii_lowercase());
        nodes
    };
    let customers = sorted(&mut graph.of_kind(Kind::Customer, with_hidden));
    let customers = customers.iter().map(|customer| {
        let projects = sorted(&mut graph.children(customer.key));
        let projects = projects.iter().map(|project| {
            let activities = sorted(&mut graph.children(project.key));
            let mut project = entry(project);
            project.insert("activities", list(activities.iter().map(entry)));
            project
        });
        let mut customer = entry(customer);
        customer.insert("projects", list(projects));
        customer
    });
    let mut global = graph
        .of_kind(Kind::Activity, with_hidden)
        .filter(|activity| activity.parent.is_none());
    let global = sorted(&mut global);
    php_array!["customers" => list(customers), "global" => list(global.iter().map(entry))]
}

/// `groupChanges($changes)`: by kind, in the order of the kinds.
pub(crate) fn changes(graph: &Graph, changes: &[Change<'_>]) -> PhpArray {
    let groups = Kind::ALL.into_iter().filter_map(|kind| {
        let changes = changes.iter().filter(|change| change.node.key.kind == kind);
        let changes: Vec<_> = changes
            .map(|change| {
                let (color, source) = change.old;
                php_array![
                    "node" => node(change.node),
                    "path" => graph.path(change.node),
                    "oldColor" => color.to_string(),
                    "oldSource" => source.name(),
                    "newColor" => change.new.to_string(),
                    "reason" => change.reason.name(),
                ]
            })
            .collect();
        (!changes.is_empty()).then(|| (kind.name(), list(changes)))
    });
    PhpArray::from_iter(groups)
}

/// The `SkippedColor` of an import.
pub(crate) fn skipped(import: &Import<'_>) -> Value {
    list(
        import
            .skipped
            .iter()
            .map(|((kind, names), (color, reason))| {
                php_array![
                    "type" => kind.name(),
                    "path" => names.join(" › "),
                    "color" => color.to_string(),
                    "reason" => php_array!["value" => reason.name()],
                ]
            }),
    )
}

/// `RestorePreview`.
pub(crate) fn preview(name: &str, preview: &Preview) -> PhpArray {
    let color = |color: &Option<String>| color.as_deref().map_or(Value::Null, Value::from);
    let entries = preview.entries.iter().map(|entry| {
        let kind = entry.key.split(':').next().unwrap_or_default();
        php_array![
            "type" => kind,
            "name" => entry.name.as_str(),
            "old" => color(&entry.old),
            "new" => color(&entry.new),
            "effect" => php_array!["value" => entry.effect.name()],
        ]
    });
    let mut effects = preview.entries.iter().map(|entry| entry.effect);
    php_array![
        "backupId" => name,
        "created" => preview.created.as_str(),
        "user" => preview.user.as_str(),
        "label" => preview.label.as_str(),
        "entries" => list(entries),
        "canRestore" => effects.any(|effect| effect == Effect::Reset),
    ]
}

/// The settings that the overview shows.
pub(crate) fn configuration(engine: &Engine<'_>) -> PhpArray {
    php_array![
        "windowDays" => engine.settings.days(),
        "threshold" => engine.threshold,
        "updateCheck" => engine.settings.checks_updates(),
    ]
}
