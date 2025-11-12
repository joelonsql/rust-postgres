//! A truly synchronous client for the PostgreSQL database.
//!
//! This crate provides a synchronous PostgreSQL client without any async/tokio dependencies.

#![warn(clippy::all, rust_2018_idioms, missing_docs)]

pub use fallible_iterator;

// Re-export from postgres-types
pub use postgres_types as types;
pub use postgres_types::{ToSql, FromSql, Type};

// Re-export from postgres-protocol
pub mod error {
    //! Error types.
    pub use crate::Error;
}

pub use crate::cancel_token::CancelToken;
pub use crate::client::Client;
pub use crate::config::Config;
pub use crate::copy_in_writer::CopyInWriter;
pub use crate::copy_out_reader::CopyOutReader;
pub use crate::error_type::Error;
pub use crate::generic_client::GenericClient;
pub use crate::notifications::Notifications;
pub use crate::row::{Row, SimpleQueryRow};
pub use crate::row_iter::RowIter;
pub use crate::simple_query_message::SimpleQueryMessage;
pub use crate::statement::{Column, Statement, ToStatement};
pub use crate::tls::NoTls;
pub use crate::transaction::*;
pub use crate::transaction_builder::TransactionBuilder;
pub use crate::notification::Notification;

/// Binary COPY support.
pub mod binary_copy;
mod cancel_token;
mod client;
mod codec;
/// Connection configuration.
pub mod config;
mod connection;
mod copy_in_writer;
mod copy_out_reader;
mod error_type;
mod generic_client;
mod notification;
/// Asynchronous notifications.
pub mod notifications;
mod row;
mod row_iter;
mod simple_query_message;
mod socket;
mod statement;
/// TLS support.
pub mod tls;
mod transaction;
mod transaction_builder;

#[cfg(test)]
mod test;
