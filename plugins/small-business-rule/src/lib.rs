//! A port of [`SmallBusinessRuleBundle`](https://github.com/LiaraAlis/kimai2-SmallBusinessRuleBundle).
//!
//! The rule for small businesses in Germany and Austria: the invoices have no
//! tax, and a note tells the reason.
//!
//! Like the PHP plugin, it takes the lines of an invoice as they are, without
//! the rounding of each line, and shows no taxes even if the rule is off.

use std::any::Any;
use std::sync::Arc;

use kimai_rs::configuration::SystemConfiguration;
use kimai_rs::doctrine::entity::{read_text, write};
use kimai_rs::form::fields::YES_NO_TYPE;
use kimai_rs::form::invoice::INVOICE_TEMPLATE_FORM;
use kimai_rs::form::{FormContext, option};
use kimai_rs::invoice::calculator;
use kimai_rs::invoice::document::Document;
use kimai_rs::invoice::model::Model;
use kimai_rs::plugin::{Metadata, Plugin};
use kimai_rs::system_setting::{Section, Setting};
use kimai_rs::timesheet::money::round_money;
use kimai_rs::twig::translator::{Messages, RequestTranslator};
use php2rs_compatibility_tools::value::{PhpArray, Thrown, Value};
use symfony_form::exception::Error as FormError;
use symfony_form::form_builder_interface::FormBuilderInterface;
use symfony_form::form_type_extension_interface::{
    FormTypeExtensionInterface, FormTypeExtensionRef,
};
use symfony_translation_contracts::TranslatorInterface as _;
use symfony_validator::exception::Error;

kimai_rs::plugin_translations!();

const ENABLE: &str = "small_business_rule.enable";

/// `isSmallBusinessRule()`.
fn is_on(configuration: &SystemConfiguration) -> bool {
    configuration.find(ENABLE).is_truthy()
}

/// `InvoiceTemplateFormExtension`: a template has no tax.
struct TemplateExtension(Arc<FormContext>);

impl FormTypeExtensionInterface for TemplateExtension {
    fn get_extended_types(&self) -> Vec<String> {
        vec![INVOICE_TEMPLATE_FORM.to_owned()]
    }

    fn build_form(
        &self,
        builder: &dyn FormBuilderInterface,
        options: &PhpArray,
    ) -> Result<(), FormError> {
        if !is_on(&self.0.configuration) {
            return Ok(());
        }
        if let Some(template) = option(options, "data").as_object() {
            write(template, "vat", Value::Float(0.0))?;
        }
        builder.get("vat")?.set_disabled(true)
    }

    fn class(&self) -> &'static str {
        "KimaiPlugin\\SmallBusinessRuleBundle\\Form\\Extension\\InvoiceTemplateFormExtension"
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// The plugin.
pub struct SmallBusinessRule;

impl Plugin for SmallBusinessRule {
    fn metadata(&self) -> Metadata {
        Metadata {
            id: "SmallBusinessRuleBundle",
            name: "SmallBusinessRuleBundle",
            description: env!("CARGO_PKG_DESCRIPTION"),
            version: env!("CARGO_PKG_VERSION"),
            homepage: env!("CARGO_PKG_HOMEPAGE"),
        }
    }

    fn configuration(&self) -> Vec<(&'static str, Value)> {
        vec![(ENABLE, false.into())]
    }

    fn translations(&self) -> &'static [Messages] {
        TRANSLATIONS
    }

    fn change_system_settings(&self, sections: &mut Vec<Section>) -> Result<(), Error> {
        for section in sections {
            if section.name == "invoice" {
                let setting = Setting::new(ENABLE, YES_NO_TYPE).label(ENABLE);
                section.settings.push(setting.optional());
            }
        }
        Ok(())
    }

    fn form_extensions(&self, context: &Arc<FormContext>) -> Vec<FormTypeExtensionRef> {
        vec![Arc::new(TemplateExtension(Arc::clone(context)))]
    }

    /// `SmallBusinessCalculator`.
    fn change_invoice_sums(&self, model: &mut Model<'_>) -> Result<(), Thrown> {
        let name = read_text(&model.template, "calculator")?;
        if let Some(calculator) = calculator::find(&name) {
            model.items = calculator.lines(&model.records)?;
        }
        let currency = model.currency()?;
        let round = |amount| round_money(amount, Some(&currency));
        let subtotal = model.items.iter().fold(0.0, |sum, item| sum + item.rate);
        let sums = &mut model.sums;
        sums.taxes.clear();
        if is_on(model.configuration) {
            sums.tax = 0.0;
        }
        sums.subtotal = round(subtotal)?;
        sums.total = round(sums.subtotal + sums.tax)?;
        sums.time_worked = model.items.iter().map(|item| item.duration).sum();
        Ok(())
    }

    /// `InvoicePreRenderEventSubscriber`: the note comes before the terms of
    /// the payment.
    fn before_invoice(&self, model: &mut Model<'_>, _: &Document) -> Result<(), Thrown> {
        if !is_on(model.configuration) {
            return Ok(());
        }
        model.hides_zero_tax = true;
        let terms = read_text(&model.template, "paymentTerms")?;
        let language = read_text(&model.template, "language")?;
        let translator = RequestTranslator::new(language);
        let id = Some(&b"invoice.small_business_rule"[..]);
        let note = translator.trans(id, &PhpArray::new(), None, None)?;
        let note = note.to_string_lossy();
        if !terms.contains(&*note) {
            let terms = format!("{note}\n\n{terms}");
            write(&model.template, "paymentTerms", terms.into())?;
        }
        Ok(())
    }
}
