//! `Form/`: the form for the rules, and the help in the form of a record.

use std::any::Any;
use std::sync::Arc;

use kimai_rs::doctrine::entity::id_of;
use kimai_rs::doctrine::mapping::TEAM;
use kimai_rs::doctrine::{RequestDatabase, entity};
use kimai_rs::form::fields::YES_NO_TYPE;
use kimai_rs::form::timesheet::{
    TIMESHEET_ADMIN_EDIT_FORM, TIMESHEET_API_EDIT_FORM, TIMESHEET_EDIT_FORM,
};
use kimai_rs::form::{FormContext, option, query, set_defaults};
use kimai_rs::timesheet::record::Timesheet;
use php2rs_compatibility_tools::value::{Object, PhpArray, Thrown, Value, php_array};
use php2rs_doctrine_orm::run_now::run_now;
use symfony_doctrine_bridge::form::types::entity_type;
use symfony_form::exception::Error;
use symfony_form::extension::core::types::{choice_type, collection_type, integer_type};
use symfony_form::form_builder_interface::FormBuilderInterface;
use symfony_form::form_interface::FormRef;
use symfony_form::form_type_extension_interface::FormTypeExtensionInterface;
use symfony_form::form_type_interface::FormTypeInterface;
use symfony_form::form_view::FormViewRef;
use symfony_options_resolver::OptionsResolver;
use symfony_translation_contracts::TranslatorInterface as _;
use symfony_validator::constraint::Constraint;
use symfony_validator::constraints::Common;
use symfony_validator::constraints::count::{Count, CountOptions};
use symfony_validator::constraints::not_null::NotNull;
use symfony_validator::constraints::range::{Range, RangeOptions};
use symfony_validator::exception::Error as ValidatorError;
use symfony_validator::validator::ConstraintObject;

use crate::calculator::review_of;
use crate::policy::{MAX_RULES, Mode, Policy, Rule};

/// `SettingsType::class`.
pub(crate) const SETTINGS_TYPE: &str = "KimaiPlugin\\AutomaticBreaksBundle\\Form\\SettingsType";
const RULE_TYPE: &str = "KimaiPlugin\\AutomaticBreaksBundle\\Form\\RuleType";
/// The most minutes in a field: one week.
const MAX_MINUTES: i64 = 10080;
const MINUTE: i64 = 60;

fn refused(error: &ValidatorError) -> Error {
    Error::php(Thrown::new("LogicException", error.to_string(), 0))
}

fn range(min: i64) -> Result<Arc<dyn Constraint>, Error> {
    let range = Range::new(RangeOptions {
        min: min.into(),
        max: MAX_MINUTES.into(),
        ..RangeOptions::default()
    });
    Ok(Arc::new(range.map_err(|error| refused(&error))?))
}

/// The types of a form with settings.
fn defaults(resolver: &OptionsResolver) -> Result<(), Error> {
    let domain = ("translation_domain", "messages".into());
    set_defaults(resolver, [domain, ("data_class", Value::Null.into())])
}

/// `RuleType`: a threshold, a break and how much of it counts.
pub(crate) struct RuleType;

impl FormTypeInterface for RuleType {
    fn class(&self) -> &'static str {
        RULE_TYPE
    }

    fn build_form(&self, builder: &dyn FormBuilderInterface, _: &PhpArray) -> Result<(), Error> {
        let mode = php_array![
            "label" => "automatic_breaks.mode",
            "help" => "automatic_breaks.help.mode",
            "choices" => php_array![
                "automatic_breaks.mode.capped" => "capped",
                "automatic_breaks.mode.fixed" => "fixed",
            ],
            "empty_data" => "fixed",
        ];
        builder.add("mode".into(), Some(choice_type::CLASS), mode)?;
        for (name, label, min) in [("threshold", "threshold", 1), ("break", "total", 0)] {
            let not_null = NotNull::new(None, Common::default());
            let data = format!("data-rule-{name}");
            let field = php_array![
                "label" => format!("automatic_breaks.{label}"),
                "help" => format!("automatic_breaks.help.{label}"),
                "constraints" => ConstraintObject::list(&[Arc::new(not_null), range(min)?]),
                "attr" => php_array!["min" => min, "max" => MAX_MINUTES, data => ""],
            ];
            builder.add(name.into(), Some(integer_type::CLASS), field)?;
        }
        Ok(())
    }

    fn configure_options(&self, resolver: &OptionsResolver) -> Result<(), Error> {
        defaults(resolver)
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// `SettingsType`.
pub(crate) struct SettingsType(pub(crate) Arc<FormContext>);

impl FormTypeInterface for SettingsType {
    fn class(&self) -> &'static str {
        SETTINGS_TYPE
    }

    fn build_form(&self, builder: &dyn FormBuilderInterface, _: &PhpArray) -> Result<(), Error> {
        let enabled = php_array!["label" => "active", "help" => "automatic_breaks.help.enabled"];
        builder.add("enabled".into(), Some(YES_NO_TYPE), enabled)?;
        let count = Count::new(CountOptions {
            min: Some(1),
            max: i64::try_from(MAX_RULES).ok(),
            ..CountOptions::default()
        });
        let count = count.map_err(|error| refused(&error))?;
        let rules = php_array![
            "entry_type" => RULE_TYPE,
            "entry_options" => php_array!["label" => false],
            "allow_add" => true,
            "allow_delete" => true,
            "constraints" => ConstraintObject::list(&[Arc::new(count)]),
            "label" => false,
        ];
        builder.add("rules".into(), Some(collection_type::CLASS), rules)?;
        for (name, label, min) in [
            ("maximumWork", "maximum", 0),
            ("resetGap", "reset", 0),
            ("workdayGap", "workday", 1),
        ] {
            let field = php_array![
                "label" => format!("automatic_breaks.{label}"),
                "help" => format!("automatic_breaks.help.{label}"),
                "constraints" => ConstraintObject::list(&[range(min)?]),
                "attr" => php_array!["min" => min, "max" => MAX_MINUTES],
            ];
            builder.add(name.into(), Some(integer_type::CLASS), field)?;
        }
        let teams = query(&self.0, |context| {
            let mut builder = context.database.manager()?.create_query_builder();
            builder
                .select(vec!["team".into()])?
                .from(TEAM, "team", None)?
                .order_by("team.name", Some("ASC".into()))?;
            Ok(builder)
        });
        let teams = php_array![
            "class" => TEAM,
            "choice_label" => "name",
            "choice_translation_domain" => false,
            "label" => "automatic_breaks.excluded",
            "help" => "automatic_breaks.help.excluded",
            "multiple" => true,
            "required" => false,
            "query_builder" => teams,
        ];
        builder.add("excludedTeams".into(), Some(entity_type::CLASS), teams)?;
        Ok(())
    }

    fn configure_options(&self, resolver: &OptionsResolver) -> Result<(), Error> {
        defaults(resolver)
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// `PolicyDataMapper::toForm($policy)`: the form has minutes and teams.
pub(crate) fn form_data(policy: &Policy, database: &RequestDatabase) -> Result<PhpArray, Thrown> {
    let rules = policy.rules.iter().map(|rule| {
        Value::from(php_array![
            "threshold" => rule.threshold / MINUTE,
            "break" => rule.pause / MINUTE,
            "mode" => match rule.mode {
                Mode::Fixed => "fixed",
                Mode::Capped => "capped",
            },
        ])
    });
    let teams = if policy.excluded_teams.is_empty() {
        Vec::new()
    } else {
        let ids = PhpArray::list(policy.excluded_teams.iter().copied().map(Value::from));
        let repository = database.manager()?.get_repository(TEAM)?;
        run_now(repository.find_by(&php_array!["id" => ids], None, None, None))?
    };
    Ok(php_array![
        "enabled" => policy.enabled,
        "rules" => PhpArray::list(rules),
        "maximumWork" => policy.maximum_work / MINUTE,
        "resetGap" => policy.reset_gap / MINUTE,
        "workdayGap" => policy.workday_gap / MINUTE,
        "excludedTeams" => PhpArray::list(teams.into_iter().map(Value::Object)),
    ])
}

/// The seconds of a field with minutes.
fn seconds(data: &PhpArray, name: &str) -> Option<i64> {
    match option(data, name) {
        Value::Int(minutes @ 0..=MAX_MINUTES) => Some(minutes * MINUTE),
        _ => None,
    }
}

fn rule(data: &PhpArray) -> Option<Rule> {
    let mode = match entity::text(&option(data, "mode")).as_deref() {
        Some("fixed") | None => Mode::Fixed,
        Some("capped") => Mode::Capped,
        Some(_) => return None,
    };
    Some(Rule {
        threshold: seconds(data, "threshold")?,
        pause: seconds(data, "break")?,
        mode,
    })
}

/// `PolicyDataMapper::fromForm($values)`. Without a result, the values do not
/// fit together.
pub(crate) fn policy(data: &Value) -> Option<Policy> {
    let data = data.as_array()?;
    let rules = option(data, "rules");
    let rules = rules.as_array()?.values();
    let mut rules = rules
        .map(|values| rule(values.as_array()?))
        .collect::<Option<Vec<_>>>()?;
    rules.sort_by_key(|rule| rule.threshold);
    let teams = entity::collection_items(&option(data, "excludedTeams")).ok()?;
    let id = |team: &Object| id_of(team).ok()?;
    let policy = Policy {
        rules,
        enabled: option(data, "enabled").is_truthy(),
        maximum_work: seconds(data, "maximumWork")?,
        reset_gap: seconds(data, "resetGap")?,
        workday_gap: seconds(data, "workdayGap")?,
        excluded_teams: teams.iter().map(id).collect::<Option<_>>()?,
    };
    policy.check().ok()
}

/// `BreakHelpExtension`: a text below the break that the plugin calculated.
pub(crate) struct BreakHelp(pub(crate) Arc<FormContext>);

impl FormTypeExtensionInterface for BreakHelp {
    fn get_extended_types(&self) -> Vec<String> {
        let forms = [
            TIMESHEET_EDIT_FORM,
            TIMESHEET_ADMIN_EDIT_FORM,
            TIMESHEET_API_EDIT_FORM,
        ];
        forms.map(str::to_owned).into()
    }

    fn finish_view(&self, view: &FormViewRef, form: &FormRef, _: &PhpArray) -> Result<(), Error> {
        let children = view.children();
        let field = children.iter().find(|(name, _)| name == "break");
        let (Some((_, field)), Some(record)) = (field, Timesheet::of(&form.get_data()?)) else {
            return Ok(());
        };
        let Some(needs_review) = review_of(&record)? else {
            return Ok(());
        };
        let text = |key: &str| {
            let text = Some(key.as_bytes());
            let text = self.0.translator.trans(text, &PhpArray::new(), None, None);
            text.map(|text| text.to_string_lossy().into_owned())
        };
        let mut help = text("automatic_breaks.editable")?;
        if needs_review {
            help = format!("{help} {}", text("automatic_breaks.review")?);
        }
        field.set_var("help", help.into());
        Ok(())
    }

    fn class(&self) -> &'static str {
        "KimaiPlugin\\AutomaticBreaksBundle\\Form\\BreakHelpExtension"
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}
