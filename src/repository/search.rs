//! `src/Repository/Search/SearchHelper.php`: the conditions of a search.

use php2rs_compatibility_tools::value::{Thrown, Value};
use php2rs_doctrine_orm::query::expr::{Andx, Join};
use php2rs_doctrine_orm::query_builder::QueryBuilder;

use crate::search_term::{SearchTerm, SearchTermPart};

/// Not the backslash: `MySQL` would read `ESCAPE '\'` as a text without an end.
const LIKE_ESCAPE: &str = " ESCAPE '!'";

/// The custom fields of an entity.
#[derive(Debug, Clone, Copy)]
pub struct MetaFields {
    pub class: &'static str,
    /// The property of the entity with the fields.
    pub property: &'static str,
    /// The property of that class with the owner.
    pub owner: &'static str,
}

/// Where a search looks (`SearchConfiguration`).
pub struct Configuration {
    /// The fields for the usual words, with their alias.
    pub fields: &'static [&'static str],
    /// The custom fields, if the entity has them.
    pub meta: Option<MetaFields>,
}

/// `%$value%`, with the wildcards of the value as usual characters.
fn contains(value: &str) -> String {
    let escaped = value
        .replace('!', "!!")
        .replace('%', "!%")
        .replace('_', "!_");
    format!("%{escaped}%")
}

/// The condition for one custom field.
fn meta_condition(
    builder: &mut QueryBuilder,
    meta: MetaFields,
    part: &SearchTermPart,
    name: &str,
    index: usize,
) -> Result<Andx, Thrown> {
    let root = builder.get_root_alias()?;
    let expr = builder.expr();
    let (alias, parameter) = (format!("meta{index}"), format!(":metaName{index}"));
    let has_name = || expr.eq(format!("{alias}.name"), parameter.as_str());
    let field = format!("{alias}.value");
    let is_missing = {
        let MetaFields { class, owner, .. } = meta;
        let other = format!("metaNotExists{index}");
        format!(
            "NOT EXISTS(SELECT {other} FROM {class} {other} \
             WHERE {other}.{owner} = {root}.id AND {other}.name = {parameter})"
        )
    };

    builder.left_join(
        &format!("{root}.{}", meta.property),
        &alias,
        Some(Join::WITH),
        Some(Value::from(has_name())),
        None,
    )?;
    let and = expr.and_x(Vec::new())?;
    match part.term.as_str() {
        "*" => {
            and.add(has_name())?.add(expr.is_not_null(&field))?;
        }
        "~" => {
            and.add(is_missing)?;
        }
        "" => {
            let is_empty = expr.and_x(vec![has_name().into(), expr.is_null(&field).into()])?;
            and.add(expr.or_x(vec![is_empty.into(), is_missing.into()])?)?;
        }
        term => {
            let value = format!("metaValue{index}");
            let pattern = format!(":{value}{LIKE_ESCAPE}");
            and.add(has_name())?;
            if part.is_excluded {
                let is_other = expr.not_like(&field, pattern);
                and.add(expr.or_x(vec![expr.is_null(&field).into(), is_other.into()])?)?;
            } else {
                and.add(expr.like(&field, pattern))?;
            }
            builder.set_parameter(value, contains(term), None);
        }
    }
    builder.set_parameter(format!("metaName{index}"), name, None);
    Ok(and)
}

/// `addSearchTerm($qb, $query)`.
///
/// # Errors
///
/// The query builder has no root alias.
pub fn add_search_term(
    builder: &mut QueryBuilder,
    configuration: &Configuration,
    search: &SearchTerm,
) -> Result<(), Thrown> {
    let expr = builder.expr();
    let all = expr.and_x(Vec::new())?;
    let fields = search.parts().iter().filter_map(|part| {
        let name = part.field.as_deref()?;
        Some((part, name))
    });
    if let Some(meta) = configuration.meta {
        for (index, (part, name)) in fields.enumerate() {
            all.add(meta_condition(builder, meta, part, name, index)?)?;
        }
    }

    let words = expr.and_x(Vec::new())?;
    let parts = search.parts().iter().filter(|part| part.field.is_none());
    let mut parameters = (0..).map(|index| format!("searchTerm{index}"));
    for part in parts {
        let word = expr.or_x(Vec::new())?;
        for (&field, parameter) in configuration.fields.iter().zip(&mut parameters) {
            let pattern = format!(":{parameter}{LIKE_ESCAPE}");
            if part.is_excluded {
                let is_other = expr.not_like(field, pattern);
                all.add(expr.or_x(vec![expr.is_null(field).into(), is_other.into()])?)?;
            } else {
                word.add(expr.like(field, pattern))?;
            }
            builder.set_parameter(parameter, contains(&part.term), None);
        }
        if word.count() > 0 {
            words.add(word)?;
        }
    }
    if words.count() > 0 {
        all.add(words)?;
    }
    if all.count() > 0 {
        builder.and_where(vec![all.into()])?;
    }
    Ok(())
}
