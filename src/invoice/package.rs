//! A document for an office program, which is a ZIP file with XML files.

use std::collections::BTreeMap;
use std::io::{Cursor, Read, Write};

use php2rs_compatibility_tools::value::Thrown;
use zip::write::SimpleFileOptions;
use zip::{ZipArchive, ZipWriter};

use super::docx::{Events, exception, read, write};

/// The files of a document. Those that do not change stay as they are.
pub(super) struct Package<'a> {
    source: ZipArchive<Cursor<&'a [u8]>>,
    changed: BTreeMap<String, Vec<u8>>,
}

impl<'a> Package<'a> {
    pub(super) fn open(document: &'a [u8]) -> Result<Self, Thrown> {
        Ok(Self {
            source: ZipArchive::new(Cursor::new(document)).map_err(exception)?,
            changed: BTreeMap::new(),
        })
    }

    /// The names of the files of the original document.
    pub(super) fn names(&mut self) -> Result<Vec<String>, Thrown> {
        let names = (0..self.source.len()).map(|index| {
            let file = self.source.by_index_raw(index).map_err(exception)?;
            Ok(file.name().map_err(exception)?.into_owned())
        });
        names.collect()
    }

    /// The XML of a file of the original document.
    pub(super) fn part(&mut self, name: &str) -> Result<Option<Events>, Thrown> {
        let Some(index) = self.source.index_for_name(name) else {
            return Ok(None);
        };
        let mut xml = String::new();
        let mut file = self.source.by_index(index).map_err(exception)?;
        file.read_to_string(&mut xml).map_err(exception)?;
        read(&xml).map(Some)
    }

    /// Puts another XML in a file, or adds the file.
    pub(super) fn set_part(&mut self, name: &str, events: Events) -> Result<(), Thrown> {
        self.set(name, write(events)?);
        Ok(())
    }

    pub(super) fn set(&mut self, name: &str, content: Vec<u8>) {
        self.changed.insert(name.to_owned(), content);
    }

    /// The document with the changed and the new files.
    pub(super) fn finish(mut self) -> Result<Vec<u8>, Thrown> {
        let mut target = ZipWriter::new(Cursor::new(Vec::new()));
        for index in 0..self.source.len() {
            let file = self.source.by_index_raw(index).map_err(exception)?;
            let name = file.name().map_err(exception)?.into_owned();
            if let Some(content) = self.changed.remove(&name) {
                add(&mut target, name, &content)?;
            } else {
                target.raw_copy_file(file).map_err(exception)?;
            }
        }
        for (name, content) in self.changed {
            add(&mut target, name, &content)?;
        }
        let target = target.finish().map_err(exception)?;
        Ok(target.into_inner())
    }
}

fn add(
    target: &mut ZipWriter<Cursor<Vec<u8>>>,
    name: String,
    content: &[u8],
) -> Result<(), Thrown> {
    let options = SimpleFileOptions::default();
    target.start_file(name, options).map_err(exception)?;
    target.write_all(content).map_err(exception)
}
