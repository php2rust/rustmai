//! `src/Saml2/Utils.php` of php-saml: `decryptElement()` and the encrypted
//! name of `generateNameId()`.

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use cbc::cipher::block_padding::Pkcs7;
use cbc::cipher::{BlockModeEncrypt as _, KeyIvInit as _};
use getrandom::SysRng;
use php2rs_compatibility_tools::value::random::random_bytes;
use rsa::Oaep;
use samael_crypto::{
    ContentEncryptionAlgorithm, KeyTransportParams, PrivateKey, decode_encrypted_value,
    decrypt_assertion_key_info, decrypt_assertion_value_bytes,
};
use uppsala::NodeId;

use super::SamlError;
use super::signature::public_key;
use super::xml::{DS, SAML, XENC, Xml};

const AES128_CBC: &str = "http://www.w3.org/2001/04/xmlenc#aes128-cbc";
const RSA_OAEP: &str = "http://www.w3.org/2001/04/xmlenc#rsa-oaep-mgf1p";
const RSA_1_5: &str = "http://www.w3.org/2001/04/xmlenc#rsa-1_5";
const ENCRYPTED_KEY: &str = "http://www.w3.org/2001/04/xmlenc#EncryptedKey";
const XENC11: &str = "http://www.w3.org/2009/xmlenc11#";
/// The length of the key and of the blocks of AES-128.
const AES128_LENGTH: i64 = 16;
/// The namespaces that an encrypted element can use without a declaration.
const PREFIXES: [(&str, &str); 3] = [
    ("saml", SAML),
    ("saml2", SAML),
    ("xsi", "http://www.w3.org/2001/XMLSchema-instance"),
];

/// Decrypts an element `EncryptedData`: the element in it, as its own
/// document.
///
/// # Errors
///
/// An algorithm is not permitted, or the key is another one. The message of
/// the second does not tell what was wrong, because that helps an attacker.
pub fn decrypt(xml: &Xml, data: NodeId, key: &PrivateKey) -> Result<Xml, SamlError> {
    let method = xml.children(data, XENC, "EncryptionMethod");
    let method = method
        .first()
        .and_then(|&node| xml.attribute(node, "Algorithm"));
    let method = method.ok_or_else(|| SamlError::new("Unknown algorithm"))?;
    let content = ContentEncryptionAlgorithm::from_uri(method).ok_or_else(|| {
        SamlError::new(format!(
            "Data encryption algorithm is not allowed: '{method}'. Enable the allowCBCEncryption security setting to accept it"
        ))
    })?;
    let encrypted_key = encrypted_key(xml, data)?;
    let method = xml.children(encrypted_key, XENC, "EncryptionMethod");
    let algorithm_of = |node: NodeId| xml.attribute(node, "Algorithm");
    let transport = method.first().copied().and_then(algorithm_of);
    let transport = transport.ok_or_else(|| SamlError::new("Unknown algorithm"))?;
    if transport == RSA_1_5 {
        return Err(SamlError::new(
            "RSA-1.5 key transport is disabled (Bleichenbacher risk); set allowRSA15KeyTransport = true to opt in. Enable the allowRSA15KeyTransport security setting to accept it",
        ));
    }
    let option = |namespace: &str, name: &str| {
        let options = method
            .iter()
            .flat_map(|&node| xml.children(node, namespace, name));
        options.into_iter().next()
    };
    let label = option(XENC, "OAEPparams").map(|node| xml.text(node));
    let digest = option(DS, "DigestMethod").and_then(algorithm_of);
    let mask = option(XENC11, "MGF").and_then(algorithm_of);
    let parameters = KeyTransportParams::new(transport)
        .with_digest_method(digest)
        .with_oaep_params(label.as_deref())
        .with_mgf(mask);
    let cipher = |node: NodeId| {
        let value = xml.below(node, &[(XENC, "CipherData"), (XENC, "CipherValue")]);
        value
            .first()
            .map_or_else(String::new, |&node| xml.text(node))
    };
    let text = decrypt_assertion_key_info(&cipher(encrypted_key), &parameters, key)
        .and_then(|secret| {
            let value = decode_encrypted_value(&cipher(data))?;
            decrypt_assertion_value_bytes(&value, content, secret.as_ref())
        })
        .ok()
        .and_then(|text| String::from_utf8(text.as_ref().to_vec()).ok());
    text.and_then(|text| element(&text))
        .ok_or_else(|| SamlError::new("Failure decrypting Data"))
}

/// `locateKeyInfo($objKey)`: the element `EncryptedKey` for some data.
fn encrypted_key(xml: &Xml, data: NodeId) -> Result<NodeId, SamlError> {
    for info in xml.children(data, DS, "KeyInfo") {
        for child in xml.elements(info) {
            match xml.name(child).1 {
                "EncryptedKey" => return Ok(child),
                "RetrievalMethod" if xml.attribute(child, "Type") == Some(ENCRYPTED_KEY) => {
                    let uri = xml.attribute(child, "URI").unwrap_or_default();
                    let Some(id) = uri.strip_prefix('#') else {
                        continue;
                    };
                    let mut keys = xml.named("EncryptedKey").into_iter();
                    let key = keys.find(|&key| xml.attribute(key, "Id") == Some(id));
                    return key.ok_or_else(|| {
                        let message = format!("Unable to locate EncryptedKey with @Id='{id}'.");
                        SamlError::new(message)
                    });
                }
                _ => {}
            }
        }
    }
    Err(SamlError::new(
        "Could not locate <dsig:KeyInfo> for the encrypted key.",
    ))
}

/// Reads a decrypted element. Some identity providers leave out the
/// declaration of a namespace, because the document around the element has it.
fn element(text: &str) -> Option<Xml> {
    let text = text.trim_start();
    if let Ok(Some(xml)) = Xml::parse(text) {
        return Some(xml);
    }
    let end = text.find(|char: char| char.is_whitespace() || matches!(char, '>' | '/'))?;
    let (name, rest) = text.split_at_checked(end)?;
    let start = rest.split('>').next()?;
    let missing = PREFIXES
        .iter()
        .filter(|(prefix, _)| !start.contains(&format!("xmlns:{prefix}=")))
        .map(|(prefix, namespace)| format!(" xmlns:{prefix}=\"{namespace}\""));
    let missing: String = missing.collect();
    Xml::parse(&format!("{name}{missing}{rest}")).ok().flatten()
}

/// The element `EncryptedID` with an element `NameID`, for the certificate of
/// the identity provider.
///
/// # Errors
///
/// The certificate has no key of RSA, or the system has no random numbers.
pub fn encrypt_name(name: &str, certificate: &str) -> Result<String, SamlError> {
    let failure = |message: &str| SamlError::new(format!("Failure encrypting Data: {message}"));
    let key = public_key(certificate).ok_or_else(|| failure("the certificate is not valid"))?;
    let random = || random_bytes(AES128_LENGTH).map_err(|_| failure("no random numbers"));
    let (secret, start) = (random()?, random()?);
    let cipher = cbc::Encryptor::<aes::Aes128>::new_from_slices(&secret, &start)
        .map_err(|_| failure("the length of the key is wrong"))?;
    let text = cipher.encrypt_padded_vec::<Pkcs7>(name.as_bytes());
    let text = STANDARD.encode([start, text].concat());
    let secret = key.encrypt(&mut SysRng, Oaep::<sha1::Sha1>::new(), &secret);
    let secret = STANDARD.encode(secret.map_err(|error| failure(&error.to_string()))?);
    Ok(format!(
        r#"<saml:EncryptedID><xenc:EncryptedData xmlns:xenc="{XENC}" xmlns:dsig="{DS}" Type="http://www.w3.org/2001/04/xmlenc#Element"><xenc:EncryptionMethod Algorithm="{AES128_CBC}"/><dsig:KeyInfo xmlns:dsig="{DS}"><xenc:EncryptedKey><xenc:EncryptionMethod Algorithm="{RSA_OAEP}"/><xenc:CipherData><xenc:CipherValue>{secret}</xenc:CipherValue></xenc:CipherData></xenc:EncryptedKey></dsig:KeyInfo>
   <xenc:CipherData>
      <xenc:CipherValue>{text}</xenc:CipherValue>
   </xenc:CipherData>
</xenc:EncryptedData></saml:EncryptedID>"#
    ))
}
