//! `src/Saml2/Utils.php` of php-saml: `loadXML()`, `query()` and
//! `validateXML()`.

use std::sync::LazyLock;

use uppsala::{Document, NodeId, NodeKind, Parser, XmlWriteOptions, XsdValidator};

use super::SamlError;

/// `Constants::NS_SAML`.
pub const SAML: &str = "urn:oasis:names:tc:SAML:2.0:assertion";
/// `Constants::NS_SAMLP`.
pub const SAMLP: &str = "urn:oasis:names:tc:SAML:2.0:protocol";
/// `Constants::NS_DS`.
pub const DS: &str = "http://www.w3.org/2000/09/xmldsig#";
/// `Constants::NS_XENC`.
pub const XENC: &str = "http://www.w3.org/2001/04/xmlenc#";
/// `Constants::NS_MD`.
pub const MD: &str = "urn:oasis:names:tc:SAML:2.0:metadata";

/// The schema of the messages.
const PROTOCOL_SCHEMA: &str = "saml-schema-protocol-2.0.xsd";
/// The schema files, which name each other.
const SCHEMAS: [(&str, &str); 4] = [
    (
        PROTOCOL_SCHEMA,
        include_str!("../../../config/saml/saml-schema-protocol-2.0.xsd"),
    ),
    (
        "saml-schema-assertion-2.0.xsd",
        include_str!("../../../config/saml/saml-schema-assertion-2.0.xsd"),
    ),
    (
        "xmldsig-core-schema.xsd",
        include_str!("../../../config/saml/xmldsig-core-schema.xsd"),
    ),
    (
        "xenc-schema.xsd",
        include_str!("../../../config/saml/xenc-schema.xsd"),
    ),
];

/// The rules for a message. An error is a defect of the files above.
static PROTOCOL: LazyLock<Result<XsdValidator, String>> =
    LazyLock::new(|| validator(PROTOCOL_SCHEMA));

/// Reads a schema and the schemas that it names. The reader takes them from a
/// directory.
fn validator(name: &str) -> Result<XsdValidator, String> {
    let directory = tempfile::tempdir().map_err(|error| error.to_string())?;
    let mut wanted = "";
    for (file, text) in SCHEMAS {
        std::fs::write(directory.path().join(file), text).map_err(|error| error.to_string())?;
        if file == name {
            wanted = text;
        }
    }
    let schema = uppsala::parse(wanted).map_err(|error| error.to_string())?;
    XsdValidator::from_schema_with_base_path(&schema, Some(directory.path()))
        .map_err(|error| error.to_string())
}

/// A document.
pub struct Xml(Document<'static>);

impl Xml {
    /// `loadXML($dom, $xml)`: `None` for a text that is not XML.
    ///
    /// # Errors
    ///
    /// The text has a document type.
    pub fn parse(text: &str) -> Result<Option<Self>, SamlError> {
        match Parser::new().with_forbid_dtd(true).parse(text) {
            Ok(document) if document.document_element().is_some() => {
                Ok(Some(Self(document.into_static())))
            }
            Err(_) if text.contains("<!DOCTYPE") => Err(SamlError::new(
                "Detected use of DOCTYPE/ENTITY in XML, disabled to prevent XXE/XEE attacks",
            )),
            _ => Ok(None),
        }
    }

    /// `$dom->documentElement`.
    pub fn root(&self) -> NodeId {
        // `parse()` lets no document without an element pass.
        let document = &self.0;
        document
            .document_element()
            .unwrap_or_else(|| document.root())
    }

    /// `$element->namespaceURI` and `$element->localName`.
    pub fn name(&self, node: NodeId) -> (&str, &str) {
        let name = self.0.element(node).map(|element| &element.name);
        name.map_or(("", ""), |name| {
            let namespace = name.namespace_uri.as_deref().unwrap_or_default();
            (namespace, &name.local_name)
        })
    }

    /// Whether an element has this name.
    pub fn is(&self, node: NodeId, namespace: &str, name: &str) -> bool {
        self.name(node) == (namespace, name)
    }

    /// `$element->tagName`.
    pub fn tag(&self, node: NodeId) -> String {
        let name = self.0.element(node).map(|element| &element.name);
        name.map_or_else(String::new, |name| name.prefixed_name().into_owned())
    }

    /// `$element->parentNode`.
    pub fn parent(&self, node: NodeId) -> Option<NodeId> {
        self.0.parent(node)
    }

    /// The elements in an element, one level down.
    pub fn elements(&self, node: NodeId) -> impl Iterator<Item = NodeId> {
        let children = self.0.children(node).into_iter();
        children.filter(|&child| self.0.element(child).is_some())
    }

    /// The elements with this name in an element, one level down.
    pub fn children(&self, node: NodeId, namespace: &str, name: &str) -> Vec<NodeId> {
        self.elements(node)
            .filter(|&child| self.is(child, namespace, name))
            .collect()
    }

    /// `query($dom, '/a:b/c:d')` from an element: all elements at the end of
    /// a path of namespaces and names.
    pub fn below(&self, node: NodeId, path: &[(&str, &str)]) -> Vec<NodeId> {
        path.iter().fold(vec![node], |nodes, (namespace, name)| {
            nodes
                .into_iter()
                .flat_map(|node| self.children(node, namespace, name))
                .collect()
        })
    }

    /// `query($dom, '/a:b/c:d')` from the start of the document.
    pub fn path(&self, path: &[(&str, &str)]) -> Vec<NodeId> {
        match path.split_first() {
            Some(((namespace, name), rest)) if self.is(self.root(), namespace, name) => {
                self.below(self.root(), rest)
            }
            _ => Vec::new(),
        }
    }

    /// `getElementsByTagName($name)`: at each level, in each namespace.
    pub fn named(&self, name: &str) -> Vec<NodeId> {
        self.0.get_elements_by_tag_name(name)
    }

    /// `$element->getElementsByTagName($name)`.
    pub fn named_below(&self, node: NodeId, name: &str) -> Vec<NodeId> {
        let descendants = self.0.descendants(node).into_iter();
        descendants
            .filter(|&child| self.name(child).1 == name)
            .collect()
    }

    /// `$element->getAttribute($name)`; `None` for an element without it.
    pub fn attribute(&self, node: NodeId, name: &str) -> Option<&str> {
        let element = self.0.element(node)?;
        let mut attributes = element.attributes.iter();
        let found = attributes.find(|attribute| {
            attribute.name.prefix.is_none() && attribute.name.local_name == name
        })?;
        Some(&found.value)
    }

    /// `$node->textContent`.
    pub fn text(&self, node: NodeId) -> String {
        self.0.text_content_deep(node)
    }

    /// `schemaValidate($schema)` with the schema of the messages.
    pub fn is_valid(&self) -> bool {
        let errors = match &*PROTOCOL {
            Ok(schema) => schema.validate(&self.0),
            Err(error) => {
                tracing::error!("The schema of the SAML messages is not valid: {error}");
                return false;
            }
        };
        if let Some(error) = errors.first() {
            tracing::info!("Error validating a SAML message: {error}");
        }
        errors.is_empty()
    }

    /// The document with another element in the place of one of its elements.
    ///
    /// # Errors
    ///
    /// The result is not XML.
    pub fn with(&self, node: NodeId, other: &Self) -> Result<Option<Self>, SamlError> {
        let mut document = self.0.clone_as_static();
        let new = document.import_subtree(&other.0, other.root());
        if let (Some(parent), Some(new)) = (document.parent(node), new) {
            document.replace_child(parent, new, node);
        }
        Self::parse(&document.to_xml())
    }

    /// `saveXML()`.
    pub fn save(&self) -> String {
        self.0.to_xml()
    }

    /// `saveXML()` with `formatOutput` and without `preserveWhiteSpace`.
    pub fn pretty(&self) -> String {
        let document = &self.0;
        let mut document = document.clone_as_static();
        for node in document.descendants(document.root()) {
            let is_space = matches!(
                document.node_kind(node),
                Some(NodeKind::Text(text)) if text.trim_ascii().is_empty()
            );
            if let Some(parent) = document.parent(node).filter(|_| is_space) {
                document.remove_child(parent, node);
            }
        }
        let text = document.to_xml_with_options(&XmlWriteOptions::pretty("  "));
        let text = text.replacen("?><", "?>\n<", 1);
        let text = text.trim_end().chars().map(|char| {
            // libxml writes the characters that are not of ASCII as numbers.
            if char.is_ascii() {
                char.to_string()
            } else {
                format!("&#x{:X};", u32::from(char))
            }
        });
        text.chain(["\n".to_owned()]).collect()
    }

    /// `saveXML($node)`.
    pub fn save_node(&self, node: NodeId) -> String {
        self.0.node_to_xml(node)
    }
}
