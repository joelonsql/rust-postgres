use crate::{Client, Error, Row, Statement, ToStatement};
use postgres_types::ToSql;

/// A database transaction.
pub struct Transaction<'a> {
    client: &'a mut Client,
    done: bool,
    depth: u32,
    savepoint_name: Option<String>,  // None for top-level, Some(name) for savepoints
}

impl<'a> Transaction<'a> {
    pub(crate) fn new(client: &'a mut Client) -> Transaction<'a> {
        Transaction {
            client,
            done: false,
            depth: 0,
            savepoint_name: None,
        }
    }

    fn new_nested(client: &'a mut Client, depth: u32, savepoint_name: String) -> Transaction<'a> {
        Transaction {
            client,
            done: false,
            depth,
            savepoint_name: Some(savepoint_name),
        }
    }

    /// Executes a statement.
    pub fn execute<T>(&mut self, query: &T, params: &[&(dyn ToSql + Sync)]) -> Result<u64, Error>
    where
        T: ?Sized + ToStatement,
    {
        self.client.execute(query, params)
    }

    /// Executes a query.
    pub fn query<T>(&mut self, query: &T, params: &[&(dyn ToSql + Sync)]) -> Result<Vec<Row>, Error>
    where
        T: ?Sized + ToStatement,
    {
        self.client.query(query, params)
    }

    /// Prepares a statement.
    pub fn prepare(&mut self, query: &str) -> Result<Statement, Error> {
        self.client.prepare(query)
    }

    /// Begins a nested transaction.
    pub fn transaction(&mut self) -> Result<Transaction<'_>, Error> {
        let depth = self.depth + 1;
        let savepoint_name = format!("sp_{}", depth);
        self.client.batch_execute(&format!("SAVEPOINT {}", savepoint_name))?;
        Ok(Transaction::new_nested(self.client, depth, savepoint_name))
    }

    /// Creates a savepoint with the specified name.
    pub fn savepoint<'b>(&'b mut self, name: &str) -> Result<Transaction<'b>, Error> {
        let depth = self.depth + 1;
        self.client.batch_execute(&format!("SAVEPOINT {}", name))?;
        Ok(Transaction::new_nested(self.client, depth, name.to_string()))
    }

    /// Commits the transaction.
    pub fn commit(mut self) -> Result<(), Error> {
        self.done = true;
        if let Some(ref savepoint_name) = self.savepoint_name {
            // For nested transactions (savepoints), release the savepoint
            self.client.batch_execute(&format!("RELEASE SAVEPOINT {}", savepoint_name))
        } else {
            self.client.batch_execute("COMMIT")
        }
    }

    /// Rolls back the transaction.
    pub fn rollback(mut self) -> Result<(), Error> {
        self.done = true;
        if let Some(ref savepoint_name) = self.savepoint_name {
            // For nested transactions (savepoints), rollback to the savepoint
            self.client.batch_execute(&format!("ROLLBACK TO SAVEPOINT {}", savepoint_name))
        } else {
            self.client.batch_execute("ROLLBACK")
        }
    }
}

impl Drop for Transaction<'_> {
    fn drop(&mut self) {
        if !self.done {
            if let Some(ref savepoint_name) = self.savepoint_name {
                let _ = self.client.batch_execute(&format!("ROLLBACK TO SAVEPOINT {}", savepoint_name));
            } else {
                let _ = self.client.batch_execute("ROLLBACK");
            }
        }
    }
}
