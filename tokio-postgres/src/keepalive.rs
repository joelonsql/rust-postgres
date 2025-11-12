pub(crate) use postgres_config::KeepaliveConfig;
use socket2::TcpKeepalive;

pub(crate) fn tcp_keepalive_from_config(keepalive_config: &KeepaliveConfig) -> TcpKeepalive {
    let mut tcp_keepalive = TcpKeepalive::new().with_time(keepalive_config.idle);

    #[cfg(not(any(
        target_os = "aix",
        target_os = "redox",
        target_os = "solaris",
        target_os = "openbsd"
    )))]
    if let Some(interval) = keepalive_config.interval {
        tcp_keepalive = tcp_keepalive.with_interval(interval);
    }

    #[cfg(not(any(
        target_os = "aix",
        target_os = "redox",
        target_os = "solaris",
        target_os = "windows",
        target_os = "openbsd"
    )))]
    if let Some(retries) = keepalive_config.retries {
        tcp_keepalive = tcp_keepalive.with_retries(retries);
    }

    tcp_keepalive
}
