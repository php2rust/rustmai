//! `src/Saml2/Settings.php` of php-saml: the data of this program (SP) and of
//! the identity provider (`IdP`).

use php2rs_compatibility_tools::value::filter::{FILTER_VALIDATE_URL, filter_var};
use php2rs_compatibility_tools::value::{Key, PhpArray, Value};

use super::{NAMEID_UNSPECIFIED, SamlError, is_empty};

const BINDING_HTTP_POST: &str = "urn:oasis:names:tc:SAML:2.0:bindings:HTTP-POST";
const BINDING_HTTP_REDIRECT: &str = "urn:oasis:names:tc:SAML:2.0:bindings:HTTP-Redirect";
const RSA_SHA256: &str = "http://www.w3.org/2001/04/xmldsig-more#rsa-sha256";
const SHA256: &str = "http://www.w3.org/2001/04/xmlenc#sha256";
const CONTACT_TYPES: [&str; 5] = ["technical", "support", "administrative", "billing", "other"];

/// The settings of a connection.
#[derive(Clone, Debug)]
pub struct Settings {
    /// Whether messages must obey all rules.
    pub is_strict: bool,
    pub base_url: String,
    pub sp: ServiceProvider,
    pub idp: IdentityProvider,
    pub security: Security,
    pub contacts: Vec<Contact>,
    pub organizations: Vec<Organization>,
}

/// The data of this program.
#[derive(Clone, Debug)]
pub struct ServiceProvider {
    pub entity_id: String,
    /// `assertionConsumerService`.
    pub consumer: Endpoint,
    /// `attributeConsumingService`.
    pub attributes: Option<AttributeService>,
    /// `singleLogoutService`.
    pub logout: Option<Endpoint>,
    pub name_id_format: String,
    /// The certificate in base64, or an empty text.
    pub certificate: String,
    /// The private key as PEM, or an empty text.
    pub private_key: String,
}

/// An address for messages.
#[derive(Clone, Debug)]
pub struct Endpoint {
    pub url: String,
    pub binding: String,
}

/// The attributes that this program wants.
#[derive(Clone, Debug)]
pub struct AttributeService {
    pub name: String,
    pub description: Option<String>,
    pub requested: Vec<RequestedAttribute>,
}

/// An attribute that this program wants.
#[derive(Clone, Debug)]
pub struct RequestedAttribute {
    pub name: String,
    pub format: Option<String>,
    pub friendly_name: Option<String>,
    pub is_required: Option<bool>,
}

/// The data of the identity provider.
#[derive(Clone, Debug)]
pub struct IdentityProvider {
    pub entity_id: String,
    pub sign_on_url: String,
    pub logout_url: Option<String>,
    /// The certificates in base64 that can sign.
    pub signing: Vec<String>,
    /// The certificate in base64 for what this program encrypts.
    pub encryption: String,
    pub fingerprint: String,
    pub fingerprint_algorithm: String,
}

/// What must be signed or encrypted.
#[derive(Clone, Debug)]
#[expect(clippy::struct_excessive_bools, reason = "each one is a setting")]
pub struct Security {
    pub is_name_id_encrypted: bool,
    /// `None` for no request of a context.
    pub requested_context: Option<Vec<String>>,
    pub signs_requests: bool,
    pub signs_logout_requests: bool,
    pub signs_logout_responses: bool,
    pub signs_metadata: bool,
    pub wants_signed_messages: bool,
    pub wants_signed_assertions: bool,
    pub wants_name_id: bool,
    pub wants_encrypted_assertions: bool,
    pub wants_encrypted_name_id: bool,
    pub wants_valid_xml: bool,
    pub signature_algorithm: String,
    pub digest_algorithm: String,
    /// `lowercaseUrlencoding`.
    pub uses_raw_encoding: bool,
}

/// A person of the installation.
#[derive(Clone, Debug)]
pub struct Contact {
    pub kind: String,
    pub given_name: String,
    pub email: String,
}

/// The owner of the installation in one language.
#[derive(Clone, Debug)]
pub struct Organization {
    pub language: String,
    pub name: String,
    pub display_name: String,
    pub url: String,
}

impl Settings {
    /// `new Settings($settings)`.
    ///
    /// # Errors
    ///
    /// A setting is missing or wrong. The message names all of them.
    pub fn new(settings: &PhpArray) -> Result<Self, SamlError> {
        let sp = array(settings, "sp");
        let idp = array(settings, "idp");
        let security = array(settings, "security").unwrap_or_default();
        let mut errors = Vec::new();
        if settings.is_empty() {
            return Err(SamlError::new("Invalid array settings: invalid_syntax"));
        }
        check_sp(sp.as_ref(), &security, &mut errors);
        check_contacts(settings, &mut errors);
        check_idp(idp.as_ref(), &security, &mut errors);
        if !errors.is_empty() {
            let errors = errors.join(", ");
            return Err(SamlError::new(format!("Invalid array settings: {errors}")));
        }
        Ok(Self {
            is_strict: flag(settings, "strict", true),
            base_url: text(settings, "baseurl"),
            sp: service_provider(&sp.unwrap_or_default()),
            idp: identity_provider(&idp.unwrap_or_default()),
            security: self::security(&security),
            contacts: contacts(settings),
            organizations: organizations(settings),
        })
    }
}

fn service_provider(sp: &PhpArray) -> ServiceProvider {
    let attributes = array(sp, "attributeConsumingService").map(|service| {
        let requested = array(&service, "requestedAttributes").unwrap_or_default();
        let requested = requested.values().filter_map(Value::as_array);
        AttributeService {
            name: optional(&service, "serviceName").unwrap_or_else(|| "Service".to_owned()),
            description: optional(&service, "serviceDescription"),
            requested: requested
                .map(|attribute| RequestedAttribute {
                    name: text(attribute, "name"),
                    format: optional(attribute, "nameFormat"),
                    friendly_name: optional(attribute, "friendlyName"),
                    is_required: value(attribute, "isRequired").map(Value::is_truthy),
                })
                .collect(),
        }
    });
    let endpoint = |name: &str, binding: &str| {
        array(sp, name).map(|service| Endpoint {
            url: text(&service, "url"),
            binding: optional(&service, "binding").unwrap_or_else(|| binding.to_owned()),
        })
    };
    ServiceProvider {
        entity_id: text(sp, "entityId"),
        consumer: endpoint("assertionConsumerService", BINDING_HTTP_POST).unwrap_or(Endpoint {
            url: String::new(),
            binding: BINDING_HTTP_POST.to_owned(),
        }),
        attributes,
        logout: endpoint("singleLogoutService", BINDING_HTTP_REDIRECT),
        name_id_format: optional(sp, "NameIDFormat")
            .unwrap_or_else(|| NAMEID_UNSPECIFIED.to_owned()),
        certificate: certificate(&text(sp, "x509cert")),
        private_key: private_key(&text(sp, "privateKey")),
    }
}

fn identity_provider(idp: &PhpArray) -> IdentityProvider {
    let url = |name: &str| array(idp, name).and_then(|service| optional(&service, "url"));
    let several = array(idp, "x509certMulti").unwrap_or_default();
    let several = |name: &str| -> Vec<String> {
        let list = array(&several, name).unwrap_or_default();
        list.values()
            .map(|value| certificate(&string(value)))
            .collect()
    };
    let own = certificate(&text(idp, "x509cert"));
    let mut signing = several("signing");
    if signing.is_empty() && !own.is_empty() {
        signing.push(own.clone());
    }
    IdentityProvider {
        entity_id: text(idp, "entityId"),
        sign_on_url: url("singleSignOnService").unwrap_or_default(),
        logout_url: url("singleLogoutService").filter(|url| !is_empty(url)),
        signing,
        encryption: several("encryption").into_iter().next().unwrap_or(own),
        fingerprint: text(idp, "certFingerprint"),
        fingerprint_algorithm: optional(idp, "certFingerprintAlgorithm")
            .unwrap_or_else(|| "sha1".to_owned()),
    }
}

fn security(security: &PhpArray) -> Security {
    let requested_context = match value(security, "requestedAuthnContext") {
        Some(Value::Bool(false)) => None,
        Some(Value::Array(contexts)) => Some(contexts.values().map(string).collect()),
        // An empty list stands for the context of php-saml itself.
        _ => Some(Vec::new()),
    };
    let is_on = |name: &str| flag(security, name, false);
    let algorithm =
        |name: &str, default: &str| optional(security, name).unwrap_or_else(|| default.to_owned());
    Security {
        is_name_id_encrypted: is_on("nameIdEncrypted"),
        requested_context,
        signs_requests: is_on("authnRequestsSigned"),
        signs_logout_requests: is_on("logoutRequestSigned"),
        signs_logout_responses: is_on("logoutResponseSigned"),
        signs_metadata: is_on("signMetadata"),
        wants_signed_messages: is_on("wantMessagesSigned"),
        wants_signed_assertions: is_on("wantAssertionsSigned"),
        wants_name_id: flag(security, "wantNameId", true),
        wants_encrypted_assertions: is_on("wantAssertionsEncrypted"),
        wants_encrypted_name_id: is_on("wantNameIdEncrypted"),
        wants_valid_xml: flag(security, "wantXMLValidation", true),
        signature_algorithm: algorithm("signatureAlgorithm", RSA_SHA256),
        digest_algorithm: algorithm("digestAlgorithm", SHA256),
        uses_raw_encoding: is_on("lowercaseUrlencoding"),
    }
}

fn contacts(settings: &PhpArray) -> Vec<Contact> {
    let contacts = array(settings, "contactPerson").unwrap_or_default();
    let contacts = contacts.iter().filter_map(|(kind, contact)| {
        let contact = contact.as_array()?;
        Some(Contact {
            kind: key(kind),
            given_name: text(contact, "givenName"),
            email: text(contact, "emailAddress"),
        })
    });
    contacts.collect()
}

fn organizations(settings: &PhpArray) -> Vec<Organization> {
    let organizations = array(settings, "organization").unwrap_or_default();
    let organizations = organizations.iter().filter_map(|(language, organization)| {
        let organization = organization.as_array()?;
        Some(Organization {
            language: key(language),
            name: text(organization, "name"),
            display_name: text(organization, "displayname"),
            url: text(organization, "url"),
        })
    });
    organizations.collect()
}

/// The first part of `checkSPSettings($settings)`.
fn check_sp(sp: Option<&PhpArray>, security: &PhpArray, errors: &mut Vec<&str>) {
    let Some(sp) = sp.filter(|sp| !sp.is_empty()) else {
        errors.push("sp_not_found");
        return;
    };
    if is_empty(&text(sp, "entityId")) {
        errors.push("sp_entityId_not_found");
    }
    let url = |name: &str| array(sp, name).and_then(|service| optional(&service, "url"));
    match url("assertionConsumerService").filter(|url| !is_empty(url)) {
        None => errors.push("sp_acs_not_found"),
        Some(url) if !is_url(&url) => errors.push("sp_acs_url_invalid"),
        Some(_) => {}
    }
    if url("singleLogoutService").is_some_and(|url| !is_url(&url)) {
        errors.push("sp_sls_url_invalid");
    }
    let needs_key = [
        "authnRequestsSigned",
        "logoutRequestSigned",
        "logoutResponseSigned",
        "wantAssertionsEncrypted",
        "wantNameIdEncrypted",
    ];
    let needs_key = needs_key.iter().any(|name| flag(security, name, false));
    if needs_key && (is_empty(&text(sp, "privateKey")) || is_empty(&text(sp, "x509cert"))) {
        errors.push("sp_certs_not_found_and_required");
    }
}

/// The second part of `checkSPSettings($settings)`.
fn check_contacts(settings: &PhpArray, errors: &mut Vec<&str>) {
    let contacts = contacts(settings);
    if contacts
        .iter()
        .any(|contact| !CONTACT_TYPES.contains(&contact.kind.as_str()))
    {
        errors.push("contact_type_invalid");
    }
    if contacts
        .iter()
        .any(|contact| is_empty(&contact.given_name) || is_empty(&contact.email))
    {
        errors.push("contact_not_enough_data");
    }
    if organizations(settings).iter().any(|organization| {
        let texts = [
            &organization.name,
            &organization.display_name,
            &organization.url,
        ];
        texts.into_iter().any(|text| is_empty(text))
    }) {
        errors.push("organization_not_enough_data");
    }
}

/// `checkIdPSettings($settings)`.
fn check_idp(idp: Option<&PhpArray>, security: &PhpArray, errors: &mut Vec<&str>) {
    let Some(idp) = idp.filter(|idp| !idp.is_empty()) else {
        errors.push("idp_not_found");
        return;
    };
    if is_empty(&text(idp, "entityId")) {
        errors.push("idp_entityId_not_found");
    }
    let url = |name: &str| {
        let url = array(idp, name).and_then(|service| optional(&service, "url"));
        url.filter(|url| !is_empty(url))
    };
    match url("singleSignOnService") {
        None => errors.push("idp_sso_not_found"),
        Some(url) if !is_url(&url) => errors.push("idp_sso_url_invalid"),
        Some(_) => {}
    }
    if url("singleLogoutService").is_some_and(|url| !is_url(&url)) {
        errors.push("idp_slo_url_invalid");
    }
    let several = array(idp, "x509certMulti").unwrap_or_default();
    let has_several = |name: &str| array(&several, name).is_some_and(|list| !list.is_empty());
    let has_certificate = !is_empty(&text(idp, "x509cert"));
    let has_fingerprint = !is_empty(&text(idp, "certFingerprint"));
    if !has_certificate && !has_fingerprint && !has_several("signing") {
        errors.push("idp_cert_or_fingerprint_not_found_and_required");
    }
    if flag(security, "nameIdEncrypted", false) && !has_certificate && !has_several("encryption") {
        errors.push("idp_cert_not_found_and_required");
    }
}

/// `filter_var($url, FILTER_VALIDATE_URL)`.
pub fn is_url(url: &str) -> bool {
    filter_var(&Value::from(url), FILTER_VALIDATE_URL, &Value::Null)
        .is_ok_and(|value| value.is_truthy())
}

/// `formatCert($cert, false)`: the base64 text of a certificate.
fn certificate(text: &str) -> String {
    const START: &str = "-----BEGIN CERTIFICATE-----";
    const END: &str = "-----END CERTIFICATE-----";
    let text = match text.split_once(START) {
        Some((_, rest)) => rest.split_once(END).map_or("", |(text, _)| text),
        None => text,
    };
    without_spaces(text)
}

/// `formatPrivateKey($key)`: the key as PEM.
fn private_key(text: &str) -> String {
    if is_empty(text) {
        return String::new();
    }
    let kinds = ["PRIVATE KEY", "RSA PRIVATE KEY"];
    let found = kinds.into_iter().find_map(|kind| {
        let (_, rest) = text.split_once(&format!("-----BEGIN {kind}-----"))?;
        let (body, _) = rest.split_once(&format!("-----END {kind}-----"))?;
        Some((kind, body))
    });
    // A key without the first and the last line is one of PKCS#1.
    let (kind, body) = found.unwrap_or(("RSA PRIVATE KEY", text));
    let body = without_spaces(body);
    let lines: Vec<_> = body
        .as_bytes()
        .chunks(64)
        .map(String::from_utf8_lossy)
        .collect();
    format!(
        "-----BEGIN {kind}-----\n{}\n-----END {kind}-----\n",
        lines.join("\n")
    )
}

fn without_spaces(text: &str) -> String {
    text.chars()
        .filter(|char| !matches!(char, '\r' | '\n' | '\t' | ' '))
        .collect()
}

/// `$array[$name]` if `isset($array[$name])`.
fn value<'a>(array: &'a PhpArray, name: &str) -> Option<&'a Value> {
    array.get(&Key::from(name)).filter(|value| !value.is_null())
}

fn array(array: &PhpArray, name: &str) -> Option<PhpArray> {
    value(array, name).and_then(Value::as_array).cloned()
}

fn flag(array: &PhpArray, name: &str, default: bool) -> bool {
    value(array, name).map_or(default, Value::is_truthy)
}

fn optional(array: &PhpArray, name: &str) -> Option<String> {
    value(array, name).map(string)
}

fn text(array: &PhpArray, name: &str) -> String {
    optional(array, name).unwrap_or_default()
}

fn string(value: &Value) -> String {
    let text = value.to_php_string().unwrap_or_default();
    text.to_string_lossy().into_owned()
}

fn key(key: &Key) -> String {
    String::from_utf8_lossy(&key.bytes()).into_owned()
}
