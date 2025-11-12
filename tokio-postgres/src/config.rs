//! Connection configuration.

use crate::connect_raw::connect_raw;
use crate::tls::TlsConnect;
use crate::{Client, Connection, Error};
use tokio::io::{AsyncRead, AsyncWrite};

// Re-export types from postgres-config
pub use postgres_config::{
    ChannelBinding, Config, Host, LoadBalanceHosts, SslMode, SslNegotiation, TargetSessionAttrs,
};

/// Extension trait for Config that adds tokio-postgres specific methods.
pub trait ConfigExt {
    /// Opens a connection to a PostgreSQL database using a pre-opened stream.
    async fn connect_raw<S, T>(
        &self,
        stream: S,
        tls: T,
    ) -> Result<(Client, Connection<S, T::Stream>), Error>
    where
        S: AsyncRead + AsyncWrite + Unpin,
        T: TlsConnect<S>;
}

impl ConfigExt for Config {
    async fn connect_raw<S, T>(
        &self,
        stream: S,
        tls: T,
    ) -> Result<(Client, Connection<S, T::Stream>), Error>
    where
        S: AsyncRead + AsyncWrite + Unpin,
        T: TlsConnect<S>,
    {
        connect_raw(stream, tls, true, self).await
    }
}
