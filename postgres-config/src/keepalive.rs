use std::time::Duration;

/// TCP keepalive configuration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeepaliveConfig {
    /// The time after which a keepalive message is sent on an idle connection.
    pub idle: Duration,
    /// The time interval between TCP keepalive probes.
    pub interval: Option<Duration>,
    /// The maximum number of TCP keepalive probes that will be sent before dropping a connection.
    pub retries: Option<u32>,
}
