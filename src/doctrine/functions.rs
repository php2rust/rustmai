//! `src/Doctrine/Extensions/`: the functions that DQL does not have.

use std::sync::Arc;

use php2rs_compatibility_tools::value::Thrown;
use php2rs_doctrine_orm::configuration::Configuration;
use php2rs_doctrine_orm::query::ast::Node;
use php2rs_doctrine_orm::query::ast::functions::FunctionNode;
use php2rs_doctrine_orm::query::{Parser, SqlWalker, TokenType};

/// The functions with their classes. All of them read a part of one date.
const FUNCTIONS: [(&str, &str); 4] = [
    ("DATE", "App\\Doctrine\\Extensions\\Date"),
    ("DAY", "App\\Doctrine\\Extensions\\Day"),
    ("MONTH", "App\\Doctrine\\Extensions\\Month"),
    ("YEAR", "App\\Doctrine\\Extensions\\Year"),
];

/// A part of a date in the database, such as `DATE(x)`.
#[derive(Debug)]
struct DatePart {
    /// The name in the query.
    name: String,
    /// The name in SQL.
    function: &'static str,
    class: &'static str,
    argument: Option<Node>,
}

impl FunctionNode for DatePart {
    fn class(&self) -> &'static str {
        self.class
    }

    fn name(&self) -> &str {
        &self.name
    }

    fn get_sql(&self, walker: &mut dyn SqlWalker<'_>) -> Result<String, Thrown> {
        let argument = self.argument.as_ref();
        let error = || {
            let message = format!("{}() has no argument.", self.function);
            Thrown::new("LogicException", message, 0)
        };
        let argument = walker.walk_arithmetic_primary(argument.ok_or_else(error)?)?;
        Ok(format!("{}({argument})", self.function))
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
    for (function, class) in FUNCTIONS {
        let factory = move |name: &str| {
            Box::new(DatePart {
                name: name.to_owned(),
                function,
                class,
                argument: None,
            }) as Box<dyn FunctionNode>
        };
        configuration.add_custom_datetime_function_callable(function, Arc::new(factory));
    }
}
