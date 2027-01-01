//! `Import/ProjectSuggester.php`: finds the project with the most similar
//! name.
//!
//! A word that only few names have says more than one that many have.

use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;

use php2rs_compatibility_tools::value::numeric::round;
use regex::Regex;

/// `MINIMUM_SCORE`: a worse project is no suggestion.
pub(crate) const MINIMUM: f64 = 0.45;
/// `CONFIDENT_SCORE`: the page selects such a suggestion.
pub(crate) const CONFIDENT: f64 = 0.8;
/// `PROJECT_FLOOR`: the lowest similarity of the names of the projects, also if
/// the customers have the same name.
const LEAST_SIMILAR: f64 = 0.4;
const LIMIT: usize = 3;
/// `NOISE`: words that do not tell which company or project it is.
const NOISE: [&str; 20] = [
    "ab", "aps", "as", "asa", "bv", "co", "gmbh", "hb", "inc", "kb", "llc", "ltd", "limited", "oy",
    "plc", "the", "och", "and", "of", "i",
];

static SEPARATORS: LazyLock<Option<Regex>> = LazyLock::new(|| Regex::new(r"[^\p{L}\p{N}]+").ok());

/// A name as its different words.
#[derive(Clone)]
struct Name {
    text: String,
    words: Vec<String>,
}

impl Name {
    fn of(words: Vec<String>) -> Self {
        Self {
            text: words.join(" "),
            words,
        }
    }

    /// `normalise($name)`.
    fn new(name: &str) -> Self {
        let name = name.to_lowercase();
        let mut known = HashSet::new();
        let words = SEPARATORS
            .iter()
            .flat_map(|separators| separators.split(&name));
        let words = words.filter(|word| !word.is_empty() && !NOISE.contains(word));
        let words = words.filter(|word| known.insert(*word));
        Self::of(words.map(str::to_owned).collect())
    }

    /// The name without the words of another one, if it has other words.
    fn without(&self, other: &Self) -> Self {
        let words = self.words.iter().filter(|word| !other.words.contains(word));
        let words: Vec<String> = words.cloned().collect();
        if words.is_empty() {
            self.clone()
        } else {
            Self::of(words)
        }
    }
}

/// `similar_text($one, $other)`: the number of bytes that are the same.
fn similar_bytes(one: &[u8], other: &[u8]) -> usize {
    let (mut longest, mut places) = (0, (0, 0));
    for first in 0..one.len() {
        for second in 0..other.len() {
            let same = one[first..].iter().zip(&other[second..]);
            let same = same.take_while(|(a, b)| a == b).count();
            if same > longest {
                (longest, places) = (same, (first, second));
            }
        }
    }
    if longest == 0 {
        return 0;
    }
    let (first, second) = places;
    longest
        + similar_bytes(&one[..first], &other[..second])
        + similar_bytes(&one[first + longest..], &other[second + longest..])
}

/// The similarity of two texts, from 0 to 1.
#[expect(clippy::cast_precision_loss, reason = "PHP also uses a float")]
fn similar_text(one: &str, other: &str) -> f64 {
    let same = similar_bytes(one.as_bytes(), other.as_bytes());
    let percent = same as f64 * 2.0 * 100.0 / (one.len() + other.len()) as f64;
    percent / 100.0
}

/// `ProjectCandidate`: a visible project and its customer.
#[derive(Clone)]
pub(crate) struct Candidate {
    pub(crate) customer: String,
    pub(crate) id: i64,
    pub(crate) name: String,
}

struct Known {
    candidate: Candidate,
    customer: Name,
    /// The name without the words of the customer.
    own: Name,
    both: Name,
}

/// `log(1 + $value)`.
#[expect(
    clippy::imprecise_flops,
    reason = "PHP does not use `log1p()` here, and the two can differ in the last digit"
)]
fn weight(value: f64) -> f64 {
    (1.0 + value).ln()
}

/// A similar project.
pub(crate) struct Suggestion {
    pub(crate) candidate: Candidate,
    pub(crate) score: f64,
}

pub(crate) struct Suggester {
    known: Vec<Known>,
    weights: HashMap<String, f64>,
    /// The weight of a word that no project has.
    unknown: f64,
}

impl Suggester {
    #[expect(clippy::cast_precision_loss, reason = "PHP also uses a float")]
    pub(crate) fn new(candidates: Vec<Candidate>) -> Self {
        let mut frequency: HashMap<String, f64> = HashMap::new();
        let known = candidates.into_iter().map(|candidate| {
            let both = Name::new(&format!("{} {}", candidate.customer, candidate.name));
            for word in &both.words {
                *frequency.entry(word.clone()).or_default() += 1.0;
            }
            let customer = Name::new(&candidate.customer);
            Known {
                own: Name::new(&candidate.name).without(&customer),
                customer,
                both,
                candidate,
            }
        });
        let known: Vec<_> = known.collect();
        let total = known.len().max(1) as f64;
        let weights = frequency.into_iter();
        Self {
            known,
            weights: weights
                .map(|(word, count)| (word, weight(total / count)))
                .collect(),
            unknown: weight(total),
        }
    }

    fn weight<'a>(&self, words: impl Iterator<Item = &'a String>) -> f64 {
        let weights = words.map(|word| self.weights.get(word).unwrap_or(&self.unknown));
        // PHP starts with 0, and a `sum()` of nothing is -0.
        weights.fold(0.0, |sum, weight| sum + weight).max(1e-9)
    }

    /// `similarity($forecast, $kimai)`: the common words, and the spelling.
    fn similarity(&self, one: &Name, other: &Name) -> f64 {
        if one.text.is_empty() || other.text.is_empty() {
            return 0.0;
        }
        if one.text == other.text {
            return 1.0;
        }
        let common = one.words.iter().filter(|word| other.words.contains(word));
        let common = self.weight(common);
        let more = other.words.iter().filter(|word| !one.words.contains(word));
        let all = self.weight(one.words.iter().chain(more));
        let found = common / self.weight(one.words.iter());
        0.35 * (common / all) + 0.35 * found + 0.3 * similar_text(&one.text, &other.text)
    }

    /// `suggest($forecastClient, $forecastProject)`. The client is the
    /// customer, or it is an agency and the name of its project has that of the
    /// customer. The better one of the two scores counts.
    pub(crate) fn suggest(&self, client: Option<&str>, project: &str) -> Vec<Suggestion> {
        let client = Name::new(client.unwrap_or_default());
        let project = Name::new(project);
        let own = project.without(&client);
        let scored = self.known.iter().filter_map(|known| {
            let score = self.similarity(&own, &known.own);
            let direct = if score < LEAST_SIMILAR {
                0.0
            } else if client.text.is_empty() {
                score
            } else {
                0.35 * self.similarity(&client, &known.customer) + 0.65 * score
            };
            let score = direct.max(0.9 * self.similarity(&project, &known.both));
            (score >= MINIMUM).then(|| Suggestion {
                candidate: known.candidate.clone(),
                score: round(score, 3),
            })
        });
        let mut scored: Vec<_> = scored.collect();
        scored.sort_by(|one, other| {
            let by_score = other.score.partial_cmp(&one.score);
            by_score
                .unwrap_or(Ordering::Equal)
                .then_with(|| one.candidate.name.cmp(&other.candidate.name))
        });
        scored.truncate(LIMIT);
        scored
    }
}
