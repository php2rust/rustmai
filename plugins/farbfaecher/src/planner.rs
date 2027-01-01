//! `Service/ColorPlanner.php` and `Model/PlannedChange.php`: new colors for
//! many entities at one time.

use std::collections::HashMap;

use php2rs_compatibility_tools::value::{Value, ops};

use crate::engine::{Clash, Engine};
use crate::graph::{Colors, Graph, Key, Kind, Node, Source};
use crate::oklab::Hex;
use crate::ranking::compare;
use crate::settings::Strategy;
use crate::style::Candidate;

/// The second pass changes a color only for a penalty that is so much less.
const IMPROVEMENT: f64 = 0.95;
/// Entities with the same time within this limit, in hours, are equal.
const SAME_HOURS: f64 = 0.01;

/// `ColorPlanner::SCOPES`: which colors can change.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Scope {
    Clashes,
    Missing,
    All,
}

impl Scope {
    /// In the order of the form.
    pub(crate) const ALL: [Self; 3] = [Self::Clashes, Self::Missing, Self::All];

    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::Clashes => "clashes",
            Self::Missing => "missing",
            Self::All => "all",
        }
    }

    pub(crate) fn of(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|scope| scope.name() == name)
    }
}

/// Why a color changes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Reason {
    Missing,
    Clash,
    Recolor,
    /// The color of the customer or the project changes.
    Follow,
    Import,
}

impl Reason {
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::Missing => "missing",
            Self::Clash => "clash",
            Self::Recolor => "recolor",
            Self::Follow => "follow",
            Self::Import => "import",
        }
    }
}

/// `PlannedChange`.
#[derive(Debug)]
pub(crate) struct Change<'g> {
    pub(crate) node: &'g Node,
    pub(crate) old: (Hex, Source),
    pub(crate) new: Hex,
    pub(crate) reason: Reason,
}

impl<'g> Change<'g> {
    pub(crate) fn new(graph: &Graph, node: &'g Node, new: Hex, reason: Reason) -> Self {
        Self {
            node,
            old: graph.color(node, &Colors::new()),
            new,
            reason,
        }
    }
}

/// The changes, with the clashes before and after them.
pub(crate) struct Plan<'g> {
    pub(crate) changes: Vec<Change<'g>>,
    pub(crate) before: Vec<Clash<'g>>,
    pub(crate) after: Vec<Clash<'g>>,
}

/// The entities whose color can change.
type Free = HashMap<Key, Reason>;

/// Makes one plan.
struct Planner<'a, 'g> {
    engine: &'a Engine<'a>,
    graph: &'g Graph,
    scope: Scope,
    strategy: Strategy,
    free: Free,
    colors: Colors,
}

/// `plan($graph, $scope, $strategy)`.
pub(crate) fn plan<'g>(
    engine: &Engine<'_>,
    graph: &'g Graph,
    scope: Scope,
    strategy: Strategy,
) -> Plan<'g> {
    let before = engine.analyze(graph, &Colors::new());
    let mut planner = Planner {
        engine,
        graph,
        scope,
        strategy,
        free: Free::new(),
        colors: Colors::new(),
    };
    planner.release(&before);
    if strategy == Strategy::Hierarchical {
        planner.release_children();
    }
    for kind in Kind::ALL {
        planner.choose(kind);
    }
    let Planner {
        free, mut colors, ..
    } = planner;
    colors.retain(|key, color| graph.get(*key).is_some_and(|node| node.own != Some(*color)));
    let changes = colors.iter().filter_map(|(key, color)| {
        let reason = *free.get(key)?;
        Some(Change::new(graph, graph.get(*key)?, *color, reason))
    });
    Plan {
        changes: changes.collect(),
        before,
        after: engine.analyze(graph, &colors),
    }
}

impl<'g> Planner<'_, 'g> {
    fn can_change(&self, node: &Node) -> bool {
        !node.is_locked && (node.is_visible || self.engine.includes_hidden)
    }

    /// `determineFree($graph, $scope, $clashes)`.
    fn release(&mut self, clashes: &[Clash<'_>]) {
        for node in self.graph.all() {
            if !self.can_change(node) {
                continue;
            }
            if node.own.is_none() {
                self.free.insert(node.key, Reason::Missing);
            } else if self.scope == Scope::All {
                self.free.insert(node.key, Reason::Recolor);
            }
        }
        if self.scope != Scope::Clashes {
            return;
        }
        for clash in clashes {
            let [one, other] = clash.entities;
            if self.free.contains_key(&one.key) || self.free.contains_key(&other.key) {
                continue;
            }
            if let Some(node) = side_to_move(one, other) {
                self.free.insert(node.key, Reason::Clash);
            }
        }
    }

    /// `addFollowers($graph, $free, $includeHidden)`.
    fn release_children(&mut self) {
        for kind in [Kind::Customer, Kind::Project] {
            for node in self.graph.of_kind(kind, self.engine.includes_hidden) {
                if matches!(self.free.get(&node.key), None | Some(Reason::Missing)) {
                    continue;
                }
                for child in self.graph.children(node.key) {
                    if self.can_change(child) {
                        self.free.entry(child.key).or_insert(Reason::Follow);
                    }
                }
            }
        }
    }

    /// `keepColor($node, $scope, $free)`: the color that is better than
    /// others, because the entity has it now.
    fn kept(&self, node: &Node) -> Option<Hex> {
        let follows = self.free.get(&node.key) == Some(&Reason::Follow);
        node.own.filter(|_| self.scope != Scope::All && !follows)
    }

    /// `candidates($graph, $node, $overrides, $strategy, $include)`.
    fn candidates(&self, node: &Node) -> Vec<Candidate> {
        let (engine, graph) = (self.engine, self.graph);
        let mut candidates = engine.candidates(graph, node, &self.colors, self.strategy);
        if let Some(kept) = self.kept(node)
            && !candidates.iter().any(|candidate| candidate.hex == kept)
        {
            candidates.push(Candidate::new(kept));
        }
        candidates
    }

    /// Chooses the colors for one kind of entities, in two passes: the
    /// entities with the most time come first.
    fn choose(&mut self, kind: Kind) {
        let nodes = self.graph.of_kind(kind, self.engine.includes_hidden);
        let is_free = |node: &&'g Node| self.free.contains_key(&node.key);
        let (mut free, fixed): (Vec<_>, Vec<_>) = nodes.partition(is_free);
        if free.is_empty() {
            return;
        }
        free.sort_by(|one, other| {
            let names = [one, other].map(|node| Value::from(node.name.as_str()));
            compare(other.hours, one.hours).then(ops::compare(&names[0], &names[1]))
        });
        let mut ranking = self.engine.ranking(self.graph);
        for node in fixed {
            ranking.place(node, self.graph.color(node, &self.colors).0);
        }
        for node in &free {
            let ranked = ranking.rank(node, &self.candidates(node), self.kept(node));
            if let Some(best) = ranked.first() {
                self.colors.insert(node.key, best.color.hex);
                ranking.place(node, best.color.hex);
            }
        }
        for node in &free {
            let Some(mut current) = self.colors.get(&node.key).copied() else {
                continue;
            };
            let kept = self.kept(node);
            ranking.remove(node);
            let own = ranking.rank(node, &[Candidate::new(current)], kept);
            let penalty = own.first().map_or(0.0, |own| own.penalty);
            if penalty > 0.0 {
                let ranked = ranking.rank(node, &self.candidates(node), kept);
                if let Some(best) = ranked.first()
                    && best.color.hex != current
                    && best.penalty < penalty * IMPROVEMENT
                {
                    current = best.color.hex;
                    self.colors.insert(node.key, current);
                }
            }
            ranking.place(node, current);
        }
    }
}

/// `pickSideToMove($a, $b)`: the entity with less time, or else the newer one.
fn side_to_move<'g>(one: &'g Node, other: &'g Node) -> Option<&'g Node> {
    match (one.is_locked, other.is_locked) {
        (true, true) => None,
        (true, false) => Some(other),
        (false, true) => Some(one),
        (false, false) if (one.hours - other.hours).abs() > SAME_HOURS => {
            Some(if one.hours < other.hours { one } else { other })
        }
        (false, false) => Some(if one.key.id > other.key.id {
            one
        } else {
            other
        }),
    }
}
