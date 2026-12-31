//! A picture that a plugin puts in the Word documents and in the workbooks of
//! the invoices, in the place of a name such as `${invoice.logo}`.

use php2rs_compatibility_tools::value::Thrown;
use quick_xml::events::{BytesEnd, BytesStart, Event};

use super::docx::{Events, ends};
use super::package::Package;

const OFFICE: &str = "urn:schemas-microsoft-com:office:office";
const VML: &str = "urn:schemas-microsoft-com:vml";
const RELATIONS: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const PACKAGE_RELATIONS: &str = "http://schemas.openxmlformats.org/package/2006/relationships";
const CONTENT_TYPES: &str = "[Content_Types].xml";
const MANIFEST: &str = "META-INF/manifest.xml";
const PNG: &str = "image/png";

/// A square picture.
#[derive(Clone, Debug)]
pub struct Picture {
    /// The name of its value, such as `invoice.logo`.
    pub name: &'static str,
    /// The PNG file.
    pub content: Vec<u8>,
    /// The size in a document.
    pub millimeters: u16,
    /// The size in an Excel workbook.
    pub pixels: u32,
    /// A text for a person who does not see the picture.
    pub title: &'static str,
}

/// The first picture whose name is in a text, also with more after the name,
/// such as `${invoice.logo:46mm:46mm}`.
pub(super) fn named<'a>(text: &str, pictures: &'a [Picture]) -> Option<&'a Picture> {
    let text = text.to_lowercase();
    pictures.iter().find(|picture| text.contains(picture.name))
}

/// An element without a content.
fn empty(name: &'static str, attributes: &[(&str, &str)]) -> Event<'static> {
    Event::Empty(start(name, attributes))
}

fn start(name: &'static str, attributes: &[(&str, &str)]) -> BytesStart<'static> {
    BytesStart::new(name).with_attributes(attributes.iter().copied())
}

fn end(name: &'static str) -> Event<'static> {
    Event::End(BytesEnd::new(name))
}

/// Puts elements before the end of the root element.
fn append(events: &mut Events, root: &str, new: Event<'static>) {
    let place = events.iter().rposition(|event| ends(event, root));
    events.insert(place.unwrap_or(events.len()), new);
}

/// `addPictureToRelations()`, `$xmlImage`: the pictures in the text of a Word
/// document.
pub(super) mod word {
    use std::collections::BTreeSet;

    use quick_xml::events::BytesText;

    use super::{
        CONTENT_TYPES, Event, Events, OFFICE, PACKAGE_RELATIONS, PNG, Package, Picture, RELATIONS,
        Thrown, VML, append, empty, end, start,
    };

    /// The places of the pictures in one file of the document.
    pub(in crate::invoice) struct Pictures<'a> {
        all: &'a [Picture],
        used: BTreeSet<usize>,
    }

    impl<'a> Pictures<'a> {
        pub(in crate::invoice) fn new(all: &'a [Picture]) -> Self {
            Self {
                all,
                used: BTreeSet::new(),
            }
        }

        /// The events with a picture in the place of each of its names.
        pub(in crate::invoice) fn fill(&mut self, events: Events) -> Events {
            if self.all.is_empty() {
                return events;
            }
            let mut result = Vec::with_capacity(events.len());
            for event in events {
                let Event::Text(text) = &event else {
                    result.push(event);
                    continue;
                };
                let mut rest = text.to_string();
                while let Some((number, before, after)) = self.find(&rest) {
                    result.push(Event::Text(BytesText::new(&before).into_owned()));
                    result.push(end("w:t"));
                    result.extend(shape(number, &self.all[number]));
                    let more = start("w:t", &[("xml:space", "preserve")]);
                    result.push(Event::Start(more));
                    self.used.insert(number);
                    rest = after;
                }
                result.push(Event::Text(BytesText::new(&rest).into_owned()));
            }
            result
        }

        /// The first picture in a text, with what is before and after it.
        fn find(&self, text: &str) -> Option<(usize, String, String)> {
            let found = text.match_indices("${").find_map(|(start, _)| {
                let rest = &text[start + 2..];
                let end = rest.find('}')?;
                let name = rest[..end].split(':').next()?;
                let number = self.all.iter().position(|picture| picture.name == name)?;
                Some((number, start, start + 2 + end + 1))
            });
            let (number, start, end) = found?;
            Some((number, text[..start].to_owned(), text[end..].to_owned()))
        }

        /// Adds the files of the used pictures to the document.
        pub(in crate::invoice) fn store(
            self,
            package: &mut Package<'_>,
            part: &str,
        ) -> Result<(), Thrown> {
            if self.used.is_empty() {
                return Ok(());
            }
            let (directory, file) = part.rsplit_once('/').unwrap_or_default();
            let name = format!("{directory}/_rels/{file}.rels");
            let mut relations = package.part(&name)?.unwrap_or_else(|| {
                let root = start("Relationships", &[("xmlns", PACKAGE_RELATIONS)]);
                vec![Event::Start(root), end("Relationships")]
            });
            open_root(&mut relations, "Relationships");
            for number in self.used {
                let target = format!("media/plugin-picture-{number}.png");
                let relation = [
                    ("Id", identifier(number)),
                    ("Type", format!("{RELATIONS}/image")),
                    ("Target", target.clone()),
                ];
                let relation = relation.each_ref().map(|(name, value)| (*name, &**value));
                append(
                    &mut relations,
                    "Relationships",
                    empty("Relationship", &relation),
                );
                let content = self.all[number].content.clone();
                package.set(&format!("{directory}/{target}"), content);
            }
            package.set_part(&name, relations)?;
            add_content_type(package)
        }
    }

    fn identifier(number: usize) -> String {
        format!("pluginPicture{number}")
    }

    /// A root element without a content gets a begin and an end.
    fn open_root(events: &mut Events, name: &'static str) {
        for place in 0..events.len() {
            if let Event::Empty(element) = &events[place]
                && element.name().as_ref() == name
            {
                let element = element.clone();
                events.splice(place..=place, [Event::Start(element), end(name)]);
                return;
            }
        }
    }

    /// The element of a picture, which has all its namespaces.
    fn shape(number: usize, picture: &Picture) -> [Event<'static>; 5] {
        let size = picture.millimeters;
        let style = format!("width:{size}mm;height:{size}mm");
        let namespaces = [
            ("xmlns:v", VML),
            ("xmlns:o", OFFICE),
            ("xmlns:r", RELATIONS),
        ];
        let shape = [
            ("type", "#_x0000_t75"),
            ("alt", picture.title),
            ("style", &style),
            ("stroked", "f"),
            ("filled", "f"),
        ];
        let data = [("r:id", &*identifier(number)), ("o:title", picture.title)];
        [
            Event::Start(start("w:pict", &namespaces)),
            Event::Start(start("v:shape", &shape)),
            empty("v:imagedata", &data),
            end("v:shape"),
            end("w:pict"),
        ]
    }

    /// Tells the program what a file with the extension `png` is.
    fn add_content_type(package: &mut Package<'_>) -> Result<(), Thrown> {
        let Some(mut types) = package.part(CONTENT_TYPES)? else {
            return Ok(());
        };
        let has_png = types.iter().any(|event| {
            let Event::Empty(element) = event else {
                return false;
            };
            let extension = element.try_get_attribute("Extension").ok().flatten();
            extension.is_some_and(|extension| extension.value.eq_ignore_ascii_case("png"))
        });
        if !has_png {
            // A default must be before the types of single files.
            let place = types.iter().position(|event| {
                matches!(event, Event::Empty(element) if element.name().as_ref() == "Default")
            });
            let png = empty("Default", &[("Extension", "png"), ("ContentType", PNG)]);
            match place {
                Some(place) => types.insert(place, png),
                None => append(&mut types, "Types", png),
            }
        }
        package.set_part(CONTENT_TYPES, types)
    }
}

/// `afterSave()` of a plugin with a picture: the pictures of an `OpenDocument`
/// workbook.
pub(super) mod open_document {
    use quick_xml::events::BytesText;

    use super::{
        Event, Events, MANIFEST, PNG, Package, Picture, Thrown, append, empty, end, start,
    };

    fn file(number: usize) -> String {
        format!("Pictures/plugin-picture-{number}.png")
    }

    /// The frame with a picture for a cell. It has all its namespaces.
    pub(in crate::invoice) fn frame(
        picture: &Picture,
        pictures: &[Picture],
    ) -> [Event<'static>; 6] {
        let number = pictures.iter().position(|other| other.name == picture.name);
        let file = file(number.unwrap_or_default());
        let size = format!("{}mm", picture.millimeters);
        let frame = [
            (
                "xmlns:draw",
                "urn:oasis:names:tc:opendocument:xmlns:drawing:1.0",
            ),
            (
                "xmlns:svg",
                "urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0",
            ),
            ("xmlns:xlink", "http://www.w3.org/1999/xlink"),
            ("draw:name", picture.title),
            ("draw:z-index", "1"),
            ("svg:width", &size),
            ("svg:height", &size),
        ];
        let image = [
            ("xlink:href", &*file),
            ("xlink:type", "simple"),
            ("xlink:show", "embed"),
            ("xlink:actuate", "onLoad"),
        ];
        [
            Event::Start(start("draw:frame", &frame)),
            empty("draw:image", &image),
            Event::Start(start("svg:title", &[])),
            Event::Text(BytesText::new(picture.title).into_owned()),
            end("svg:title"),
            end("draw:frame"),
        ]
    }

    /// If a cell of the workbook has the picture.
    fn is_used(content: &Events, file: &str) -> bool {
        content.iter().any(|event| {
            let Event::Empty(element) = event else {
                return false;
            };
            let address = element.try_get_attribute("xlink:href").ok().flatten();
            address.is_some_and(|address| address.value.as_ref() == file)
        })
    }

    /// Adds the files of the used pictures to the workbook.
    pub(in crate::invoice) fn store(
        content: &Events,
        pictures: &[Picture],
        package: &mut Package<'_>,
    ) -> Result<(), Thrown> {
        let files = pictures.iter().enumerate();
        let files = files.map(|(number, picture)| (file(number), picture));
        let files: Vec<_> = files.filter(|(name, _)| is_used(content, name)).collect();
        if files.is_empty() {
            return Ok(());
        }
        let mut manifest = package.part(MANIFEST)?;
        for (name, picture) in files {
            if let Some(manifest) = &mut manifest {
                let entry = [("manifest:full-path", &*name), ("manifest:media-type", PNG)];
                let entry = empty("manifest:file-entry", &entry);
                append(manifest, "manifest:manifest", entry);
            }
            package.set(&name, picture.content.clone());
        }
        match manifest {
            Some(manifest) => package.set_part(MANIFEST, manifest),
            None => Ok(()),
        }
    }
}
