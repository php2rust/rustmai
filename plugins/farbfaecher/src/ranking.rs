//! `Color/RankingContext.php`: which color is the best for an entity, next to
//! the colors that the others have.

use std::cmp::Ordering;
use std::collections::HashMap;

use indexmap::{IndexMap, IndexSet};

use crate::graph::{BASE_WEIGHT, Graph, Key, Node, base_weight, discount};
use crate::oklab::{Hex, Variants};
use crate::style::Candidate;

const CLASH_FACTOR: f64 = 10.0;
/// Colors that are so near are the same for a person.
const SAME_DISTANCE: f64 = 3.0;
const SAME_PENALTY: f64 = 1.0e6;
/// What is left of the penalty of the color that an entity has now.
const KEEP_FACTOR: f64 = 0.8;

/// A color with its penalty. Less is better.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Ranked {
    pub(crate) color: Candidate,
    pub(crate) penalty: f64,
}

/// The order of two numbers as in PHP, where `-0.0` is `0.0`.
pub(crate) fn compare(one: f64, other: f64) -> Ordering {
    one.partial_cmp(&other).unwrap_or(Ordering::Equal)
}

struct Placed<'g> {
    node: &'g Node,
    variants: Variants,
}

/// How near a color is to all placed ones.
struct Field {
    variants: Variants,
    visible: f64,
    hidden: f64,
}

/// `RankingContext`.
pub(crate) struct Ranking<'g> {
    graph: &'g Graph,
    /// A color that is farther away does not matter.
    limit: f64,
    is_color_blind: bool,
    placed: IndexMap<Key, Placed<'g>>,
    fields: HashMap<Hex, Field>,
}

impl<'g> Ranking<'g> {
    pub(crate) fn new(graph: &'g Graph, limit: f64, is_color_blind: bool) -> Self {
        Self {
            graph,
            limit,
            is_color_blind,
            placed: IndexMap::new(),
            fields: HashMap::new(),
        }
    }

    /// `place($node, $hex)`.
    pub(crate) fn place(&mut self, node: &'g Node, color: Hex) {
        self.remove(node);
        let variants = Variants::of(color, self.is_color_blind);
        self.update(&variants, node.is_visible, 1.0);
        self.placed.insert(node.key, Placed { node, variants });
    }

    /// `remove($node)`.
    pub(crate) fn remove(&mut self, node: &Node) {
        if let Some(placed) = self.placed.shift_remove(&node.key) {
            self.update(&placed.variants, node.is_visible, -1.0);
        }
    }

    /// `rank($node, $candidates, $keepColor)`: the best color comes first.
    pub(crate) fn rank(
        &mut self,
        node: &Node,
        colors: &[Candidate],
        keep: Option<Hex>,
    ) -> Vec<Ranked> {
        for color in colors {
            self.prepare(color.hex);
        }
        let neighbors = self.neighbors(node);
        let [to_visible, to_hidden] = [true, false].map(|other| discount([node.is_visible, other]));
        let rank = |color: &Candidate| {
            let field = self.fields.get(&color.hex)?;
            let base = to_visible * field.visible + to_hidden * field.hidden;
            let mut penalty = BASE_WEIGHT * base;
            for (weight, variants) in &neighbors {
                penalty += weight * falloff(self.limit, &field.variants, variants);
            }
            if keep == Some(color.hex) {
                penalty *= KEEP_FACTOR;
            }
            let color = *color;
            Some(Ranked { color, penalty })
        };
        let mut ranked: Vec<_> = colors.iter().filter_map(rank).collect();
        ranked.sort_by(|one, other| compare(one.penalty, other.penalty));
        ranked
    }

    /// `specificNeighbors($node)`: the entities whose color matters more than
    /// that of all others, and how much more.
    fn neighbors(&self, node: &Node) -> Vec<(f64, &Variants)> {
        let siblings = self.graph.siblings(node).into_iter();
        let mut keys: IndexSet<Key> = siblings.map(|sibling| sibling.key).collect();
        if node.key.id.is_some() {
            keys.extend(self.graph.partners(node.key));
        }
        let neighbor = |key: &Key| {
            let placed = self.placed.get(key)?;
            let weight = self.graph.weight(node, placed.node) - base_weight(node, placed.node);
            (weight > 0.0).then_some((weight, &placed.variants))
        };
        keys.iter().filter_map(neighbor).collect()
    }

    /// `initField($hex)`.
    fn prepare(&mut self, color: Hex) {
        if self.fields.contains_key(&color) {
            return;
        }
        let variants = Variants::of(color, self.is_color_blind);
        let (mut visible, mut hidden) = (0.0, 0.0);
        for placed in self.placed.values() {
            let sum = if placed.node.is_visible {
                &mut visible
            } else {
                &mut hidden
            };
            *sum += falloff(self.limit, &variants, &placed.variants);
        }
        let field = Field {
            variants,
            visible,
            hidden,
        };
        self.fields.insert(color, field);
    }

    /// `updateFields($variants, $visible, $sign)`.
    fn update(&mut self, variants: &Variants, is_visible: bool, sign: f64) {
        for field in self.fields.values_mut() {
            let change = sign * falloff(self.limit, &field.variants, variants);
            if is_visible {
                field.visible += change;
            } else {
                field.hidden += change;
            }
        }
    }
}

/// `falloff($a, $b)`: how bad it is that two colors are so near.
fn falloff(limit: f64, one: &Variants, other: &Variants) -> f64 {
    let distance = one.distance(other);
    if distance >= limit {
        return 0.0;
    }
    let threshold = limit / 2.0;
    let clash = if distance < threshold {
        CLASH_FACTOR * (threshold - distance).powf(2.0)
    } else {
        0.0
    };
    let same = if distance < SAME_DISTANCE {
        SAME_PENALTY
    } else {
        0.0
    };
    (limit - distance).powf(2.0) + clash + same
}
