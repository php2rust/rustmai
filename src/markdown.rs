//! `src/Utils/Markdown.php`: Markdown as HTML. The original uses the library
//! Parsedown with the changes of `src/Utils/Parsedown.php`; here it is the
//! crate `comrak` with the same changes.

use std::collections::HashSet;
use std::fmt::Write;

use comrak::html::ChildRendering;
use comrak::nodes::{AstNode, NodeValue};
use comrak::{Arena, Options, create_formatter, parse_document};

create_formatter!(Formatter<HashSet<String>>, {
    // A browser or the PDF writer would load an image from another server.
    // So an image is only a link to it.
    NodeValue::Image(ref link) => |context, node, entering| {
        if entering {
            let text = node.collect_text();
            context.write_str("<a href=\"")?;
            write_address(context, &link.url)?;
            context.write_str("\" rel=\"noopener noreferrer\" target=\"_blank\">")?;
            context.escape(if text.is_empty() { &link.url } else { &text })?;
            context.write_str("</a>")?;
            return Ok(ChildRendering::Skip);
        }
    },
    NodeValue::Link(ref link) => |context, node, entering| {
        if entering {
            context.write_str("<a href=\"")?;
            write_address(context, &link.url)?;
            if !link.title.is_empty() {
                context.write_str("\" title=\"")?;
                context.escape(&link.title)?;
            }
            // Only an address without a mark opens a new window.
            if node.collect_text() == link.url {
                context.write_str("\" target=\"_blank")?;
            }
            context.write_str("\">")?;
        } else {
            context.write_str("</a>")?;
        }
    },
    NodeValue::Heading(ref heading) => |context, node, entering| {
        if entering {
            let id = heading_id(node, &mut context.user);
            context.cr()?;
            write!(context, "<h{} id=\"{id}\">", heading.level)?;
        } else {
            writeln!(context, "</h{}>", heading.level)?;
        }
    },
    NodeValue::HtmlBlock(ref block) => |context, entering| {
        if entering {
            context.cr()?;
            context.write_str("<p>")?;
            context.escape(block.literal.trim_end())?;
            context.write_str("</p>\n")?;
        }
    },
    NodeValue::Table(..) => |context, node, entering| {
        if entering {
            context.cr()?;
            context.write_str("<table class=\"table table-striped table-vcenter\">\n")?;
        } else {
            // The first row is the head.
            if node.children().count() > 1 {
                context.cr()?;
                context.write_str("</tbody>\n")?;
            }
            context.cr()?;
            context.write_str("</table>\n")?;
        }
    },
});

/// The address of a link, if it is no script.
fn write_address<T>(context: &mut comrak::html::Context<'_, '_, T>, url: &str) -> std::fmt::Result {
    if comrak::html::dangerous_url(url) {
        return Ok(());
    }
    context.escape_href(url)
}

/// `getIDfromText($text)`: the text as it is in an address, with a number if
/// another title has the same one.
fn heading_id<'a>(node: &'a AstNode<'a>, known: &mut HashSet<String>) -> String {
    let text = node.collect_text().to_ascii_lowercase();
    let text = text
        .chars()
        .filter(|letter| letter.is_ascii_alphanumeric() || matches!(letter, '-' | ' '));
    let text: String = text
        .map(|letter| if letter == ' ' { '-' } else { letter })
        .collect();
    let mut id = text.clone();
    let mut number = 0;
    while !known.insert(id.clone()) {
        number += 1;
        id = format!("{text}-{number}");
    }
    id
}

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
    let arena = Arena::new();
    let document = parse_document(&arena, text, options);
    let mut html = String::new();
    // A `String` takes each text.
    drop(Formatter::format_document(
        document,
        options,
        &mut html,
        HashSet::new(),
    ));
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
