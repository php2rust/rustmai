//! `Model/ColorGraph.php` and `Model/ColorNode.php`: the customers, projects
//! and activities with their colors, and how often two of them are in the
//! records of the same user and week.

use std::collections::HashMap;
use std::fmt::{self, Display, Formatter};

use indexmap::{IndexMap, IndexSet};

use crate::oklab::{Hex, Lab};

/// `ColorGraph::BASE_WEIGHT`.
pub(crate) const BASE_WEIGHT: f64 = 0.3;
const SIBLING_WEIGHT: f64 = 0.7;
const COOCCURRENCE_WEIGHT: f64 = 1.5;
/// A hidden entity counts less.
const HIDDEN_FACTOR: f64 = 0.1;

/// The colors that a plan gives to entities.
pub(crate) type Colors = IndexMap<Key, Hex>;

/// `ColorNode::TYPES`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum Kind {
    Customer,
    Project,
    Activity,
}

impl Kind {
    pub(crate) const ALL: [Self; 3] = [Self::Customer, Self::Project, Self::Activity];

    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::Customer => "customer",
            Self::Project => "project",
            Self::Activity => "activity",
        }
    }

    pub(crate) fn of(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.name() == name)
    }
}

/// `makeKey($type, $id)`: an entity that is not stored has no id.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct Key {
    pub(crate) kind: Kind,
    pub(crate) id: Option<i64>,
}

impl Key {
    pub(crate) const fn new(kind: Kind, id: i64) -> Self {
        let id = Some(id);
        Self { kind, id }
    }

    /// The key of a stored entity from its text.
    pub(crate) fn parse(text: &str) -> Option<Self> {
        let (kind, id) = text.split_once(':')?;
        if id.is_empty() || !id.bytes().all(|digit| digit.is_ascii_digit()) {
            return None;
        }
        Some(Self::new(Kind::of(kind)?, id.parse().ok()?))
    }
}

impl Display for Key {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        let kind = self.kind.name();
        match self.id {
            Some(id) => write!(formatter, "{kind}:{id}"),
            None => write!(formatter, "{kind}:new"),
        }
    }
}

/// Where the color of an entity comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Source {
    Own,
    Inherited,
    Generated,
}

impl Source {
    pub(crate) const ALL: [Self; 3] = [Self::Own, Self::Inherited, Self::Generated];

    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::Own => "own",
            Self::Inherited => "inherited",
            Self::Generated => "generated",
        }
    }
}

/// `ColorNode`.
#[derive(Debug, Clone)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "a hidden entity can be locked, and the original has both"
)]
pub(crate) struct Node {
    pub(crate) key: Key,
    pub(crate) name: String,
    pub(crate) own: Option<Hex>,
    /// The color that Kimai shows if no entity has an own color.
    pub(crate) generated: Hex,
    pub(crate) parent: Option<Key>,
    pub(crate) is_visible: bool,
    pub(crate) is_locked: bool,
    /// The recorded time.
    pub(crate) hours: f64,
}

impl Node {
    /// An entity that is not stored.
    pub(crate) const fn new(kind: Kind, name: String, parent: Option<Key>) -> Self {
        Self {
            key: Key { kind, id: None },
            name,
            own: None,
            generated: Hex::NONE,
            parent,
            is_visible: true,
            is_locked: false,
            hours: 0.0,
        }
    }

    fn is_sibling(&self, other: &Self) -> bool {
        self.key.kind == other.key.kind && self.parent == other.parent
    }
}

/// `discount($aVisible, $bVisible)`.
pub(crate) const fn discount([one, other]: [bool; 2]) -> f64 {
    if one && other { 1.0 } else { HIDDEN_FACTOR }
}

/// `baseWeight($a, $b)`.
pub(crate) fn base_weight(one: &Node, other: &Node) -> f64 {
    if one.key.kind != other.key.kind || one.key == other.key {
        return 0.0;
    }
    BASE_WEIGHT * discount([one.is_visible, other.is_visible])
}

/// `ColorGraph`.
#[derive(Debug, Default)]
pub(crate) struct Graph {
    nodes: IndexMap<Key, Node>,
    children: HashMap<Key, Vec<Key>>,
    /// The number of weeks with both entities, for each of the two.
    weeks: HashMap<(Key, Key), u32>,
    partners: HashMap<Key, IndexSet<Key>>,
}

impl Graph {
    pub(crate) fn add(&mut self, node: Node) {
        if let Some(parent) = node.parent {
            self.children.entry(parent).or_default().push(node.key);
        }
        self.nodes.insert(node.key, node);
    }

    pub(crate) fn get(&self, key: Key) -> Option<&Node> {
        self.nodes.get(&key)
    }

    pub(crate) fn all(&self) -> impl ExactSizeIterator<Item = &Node> + Clone {
        self.nodes.values()
    }

    /// `byType($type, $includeHidden)`.
    pub(crate) fn of_kind(&self, kind: Kind, with_hidden: bool) -> impl Iterator<Item = &Node> {
        self.all()
            .filter(move |node| node.key.kind == kind && (with_hidden || node.is_visible))
    }

    /// `children($parentKey)`.
    pub(crate) fn children(&self, parent: Key) -> impl Iterator<Item = &Node> {
        let children = self.children.get(&parent).into_iter().flatten();
        children.filter_map(|key| self.get(*key))
    }

    /// `siblings($node)`: an activity without a project is a sibling of the
    /// others of that kind.
    pub(crate) fn siblings(&self, node: &Node) -> Vec<&Node> {
        let mut siblings: Vec<_> = match node.parent {
            Some(parent) => self.children(parent).collect(),
            None => self
                .of_kind(node.key.kind, true)
                .filter(|other| other.parent.is_none())
                .collect(),
        };
        siblings.retain(|other| other.key != node.key);
        siblings
    }

    /// `partners($key)`.
    pub(crate) fn partners(&self, key: Key) -> impl Iterator<Item = Key> {
        self.partners.get(&key).into_iter().flatten().copied()
    }

    /// `addCooccurrence($a, $b)`: one more week.
    pub(crate) fn add_week(&mut self, one: Key, other: Key) {
        for (one, other) in [(one, other), (other, one)] {
            *self.weeks.entry((one, other)).or_default() += 1;
            self.partners.entry(one).or_default().insert(other);
        }
    }

    /// `getCooccurrence($a, $b)`.
    pub(crate) fn weeks(&self, one: Key, other: Key) -> u32 {
        self.weeks.get(&(one, other)).copied().unwrap_or_default()
    }

    /// `weight($a, $b)`: how important it is that the colors are different.
    pub(crate) fn weight(&self, one: &Node, other: &Node) -> f64 {
        if one.key.kind != other.key.kind || one.key == other.key {
            return 0.0;
        }
        let mut weight = BASE_WEIGHT;
        if one.is_sibling(other) {
            weight += SIBLING_WEIGHT;
        }
        let weeks = self.weeks(one.key, other.key);
        if weeks > 0 {
            weight += COOCCURRENCE_WEIGHT * f64::from(1 + weeks).log2();
        }
        weight * discount([one.is_visible, other.is_visible])
    }

    /// The parents of an entity, from the nearest.
    fn parents(&self, node: &Node) -> impl Iterator<Item = &Node> {
        let first = node.parent.and_then(|parent| self.get(parent));
        std::iter::successors(first, |node| self.get(node.parent?))
    }

    /// `effectiveColor($key, $overrides)` and `colorSource($key, $overrides)`.
    pub(crate) fn color(&self, node: &Node, colors: &Colors) -> (Hex, Source) {
        let own = |node: &Node| colors.get(&node.key).copied().or(node.own);
        if let Some(color) = own(node) {
            return (color, Source::Own);
        }
        let inherited = self.parents(node).find_map(own);
        inherited.map_or((node.generated, Source::Generated), |color| {
            (color, Source::Inherited)
        })
    }

    /// `effectiveLab($key, $overrides)`.
    pub(crate) fn lab(&self, node: &Node, colors: &Colors) -> Lab {
        self.color(node, colors).0.lab()
    }

    /// The names of the parents and of the entity.
    pub(crate) fn names<'a>(&'a self, node: &'a Node) -> Vec<&'a str> {
        let mut names: Vec<_> = self.parents(node).map(|node| node.name.as_str()).collect();
        names.reverse();
        names.push(&node.name);
        names
    }

    /// `path($key)`.
    pub(crate) fn path(&self, node: &Node) -> String {
        self.names(node).join(" › ")
    }

    /// `ColorNode::isSibling()` for two entities of the graph.
    pub(crate) fn is_sibling(one: &Node, other: &Node) -> bool {
        one.is_sibling(other)
    }
}
