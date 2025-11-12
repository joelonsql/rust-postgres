use crate::{Client, Error, Transaction};

/// A builder for database transactions.
pub struct TransactionBuilder<'a> {
    client: &'a mut Client,
}

impl<'a> TransactionBuilder<'a> {
    pub(crate) fn new(client: &'a mut Client) -> TransactionBuilder<'a> {
        TransactionBuilder { client }
    }

    /// Begins the transaction.
    pub fn start(self) -> Result<Transaction<'a>, Error> {
        self.client.batch_execute("BEGIN")?;
        Ok(Transaction::new(self.client))
    }
}
