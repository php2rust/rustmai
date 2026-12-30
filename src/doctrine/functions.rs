//! `src/Doctrine/Extensions/Date.php`: a function that DQL does not have.

use std::sync::Arc;

use php2rs_compatibility_tools::value::Thrown;
use php2rs_doctrine_orm::configuration::Configuration;
use php2rs_doctrine_orm::query::ast::Node;
use php2rs_doctrine_orm::query::ast::functions::FunctionNode;
use php2rs_doctrine_orm::query::{Parser, SqlWalker, TokenType};

/// `DATE(x)`: the day of a date in the database.
#[derive(Debug)]
struct Date {
    name: String,
    argument: Option<Node>,
}

impl FunctionNode for Date {
    fn class(&self) -> &'static str {
        "App\\Doctrine\\Extensions\\Date"
    }

    fn name(&self) -> &str {
        &self.name
    }

    fn get_sql(&self, walker: &mut dyn SqlWalker<'_>) -> Result<String, Thrown> {
        let argument = self.argument.as_ref();
        let error = || Thrown::new("LogicException", "DATE() has no argument.", 0);
        let argument = walker.walk_arithmetic_primary(argument.ok_or_else(error)?)?;
        Ok(format!("DATE({argument})"))
    }

    fn parse(&mut self, parser: &mut Parser<'_>) -> Result<(), Thrown> {
        parser.match_token(TokenType::T_IDENTIFIER)?;
        parser.match_token(TokenType::T_OPEN_PARENTHESIS)?;
        self.argument = Some(parser.arithmetic_primary()?);
        parser.match_token(TokenType::T_CLOSE_PARENTHESIS)
    }
}

/// Declares the functions (`doctrine.orm.dql`).
pub(super) fn register(configuration: &Configuration) {
    configuration.add_custom_datetime_function_callable(
        "DATE",
        Arc::new(|name| {
            Box::new(Date {
                name: name.to_owned(),
                argument: None,
            })
        }),
    );
}
