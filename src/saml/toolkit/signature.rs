//! `src/Saml2/Utils.php` and `src/Saml2/Auth.php` of php-saml: the signatures.

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use php2rs_compatibility_tools::hash::{Output, hash};
use php2rs_compatibility_tools::value::url::{rawurlencode, urlencode};
use rsa::pkcs1v15::{Signature, SigningKey, VerifyingKey};
use rsa::pkcs8::{DecodePrivateKey as _, DecodePublicKey as _};
use rsa::signature::{SignatureEncoding as _, Signer as _, Verifier as _};
use samael_crypto::{
    C14nAlgorithm, Certificate, DigestAlgorithm, PrivateKey, SignatureAlgorithm, SignaturePolicy,
    sign_xml, verify_and_extract_signed,
};
use uppsala::NodeId;

use super::messages::from_base64;
use super::settings::{IdentityProvider, Settings};
use super::xml::{DS, Xml};
use super::{SamlError, is_empty};

const RSA_SHA1: &str = "http://www.w3.org/2000/09/xmldsig#rsa-sha1";
const RSA_SHA256: &str = "http://www.w3.org/2001/04/xmldsig-more#rsa-sha256";
const RSA_SHA384: &str = "http://www.w3.org/2001/04/xmldsig-more#rsa-sha384";
const RSA_SHA512: &str = "http://www.w3.org/2001/04/xmldsig-more#rsa-sha512";
const ENVELOPED: &str = "http://www.w3.org/2000/09/xmldsig#enveloped-signature";
const EXCLUSIVE: &str = "http://www.w3.org/2001/10/xml-exc-c14n#";
/// `ALLOWED_CANONICALIZATION_METHODS`.
const CANONICAL_METHODS: [&str; 4] = [
    EXCLUSIVE,
    "http://www.w3.org/2001/10/xml-exc-c14n#WithComments",
    "http://www.w3.org/TR/2001/REC-xml-c14n-20010315",
    "http://www.w3.org/TR/2001/REC-xml-c14n-20010315#WithComments",
];
/// The bits of a key of an old identity provider. php-saml has no limit.
const MIN_KEY_BITS: usize = 1_024;

/// What php-saml permits: RSA with each of these hashes.
fn policy() -> SignaturePolicy {
    SignaturePolicy::default()
        .with_signature_algorithms([
            SignatureAlgorithm::RsaSha1,
            SignatureAlgorithm::RsaSha256,
            SignatureAlgorithm::RsaSha384,
            SignatureAlgorithm::RsaSha512,
        ])
        .with_digest_algorithms([
            DigestAlgorithm::Sha1,
            DigestAlgorithm::Sha256,
            DigestAlgorithm::Sha384,
            DigestAlgorithm::Sha512,
        ])
        .with_canonicalization_algorithms([
            C14nAlgorithm::Exclusive,
            C14nAlgorithm::ExclusiveWithComments,
            C14nAlgorithm::Inclusive,
            C14nAlgorithm::InclusiveWithComments,
        ])
        .with_min_rsa_bits(MIN_KEY_BITS)
}

/// `validateSign($xml, ...)` for all signatures of a document: what they
/// protect, as its own document. Only this document is safe to read, because
/// it is the text that was signed.
///
/// # Errors
///
/// A signature is not valid, or not one of the identity provider.
pub fn verify(xml: &Xml, text: &str, idp: &IdentityProvider) -> Result<Xml, SamlError> {
    let mut embedded = Vec::new();
    for signature in xml.named("Signature") {
        check_structure(xml, signature)?;
        for certificate in xml.named_below(signature, "X509Certificate") {
            embedded.push(xml.text(certificate));
        }
    }
    let read = |text: &String| Certificate::from_base64(text).ok();
    let certificates: Vec<_> = if idp.signing.is_empty() {
        // The message brings the certificate, and only its fingerprint is
        // known.
        let certificates = embedded.iter().filter_map(read);
        certificates
            .filter(|certificate| has_fingerprint(certificate, idp))
            .collect()
    } else {
        idp.signing.iter().filter_map(read).collect()
    };
    let signed = verify_and_extract_signed(text, &certificates, &policy()).map_err(|error| {
        tracing::info!("The signature of a SAML message is not valid: {error}");
        SamlError::new("Signature validation failed. SAML Response rejected")
    })?;
    Xml::parse(signed.xml())?
        .ok_or_else(|| SamlError::new("Signature validation failed. SAML Response rejected"))
}

/// `calculateX509Fingerprint($cert, $algorithm)` against the setting.
fn has_fingerprint(certificate: &Certificate, idp: &IdentityProvider) -> bool {
    let algorithm = match idp.fingerprint_algorithm.as_str() {
        algorithm @ ("sha256" | "sha384" | "sha512") => algorithm,
        _ => "sha1",
    };
    let wanted = idp.fingerprint.replace(':', "").to_lowercase();
    let own = hash(algorithm.as_bytes(), certificate.as_der(), Output::Hex);
    !is_empty(&wanted) && own.is_ok_and(|own| own.as_bytes() == wanted.as_bytes())
}

/// `validateSignatureStructure($signatureNode)`.
fn check_structure(xml: &Xml, signature: NodeId) -> Result<(), SamlError> {
    let one = |node: NodeId, name: &str| match xml.children(node, DS, name).as_slice() {
        [child] => Some(*child),
        _ => None,
    };
    let algorithm = |node: NodeId| xml.attribute(node, "Algorithm").unwrap_or_default();
    let error = |message: &str| Err(SamlError::new(message));

    let Some(info) = one(signature, "SignedInfo") else {
        return error("Invalid Signature structure");
    };
    if one(signature, "SignatureValue").is_none() {
        return error("Invalid Signature structure");
    }
    for key in xml.children(signature, DS, "KeyInfo") {
        let mut names = xml.elements(key).map(|child| xml.name(child).1);
        if names.any(|name| ["RetrievalMethod", "EncryptedKey"].contains(&name)) {
            return error("Unsupported KeyInfo in the Signature");
        }
    }
    let method = one(info, "CanonicalizationMethod");
    if !method.is_some_and(|method| CANONICAL_METHODS.contains(&algorithm(method))) {
        return error("Unsupported CanonicalizationMethod in the Signature");
    }
    let method = one(info, "SignatureMethod");
    if !method.is_some_and(|method| is_supported(algorithm(method))) {
        return error("Unsupported signing algorithm.");
    }
    let Some(reference) = one(info, "Reference") else {
        return error("Unexpected number of Reference nodes found for signature");
    };
    let transforms = xml.children(reference, DS, "Transforms");
    if one(reference, "DigestMethod").is_none()
        || one(reference, "DigestValue").is_none()
        || transforms.len() > 1
    {
        return error("Invalid Reference structure in the Signature");
    }
    for transform in transforms
        .into_iter()
        .flat_map(|transforms| xml.children(transforms, DS, "Transform"))
    {
        let algorithm = algorithm(transform);
        if algorithm != ENVELOPED && !CANONICAL_METHODS.contains(&algorithm) {
            return error("Unsupported Transform in the Signature");
        }
    }
    Ok(())
}

fn is_supported(algorithm: &str) -> bool {
    [RSA_SHA1, RSA_SHA256, RSA_SHA384, RSA_SHA512].contains(&algorithm)
}

/// The query that a signature protects: the message, the state and the
/// algorithm.
fn signed_query(
    parameter: &str,
    message: &str,
    state: Option<&str>,
    algorithm: &str,
    is_raw: bool,
) -> String {
    let encode = |text: &str| {
        let text = if is_raw {
            rawurlencode(text.as_bytes())
        } else {
            urlencode(text.as_bytes())
        };
        String::from_utf8_lossy(&text).into_owned()
    };
    let state = state.map_or_else(String::new, |state| {
        format!("&RelayState={}", encode(state))
    });
    let message = encode(message);
    format!("{parameter}={message}{state}&SigAlg={}", encode(algorithm))
}

/// `buildMessageSignature($message, $relayState, $algorithm, $parameter)`: the
/// value of the parameter `Signature`.
///
/// # Errors
///
/// The private key is missing or wrong.
pub fn sign_query(
    settings: &Settings,
    parameter: &str,
    message: &str,
    state: Option<&str>,
) -> Result<String, SamlError> {
    if settings.sp.private_key.is_empty() {
        let kind = parameter.trim_start_matches("SAML");
        return Err(SamlError::new(format!(
            "Trying to sign the SAML {kind} but can't load the SP private key"
        )));
    }
    let algorithm = settings.security.signature_algorithm.as_str();
    let is_raw = settings.security.uses_raw_encoding;
    let query = signed_query(parameter, message, state, algorithm, is_raw);
    let key = private_key(settings)?;
    let der = key.to_pkcs8_der().map_err(|error| {
        SamlError::new(format!("The private key of the SP is not valid: {error}"))
    })?;
    let key = rsa::PrivateKey::from_pkcs8_der(der.as_ref())
        .map_err(|_| SamlError::new("The private key of the SP is not a key of RSA"))?;
    let query = query.as_bytes();
    let signature = match algorithm {
        RSA_SHA1 => SigningKey::<sha1::Sha1>::new(key).try_sign(query),
        RSA_SHA256 => SigningKey::<sha2::Sha256>::new(key).try_sign(query),
        RSA_SHA384 => SigningKey::<sha2::Sha384>::new(key).try_sign(query),
        RSA_SHA512 => SigningKey::<sha2::Sha512>::new(key).try_sign(query),
        _ => return Err(SamlError::new("Invalid Key Type")),
    };
    let signature = signature.map_err(|error| SamlError::new(error.to_string()))?;
    Ok(STANDARD.encode(signature.to_bytes()))
}

/// The parameters of a signed query.
#[derive(Clone, Copy, Debug)]
pub struct SignedQuery<'a> {
    /// `SAMLRequest` or `SAMLResponse`.
    pub parameter: &'a str,
    pub message: &'a str,
    pub state: Option<&'a str>,
    pub algorithm: Option<&'a str>,
    pub signature: &'a str,
}

/// `validateBinarySign($parameter, $_GET, $idpData)`.
///
/// # Errors
///
/// The settings have no certificate, or the algorithm is not one of RSA.
pub fn verify_query(query: &SignedQuery<'_>, idp: &IdentityProvider) -> Result<bool, SamlError> {
    let kind = query.parameter.trim_start_matches("SAML");
    if idp.signing.is_empty() {
        return Err(SamlError::new(format!(
            "In order to validate the sign on the Logout {kind}, the x509cert of the IdP is required"
        )));
    }
    let algorithm = query.algorithm.unwrap_or(RSA_SHA1);
    if !is_supported(algorithm) {
        return Err(SamlError::new(format!(
            "Invalid signAlg in the received Logout {kind}"
        )));
    }
    let text = signed_query(
        query.parameter,
        query.message,
        query.state,
        algorithm,
        false,
    );
    let signature = from_base64(query.signature);
    let Ok(signature) = Signature::try_from(signature.as_slice()) else {
        return Ok(false);
    };
    let is_valid = |certificate: &String| {
        let key = public_key(certificate)?;
        let text = text.as_bytes();
        match algorithm {
            RSA_SHA1 => VerifyingKey::<sha1::Sha1>::new(key).verify(text, &signature),
            RSA_SHA256 => VerifyingKey::<sha2::Sha256>::new(key).verify(text, &signature),
            RSA_SHA384 => VerifyingKey::<sha2::Sha384>::new(key).verify(text, &signature),
            _ => VerifyingKey::<sha2::Sha512>::new(key).verify(text, &signature),
        }
        .ok()
    };
    Ok(idp.signing.iter().any(|text| is_valid(text).is_some()))
}

/// The key of a certificate in base64.
pub(super) fn public_key(certificate: &str) -> Option<rsa::PublicKey> {
    let certificate = Certificate::from_base64(certificate).ok()?;
    let key = certificate.public_key().ok()?.to_spki_der().ok()?;
    rsa::PublicKey::from_public_key_der(&key).ok()
}

/// The private key of this program.
///
/// # Errors
///
/// The setting is not a key.
pub(super) fn private_key(settings: &Settings) -> Result<PrivateKey, SamlError> {
    PrivateKey::from_pem(settings.sp.private_key.as_bytes())
        .map_err(|error| SamlError::new(format!("The private key of the SP is not valid: {error}")))
}

/// `addSign($xml, $key, $cert)`: signs the metadata.
///
/// # Errors
///
/// The key or an algorithm is not valid.
pub fn sign_metadata(xml: &str, id: &str, settings: &Settings) -> Result<String, SamlError> {
    let security = &settings.security;
    let signature = format!(
        r##"<ds:Signature xmlns:ds="{DS}"><ds:SignedInfo><ds:CanonicalizationMethod Algorithm="{EXCLUSIVE}"/><ds:SignatureMethod Algorithm="{method}"/><ds:Reference URI="#{id}"><ds:Transforms><ds:Transform Algorithm="{ENVELOPED}"/><ds:Transform Algorithm="{EXCLUSIVE}"/></ds:Transforms><ds:DigestMethod Algorithm="{digest}"/><ds:DigestValue></ds:DigestValue></ds:Reference></ds:SignedInfo><ds:SignatureValue></ds:SignatureValue><ds:KeyInfo><ds:X509Data><ds:X509Certificate>{certificate}</ds:X509Certificate></ds:X509Data></ds:KeyInfo></ds:Signature>"##,
        method = super::messages::escape(&security.signature_algorithm),
        digest = super::messages::escape(&security.digest_algorithm),
        certificate = settings.sp.certificate,
    );
    // The signature is the first element in the root, which gets the id.
    let error = || SamlError::new("Error parsing xml string");
    let root = xml.find("<md:").ok_or_else(error)?;
    let end = xml
        .get(root..)
        .and_then(|rest| rest.find('>'))
        .ok_or_else(error)?
        + root;
    let (head, body) = xml.split_at(end);
    let body = body.strip_prefix('>').ok_or_else(error)?;
    let xml = format!("{head} ID=\"{id}\">{signature}{body}");
    sign_xml(&xml, &private_key(settings)?, &policy())
        .map_err(|error| SamlError::new(format!("The metadata cannot be signed: {error}")))
}
