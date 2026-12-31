//! `src/Saml2/AuthnRequest.php`, `LogoutRequest.php` and `LogoutResponse.php`
//! of php-saml: the messages that this program sends.

use std::io::{Read as _, Write as _};

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use flate2::Compression;
use flate2::read::DeflateDecoder;
use flate2::write::DeflateEncoder;
use php2rs_compatibility_tools::hash::{Output, hash};
use php2rs_compatibility_tools::value::html::htmlspecialchars;
use php2rs_compatibility_tools::value::random::random_bytes;

use super::settings::Settings;
use super::{NAMEID_ENCRYPTED, NAMEID_ENTITY, NAMEID_UNSPECIFIED, SamlError, encryption, time};

const PASSWORD_CONTEXT: &str = "urn:oasis:names:tc:SAML:2.0:ac:classes:PasswordProtectedTransport";
/// The length of a message that is not compressed. A longer one is an attack.
const MAX_MESSAGE_LENGTH: u64 = 1_000_000;

/// `htmlspecialchars($text, ENT_QUOTES)`.
pub(super) fn escape(text: &str) -> String {
    String::from_utf8_lossy(&htmlspecialchars(text.as_bytes())).into_owned()
}

/// `generateUniqueID()`: the id of a message.
///
/// # Errors
///
/// The system has no random numbers.
pub fn new_id() -> Result<String, SamlError> {
    let bytes = random_bytes(20).map_err(|_| SamlError::new("Could not gather random data"))?;
    let hash = hash(b"sha1", &bytes, Output::Hex).unwrap_or_default();
    Ok(format!(
        "ONELOGIN_{}",
        String::from_utf8_lossy(hash.as_bytes())
    ))
}

/// `new AuthnRequest($settings)`: asks for a sign-in.
pub fn sign_in_request(settings: &Settings, id: &str, now: i64) -> String {
    let sp = &settings.sp;
    let mut organizations = settings.organizations.iter();
    let organization = organizations
        .clone()
        .find(|organization| organization.language == "en-US")
        .or_else(|| organizations.next());
    let provider = organization.map_or_else(String::new, |organization| {
        let name = escape(&organization.display_name);
        format!("    ProviderName=\"{name}\"")
    });
    let format = if settings.security.wants_encrypted_name_id {
        NAMEID_ENCRYPTED
    } else {
        &sp.name_id_format
    };
    let format = escape(format);
    let context = match settings.security.requested_context.as_deref() {
        None => String::new(),
        Some([]) => format!(
            r#"
    <samlp:RequestedAuthnContext Comparison="exact">
        <saml:AuthnContextClassRef>{PASSWORD_CONTEXT}</saml:AuthnContextClassRef>
    </samlp:RequestedAuthnContext>"#
        ),
        Some(contexts) => {
            let contexts = contexts.iter().map(|context| {
                let context = escape(context);
                format!(
                    "        <saml:AuthnContextClassRef>{context}</saml:AuthnContextClassRef>\n"
                )
            });
            let contexts: String = contexts.collect();
            format!(
                "    <samlp:RequestedAuthnContext Comparison=\"exact\">\n{contexts}    </samlp:RequestedAuthnContext>"
            )
        }
    };
    format!(
        r#"<samlp:AuthnRequest
    xmlns:samlp="urn:oasis:names:tc:SAML:2.0:protocol"
    xmlns:saml="urn:oasis:names:tc:SAML:2.0:assertion"
    ID="{id}"
    Version="2.0"
{provider}
    IssueInstant="{now}"
    Destination="{destination}"
    ProtocolBinding="{binding}"
    AssertionConsumerServiceURL="{url}">
    <saml:Issuer>{issuer}</saml:Issuer>
    <samlp:NameIDPolicy
        Format="{format}"
        AllowCreate="true" />{context}
</samlp:AuthnRequest>"#,
        now = time::to_text(now),
        destination = escape(&settings.idp.sign_on_url),
        binding = escape(&sp.consumer.binding),
        url = escape(&sp.consumer.url),
        issuer = escape(&sp.entity_id),
    )
}

/// `new LogoutRequest($settings, null, $nameId, $sessionIndex)`: tells the
/// identity provider that a user signs out.
///
/// # Errors
///
/// The name cannot be encrypted.
pub fn sign_out_request(
    settings: &Settings,
    id: &str,
    now: i64,
    name: &str,
    session_index: Option<&str>,
) -> Result<String, SamlError> {
    let own_format = settings.sp.name_id_format.as_str();
    let (name, format) = if super::is_empty(name) {
        (settings.idp.entity_id.as_str(), NAMEID_ENTITY)
    } else {
        (name, own_format)
    };
    let format = if format == NAMEID_UNSPECIFIED {
        String::new()
    } else {
        format!(" Format=\"{}\"", escape(format))
    };
    let mut name = format!("<saml:NameID{format}>{}</saml:NameID>", escape_text(name));
    if settings.security.is_name_id_encrypted {
        name = encryption::encrypt_name(&name, &settings.idp.encryption)?;
    }
    let session_index = session_index.map_or_else(String::new, |index| {
        format!("<samlp:SessionIndex>{}</samlp:SessionIndex>", escape(index))
    });
    let logout_url = settings.idp.logout_url.as_deref().unwrap_or_default();
    Ok(format!(
        r#"<samlp:LogoutRequest
    xmlns:samlp="urn:oasis:names:tc:SAML:2.0:protocol"
    xmlns:saml="urn:oasis:names:tc:SAML:2.0:assertion"
    ID="{id}"
    Version="2.0"
    IssueInstant="{now}"
    Destination="{destination}">
    <saml:Issuer>{issuer}</saml:Issuer>
    {name}
    {session_index}
</samlp:LogoutRequest>"#,
        now = time::to_text(now),
        destination = escape(logout_url),
        issuer = escape(&settings.sp.entity_id),
    ))
}

/// `build($inResponseTo)`: tells the identity provider that a user signed out
/// as it asked.
pub fn sign_out_response(settings: &Settings, id: &str, now: i64, request: &str) -> String {
    let logout_url = settings.idp.logout_url.as_deref().unwrap_or_default();
    format!(
        r#"<samlp:LogoutResponse xmlns:samlp="urn:oasis:names:tc:SAML:2.0:protocol"
                  xmlns:saml="urn:oasis:names:tc:SAML:2.0:assertion"
                  ID="{id}"
                  Version="2.0"
                  IssueInstant="{now}"
                  Destination="{destination}"
                  InResponseTo="{request}"
                  >
    <saml:Issuer>{issuer}</saml:Issuer>
    <samlp:Status>
        <samlp:StatusCode Value="urn:oasis:names:tc:SAML:2.0:status:Success" />
    </samlp:Status>
</samlp:LogoutResponse>"#,
        now = time::to_text(now),
        destination = escape(logout_url),
        request = escape(request),
        issuer = escape(&settings.sp.entity_id),
    )
}

/// The text of an element as `saveXML()` writes it.
fn escape_text(text: &str) -> String {
    let text = text.replace('&', "&amp;").replace('<', "&lt;");
    text.replace('>', "&gt;").replace('\r', "&#13;")
}

/// `base64_encode(gzdeflate($message))`: a message for the query of a URL.
///
/// # Errors
///
/// The message cannot be compressed.
pub fn encode(message: &str) -> Result<String, SamlError> {
    let mut encoder = DeflateEncoder::new(Vec::new(), Compression::default());
    let compressed = encoder
        .write_all(message.as_bytes())
        .and_then(|()| encoder.finish());
    let compressed = compressed.map_err(|error| SamlError::new(error.to_string()))?;
    Ok(STANDARD.encode(compressed))
}

/// The message in the query of a URL, compressed or not.
pub(super) fn decode(message: &str) -> String {
    let bytes = from_base64(message);
    let mut text = Vec::new();
    let decoder = DeflateDecoder::new(bytes.as_slice());
    let is_compressed = decoder
        .take(MAX_MESSAGE_LENGTH)
        .read_to_end(&mut text)
        .is_ok();
    let text = if is_compressed && !text.is_empty() {
        text
    } else {
        bytes
    };
    String::from_utf8(text).unwrap_or_default()
}

/// `base64_decode($text)`: it leaves out the characters that are not of the
/// alphabet.
pub(super) fn from_base64(text: &str) -> Vec<u8> {
    use base64::alphabet;
    use base64::engine::{DecodePaddingMode, GeneralPurpose, GeneralPurposeConfig};
    let options = GeneralPurposeConfig::new()
        .with_decode_padding_mode(DecodePaddingMode::Indifferent)
        .with_decode_allow_trailing_bits(true);
    let is_known = |byte: &u8| byte.is_ascii_alphanumeric() || matches!(byte, b'+' | b'/');
    let bytes: Vec<u8> = text.bytes().filter(is_known).collect();
    GeneralPurpose::new(&alphabet::STANDARD, options)
        .decode(bytes)
        .unwrap_or_default()
}
