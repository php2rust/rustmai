//! `src/Saml2/Response.php` of php-saml: the answer of the identity provider
//! to a sign-in.
//!
//! php-saml checks the signatures and then reads the message that came. This
//! port reads the user only from the text that a signature protects, so that
//! no second assertion in the message can take the place of the signed one.

use uppsala::NodeId;

use super::messages::from_base64;
use super::settings::Settings;
use super::signature::{private_key, verify};
use super::url::Address;
use super::xml::{DS, SAML, SAMLP, XENC, Xml};
use super::{CLOCK_DRIFT, STATUS_SUCCESS, SamlError, encryption, is_empty, time};

const BEARER: &str = "urn:oasis:names:tc:SAML:2.0:cm:bearer";
const REJECTED: &str = "No Signature found. SAML Response rejected";

/// Why a message gives no user.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Failure {
    /// The message is not valid: `isValid()` is `false`.
    Invalid(SamlError),
    /// php-saml throws the error.
    Thrown(SamlError),
}

/// The user that the identity provider names.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SignIn {
    /// `getAttributes()`: the names and the values.
    pub attributes: Vec<(String, Vec<String>)>,
    /// `getNameId()`.
    pub name_id: Option<String>,
    /// `getSessionIndex()`.
    pub session_index: Option<String>,
    /// `getId()`.
    pub id: Option<String>,
    /// `getAssertionId()`.
    pub assertion_id: Option<String>,
    /// `getAssertionNotOnOrAfter()`.
    pub not_on_or_after: Option<i64>,
}

/// An assertion in a document.
#[derive(Clone, Copy)]
struct Assertion<'a> {
    xml: &'a Xml,
    node: NodeId,
}

impl Assertion<'_> {
    fn below(&self, path: &[(&str, &str)]) -> Vec<NodeId> {
        self.xml.below(self.node, path)
    }

    fn attribute(&self, node: NodeId, name: &str) -> Option<&str> {
        self.xml.attribute(node, name)
    }

    fn encrypted_name(&self) -> Vec<NodeId> {
        self.below(&[
            (SAML, "Subject"),
            (SAML, "EncryptedID"),
            (XENC, "EncryptedData"),
        ])
    }

    fn statements(&self) -> Vec<NodeId> {
        self.below(&[(SAML, "AuthnStatement")])
    }
}

/// The message while it is checked.
struct Message<'a> {
    settings: &'a Settings,
    address: &'a Address,
    now: i64,
    /// What came.
    document: Xml,
    /// The message with the decrypted assertion in it, and this assertion.
    decrypted: Option<(Xml, Xml)>,
}

/// `processResponse()` for the value of the field `SAMLResponse`.
///
/// # Errors
///
/// The message is not valid.
pub fn read(
    settings: &Settings,
    address: &Address,
    response: &str,
    now: i64,
) -> Result<SignIn, Failure> {
    let text = from_base64(response);
    let text = String::from_utf8_lossy(&text);
    let document = Xml::parse(&text).map_err(Failure::Thrown)?;
    let document = document
        .ok_or_else(|| Failure::Thrown(SamlError::new("SAML Response could not be processed")))?;
    let mut message = Message {
        settings,
        address,
        now,
        document,
        decrypted: None,
    };
    let (verified, not_on_or_after) = message.check(&text).map_err(Failure::Invalid)?;
    let assertion = assertion(&verified).map_err(Failure::Invalid)?;
    message
        .sign_in(assertion, not_on_or_after)
        .map_err(Failure::Thrown)
}

/// The assertion of a document that has only one.
fn assertion(xml: &Xml) -> Result<Assertion<'_>, SamlError> {
    let root = xml.root();
    let node = if xml.is(root, SAML, "Assertion") {
        Some(root)
    } else {
        let nodes = xml.path(&[(SAMLP, "Response"), (SAML, "Assertion")]);
        nodes.first().copied()
    };
    // php-saml finds no element of an assertion at another place, and the
    // first one that it wants is this one.
    let node =
        node.ok_or_else(|| SamlError::new("The Assertion must include a Conditions element"))?;
    Ok(Assertion { xml, node })
}

impl Message<'_> {
    /// `isValid()`: the document with the assertion that a signature protects,
    /// and the time at which the assertion ends.
    fn check(&mut self, text: &str) -> Result<(Xml, Option<i64>), SamlError> {
        let idp = &self.settings.idp;
        let signature = [(SAMLP, "Response"), (DS, "Signature")];
        let is_encrypted = !self.document.named("EncryptedAssertion").is_empty();
        let is_signed = self.document.path(&signature).len() == 1;
        if is_encrypted {
            // The signature is checked before the program decrypts: an
            // attacker learns nothing from changed data.
            let security = &self.settings.security;
            if is_signed {
                self.document = verify(&self.document, text, idp)?;
            } else if self.settings.is_strict && security.wants_signed_messages {
                return Err(SamlError::new(
                    "The Message of the Response is not signed and the SP requires it",
                ));
            }
            self.decrypted = Some(self.decrypt()?);
        }
        self.check_message()?;
        let view = self.view();
        let signed = signed_elements(view, &self.document)?;
        let has = |name: &str| signed.iter().any(|(_, element)| element == name);
        // The protected text has no signature of the message any more.
        let has_response = has("Response") || (is_encrypted && is_signed);
        let has_assertion = has("Assertion");
        if self.settings.is_strict {
            if self.settings.security.wants_valid_xml
                && !(self.document.is_valid() && view.is_valid())
            {
                return Err(SamlError::new(
                    "Invalid SAML Response. Not match the saml-schema-protocol-2.0.xsd",
                ));
            }
            self.check_assertion(assertion(view)?)?;
            let security = &self.settings.security;
            if security.wants_signed_assertions && !has_assertion {
                return Err(SamlError::new(
                    "The Assertion of the Response is not signed and the SP requires it",
                ));
            }
            if security.wants_signed_messages && !has_response {
                return Err(SamlError::new(
                    "The Message of the Response is not signed and the SP requires it",
                ));
            }
        }
        if !has_response && !has_assertion {
            return Err(SamlError::new(REJECTED));
        }
        let verified = match &self.decrypted {
            None => verify(&self.document, text, idp)?,
            Some((_, assertion)) if has_assertion => verify(assertion, &assertion.save(), idp)?,
            // The document is the one that the signature protects.
            Some((_, assertion)) if is_signed => {
                Xml::parse(&assertion.save())?.ok_or_else(|| SamlError::new(REJECTED))?
            }
            Some(_) => return Err(SamlError::new(REJECTED)),
        };
        // The same checks for the protected text.
        let protected = assertion(&verified)?;
        let not_on_or_after = if self.settings.is_strict {
            self.check_assertion(protected)?
        } else {
            None
        };
        if !protected.encrypted_name().is_empty() {
            self.name_id(protected)?;
        }
        Ok((verified, not_on_or_after))
    }

    /// The document with a readable assertion.
    fn view(&self) -> &Xml {
        let decrypted = self.decrypted.as_ref();
        decrypted.map_or(&self.document, |(view, _)| view)
    }

    /// `decryptAssertion($dom)`.
    fn decrypt(&self) -> Result<(Xml, Xml), SamlError> {
        if self.settings.sp.private_key.is_empty() {
            return Err(SamlError::new("No private key available, check settings"));
        }
        let path = [
            (SAMLP, "Response"),
            (SAML, "EncryptedAssertion"),
            (XENC, "EncryptedData"),
        ];
        let document = &self.document;
        let data = document.path(&path).first().copied();
        let element = data.and_then(|data| document.parent(data));
        let (Some(data), Some(element)) = (data, element) else {
            return Err(SamlError::new("Cannot locate encrypted assertion"));
        };
        let assertion = encryption::decrypt(document, data, &private_key(self.settings)?)?;
        let view = document
            .with(element, &assertion)?
            .ok_or_else(|| SamlError::new("Failure decrypting Data"))?;
        Ok((view, assertion))
    }

    /// The checks of the message itself.
    fn check_message(&self) -> Result<(), SamlError> {
        let document = &self.document;
        let root = document.root();
        if document.attribute(root, "Version") != Some("2.0") {
            return Err(SamlError::new("Unsupported SAML version"));
        }
        if document.attribute(root, "ID").is_none() {
            return Err(SamlError::new("Missing ID attribute on SAML Response"));
        }
        check_status(document)?;
        let count = document.named("Assertion").len() + document.named("EncryptedAssertion").len();
        let assertions = self.view().named("Assertion");
        if count != 1 || assertions.len() != 1 {
            return Err(SamlError::new("SAML Response must contain 1 assertion"));
        }
        let version = |&node: &NodeId| self.view().attribute(node, "Version") == Some("2.0");
        if !assertions.iter().all(version) {
            return Err(SamlError::new("Unsupported SAML version on the Assertion"));
        }
        Ok(())
    }

    /// The part of `isValid()` for the setting `strict`. The result is the
    /// time at which the assertion ends.
    fn check_assertion(&self, assertion: Assertion<'_>) -> Result<Option<i64>, SamlError> {
        let error = |message: &str| Err(SamlError::new(message));
        let security = &self.settings.security;
        if self.decrypted.is_none() && security.wants_encrypted_assertions {
            return error("The assertion of the Response is not encrypted and the SP requires it");
        }
        if assertion.encrypted_name().is_empty() && security.wants_encrypted_name_id {
            return error("The NameID of the Response is not encrypted and the SP requires it");
        }
        let conditions = assertion.below(&[(SAML, "Conditions")]);
        let [conditions] = conditions.as_slice() else {
            return error("The Assertion must include a Conditions element");
        };
        self.check_times(assertion, *conditions)?;
        if assertion.statements().len() != 1 {
            return error("The Assertion must include an AuthnStatement element");
        }
        let path = [(SAML, "AttributeStatement"), (SAML, "EncryptedAttribute")];
        if !assertion.below(&path).is_empty() {
            return error(
                "There is an EncryptedAttribute in the Response and this SP not support them",
            );
        }
        check_destination(&self.document, self.address, "response")?;
        self.check_audience(assertion)?;
        self.check_issuers(assertion)?;
        let end = self.session_end(assertion)?;
        if end.is_some_and(|end| end != 0 && end + CLOCK_DRIFT <= self.now) {
            return error(
                "The attributes have expired, based on the SessionNotOnOrAfter of the AttributeStatement of this Response",
            );
        }
        self.confirmation(assertion)
    }

    /// `validateTimestamps()`.
    fn check_times(&self, assertion: Assertion<'_>, node: NodeId) -> Result<(), SamlError> {
        let time = |name: &str| {
            let text = assertion.attribute(node, name);
            text.map_or(Ok(None), |text| {
                time::parse(text).map(|time| Some(time.unwrap_or_default()))
            })
        };
        if time("NotBefore")?.is_some_and(|start| start > self.now + CLOCK_DRIFT) {
            return Err(SamlError::new(
                "Could not validate timestamp: not yet valid. Check system clock.",
            ));
        }
        if time("NotOnOrAfter")?.is_some_and(|end| end + CLOCK_DRIFT <= self.now) {
            return Err(SamlError::new(
                "Could not validate timestamp: expired. Check system clock.",
            ));
        }
        Ok(())
    }

    /// `getAudiences()` with the id of this program.
    fn check_audience(&self, assertion: Assertion<'_>) -> Result<(), SamlError> {
        let path = [
            (SAML, "Conditions"),
            (SAML, "AudienceRestriction"),
            (SAML, "Audience"),
        ];
        let mut audiences: Vec<String> = Vec::new();
        for node in assertion.below(&path) {
            let audience = trim(&assertion.xml.text(node)).to_owned();
            if !is_empty(&audience) && !audiences.contains(&audience) {
                audiences.push(audience);
            }
        }
        let own = &self.settings.sp.entity_id;
        if audiences.is_empty() || audiences.contains(own) {
            return Ok(());
        }
        let audiences = audiences.join(",");
        Err(SamlError::new(format!(
            "Invalid audience for this Response (expected '{own}', got '{audiences}')"
        )))
    }

    /// `getIssuers()` with the id of the identity provider.
    fn check_issuers(&self, assertion: Assertion<'_>) -> Result<(), SamlError> {
        let document = &self.document;
        let mut issuers = Vec::new();
        match document
            .path(&[(SAMLP, "Response"), (SAML, "Issuer")])
            .as_slice()
        {
            [] => {}
            [issuer] => issuers.push(document.text(*issuer)),
            _ => return Err(SamlError::new("Issuer of the Response is multiple.")),
        }
        let [issuer] = assertion.below(&[(SAML, "Issuer")])[..] else {
            return Err(SamlError::new(
                "Issuer of the Assertion not found or multiple.",
            ));
        };
        issuers.push(assertion.xml.text(issuer));
        let wanted = &self.settings.idp.entity_id;
        for issuer in issuers {
            let issuer = trim(&issuer);
            if is_empty(issuer) || issuer != wanted {
                return Err(SamlError::new(format!(
                    "Invalid issuer in the Assertion/Response (expected '{wanted}', got '{issuer}')"
                )));
            }
        }
        Ok(())
    }

    /// `getSessionNotOnOrAfter()`.
    #[expect(clippy::unused_self, reason = "one of the checks")]
    fn session_end(&self, assertion: Assertion<'_>) -> Result<Option<i64>, SamlError> {
        let statements = assertion.statements().into_iter();
        let mut ends = statements
            .filter_map(|statement| assertion.attribute(statement, "SessionNotOnOrAfter"));
        ends.next().map_or(Ok(None), time::parse)
    }

    /// The time at which the first valid `SubjectConfirmation` ends.
    fn confirmation(&self, assertion: Assertion<'_>) -> Result<Option<i64>, SamlError> {
        let url = self.address.routed();
        let response = self
            .document
            .attribute(self.document.root(), "InResponseTo");
        let path = [(SAML, "Subject"), (SAML, "SubjectConfirmation")];
        for node in assertion.below(&path) {
            let method = assertion.attribute(node, "Method");
            let data = assertion.xml.named_below(node, "SubjectConfirmationData");
            let Some(&data) = data.first() else {
                continue;
            };
            if method.is_some_and(|method| method != BEARER) {
                continue;
            }
            let request = assertion.attribute(data, "InResponseTo");
            if request.is_some() && response.is_some() && request != response {
                continue;
            }
            let recipient = assertion.attribute(data, "Recipient").unwrap_or_default();
            if !is_empty(recipient) && !recipient.contains(&url) {
                continue;
            }
            let time = |name: &str| {
                let text = assertion.attribute(data, name);
                text.map(|text| time::parse(text).map(Option::unwrap_or_default))
                    .transpose()
            };
            let end = time("NotOnOrAfter")?;
            if end.is_some_and(|end| end + CLOCK_DRIFT <= self.now) {
                continue;
            }
            if time("NotBefore")?.is_some_and(|start| start > self.now + CLOCK_DRIFT) {
                continue;
            }
            return Ok(end);
        }
        Err(SamlError::new(
            "A valid SubjectConfirmation was not found on this Response",
        ))
    }

    /// `getNameId()`.
    fn name_id(&self, assertion: Assertion<'_>) -> Result<Option<String>, SamlError> {
        let settings = self.settings;
        let (sp, security) = (&settings.sp, &settings.security);
        let encrypted = assertion.encrypted_name();
        let decrypted;
        let (xml, node) = if let [data] = encrypted.as_slice() {
            if sp.private_key.is_empty() {
                return Err(SamlError::new("No private key available, check settings"));
            }
            decrypted = encryption::decrypt(assertion.xml, *data, &private_key(settings)?)?;
            (&decrypted, Some(decrypted.root()))
        } else {
            let names = assertion.below(&[(SAML, "Subject"), (SAML, "NameID")]);
            let name = (names.len() == 1).then(|| names[0]);
            (assertion.xml, name)
        };
        let Some(node) = node else {
            return if security.wants_name_id {
                Err(SamlError::new(
                    "NameID not found in the assertion of the Response",
                ))
            } else {
                Ok(None)
            };
        };
        let name = xml.text(node);
        if settings.is_strict && security.wants_name_id && is_empty(&name) {
            return Err(SamlError::new("An empty NameID value found"));
        }
        let qualifier = xml.attribute(node, "SPNameQualifier");
        if settings.is_strict && qualifier.is_some_and(|qualifier| qualifier != sp.entity_id) {
            return Err(SamlError::new(
                "The SPNameQualifier value mismatch the SP entityID value.",
            ));
        }
        Ok(Some(name))
    }

    /// The values of `Auth` after a valid message.
    fn sign_in(
        &self,
        assertion: Assertion<'_>,
        not_on_or_after: Option<i64>,
    ) -> Result<SignIn, SamlError> {
        let attributes = attributes(assertion, "Name")?;
        self::attributes(assertion, "FriendlyName")?;
        let name_id = self.name_id(assertion)?;
        self.session_end(assertion)?;
        let statements = assertion.statements().into_iter();
        let mut indexes =
            statements.filter_map(|statement| assertion.attribute(statement, "SessionIndex"));
        let id = |xml: &Xml, node: NodeId| xml.attribute(node, "ID").map(str::to_owned);
        Ok(SignIn {
            attributes,
            name_id,
            session_index: indexes.next().map(str::to_owned),
            id: id(&self.document, self.document.root()),
            assertion_id: id(assertion.xml, assertion.node),
            not_on_or_after,
        })
    }
}

/// `trim($text)` of PHP.
fn trim(text: &str) -> &str {
    text.trim_matches([' ', '\t', '\n', '\r', '\0', '\x0B'])
}

/// `checkStatus()`.
fn check_status(document: &Xml) -> Result<(), SamlError> {
    let status = document.path(&[(SAMLP, "Response"), (SAMLP, "Status")]);
    let [status] = status.as_slice() else {
        return Err(SamlError::new("Missing Status on response"));
    };
    let below = |path: &[(&str, &str)]| document.below(*status, path);
    let codes = below(&[(SAMLP, "StatusCode")]);
    let [code] = codes.as_slice() else {
        return Err(SamlError::new("Missing Status Code on response"));
    };
    let value = |node: NodeId| document.attribute(node, "Value").unwrap_or_default();
    let code = value(*code);
    if code == STATUS_SUCCESS {
        return Ok(());
    }
    let detail = match below(&[(SAMLP, "StatusMessage")]).as_slice() {
        [] => match below(&[(SAMLP, "StatusCode"), (SAMLP, "StatusCode")]).as_slice() {
            [code] => value(*code).to_owned(),
            _ => String::new(),
        },
        [message] => document.text(*message),
        _ => String::new(),
    };
    let code = code.rsplit(':').next().unwrap_or_default();
    let mut message = format!("The status code of the Response was not Success, was {code}");
    if !is_empty(&detail) {
        message = format!("{message} -> {detail}");
    }
    Err(SamlError::new(message))
}

/// `processSignedElements()`: the signed elements with their ids.
fn signed_elements(view: &Xml, document: &Xml) -> Result<Vec<(String, String)>, SamlError> {
    let error = |message: &str| Err(SamlError::new(message));
    let mut signed: Vec<(String, String)> = Vec::new();
    for signature in view.named("Signature") {
        let parent = view.parent(signature).unwrap_or(signature);
        let (namespace, name) = view.name(parent);
        if (namespace, name) != (SAMLP, "Response") && (namespace, name) != (SAML, "Assertion") {
            return Err(SamlError::new(format!(
                "Invalid Signature Element {{{namespace}}}{name} SAML Response rejected"
            )));
        }
        let id = view.attribute(parent, "ID").unwrap_or_default();
        if is_empty(id) {
            return error("Signed Element must contain an ID. SAML Response rejected");
        }
        if signed.iter().any(|(known, _)| known == id) {
            return error("Duplicated ID. SAML Response rejected");
        }
        let [reference] = view.named_below(signature, "Reference")[..] else {
            return error(
                "Unexpected number of Reference nodes found for signature. SAML Response rejected.",
            );
        };
        let uri = view.attribute(reference, "URI").unwrap_or_default();
        if !is_empty(uri) && uri.get(1..) != Some(id) {
            return error("Found an invalid Signed Element. SAML Response rejected");
        }
        signed.push((id.to_owned(), name.to_owned()));
    }
    let count = |name: &str| signed.iter().filter(|(_, element)| element == name).count();
    let (responses, assertions) = (count("Response"), count("Assertion"));
    if responses > 1 || assertions > 1 {
        return error("Found an unexpected Signature Element. SAML Response rejected");
    }
    let path = [(SAMLP, "Response"), (DS, "Signature")];
    if responses == 1 && document.path(&path).len() != 1 {
        return error("Unexpected number of Response signatures found. SAML Response rejected.");
    }
    let path = [(SAMLP, "Response"), (SAML, "Assertion"), (DS, "Signature")];
    if assertions == 1 && view.path(&path).len() != 1 {
        return error("Unexpected number of Assertion signatures found. SAML Response rejected.");
    }
    Ok(signed)
}

/// `checkDestination($dom, $security, $currentURL, $type)`.
///
/// # Errors
///
/// The message is for another address.
pub(super) fn check_destination(
    document: &Xml,
    address: &Address,
    kind: &str,
) -> Result<(), SamlError> {
    let Some(destination) = document.attribute(document.root(), "Destination") else {
        return Ok(());
    };
    let destination = trim(destination);
    if is_empty(destination) {
        return Err(SamlError::new(format!(
            "The {kind} has an empty Destination value"
        )));
    }
    let url = address.routed();
    if destination.starts_with(&url) || destination.starts_with(&address.script()) {
        return Ok(());
    }
    Err(SamlError::new(format!(
        "The {kind} was received at {url} instead of {destination}"
    )))
}

/// `_getAttributesByKeyName($keyName)`.
fn attributes(
    assertion: Assertion<'_>,
    key: &str,
) -> Result<Vec<(String, Vec<String>)>, SamlError> {
    let xml = assertion.xml;
    let mut attributes: Vec<(String, Vec<String>)> = Vec::new();
    for node in assertion.below(&[(SAML, "AttributeStatement"), (SAML, "Attribute")]) {
        let Some(name) = xml.attribute(node, key) else {
            continue;
        };
        if attributes.iter().any(|(known, _)| known == name) {
            return Err(SamlError::new(format!(
                "Found an Attribute element with duplicated {key}"
            )));
        }
        let values = xml.elements(node);
        let values = values.filter(|&value| xml.name(value).1 == "AttributeValue");
        attributes.push((
            name.to_owned(),
            values.map(|value| xml.text(value)).collect(),
        ));
    }
    Ok(attributes)
}
