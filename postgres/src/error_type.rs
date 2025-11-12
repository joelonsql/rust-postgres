use postgres_protocol::message::backend::ErrorResponseBody;
use std::error::Error as StdError;
use std::fmt;
use std::io;

/// The error type returned by postgres operations.
#[derive(Debug)]
pub enum Error {
    /// An error from the PostgreSQL server.
    Db(Box<DbError>),
    /// An I/O error.
    Io(io::Error),
    /// A configuration error.
    Config(Box<str>),
    /// An encoding/decoding error.
    Encode(Box<dyn StdError + Send + Sync>),
    /// A parsing error.
    Parse(io::Error),
    /// An authentication error.
    Authentication(Box<str>),
    /// An unexpected message was received.
    UnexpectedMessage,
    /// The connection was closed.
    Closed,
    /// Row count error.
    RowCount,
    /// Todo/unimplemented feature.
    Todo(Box<str>),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Db(e) => write!(f, "database error: {}", e.message()),
            Error::Io(e) => write!(f, "I/O error: {}", e),
            Error::Config(e) => write!(f, "configuration error: {}", e),
            Error::Encode(e) => write!(f, "encoding error: {}", e),
            Error::Parse(e) => write!(f, "parse error: {}", e),
            Error::Authentication(e) => write!(f, "authentication error: {}", e),
            Error::UnexpectedMessage => write!(f, "unexpected message"),
            Error::Closed => write!(f, "connection closed"),
            Error::RowCount => write!(f, "unexpected row count"),
            Error::Todo(s) => write!(f, "not yet implemented: {}", s),
        }
    }
}

impl StdError for Error {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        match self {
            Error::Io(e) => Some(e),
            Error::Parse(e) => Some(e),
            Error::Encode(e) => Some(e.as_ref()),
            _ => None,
        }
    }
}

impl From<io::Error> for Error {
    fn from(error: io::Error) -> Error {
        Error::Io(error)
    }
}

impl From<postgres_config::Error> for Error {
    fn from(error: postgres_config::Error) -> Error {
        Error::Config(error.to_string().into())
    }
}

impl Error {
    pub(crate) fn db(body: ErrorResponseBody) -> Error {
        Error::Db(Box::new(DbError::from_body(body)))
    }

    pub(crate) fn io(error: io::Error) -> Error {
        Error::Io(error)
    }

    pub(crate) fn config(msg: Box<str>) -> Error {
        Error::Config(msg)
    }

    pub(crate) fn encode(error: Box<dyn StdError + Send + Sync>) -> Error {
        Error::Encode(error)
    }

    pub(crate) fn parse(error: io::Error) -> Error {
        Error::Parse(error)
    }

    pub(crate) fn authentication(msg: Box<str>) -> Error {
        Error::Authentication(msg)
    }

    pub(crate) fn unexpected_message() -> Error {
        Error::UnexpectedMessage
    }

    pub(crate) fn row_count() -> Error {
        Error::RowCount
    }

    pub(crate) fn todo(msg: &str) -> Error {
        Error::Todo(msg.into())
    }

    /// Returns the SQLSTATE code of the error, if it's a database error.
    pub fn code(&self) -> Option<&str> {
        match self {
            Error::Db(e) => Some(e.code()),
            _ => None,
        }
    }

    /// Returns the underlying DbError if this is a database error.
    pub fn as_db_error(&self) -> Option<&DbError> {
        match self {
            Error::Db(e) => Some(e),
            _ => None,
        }
    }
}

/// A PostgreSQL database error.
pub struct DbError {
    message: String,
    code: String,
}

impl DbError {
    fn from_body(body: ErrorResponseBody) -> DbError {
        use fallible_iterator::FallibleIterator;

        let mut message = String::from("unknown error");
        let mut code = String::from("00000");

        let mut fields = body.fields();
        while let Ok(Some(field)) = fields.next() {
            match field.type_() {
                b'M' => {
                    if let Ok(s) = std::str::from_utf8(field.value_bytes()) {
                        message = s.to_string();
                    }
                }
                b'C' => {
                    if let Ok(s) = std::str::from_utf8(field.value_bytes()) {
                        code = s.to_string();
                    }
                }
                _ => {}
            }
        }

        DbError { message, code }
    }

    /// Returns the error message.
    pub fn message(&self) -> &str {
        &self.message
    }

    /// Returns the SQLSTATE error code.
    pub fn code(&self) -> &str {
        &self.code
    }
}

impl std::fmt::Debug for DbError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DbError")
            .field("message", &self.message())
            .field("code", &self.code())
            .finish()
    }
}

impl fmt::Display for DbError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.code(), self.message())
    }
}

impl StdError for DbError {}
