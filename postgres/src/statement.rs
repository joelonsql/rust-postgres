use crate::{Client, Error};
use postgres_types::Type;
use std::fmt;
use std::sync::Arc;

/// Information about a column of a query.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Column {
    name: String,
    type_: Type,
}

impl Column {
    pub(crate) fn new(name: String, type_: Type) -> Column {
        Column { name, type_ }
    }

    /// Returns the name of the column.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Returns the type of the column.
    pub fn type_(&self) -> &Type {
        &self.type_
    }
}

/// A prepared statement.
#[derive(Clone)]
pub struct Statement {
    inner: Arc<StatementInner>,
}

struct StatementInner {
    name: String,
    sql: String,
    params: Vec<Type>,
    columns: Vec<Column>,
}

impl Statement {
    pub(crate) fn new(name: String, sql: String, params: Vec<Type>, columns: Vec<Column>) -> Statement {
        Statement {
            inner: Arc::new(StatementInner {
                name,
                sql,
                params,
                columns,
            }),
        }
    }

    /// Returns the name of the prepared statement.
    pub fn name(&self) -> &str {
        &self.inner.name
    }

    /// Returns the SQL query.
    pub fn sql(&self) -> &str {
        &self.inner.sql
    }

    /// Returns the expected types of the statement's parameters.
    pub fn params(&self) -> &[Type] {
        &self.inner.params
    }

    /// Returns information about the columns returned by the statement.
    pub fn columns(&self) -> &[Column] {
        &self.inner.columns
    }
}

impl fmt::Debug for Statement {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Statement")
            .field("name", &self.inner.name)
            .field("sql", &self.inner.sql)
            .finish()
    }
}

/// A trait for types that can be converted into a `Statement`.
pub trait ToStatement {
    /// Converts the type to a `Statement`.
    #[doc(hidden)]
    fn __convert(&self, client: &mut Client) -> Result<Statement, Error>;
}

impl ToStatement for Statement {
    fn __convert(&self, _client: &mut Client) -> Result<Statement, Error> {
        Ok(self.clone())
    }
}

impl ToStatement for str {
    fn __convert(&self, client: &mut Client) -> Result<Statement, Error> {
        client.prepare(self)
    }
}

impl ToStatement for String {
    fn __convert(&self, client: &mut Client) -> Result<Statement, Error> {
        client.prepare(self)
    }
}
