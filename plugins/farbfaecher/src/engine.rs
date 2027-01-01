//! `Service/ColorEngine.php`, `Model/Clash.php` and `Model/ClashLevel.php`:
//! finds the colors that are too near, and suggests others.

use std::collections::HashMap;

use crate::graph::{Colors, Graph, Kind, Node};
use crate::oklab::{GRAY_CHROMA, Hex, Lab, Variants, distance, hue_distance, to_lch};
use crate::ranking::{Ranking, compare};
use crate::settings::{Settings, Strategy};
use crate::style::{Candidate, ColorStyle};

const ACTIVITY_HALF_WIDTH: f64 = 14.0;
/// The number of clashes in the answer for the field of a form.
const MAX_FIELD_CLASHES: usize = 8;
/// A suggestion that is nearer to the color that an entity has is no change.
const UNCHANGED_DISTANCE: f64 = 2.0;

/// `ClashLevel`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Level {
    Critical,
    Warning,
    Info,
}

impl Level {
    pub(crate) const ALL: [Self; 3] = [Self::Critical, Self::Warning, Self::Info];

    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::Critical => "critical",
            Self::Warning => "warning",
            Self::Info => "info",
        }
    }

    pub(crate) const fn strength(self) -> i64 {
        match self {
            Self::Critical => 3,
            Self::Warning => 2,
            Self::Info => 1,
        }
    }

    pub(crate) const fn color(self) -> &'static str {
        match self {
            Self::Critical => "red",
            Self::Warning => "orange",
            Self::Info => "yellow",
        }
    }

    pub(crate) fn label(self) -> String {
        format!("farbfaecher.level.{}", self.name())
    }

    /// `count($clashes)`, in the order of [`Self::ALL`].
    pub(crate) fn count(clashes: &[Clash<'_>]) -> [usize; 3] {
        Self::ALL.map(|level| {
            let clashes = clashes.iter();
            clashes.filter(|clash| clash.level() == level).count()
        })
    }
}

/// Two entities whose colors are too near.
#[derive(Debug)]
pub(crate) struct Clash<'g> {
    pub(crate) entities: [&'g Node; 2],
    pub(crate) colors: [Hex; 2],
    pub(crate) distance: f64,
    weight: f64,
    pub(crate) weeks: u32,
    pub(crate) is_color_blind_only: bool,
    threshold: f64,
}

impl Clash<'_> {
    pub(crate) fn severity(&self) -> f64 {
        self.weight * (1.0 - self.distance / self.threshold)
    }

    pub(crate) fn level(&self) -> Level {
        if self.distance < self.threshold * 0.4 && self.weight >= 1.0 {
            Level::Critical
        } else if self.severity() >= 0.3 {
            Level::Warning
        } else {
            Level::Info
        }
    }

    pub(crate) fn is_between_siblings(&self) -> bool {
        let [one, other] = self.entities;
        Graph::is_sibling(one, other)
    }
}

/// The colors for the field of a form.
pub(crate) struct Suggestions<'g> {
    pub(crate) colors: Vec<Hex>,
    /// The clashes of the color that the field has now. The second entity is
    /// the other one.
    pub(crate) clashes: Vec<Clash<'g>>,
}

/// `ColorEngine`.
pub(crate) struct Engine<'a> {
    pub(crate) settings: Settings<'a>,
    pub(crate) style: ColorStyle,
    pub(crate) threshold: f64,
    /// The hidden entities count too.
    pub(crate) includes_hidden: bool,
}

impl<'a> Engine<'a> {
    pub(crate) fn new(settings: Settings<'a>) -> Self {
        Self {
            settings,
            style: settings.style(),
            threshold: settings.threshold(),
            includes_hidden: settings.includes_hidden(),
        }
    }

    pub(crate) fn variants(&self, color: Hex) -> Variants {
        Variants::of(color, self.settings.is_color_blind())
    }

    /// `createContext($graph)`.
    pub(crate) fn ranking<'g>(&self, graph: &'g Graph) -> Ranking<'g> {
        Ranking::new(graph, 2.0 * self.threshold, self.settings.is_color_blind())
    }

    /// `analyze($graph, $overrides)`: the clashes, the worst first.
    pub(crate) fn analyze<'g>(&self, graph: &'g Graph, colors: &Colors) -> Vec<Clash<'g>> {
        let mut known: HashMap<Hex, Variants> = HashMap::new();
        let mut clashes = Vec::new();
        for kind in Kind::ALL {
            let nodes = graph.of_kind(kind, self.includes_hidden);
            let nodes = nodes.map(|node| {
                let color = graph.color(node, colors).0;
                let variants = known.entry(color).or_insert_with(|| self.variants(color));
                (node, color, variants.clone())
            });
            let nodes: Vec<_> = nodes.collect();
            for (index, (one, color, variants)) in nodes.iter().enumerate() {
                for (other, other_color, others) in &nodes[index + 1..] {
                    let near = variants.distance(others);
                    let weight = graph.weight(one, other);
                    if near >= self.threshold || weight <= 0.0 {
                        continue;
                    }
                    let normal = distance(variants.normal(), others.normal());
                    clashes.push(Clash {
                        entities: [one, other],
                        colors: [*color, *other_color],
                        distance: near,
                        weight,
                        weeks: graph.weeks(one.key, other.key),
                        is_color_blind_only: normal >= self.threshold,
                        threshold: self.threshold,
                    });
                }
            }
        }
        clashes.sort_by(|one, other| compare(other.severity(), one.severity()));
        clashes
    }

    /// `candidatesFor($graph, $node, $overrides, $strategy)`.
    pub(crate) fn candidates(
        &self,
        graph: &Graph,
        node: &Node,
        colors: &Colors,
        strategy: Strategy,
    ) -> Vec<Candidate> {
        if strategy != Strategy::Hierarchical {
            return self.style.all();
        }
        if node.key.kind == Kind::Customer {
            return self.style.customers();
        }
        let Some(parent) = node.parent.and_then(|parent| graph.get(parent)) else {
            return self.style.all();
        };
        let [_, chroma, hue] = to_lch(graph.lab(parent, colors));
        if chroma < GRAY_CHROMA {
            return self.style.all();
        }
        let half_width = if node.key.kind == Kind::Activity {
            let customer = parent.parent.and_then(|customer| graph.get(customer));
            customer.map_or(ACTIVITY_HALF_WIDTH, |customer| {
                let width = self.sector_half_width(graph, customer, colors);
                ACTIVITY_HALF_WIDTH.min(0.6 * width)
            })
        } else {
            self.sector_half_width(graph, parent, colors)
        };
        self.style.sector(hue - half_width, hue + half_width)
    }

    /// `sectorHalfWidth($graph, $customerKey, $overrides)`: half of the way to
    /// the hue of the nearest customer.
    fn sector_half_width(&self, graph: &Graph, customer: &Node, colors: &Colors) -> f64 {
        let hue = |node: &Node| {
            let [_, chroma, hue] = to_lch(graph.lab(node, colors));
            (chroma >= GRAY_CHROMA).then_some(hue)
        };
        let own = to_lch(graph.lab(customer, colors))[2];
        let others = graph.of_kind(Kind::Customer, self.includes_hidden);
        let others = others.filter(|other| other.key != customer.key);
        let nearest = others
            .filter_map(hue)
            .map(|hue| hue_distance(own, hue))
            .fold(360.0, f64::min);
        (nearest / 2.0).clamp(8.0, 40.0)
    }

    /// `suggest($graph, $node, $currentColor, $count)`.
    pub(crate) fn suggest<'g>(
        &self,
        graph: &'g Graph,
        node: &'g Node,
        current: Option<Hex>,
        count: usize,
    ) -> Suggestions<'g> {
        let unchanged = Colors::new();
        let others = graph.of_kind(node.key.kind, self.includes_hidden);
        let others: Vec<_> = others
            .filter(|other| other.key != node.key)
            .map(|other| (other, graph.color(other, &unchanged).0))
            .collect();
        let mut ranking = self.ranking(graph);
        for (other, color) in &others {
            ranking.place(other, *color);
        }
        let candidates = self.candidates(graph, node, &unchanged, self.settings.strategy());
        let ranked = ranking.rank(node, &candidates, None);
        let current_lab = current.map(Hex::lab);
        let mut picked: Vec<Lab> = Vec::new();
        let mut colors = Vec::new();
        for entry in ranked {
            let lab = entry.color.lab;
            let is_near = |other: &Lab, limit: f64| distance(lab, *other) < limit;
            let is_known = current_lab.is_some_and(|known| is_near(&known, UNCHANGED_DISTANCE))
                || picked
                    .iter()
                    .any(|other| is_near(other, self.threshold / 2.0));
            if is_known {
                continue;
            }
            picked.push(lab);
            colors.push(entry.color.hex);
            if colors.len() >= count {
                break;
            }
        }
        let clashes = current.map(|color| self.clashes_of(graph, node, color, &others));
        Suggestions {
            colors,
            clashes: clashes.unwrap_or_default(),
        }
    }

    /// The clashes of one color with those of the other entities.
    fn clashes_of<'g>(
        &self,
        graph: &Graph,
        node: &'g Node,
        color: Hex,
        others: &[(&'g Node, Hex)],
    ) -> Vec<Clash<'g>> {
        let own = self.variants(color);
        let clash = |(other, other_color): &(&'g Node, Hex)| {
            let distance = own.distance(&self.variants(*other_color));
            (distance < self.threshold).then(|| Clash {
                entities: [node, other],
                colors: [color, *other_color],
                distance,
                weight: graph.weight(node, other),
                weeks: graph.weeks(node.key, other.key),
                is_color_blind_only: false,
                threshold: self.threshold,
            })
        };
        let mut clashes: Vec<_> = others.iter().filter_map(clash).collect();
        clashes.sort_by(|one, other| compare(other.severity(), one.severity()));
        clashes.truncate(MAX_FIELD_CLASHES);
        clashes
    }
}
