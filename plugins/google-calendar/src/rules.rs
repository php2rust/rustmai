//! `Service/MappingRules.php` and `Service/TextMatcher.php`.
//!
//! PHP reads the lines of the rules as bytes, so a letter such as `Å` ends a
//! line there. Here it does not.

use php2rs_compatibility_tools::regex::{Pcre, preg_quote};

/// The characters that `trim()` removes.
const BLANKS: [char; 6] = [' ', '\n', '\r', '\t', '\u{b}', '\0'];
/// `\R`.
const LINE_ENDS: [char; 7] = [
    '\n', '\r', '\u{b}', '\u{c}', '\u{85}', '\u{2028}', '\u{2029}',
];

/// `trim($text)`.
pub(crate) fn trim(text: &str) -> &str {
    text.trim_matches(BLANKS)
}

/// A line `keyword => project / activity`.
pub(crate) struct Rule<'a> {
    keyword: &'a str,
    pub(crate) project: Option<&'a str>,
    pub(crate) activity: Option<&'a str>,
}

/// `parse($rules)`.
fn parse(rules: &str) -> impl Iterator<Item = Rule<'_>> {
    rules.split(LINE_ENDS).filter_map(|line| {
        let line = trim(line);
        if line.starts_with('#') {
            return None;
        }
        let (keyword, target) = line.split_once("=>")?;
        let (project, activity) = target.split_once('/').unwrap_or((target, ""));
        let name = |text| Some(trim(text)).filter(|text| !text.is_empty());
        let rule = Rule {
            keyword: name(keyword)?,
            project: name(project),
            activity: name(activity),
        };
        (rule.project.is_some() || rule.activity.is_some()).then_some(rule)
    })
}

/// `matching($rules, $title)`: the rules whose keyword is a word of the title.
pub(crate) fn matching<'a>(rules: &'a str, title: &str) -> impl Iterator<Item = Rule<'a>> {
    parse(rules).filter(move |rule| contains_word(title, rule.keyword))
}

/// `containsWord($text, $word)`.
pub(crate) fn contains_word(text: &str, word: &str) -> bool {
    if text.is_empty() || word.is_empty() {
        return false;
    }
    let mut pattern = br"/(?<![\p{L}\p{N}])".to_vec();
    pattern.extend(preg_quote(word.as_bytes(), Some(b'/')));
    pattern.extend(br"(?![\p{L}\p{N}])/iu");
    let pattern = Pcre::new(&pattern);
    pattern.is_ok_and(|pattern| pattern.is_match(text.as_bytes()).unwrap_or(false))
}
