use crate::SimpleQueryRow;

/// A message from a simple query.
#[derive(Debug)]
pub enum SimpleQueryMessage {
    /// A row of data.
    Row(SimpleQueryRow),
    /// A command completion message.
    CommandComplete(u64),
}
