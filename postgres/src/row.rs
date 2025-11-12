use crate::{Error, Statement};
use bytes::Bytes;
use fallible_iterator::FallibleIterator;
use postgres_types::FromSql;

/// A row of data from a query.
pub struct Row {
    statement: Statement,
    data: Bytes,
    ranges: Vec<Option<std::ops::Range<usize>>>,
}

impl Row {
    pub(crate) fn new(statement: Statement, body: postgres_protocol::message::backend::DataRowBody) -> Result<Row, Error> {
        // Copy the buffer to own it
        let data = Bytes::copy_from_slice(body.buffer());

        // Extract and store the ranges
        let mut ranges = Vec::new();
        let mut iter = body.ranges();
        while let Some(range) = iter.next().map_err(Error::parse)? {
            ranges.push(range);
        }

        Ok(Row {
            statement,
            data,
            ranges,
        })
    }

    /// Returns information about the columns of the row.
    pub fn columns(&self) -> &[crate::statement::Column] {
        self.statement.columns()
    }

    /// Returns the number of columns in the row.
    pub fn len(&self) -> usize {
        self.ranges.len()
    }

    /// Returns true if the row contains no columns.
    pub fn is_empty(&self) -> bool {
        self.ranges.is_empty()
    }

    /// Gets the value of a column.
    pub fn get<'a, I, T>(&'a self, idx: I) -> T
    where
        I: RowIndex,
        T: FromSql<'a>,
    {
        match self.try_get(idx) {
            Ok(value) => value,
            Err(e) => panic!("error retrieving column: {}", e),
        }
    }

    /// Tries to get the value of a column.
    pub fn try_get<'a, I, T>(&'a self, idx: I) -> Result<T, Error>
    where
        I: RowIndex,
        T: FromSql<'a>,
    {
        let idx = idx.index(self)?;
        let col = &self.columns()[idx];

        let range = self.ranges.get(idx)
            .ok_or_else(|| Error::config("column index out of range".into()))?;

        match range {
            Some(range) => {
                let bytes = &self.data[range.clone()];
                T::from_sql(col.type_(), bytes).map_err(Error::encode)
            }
            None => T::from_sql_null(col.type_()).map_err(Error::encode),
        }
    }
}

/// A trait for indexing into a row.
pub trait RowIndex {
    /// Returns the index of the column.
    fn index(&self, row: &Row) -> Result<usize, Error>;
}

impl RowIndex for usize {
    fn index(&self, _row: &Row) -> Result<usize, Error> {
        Ok(*self)
    }
}

impl RowIndex for str {
    fn index(&self, row: &Row) -> Result<usize, Error> {
        row.columns()
            .iter()
            .position(|c| c.name() == self)
            .ok_or_else(|| Error::config(format!("column '{}' not found", self).into()))
    }
}

impl RowIndex for String {
    fn index(&self, row: &Row) -> Result<usize, Error> {
        self.as_str().index(row)
    }
}

/// A row from a simple query.
#[derive(Debug)]
pub struct SimpleQueryRow {
    columns: Vec<String>,
    values: Vec<Option<String>>,
}

impl SimpleQueryRow {
    /// Returns the value of a column.
    pub fn get(&self, idx: usize) -> Option<&str> {
        self.values.get(idx).and_then(|v| v.as_deref())
    }

    /// Tries to get a column by name.
    pub fn try_get(&self, name: &str) -> Option<&str> {
        self.columns
            .iter()
            .position(|c| c == name)
            .and_then(|idx| self.get(idx))
    }

    /// Returns the number of columns.
    pub fn len(&self) -> usize {
        self.values.len()
    }

    /// Returns true if there are no columns.
    pub fn is_empty(&self) -> bool {
        self.values.is_empty()
    }
}
