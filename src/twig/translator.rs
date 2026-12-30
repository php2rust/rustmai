//! `translator`: the messages of Symfony, of the theme and of the
//! application, in the locale of one request.

use std::sync::{Arc, OnceLock};

use php2rs_compatibility_tools::value::{PhpArray, PhpString, Thrown, Value};
use symfony_form::translations as form;
use symfony_security_core::translations as security;
use symfony_translation::Translator;
use symfony_translation::loader::XliffFileLoader;
use symfony_translation_contracts::TranslatorInterface;
use symfony_validator::translations as validator;

use crate::{constants, locales};

/// The files that `build.rs` found.
mod files {
    /// The locale, the domain and the XLIFF text of a file.
    pub type Messages = (&'static str, &'static str, &'static str);

    include!(concat!(env!("OUT_DIR"), "/translations.rs"));
}

/// The placeholder of the product name in the texts of the application.
const SOFTWARE: &str = "%software%";

/// The domain of the messages about values that are not valid.
const VALIDATORS: &str = "validators";

/// The name of the XLIFF loader.
const XLIFF: &str = "xlf";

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
    translator.set_fallback_locales(&[locales::DEFAULT])?;
    let validators = validator::CATALOGUES
        .iter()
        .chain(form::CATALOGUES)
        .map(|(locale, text)| (*locale, VALIDATORS, *text));
    let security = security::CATALOGUES
        .iter()
        .map(|(locale, text)| (*locale, security::DOMAIN, *text));
    let files = files::THEME.iter().chain(files::APPLICATION).copied();
    for (locale, domain, text) in validators.chain(security).chain(files) {
        translator.add_resource(XLIFF, Value::from(text), locale, Some(domain))?;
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
