//! `src/Saml2/Metadata.php` of php-saml: what an identity provider has to know
//! about this program.

use super::messages::escape;
use super::settings::Settings;
use super::xml::{DS, Xml};
use super::{SamlError, signature, time};

/// `TIME_VALID`: two days.
const VALID_SECONDS: i64 = 172_800;
/// `TIME_CACHED`: one week.
const CACHE_SECONDS: i64 = 604_800;

/// `getSPMetadata()`. The id is for the signature.
///
/// # Errors
///
/// The settings want a signature and have no valid key.
pub fn metadata(settings: &Settings, id: &str, now: i64) -> Result<String, SamlError> {
    let certificate = settings.sp.certificate.as_str();
    let mut metadata = template(settings, now);
    if !certificate.is_empty() {
        let xml = Xml::parse(&metadata)?.ok_or_else(|| SamlError::new("Error parsing metadata"))?;
        metadata = xml.pretty();
    }
    if settings.security.signs_metadata {
        if settings.sp.private_key.is_empty() {
            return Err(SamlError::new("SP Private key not found."));
        }
        if certificate.is_empty() {
            return Err(SamlError::new("SP Public cert not found."));
        }
        metadata = signature::sign_metadata(&metadata, id, settings)?;
    }
    Ok(metadata)
}

/// `addX509KeyDescriptors($metadata, $cert, $wantsEncrypted)`.
fn key_descriptors(settings: &Settings) -> String {
    let certificate = &settings.sp.certificate;
    if certificate.is_empty() {
        return String::new();
    }
    let security = &settings.security;
    let is_for_encryption = security.wants_encrypted_name_id || security.wants_encrypted_assertions;
    let uses = ["signing", "encryption"].into_iter();
    let descriptors = uses
        .take(if is_for_encryption { 2 } else { 1 })
        .map(|usage| {
            format!(
                r#"<md:KeyDescriptor use="{usage}"><ds:KeyInfo xmlns:ds="{DS}"><ds:X509Data><ds:X509Certificate>{certificate}</ds:X509Certificate></ds:X509Data></ds:KeyInfo></md:KeyDescriptor>"#
            )
        });
    descriptors.collect::<Vec<_>>().concat()
}

/// `builder($sp, $authnsign, $wsign, ...)`.
fn template(settings: &Settings, now: i64) -> String {
    let sp = &settings.sp;
    let logout = sp.logout.as_ref().map_or_else(String::new, |logout| {
        format!(
            r#"        <md:SingleLogoutService Binding="{}"
                                Location="{}" />
"#,
            escape(&logout.binding),
            escape(&logout.url),
        )
    });
    format!(
        r#"<?xml version="1.0"?>
<md:EntityDescriptor xmlns:md="urn:oasis:names:tc:SAML:2.0:metadata"
                     validUntil="{valid}"
                     cacheDuration="PT{CACHE_SECONDS}S"
                     entityID="{entity}">
    <md:SPSSODescriptor AuthnRequestsSigned="{signs}" WantAssertionsSigned="{wants}" protocolSupportEnumeration="urn:oasis:names:tc:SAML:2.0:protocol">{keys}
{logout}        <md:NameIDFormat>{format}</md:NameIDFormat>
        <md:AssertionConsumerService Binding="{binding}"
                                     Location="{url}"
                                     index="1" />{attributes}
    </md:SPSSODescriptor>{organizations}{contacts}
</md:EntityDescriptor>"#,
        valid = time::to_text(now + VALID_SECONDS),
        entity = escape(&sp.entity_id),
        signs = settings.security.signs_requests,
        wants = settings.security.wants_signed_assertions,
        keys = key_descriptors(settings),
        format = escape(&sp.name_id_format),
        binding = escape(&sp.consumer.binding),
        url = escape(&sp.consumer.url),
        attributes = attributes(settings),
        organizations = organizations(settings),
        contacts = contacts(settings),
    )
}

fn attributes(settings: &Settings) -> String {
    let Some(service) = &settings.sp.attributes else {
        return String::new();
    };
    let description = service.description.as_ref().map_or_else(String::new, |text| {
        let text = escape(text);
        format!("            <md:ServiceDescription xml:lang=\"en\">{text}</md:ServiceDescription>\n")
    });
    let requested = service.requested.iter().map(|attribute| {
        let optional = |name: &str, value: Option<&String>| {
            value.map_or_else(String::new, |value| {
                format!(" {name}=\"{}\"", escape(value))
            })
        };
        let required = attribute
            .is_required
            .map(|is_required| is_required.to_string());
        format!(
            "            <md:RequestedAttribute Name=\"{}\"{}{}{} />",
            escape(&attribute.name),
            optional("NameFormat", attribute.format.as_ref()),
            optional("FriendlyName", attribute.friendly_name.as_ref()),
            optional("isRequired", required.as_ref()),
        )
    });
    let requested: Vec<_> = requested.collect();
    format!(
        r#"
        <md:AttributeConsumingService index="1">
            <md:ServiceName xml:lang="en">{name}</md:ServiceName>
{description}{requested}
        </md:AttributeConsumingService>"#,
        name = escape(&service.name),
        requested = requested.join("\n"),
    )
}

fn organizations(settings: &Settings) -> String {
    let organizations = &settings.organizations;
    if organizations.is_empty() {
        return String::new();
    }
    let kinds = ["Name", "DisplayName", "URL"];
    let lines = kinds.iter().flat_map(|kind| {
        organizations.iter().map(move |organization| {
            let text = match *kind {
                "Name" => &organization.name,
                "DisplayName" => &organization.display_name,
                _ => &organization.url,
            };
            let (language, text) = (escape(&organization.language), escape(text));
            format!("       <md:Organization{kind} xml:lang=\"{language}\">{text}</md:Organization{kind}>\n")
        })
    });
    let lines: String = lines.collect();
    format!("\n    <md:Organization>\n{lines}    </md:Organization>")
}

fn contacts(settings: &Settings) -> String {
    let contacts = settings.contacts.iter().map(|contact| {
        format!(
            r#"
    <md:ContactPerson contactType="{}">
        <md:GivenName>{}</md:GivenName>
        <md:EmailAddress>{}</md:EmailAddress>
    </md:ContactPerson>"#,
            escape(&contact.kind),
            escape(&contact.given_name),
            escape(&contact.email),
        )
    });
    contacts.collect()
}
