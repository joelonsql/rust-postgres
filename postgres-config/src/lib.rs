//! PostgreSQL connection configuration parsing

mod config;
mod error;
#[cfg(not(target_arch = "wasm32"))]
mod keepalive;

pub use config::{
    ChannelBinding, Config, Host, LoadBalanceHosts, SslMode, SslNegotiation, TargetSessionAttrs,
};
pub use error::Error;
#[cfg(not(target_arch = "wasm32"))]
pub use keepalive::KeepaliveConfig;
