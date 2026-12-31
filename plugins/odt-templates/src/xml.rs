//! The parts of `DOMDocument` that a text document needs: a tree with elements
//! and texts.
//!
//! The names of the elements have the usual prefixes, as each office program
//! writes them: `text:p`, and not another prefix for the same namespace.

use php2rs_compatibility_tools::value::Thrown;
use quick_xml::escape::resolve_predefined_entity;
use quick_xml::events::{BytesEnd, BytesStart, BytesText, Event};
use quick_xml::{Reader, Writer};

/// The largest number of elements around a text, as in libxml.
const MAX_DEPTH: usize = 256;

#[derive(Debug, Clone)]
pub(crate) enum Node {
    Element(Element),
    /// A text without references such as `&amp;`.
    Text(String),
    /// A comment, a declaration, or an instruction for a program.
    Other(Event<'static>),
}

impl Node {
    /// An element without attributes and without a content.
    pub(crate) fn empty(name: &'static str) -> Self {
        Self::Element(Element {
            start: BytesStart::new(name),
            children: Vec::new(),
        })
    }
}

#[derive(Debug, Clone)]
pub(crate) struct Element {
    start: BytesStart<'static>,
    pub(crate) children: Vec<Node>,
}

/// An error of the file as an exception.
pub(crate) fn invalid(error: &dyn ToString) -> Thrown {
    let message = format!("The ODT template is invalid: {}", error.to_string());
    Thrown::new("RuntimeException", message, 0)
}

impl Element {
    /// If the element has this name, with its prefix.
    pub(crate) fn is(&self, name: &str) -> bool {
        self.start.name().as_ref() == name
    }

    /// If it is a paragraph or a heading.
    pub(crate) fn is_paragraph(&self) -> bool {
        self.is("text:p") || self.is("text:h")
    }

    fn add_text(&mut self, more: &str) {
        if let Some(Node::Text(text)) = self.children.last_mut() {
            text.push_str(more);
        } else {
            self.children.push(Node::Text(more.to_owned()));
        }
    }

    /// `loadXML($xml)`: an element without a name around the document.
    pub(crate) fn read(xml: &str) -> Result<Self, Thrown> {
        let new = |start| Self {
            start,
            children: Vec::new(),
        };
        let mut reader = Reader::from_str(xml);
        let mut current = new(BytesStart::new(""));
        let mut parents = Vec::new();
        loop {
            match reader.read_event().map_err(|error| invalid(&error))? {
                Event::Eof if parents.is_empty() => return Ok(current),
                Event::Eof => return Err(invalid(&"an element has no end")),
                Event::Start(start) => {
                    if parents.len() == MAX_DEPTH {
                        return Err(invalid(&"it has too many levels"));
                    }
                    parents.push(std::mem::replace(&mut current, new(start.into_owned())));
                }
                Event::End(_) => {
                    let parent = parents
                        .pop()
                        .ok_or_else(|| invalid(&"an element has no start"))?;
                    let element = std::mem::replace(&mut current, parent);
                    current.children.push(Node::Element(element));
                }
                Event::Empty(start) => {
                    current
                        .children
                        .push(Node::Element(new(start.into_owned())));
                }
                Event::Text(text) => current.add_text(&text.xml10_content()),
                Event::CData(text) => current.add_text(&text.xml10_content()),
                Event::GeneralRef(name) => {
                    let letter = name.resolve_char_ref().map_err(|error| invalid(&error))?;
                    if let Some(letter) = letter {
                        current.add_text(letter.encode_utf8(&mut [0; 4]));
                    } else if let Some(text) = resolve_predefined_entity(&name) {
                        current.add_text(text);
                    } else {
                        return Err(invalid(&"it has an unknown entity"));
                    }
                }
                event => current.children.push(Node::Other(event.into_owned())),
            }
        }
    }

    /// `saveXML()`.
    pub(crate) fn write(&self) -> Result<Vec<u8>, Thrown> {
        let mut writer = Writer::new(Vec::new());
        self.write_children(&mut writer)
            .map_err(|error| invalid(&error))?;
        Ok(writer.into_inner())
    }

    fn write_children(&self, writer: &mut Writer<Vec<u8>>) -> std::io::Result<()> {
        for child in &self.children {
            match child {
                Node::Text(text) => writer.write_event(Event::Text(BytesText::new(text)))?,
                Node::Other(event) => writer.write_event(event.borrow())?,
                Node::Element(element) if element.children.is_empty() => {
                    writer.write_event(Event::Empty(element.start.borrow()))?;
                }
                Node::Element(element) => {
                    writer.write_event(Event::Start(element.start.borrow()))?;
                    element.write_children(writer)?;
                    let name = element.start.name();
                    writer.write_event(Event::End(BytesEnd::new(name.as_ref())))?;
                }
            }
        }
        Ok(())
    }

    /// Calls a function with each element below this one.
    pub(crate) fn for_each(&mut self, change: &mut impl FnMut(&mut Self)) {
        for child in &mut self.children {
            if let Node::Element(element) = child {
                change(element);
                element.for_each(change);
            }
        }
    }

    /// `textNodes($node, true)`: the texts of this paragraph, without those of
    /// the paragraphs in it, such as footnotes.
    pub(crate) fn own_texts<'a>(&'a mut self, texts: &mut Vec<&'a mut String>) {
        for child in &mut self.children {
            match child {
                Node::Text(text) => texts.push(text),
                Node::Element(element) if !element.is_paragraph() => element.own_texts(texts),
                _ => {}
            }
        }
    }
}
