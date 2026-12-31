//! A port of [`SlovakiaBundle`](https://github.com/Enginecrafter77/kimai-slovak-plugin).
//!
//! The fields that an invoice needs in Slovakia, and a document for it.

use kimai_rs::configuration::SystemConfiguration;
use kimai_rs::customer::formatted_address;
use kimai_rs::doctrine::entity::{items, read, read_text, related};
use kimai_rs::invoice::document::Document;
use kimai_rs::invoice::model::Model;
use kimai_rs::own_field::{OwnField, Owner, value};
use kimai_rs::plugin::{Metadata, Plugin};
use php2rs_compatibility_tools::value::{Object, PhpArray, Thrown, Value, php_array};
use symfony_form::extension::core::types::text_type;
use twig::loader::CompiledEntry;

kimai_rs::plugin_templates!();

/// The values of the own fields of an entity, with a prefix.
fn own_values(values: &mut PhpArray, entity: &Object, prefix: &str) -> Result<(), Thrown> {
    for field in items(entity, "meta")? {
        let name = read_text(&field, "name")?;
        values.insert(format!("{prefix}.{name}").as_str(), value(&field)?);
    }
    Ok(())
}

/// `InvoiceIssuerHydrator`: the customer who makes the invoice.
fn issuer_values(values: &mut PhpArray, issuer: &Object) -> Result<(), Thrown> {
    for (name, property) in [
        ("issuer.name", "name"),
        ("issuer.company", "company"),
        ("issuer.vat_id", "vatId"),
    ] {
        values.insert(name, read(issuer, property)?);
    }
    let address = formatted_address(issuer)?;
    values.insert("issuer.address", address.map_or(Value::Null, Value::from));
    for (name, property) in [
        ("issuer.number", "number"),
        ("issuer.email", "email"),
        ("issuer.contact", "contact"),
    ] {
        values.insert(name, read(issuer, property)?);
    }
    own_values(values, issuer, "issuer.meta")
}

/// The plugin.
pub struct Slovakia;

impl Plugin for Slovakia {
    fn metadata(&self) -> Metadata {
        Metadata {
            id: "SlovakiaBundle",
            name: "Slovak Invoice Plugin",
            description: env!("CARGO_PKG_DESCRIPTION"),
            version: env!("CARGO_PKG_VERSION"),
            homepage: env!("CARGO_PKG_HOMEPAGE"),
        }
    }

    fn templates(&self) -> &'static [CompiledEntry] {
        templates::TEMPLATES
    }

    fn own_fields(
        &self,
        _: &SystemConfiguration,
        owner: Owner,
        _: &Object,
    ) -> Result<Vec<OwnField>, Thrown> {
        if owner != Owner::Customer {
            return Ok(Vec::new());
        }
        let field = |name, label: &str, help: &str, is_required| OwnField {
            label: Some(label.to_owned()),
            options: php_array!["label" => label, "help" => help],
            is_required,
            ..OwnField::new(name, text_type::CLASS)
        };
        Ok(vec![
            field("s_ico", "IČO", "IČO", true),
            field("s_dic", "DIČ", "DIČ", true),
            field(
                "s_registration",
                "Registrácia",
                "Registrácia právnickej osoby",
                false,
            ),
        ])
    }

    fn invoice_documents(&self) -> Vec<Document> {
        vec![Document::plugin(
            "Slovak.pdf.twig",
            "@Slovakia/invoices/Slovak.pdf.twig",
            include_str!("../templates/invoices/Slovak.pdf.twig"),
        )]
    }

    fn invoice_values(&self, model: &Model<'_>) -> Result<PhpArray, Thrown> {
        let mut values = PhpArray::new();
        own_values(&mut values, &model.template, "template.meta")?;
        if let Some(issuer) = related(&model.template, "customer")? {
            issuer_values(&mut values, &issuer)?;
        }
        Ok(values)
    }
}
