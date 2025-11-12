use crate::codec::FrontendMessage;
use crate::connection::Connection;
use crate::{
    CancelToken, Config, CopyInWriter, CopyOutReader, Error, Notifications, Row,
    RowIter, SimpleQueryMessage, Statement, ToStatement, Transaction, TransactionBuilder,
};
use bytes::{BufMut, BytesMut};
use fallible_iterator::FallibleIterator;
use postgres_protocol::message::backend::Message;
use postgres_protocol::message::frontend;
use postgres_types::{BorrowToSql, ToSql, Type};
use std::collections::HashMap;

/// A synchronous PostgreSQL client.
pub struct Client {
    connection: Connection,
    statements: HashMap<String, Statement>,
    type_cache: HashMap<u32, Type>,
}

impl Drop for Client {
    fn drop(&mut self) {
        let _ = self.close_inner();
    }
}

impl Client {
    pub(crate) fn new(connection: Connection) -> Client {
        Client {
            connection,
            statements: HashMap::new(),
            type_cache: HashMap::new(),
        }
    }

    /// A convenience function which parses a configuration string into a `Config` and then connects to the database.
    pub fn connect(params: &str, tls_mode: crate::tls::NoTls) -> Result<Client, Error> {
        params.parse::<Config>()?.connect(tls_mode)
    }

    /// Returns a new `Config` object which can be used to configure and connect to a database.
    pub fn configure() -> Config {
        Config::new()
    }

    /// Executes a statement, returning the number of rows modified.
    pub fn execute<T>(&mut self, query: &T, params: &[&(dyn ToSql + Sync)]) -> Result<u64, Error>
    where
        T: ?Sized + ToStatement,
    {
        let statement = query.__convert(self)?;
        let param_types = statement.params();

        let mut buf = BytesMut::new();

        // Use extended query protocol: Parse, Bind, Describe, Execute, Sync
        if !self.statements.contains_key(statement.name()) {
            // Send Parse if not already prepared
            frontend::parse(statement.name(), statement.sql(), param_types.iter().map(|t| t.oid()), &mut buf)
                .map_err(Error::io)?;
        }

        // Bind parameters
        encode_bind(statement.name(), params, param_types, &mut buf)?;

        // Execute
        frontend::execute("", 0, &mut buf).map_err(Error::io)?;
        frontend::sync(&mut buf);

        self.connection
            .send_message(FrontendMessage::Raw(buf.freeze()))?;

        // Read responses
        let mut rows_modified = 0;
        loop {
            let message = self.connection.read_message()?;
            match message {
                Message::ParseComplete => {}
                Message::BindComplete => {}
                Message::CommandComplete(body) => {
                    let tag = body.tag().map_err(Error::parse)?;
                    rows_modified = parse_row_count(tag);
                }
                Message::ReadyForQuery(_) => break,
                Message::ErrorResponse(body) => return Err(Error::db(body)),
                _ => {}
            }
        }

        Ok(rows_modified)
    }

    /// Executes a statement, returning the resulting rows.
    pub fn query<T>(&mut self, query: &T, params: &[&(dyn ToSql + Sync)]) -> Result<Vec<Row>, Error>
    where
        T: ?Sized + ToStatement,
    {
        let statement = query.__convert(self)?;
        let param_types = statement.params();

        let mut buf = BytesMut::new();

        // Send Parse, Bind, Execute, Sync
        if !self.statements.contains_key(statement.name()) {
            frontend::parse(statement.name(), statement.sql(), param_types.iter().map(|t| t.oid()), &mut buf)
                .map_err(Error::io)?;
        }

        encode_bind(statement.name(), params, param_types, &mut buf)?;
        frontend::execute("", 0, &mut buf).map_err(Error::io)?;
        frontend::sync(&mut buf);

        self.connection
            .send_message(FrontendMessage::Raw(buf.freeze()))?;

        // Read responses and collect rows
        let mut rows = Vec::new();

        loop {
            let message = self.connection.read_message()?;
            match message {
                Message::ParseComplete => {}
                Message::BindComplete => {}
                Message::RowDescription(_body) => {
                    // Ignore - we use the cached columns from the Statement
                }
                Message::DataRow(body) => {
                    let row = Row::new(statement.clone(), body)?;
                    rows.push(row);
                }
                Message::CommandComplete(_) => {}
                Message::ReadyForQuery(_) => break,
                Message::ErrorResponse(body) => return Err(Error::db(body)),
                _ => {}
            }
        }

        Ok(rows)
    }

    /// Executes a statement which returns a single row, returning it.
    pub fn query_one<T>(&mut self, query: &T, params: &[&(dyn ToSql + Sync)]) -> Result<Row, Error>
    where
        T: ?Sized + ToStatement,
    {
        let rows = self.query(query, params)?;
        match rows.len() {
            0 => Err(Error::row_count()),
            1 => Ok(rows.into_iter().next().unwrap()),
            _ => Err(Error::row_count()),
        }
    }

    /// Executes a statement which returns zero or one rows, returning it.
    pub fn query_opt<T>(
        &mut self,
        query: &T,
        params: &[&(dyn ToSql + Sync)],
    ) -> Result<Option<Row>, Error>
    where
        T: ?Sized + ToStatement,
    {
        let rows = self.query(query, params)?;
        match rows.len() {
            0 => Ok(None),
            1 => Ok(Some(rows.into_iter().next().unwrap())),
            _ => Err(Error::row_count()),
        }
    }

    /// A maximally-flexible version of `query`.
    pub fn query_raw<T, P, I>(&mut self, _query: &T, _params: I) -> Result<RowIter<'_>, Error>
    where
        T: ?Sized + ToStatement,
        P: BorrowToSql,
        I: IntoIterator<Item = P>,
        I::IntoIter: ExactSizeIterator,
    {
        // For now, collect and use query()
        // A full implementation would stream rows
        Err(Error::todo("query_raw not yet implemented"))
    }

    /// Like `query`, but requires the types of query parameters to be explicitly specified.
    pub fn query_typed(
        &mut self,
        _query: &str,
        _params: &[(&(dyn ToSql + Sync), Type)],
    ) -> Result<Vec<Row>, Error> {
        // Similar to query but with explicit types
        Err(Error::todo("query_typed not yet implemented"))
    }

    /// The maximally flexible version of `query_typed`.
    pub fn query_typed_raw<P, I>(&mut self, _query: &str, _params: I) -> Result<RowIter<'_>, Error>
    where
        P: BorrowToSql,
        I: IntoIterator<Item = (P, Type)>,
    {
        Err(Error::todo("query_typed_raw not yet implemented"))
    }

    /// Creates a new prepared statement.
    pub fn prepare(&mut self, query: &str) -> Result<Statement, Error> {
        self.prepare_typed(query, &[])
    }

    /// Like `prepare`, but allows the types of query parameters to be explicitly specified.
    pub fn prepare_typed(&mut self, query: &str, param_types: &[Type]) -> Result<Statement, Error> {
        let name = format!("s{}", self.statements.len());

        let mut buf = BytesMut::new();
        frontend::parse(&name, query, param_types.iter().map(|t| t.oid()), &mut buf).map_err(Error::io)?;
        frontend::describe(b'S', &name, &mut buf).map_err(Error::io)?;
        frontend::sync(&mut buf);

        self.connection
            .send_message(FrontendMessage::Raw(buf.freeze()))?;

        // Read response
        let mut params = Vec::new();
        let mut columns = Vec::new();

        loop {
            let message = self.connection.read_message()?;
            match message {
                Message::ParseComplete => {}
                Message::ParameterDescription(body) => {
                    let mut oids = Vec::new();
                    let mut iter = body.parameters();
                    while let Some(oid) = iter.next().map_err(Error::parse)? {
                        oids.push(oid);
                    }
                    params = oids.into_iter()
                        .map(|oid| Type::from_oid(oid).unwrap_or(Type::UNKNOWN))
                        .collect();
                }
                Message::RowDescription(body) => {
                    let mut cols = Vec::new();
                    let mut iter = body.fields();
                    while let Some(f) = iter.next().map_err(Error::parse)? {
                        let name = f.name().to_string();
                        let oid = f.type_oid();
                        let type_ = Type::from_oid(oid).unwrap_or(Type::UNKNOWN);
                        cols.push(crate::statement::Column::new(name, type_));
                    }
                    columns = cols;
                }
                Message::NoData => {}
                Message::ReadyForQuery(_) => break,
                Message::ErrorResponse(body) => return Err(Error::db(body)),
                _ => {}
            }
        }

        let statement = Statement::new(name, query.to_string(), params, columns);
        self.statements.insert(statement.name().to_string(), statement.clone());
        Ok(statement)
    }

    /// Executes a `COPY FROM STDIN` statement, returning a writer.
    pub fn copy_in<T>(&mut self, _query: &T) -> Result<CopyInWriter<'_>, Error>
    where
        T: ?Sized + ToStatement,
    {
        Err(Error::todo("copy_in not yet implemented"))
    }

    /// Executes a `COPY TO STDOUT` statement, returning a reader.
    pub fn copy_out<T>(&mut self, _query: &T) -> Result<CopyOutReader<'_>, Error>
    where
        T: ?Sized + ToStatement,
    {
        Err(Error::todo("copy_out not yet implemented"))
    }

    /// Executes a sequence of SQL statements using the simple query protocol.
    pub fn simple_query(&mut self, query: &str) -> Result<Vec<SimpleQueryMessage>, Error> {
        let mut buf = BytesMut::new();
        frontend::query(query, &mut buf).map_err(Error::io)?;

        self.connection
            .send_message(FrontendMessage::Raw(buf.freeze()))?;

        let mut results = Vec::new();

        loop {
            let message = self.connection.read_message()?;
            match message {
                Message::RowDescription(_body) => {
                    // Store for later use with DataRow - not implemented yet
                }
                Message::DataRow(_body) => {
                    // Not implemented yet - would need to parse and store
                }
                Message::CommandComplete(body) => {
                    let tag = body.tag().map_err(Error::parse)?.to_string();
                    results.push(SimpleQueryMessage::CommandComplete(parse_row_count(&tag)));
                }
                Message::ReadyForQuery(_) => break,
                Message::ErrorResponse(body) => return Err(Error::db(body)),
                _ => {}
            }
        }

        Ok(results)
    }

    /// Checks if the connection is still valid.
    pub fn is_valid(&mut self, _timeout: std::time::Duration) -> Result<(), Error> {
        // Simple query to test connection
        self.simple_query("").map(|_| ())
    }

    /// Executes a sequence of SQL statements.
    pub fn batch_execute(&mut self, query: &str) -> Result<(), Error> {
        self.simple_query(query)?;
        Ok(())
    }

    /// Checks the connection health by sending a simple query.
    pub fn check_connection(&mut self) -> Result<(), Error> {
        let mut buf = BytesMut::new();
        frontend::sync(&mut buf);
        self.connection
            .send_message(FrontendMessage::Raw(buf.freeze()))?;

        loop {
            let message = self.connection.read_message()?;
            match message {
                Message::ReadyForQuery(_) => return Ok(()),
                Message::ErrorResponse(body) => return Err(Error::db(body)),
                _ => {}
            }
        }
    }

    /// Begins a new database transaction.
    pub fn transaction(&mut self) -> Result<Transaction<'_>, Error> {
        self.batch_execute("BEGIN")?;
        Ok(Transaction::new(self))
    }

    /// Returns a builder for a transaction with custom settings.
    pub fn build_transaction(&mut self) -> TransactionBuilder<'_> {
        TransactionBuilder::new(self)
    }

    /// Returns an iterator over asynchronous notifications.
    pub fn notifications(&mut self) -> Notifications<'_> {
        Notifications::new(self)
    }

    /// Returns a cancel token that can be used to cancel in-progress queries.
    pub fn cancel_token(&self) -> CancelToken {
        CancelToken::new(
            self.connection.process_id(),
            self.connection.secret_key(),
        )
    }

    /// Clears the client's type cache.
    pub fn clear_type_cache(&mut self) {
        self.type_cache.clear();
    }

    /// Returns true if the connection has been closed.
    pub fn is_closed(&self) -> bool {
        false // TODO: track connection state
    }

    /// Consumes the client, closing the connection.
    pub fn close(mut self) -> Result<(), Error> {
        self.close_inner()
    }

    fn close_inner(&mut self) -> Result<(), Error> {
        let mut buf = BytesMut::new();
        frontend::terminate(&mut buf);
        self.connection
            .send_message(FrontendMessage::Raw(buf.freeze()))?;
        Ok(())
    }

    pub(crate) fn connection(&mut self) -> &mut Connection {
        &mut self.connection
    }
}

// Helper functions

fn encode_bind(
    statement_name: &str,
    params: &[&(dyn ToSql + Sync)],
    param_types: &[Type],
    buf: &mut BytesMut,
) -> Result<(), Error> {
    // Encode parameters to bytes first, without writing to buf
    let mut param_buffers = Vec::new();
    for (param, ty) in params.iter().zip(param_types) {
        let mut param_buf = BytesMut::new();
        match param.to_sql_checked(ty, &mut param_buf) {
            Ok(postgres_types::IsNull::No) => {
                param_buffers.push(Some(param_buf.freeze().to_vec()));
            }
            Ok(postgres_types::IsNull::Yes) => {
                param_buffers.push(None);
            }
            Err(e) => return Err(Error::encode(e)),
        }
    }

    // Convert to the format expected by frontend::bind
    let param_refs: Vec<Option<&[u8]>> = param_buffers
        .iter()
        .map(|p| p.as_ref().map(|v| v.as_slice()))
        .collect();

    // Use frontend::bind from postgres_protocol
    frontend::bind(
        "",              // portal name (empty)
        statement_name,  // statement name
        vec![1],         // param formats (1 = binary for all params)
        param_refs.iter().copied(),  // parameter values
        |val: Option<&[u8]>, buf: &mut BytesMut| {  // serializer
            match val {
                Some(bytes) => {
                    buf.put_slice(bytes);
                    Ok(postgres_protocol::IsNull::No)
                }
                None => Ok(postgres_protocol::IsNull::Yes),
            }
        },
        vec![1],         // result formats (1 = binary for all results)
        buf,
    )
    .map_err(|_e| Error::io(std::io::Error::new(std::io::ErrorKind::Other, "bind error")))?;

    Ok(())
}

fn parse_row_count(tag: &str) -> u64 {
    tag.split_whitespace()
        .last()
        .and_then(|s| s.parse().ok())
        .unwrap_or(0)
}
