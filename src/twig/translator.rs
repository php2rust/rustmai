//! `translator`: the messages of Symfony, of the bundles and of the
//! application, in the locale of one request.

use std::sync::{Arc, OnceLock};

use php2rs_compatibility_tools::value::{PhpArray, PhpString, Thrown, Value};
use symfony_form::translations as form;
use symfony_security_core::translations as security;
use symfony_translation::Translator;
use symfony_translation::loader::{ArrayLoader, XliffFileLoader};
use symfony_translation_contracts::TranslatorInterface;
use symfony_validator::translations as validator;
use symfony_yaml::Flags;

use crate::plugin::plugins;
use crate::{constants, locales};

/// The format, the locale, the domain and the text of a file.
pub type Messages = (&'static str, &'static str, &'static str, &'static str);

/// The files that `build.rs` found.
mod files {
    use super::Messages;

    include!(concat!(env!("OUT_DIR"), "/translations.rs"));
}

/// The placeholder of the product name in the texts of the application.
const SOFTWARE: &str = "%software%";

/// The domain of the messages about values that are not valid.
const VALIDATORS: &str = "validators";

/// The name of the XLIFF loader.
const XLIFF: &str = "xlf";
/// The name of the loader for the messages of a YAML file. The port of the
/// YAML loader reads only files, and these texts are in the program.
const YAML: &str = "yml";

/// The catalogues. All requests share them, because each locale is parsed
/// when it is first used.
fn catalogues() -> Result<&'static Translator, Thrown> {
    static CATALOGUES: OnceLock<Result<Translator, Thrown>> = OnceLock::new();
    CATALOGUES.get_or_init(load).as_ref().map_err(Thrown::clone)
}

/// Registers the files. A later file replaces the messages of an earlier one.
fn load() -> Result<Translator, Thrown> {
    let translator = Translator::new(locales::DEFAULT, None, None, false, PhpArray::new())?;
    translator.add_loader(XLIFF, Arc::new(XliffFileLoader::default()));
    translator.add_loader(YAML, Arc::new(ArrayLoader));
    translator.set_fallback_locales(&[locales::DEFAULT])?;
    let validators = validator::CATALOGUES
        .iter()
        .chain(form::CATALOGUES)
        .map(|(locale, text)| (XLIFF, *locale, VALIDATORS, *text));
    let security = security::CATALOGUES
        .iter()
        .map(|(locale, text)| (XLIFF, *locale, security::DOMAIN, *text));
    let plugins = plugins().iter().flat_map(|plugin| plugin.translations());
    let files = files::BUNDLES.iter().chain(plugins);
    let files = files.chain(files::APPLICATION).copied();
    for (format, locale, domain, text) in validators.chain(security).chain(files) {
        let resource = if format == YAML {
            symfony_yaml::parse(text.as_bytes(), Flags::default()).map_err(|error| {
                let message = format!("{domain}.{locale}.yml: {error}");
                Thrown::new("RuntimeException", message, 0)
            })?
        } else {
            Value::from(text)
        };
        translator.add_resource(format, resource, locale, Some(domain))?;
    }
    Ok(translator)
}

/// The translator whose current locale is that of a request.
#[derive(Debug, Clone)]
pub struct RequestTranslator {
    locale: String,
}

impl RequestTranslator {
    /// The translator for a locale.
    pub const fn new(locale: String) -> Self {
        Self { locale }
    }
}

impl TranslatorInterface for RequestTranslator {
    fn trans(
        &self,
        id: Option<&[u8]>,
        parameters: &PhpArray,
        domain: Option<&str>,
        locale: Option<&str>,
    ) -> Result<PhpString, Thrown> {
        let locale = locale.or(Some(&self.locale));
        let mut parameters = parameters.clone();
        parameters.insert(SOFTWARE, Value::from(constants::SOFTWARE));
        catalogues()?.trans(id, &parameters, domain, locale)
    }

    fn get_locale(&self) -> String {
        self.locale.clone()
    }
}
