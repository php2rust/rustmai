//! `Service/ColorScheme.php`, `Model/SkippedColor.php` and
//! `Service/SchemeException.php`: carries the colors to another installation
//! in a YAML file. The names of the entities are the same there, not the ids.

use std::collections::HashMap;

use indexmap::IndexMap;
use php2rs_compatibility_tools::value::{Key as Name, PhpArray, PhpString, Value, ops, php_array};
use symfony_yaml::Flags;

use crate::graph::{Graph, Kind, Node};
use crate::oklab::Hex;
use crate::planner::{Change, Reason};

const FORMAT: i64 = 1;
const MAX_BYTES: usize = 512 * 1024;
const BLOCK_DEPTH: i64 = 3;
const INDENT: i64 = 2;
/// So many spaces at the start of a line are too deep for a file of this
/// plugin.
const DEEP: &str = "         ";

/// Why a color of the file is not used.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Skip {
    /// No entity has this name.
    Missing,
    /// More than one entity has this name.
    Ambiguous,
    /// The file has the name more than one time.
    Duplicate,
    Locked,
    /// Kimai uses this color for an entity without a color.
    NoColor,
}

impl Skip {
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::Missing => "missing",
            Self::Ambiguous => "ambiguous",
            Self::Duplicate => "duplicate",
            Self::Locked => "locked",
            Self::NoColor => "no_color",
        }
    }
}

/// The kind and the names of an entity and its parents.
type Identity = (Kind, Vec<String>);

/// What the file changes, and what it cannot change.
pub(crate) struct Import<'g> {
    pub(crate) changes: Vec<Change<'g>>,
    pub(crate) skipped: IndexMap<Identity, (Hex, Skip)>,
}

/// The file is not valid: a key of a text, and the number of the entry.
#[derive(Debug)]
pub(crate) struct Invalid {
    pub(crate) message: &'static str,
    pub(crate) entry: Option<usize>,
}

impl Invalid {
    const fn file(message: &'static str) -> Self {
        let entry = None;
        Self { message, entry }
    }
}

const STRUCTURE: Invalid = Invalid::file("farbfaecher.import.error.structure");
const YAML: Invalid = Invalid::file("farbfaecher.import.error.yaml");

/// `namePath($graph, $node)`.
fn names(graph: &Graph, node: &Node) -> Vec<String> {
    graph.names(node).into_iter().map(str::to_owned).collect()
}

/// `export($graph)`: the own colors, by the names.
pub(crate) fn export(graph: &Graph) -> Result<PhpString, symfony_yaml::DumpError> {
    let mut colors = Vec::new();
    for kind in Kind::ALL {
        let entries = graph.of_kind(kind, true).filter_map(|node| {
            let names = names(graph, node).into_iter().map(Value::from);
            Some((Value::Array(PhpArray::list(names)), node.own?))
        });
        let mut entries: Vec<_> = entries.collect();
        entries.sort_by(|(one, _), (other, _)| ops::compare(one, other));
        colors.extend(entries.into_iter().map(|(path, color)| {
            let color = color.to_string();
            Value::from(php_array!["type" => kind.name(), "path" => path, "color" => color])
        }));
    }
    let scheme = php_array!["format" => FORMAT, "colors" => PhpArray::list(colors)];
    symfony_yaml::dump(&scheme.into(), BLOCK_DEPTH, INDENT, Flags::default())
}

/// `read($yaml, $graph)`.
pub(crate) fn read<'g>(yaml: &[u8], graph: &'g Graph) -> Result<Import<'g>, Invalid> {
    let entries = parse(yaml)?;
    let mut in_file: HashMap<&Identity, usize> = HashMap::new();
    for (identity, _) in &entries {
        *in_file.entry(identity).or_default() += 1;
    }
    let mut here: HashMap<Identity, Vec<&Node>> = HashMap::new();
    for node in graph.all() {
        let identity = (node.key.kind, names(graph, node));
        here.entry(identity).or_default().push(node);
    }
    let mut import = Import {
        changes: Vec::new(),
        skipped: IndexMap::new(),
    };
    for (identity, color) in &entries {
        let nodes = here.get(identity).map_or_default(Vec::as_slice);
        let is_duplicate = in_file.get(identity).is_some_and(|count| *count > 1);
        match target(nodes, is_duplicate, *color) {
            Err(reason) => {
                import.skipped.insert(identity.clone(), (*color, reason));
            }
            Ok(node) if node.own == Some(*color) => {}
            Ok(node) => {
                let change = Change::new(graph, node, *color, Reason::Import);
                import.changes.push(change);
            }
        }
    }
    Ok(import)
}

/// `reasonToSkip($nodes, $timesInFile, $color)`.
fn target<'g>(nodes: &[&'g Node], is_duplicate: bool, color: Hex) -> Result<&'g Node, Skip> {
    let [first, others @ ..] = nodes else {
        return Err(Skip::Missing);
    };
    if is_duplicate {
        Err(Skip::Duplicate)
    } else if !others.is_empty() {
        Err(Skip::Ambiguous)
    } else if color == Hex::NONE {
        Err(Skip::NoColor)
    } else if first.is_locked && first.own != Some(color) {
        Err(Skip::Locked)
    } else {
        Ok(first)
    }
}

/// `DEEP_NESTING`: a line with deep lists, anchors, aliases or tags, which a
/// file of this plugin does not have.
fn is_deep(line: &[u8]) -> bool {
    let is_blank = |byte: &u8| matches!(byte, b' ' | b'\t');
    if let Some(rest) = line.strip_prefix(b"---")
        && rest.iter().all(is_blank)
    {
        return false;
    }
    let skip_blanks = |line: &[u8]| {
        let blanks = line.iter().take_while(|byte| is_blank(byte)).count();
        (blanks, line.get(blanks).copied())
    };
    let (blanks, first) = skip_blanks(line);
    let is_nested = match first {
        Some(b'-') => {
            let rest = &line[blanks + 1..];
            matches!(
                skip_blanks(rest),
                (1.., Some(b'-' | b'&' | b'*' | b'!' | b'?'))
            )
        }
        Some(b'&' | b'!' | b'?') => true,
        _ => false,
    };
    is_nested || line.starts_with(DEEP.as_bytes())
}

/// `parse($yaml)`.
fn parse(yaml: &[u8]) -> Result<Vec<(Identity, Hex)>, Invalid> {
    if yaml.len() > MAX_BYTES {
        return Err(Invalid::file("farbfaecher.import.error.size"));
    }
    let yaml = yaml.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(yaml);
    // `\r\n` and `\r` become `\n`.
    let mut lines = Vec::with_capacity(yaml.len());
    for (index, byte) in yaml.iter().enumerate() {
        match byte {
            b'\n' if index > 0 && yaml[index - 1] == b'\r' => {}
            b'\r' => lines.push(b'\n'),
            _ => lines.push(*byte),
        }
    }
    if lines.split(|byte| *byte == b'\n').any(is_deep) {
        return Err(YAML);
    }
    let data = symfony_yaml::parse(&lines, Flags::default()).map_err(|_| YAML)?;
    let data = data.as_array().ok_or(STRUCTURE)?;
    match data.get(&Name::from("format")).ok_or(STRUCTURE)? {
        Value::Int(FORMAT) => {}
        _ => return Err(Invalid::file("farbfaecher.import.error.format")),
    }
    let colors = data.get(&Name::from("colors")).and_then(Value::as_array);
    let colors = colors.filter(|colors| colors.is_list()).ok_or(STRUCTURE)?;
    let entries = colors.values().enumerate();
    entries
        .map(|(index, entry)| {
            read_entry(entry).map_err(|message| Invalid {
                message,
                entry: Some(index + 1),
            })
        })
        .collect()
}

/// `entry($entry, $index)`.
fn read_entry(entry: &Value) -> Result<(Identity, Hex), &'static str> {
    const PATH: &str = "farbfaecher.import.error.path";
    let get = |name: &str| entry.as_array()?.get(&Name::from(name));
    let text = |value: &Value| match value {
        Value::String(text) => str::from_utf8(text.as_bytes()).ok().map(str::to_owned),
        _ => None,
    };
    let kind = get("type").and_then(text);
    let kind = kind.and_then(|kind| Kind::of(&kind));
    let kind = kind.ok_or("farbfaecher.import.error.type")?;
    let lengths: &[usize] = match kind {
        Kind::Customer => &[1],
        Kind::Project => &[2],
        Kind::Activity => &[1, 3],
    };
    let path = get("path").and_then(Value::as_array).ok_or(PATH)?;
    if !path.is_list() || !lengths.contains(&path.len()) {
        return Err(PATH);
    }
    let names = path.values().map(text);
    let names = names.map(|name| name.filter(|name| !name.is_empty()));
    let names = names.collect::<Option<Vec<_>>>().ok_or(PATH)?;
    let color = get("color").and_then(text);
    let color = color.and_then(|color| Hex::parse(&color));
    let color = color.ok_or("farbfaecher.import.error.color")?;
    Ok(((kind, names), color))
}
