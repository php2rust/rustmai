//! Puts the pages of one PDF file on the pages of another one.

use lopdf::{Dictionary, Document, Object, ObjectId, Result, Stream, dictionary};

/// The page as a drawing that other pages can show.
fn drawing(document: &Document, page: ObjectId) -> Result<Stream> {
    let content = document.get_page_content(page);
    let mut resources = Dictionary::new();
    let (direct, inherited) = document.get_page_resources(page)?;
    for id in inherited.into_iter().rev() {
        resources.extend(document.get_dictionary(id)?);
    }
    if let Some(direct) = direct {
        resources.extend(direct);
    }
    let mut node = document.get_dictionary(page)?;
    while !node.has(b"MediaBox") {
        node = document.get_dictionary(node.get(b"Parent")?.as_reference()?)?;
    }
    let description = dictionary! {
        "Type" => "XObject",
        "Subtype" => "Form",
        "BBox" => node.get(b"MediaBox")?.clone(),
        "Resources" => resources,
    };
    let mut drawing = Stream::new(description, content);
    drawing.compress()?;
    Ok(drawing)
}

/// Adds each page of `strips` to the page of `target` with the same number.
///
/// # Errors
///
/// A document is not complete.
pub fn add(target: &mut Document, mut strips: Document, name: &str) -> Result<()> {
    strips.renumber_objects_with(target.max_id + 1);
    let pages: Vec<ObjectId> = target.page_iter().collect();
    let drawings: Result<Vec<Stream>> = strips
        .page_iter()
        .map(|page| drawing(&strips, page))
        .collect();
    let drawings = drawings?;
    target.max_id = strips.max_id;
    target.objects.append(&mut strips.objects);
    for (page, drawing) in pages.into_iter().zip(drawings) {
        let drawing = target.add_object(drawing);
        target.add_xobject(page, name, drawing)?;
        // The content of the page can end with other settings than it began.
        let mut content = b"q\n".to_vec();
        content.extend(target.get_page_content(page));
        content.extend_from_slice(b"\nQ\n/Artifact BMC\nq\n/");
        content.extend_from_slice(name.as_bytes());
        content.extend_from_slice(b" Do\nQ\nEMC\n");
        let mut content = Stream::new(Dictionary::new(), content);
        content.compress()?;
        let content = target.add_object(content);
        let page = target.get_dictionary_mut(page)?;
        page.set("Contents", Object::Reference(content));
    }
    Ok(())
}
