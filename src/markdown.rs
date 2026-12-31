//! `src/Utils/Markdown.php`: Markdown as HTML. The original uses the library
//! Parsedown; here it is the crate `comrak`.

use comrak::{Options, markdown_to_html};

/// The options of both kinds: links without a mark, a line end is a break,
/// and HTML in the text is only text.
fn options() -> Options<'static> {
    let mut options = Options::default();
    options.extension.autolink = true;
    options.extension.strikethrough = true;
    options.extension.table = true;
    options.render.hardbreaks = true;
    options.render.escape = true;
    options
}

/// `withFullMarkdownSupport($text)`.
pub fn full(text: &str) -> String {
    html(text, &options())
}

/// `toHtml($text)`: without headings, because a `#` is often the number of a
/// task.
pub fn without_headings(text: &str) -> String {
    let mut options = options();
    options.parse.ignore_setext = true;
    html(&escape_headings(text), &options)
}

fn html(text: &str, options: &Options<'_>) -> String {
    let html = markdown_to_html(text, options);
    html.trim_end_matches('\n').to_owned()
}

/// Puts a `\` before each `#` that would begin a heading.
fn escape_headings(text: &str) -> String {
    // The mark that ends the current block of code.
    let mut fence: Option<&str> = None;
    let lines = text.split('\n').map(|line| {
        let content = line.trim_start_matches([' ', '>']);
        let mark = ["```", "~~~"]
            .into_iter()
            .find(|mark| content.starts_with(mark));
        match (fence, mark) {
            (None, Some(mark)) => fence = Some(mark),
            (Some(open), Some(mark)) if open == mark => fence = None,
            (None, None) if content.starts_with('#') => {
                let (indent, _) = line.split_at(line.len() - content.len());
                return format!("{indent}\\{content}");
            }
            _ => {}
        }
        line.to_owned()
    });
    lines.collect::<Vec<_>>().join("\n")
}
