//! `processSLO()` of `src/Saml2/Auth.php` of php-saml, with the checks of
//! `LogoutRequest.php` and `LogoutResponse.php`.

use super::response::{Failure, check_destination};
use super::settings::Settings;
use super::signature::{SignedQuery, private_key, sign_query, verify_query};
use super::url::{Address, redirect};
use super::xml::{SAML, SAMLP, XENC, Xml};
use super::{SamlError, encryption, is_empty, messages, time};

/// The parameters of the request.
#[derive(Clone, Debug, Default)]
pub struct Query {
    /// `SAMLRequest`.
    pub request: Option<String>,
    /// `SAMLResponse`.
    pub response: Option<String>,
    /// `RelayState`.
    pub state: Option<String>,
    /// `SigAlg`.
    pub algorithm: Option<String>,
    /// `Signature`.
    pub signature: Option<String>,
}

/// One of the two messages.
#[derive(Clone, Copy)]
enum Kind {
    Request,
    Response,
}

impl Kind {
    /// The name in the texts of php-saml.
    fn name(self) -> &'static str {
        match self {
            Self::Request => "Request",
            Self::Response => "Response",
        }
    }
}

/// `processSLO()`: the address for an answer to the identity provider, if it
/// asked to sign a user out. php-saml notes that a message is not valid, and
/// Kimai signs the user out in this case too.
///
/// # Errors
///
/// [`Failure::Invalid`] for an `Error` of php-saml, which means that the
/// request has no message of an identity provider: Kimai sends its own. Each
/// other failure stops the request.
pub fn process(
    settings: &Settings,
    address: &Address,
    query: &Query,
    new_id: &str,
    now: i64,
) -> Result<Option<String>, Failure> {
    let (kind, text) = match (&query.response, &query.request) {
        (Some(text), _) => (Kind::Response, text),
        (None, Some(text)) => (Kind::Request, text),
        (None, None) => {
            return Err(Failure::Invalid(SamlError::new(
                "SAML LogoutRequest/LogoutResponse not found. Only supported HTTP_REDIRECT Binding",
            )));
        }
    };
    let xml = Xml::parse(&messages::decode(text)).map_err(Failure::Thrown)?;
    let xml = xml.ok_or_else(|| {
        let message = format!("Logout{} could not be processed", kind.name());
        Failure::Invalid(SamlError::new(message))
    })?;
    if let Err(error) = check(settings, address, query, &xml, kind, now) {
        tracing::info!("A SAML logout message is not valid: {error}");
        return Ok(None);
    }
    if matches!(kind, Kind::Response) {
        return Ok(None);
    }
    let request = xml.attribute(xml.root(), "ID").unwrap_or_default();
    let message = messages::sign_out_response(settings, new_id, now, request);
    let state = query.state.as_deref();
    let is_signed = settings.security.signs_logout_responses;
    let url = settings.idp.logout_url.as_deref().unwrap_or_default();
    let url = send(
        settings,
        address,
        url,
        "SAMLResponse",
        &message,
        state,
        is_signed,
    );
    url.map(Some).map_err(Failure::Invalid)
}

/// The address that takes a message to the identity provider.
///
/// # Errors
///
/// The key or the address is not valid.
pub fn send(
    settings: &Settings,
    address: &Address,
    url: &str,
    parameter: &str,
    message: &str,
    state: Option<&str>,
    is_signed: bool,
) -> Result<String, SamlError> {
    let message = messages::encode(message)?;
    let mut parameters = vec![(parameter, message.as_str())];
    if let Some(state) = state {
        parameters.push(("RelayState", state));
    }
    let signature;
    if is_signed {
        signature = sign_query(settings, parameter, &message, state)?;
        parameters.push(("SigAlg", &settings.security.signature_algorithm));
        parameters.push(("Signature", &signature));
    }
    redirect(address, url, &parameters)
}

/// `isValid()` of the two messages.
fn check(
    settings: &Settings,
    address: &Address,
    query: &Query,
    xml: &Xml,
    kind: Kind,
    now: i64,
) -> Result<(), SamlError> {
    let name = kind.name();
    let error = |message: String| Err(SamlError::new(message));
    let root = xml.root();
    let element = format!("Logout{name}");
    if settings.is_strict {
        if settings.security.wants_valid_xml && !xml.is_valid() {
            return error(format!(
                "Invalid SAML Logout {name}. Not match the saml-schema-protocol-2.0.xsd"
            ));
        }
        if matches!(kind, Kind::Request)
            && let Some(end) = xml.attribute(root, "NotOnOrAfter")
            && time::parse(end)?.unwrap_or_default() <= now
        {
            return error("Could not validate timestamp: expired. Check system clock.".to_owned());
        }
        check_destination(xml, address, &element)?;
        let issuer = xml.path(&[(SAMLP, &element), (SAML, "Issuer")]);
        if let [issuer] = issuer.as_slice() {
            let issuer = xml.text(*issuer);
            if !is_empty(&issuer) && issuer != settings.idp.entity_id {
                return error(format!("Invalid issuer in the Logout {name}"));
            }
        }
        if settings.security.wants_signed_messages && query.signature.is_none() {
            return error(format!(
                "The Message of the Logout {name} is not signed and the SP requires it"
            ));
        }
    }
    if let Some(signature) = &query.signature {
        let (Some(message), None) = (match kind {
            Kind::Request => (query.request.as_deref(), query.response.as_deref()),
            Kind::Response => (query.response.as_deref(), query.request.as_deref()),
        }) else {
            return error("Both SAMLRequest and SAMLResponse provided".to_owned());
        };
        let query = SignedQuery {
            parameter: &format!("SAML{name}"),
            message,
            state: query.state.as_deref(),
            algorithm: query.algorithm.as_deref(),
            signature,
        };
        if !verify_query(&query, &settings.idp)? {
            return error(format!(
                "Signature validation failed. Logout {name} rejected"
            ));
        }
    }
    if matches!(kind, Kind::Request) {
        check_name(settings, xml)?;
    }
    Ok(())
}

/// `getNameId($request)`: a request has to name the user.
fn check_name(settings: &Settings, xml: &Xml) -> Result<(), SamlError> {
    let root = (SAMLP, "LogoutRequest");
    let encrypted = xml.path(&[root, (SAML, "EncryptedID"), (XENC, "EncryptedData")]);
    if let [data] = encrypted.as_slice() {
        if settings.sp.private_key.is_empty() {
            return Err(SamlError::new(
                "Private Key is required in order to decrypt the NameID, check settings",
            ));
        }
        encryption::decrypt(xml, *data, &private_key(settings)?)?;
    } else if xml.path(&[root, (SAML, "NameID")]).len() != 1 {
        return Err(SamlError::new("NameID not found in the Logout Request"));
    }
    Ok(())
}
