///! Connection configuration.

use crate::connection::Connection;
use crate::{Client, Error};
use log::info;
use std::fmt;
use std::str::FromStr;
use std::sync::Arc;

// Re-export types from postgres-config
pub use postgres_config::{
    ChannelBinding, Host, LoadBalanceHosts, SslMode, SslNegotiation, TargetSessionAttrs,
};

/// Connection configuration.
#[derive(Clone)]
pub struct Config {
    pub(crate) inner: postgres_config::Config,
    pub(crate) notice_callback: Arc<dyn Fn(&str) + Send + Sync>,
}

impl fmt::Debug for Config {
    fn fmt(&self, fmt: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt.debug_struct("Config")
            .field("user", &self.inner.user)
            .field("dbname", &self.inner.dbname)
            .field("host", &self.inner.host)
            .field("port", &self.inner.port)
            .finish()
    }
}

impl Default for Config {
    fn default() -> Config {
        Config::new()
    }
}

impl Config {
    /// Creates a new configuration.
    pub fn new() -> Config {
        Config {
            inner: postgres_config::Config::new(),
            notice_callback: Arc::new(|notice| {
                info!("NOTICE: {}", notice)
            }),
        }
    }

    /// Sets the user to authenticate with.
    pub fn user(&mut self, user: impl Into<String>) -> &mut Config {
        self.inner.user(user);
        self
    }

    /// Gets the user.
    pub fn get_user(&self) -> Option<&str> {
        self.inner.get_user()
    }

    /// Sets the password to authenticate with.
    pub fn password<T>(&mut self, password: T) -> &mut Config
    where
        T: AsRef<[u8]>,
    {
        self.inner.password(password);
        self
    }

    /// Gets the password.
    pub fn get_password(&self) -> Option<&[u8]> {
        self.inner.get_password()
    }

    /// Sets the name of the database to connect to.
    pub fn dbname(&mut self, dbname: impl Into<String>) -> &mut Config {
        self.inner.dbname(dbname);
        self
    }

    /// Gets the name of the database.
    pub fn get_dbname(&self) -> Option<&str> {
        self.inner.get_dbname()
    }

    /// Sets command line options used to configure the server.
    pub fn options(&mut self, options: impl Into<String>) -> &mut Config {
        self.inner.options(options);
        self
    }

    /// Gets the command line options.
    pub fn get_options(&self) -> Option<&str> {
        self.inner.get_options()
    }

    /// Sets the value of the `application_name` runtime parameter.
    pub fn application_name(&mut self, application_name: impl Into<String>) -> &mut Config {
        self.inner.application_name(application_name);
        self
    }

    /// Gets the value of the `application_name` runtime parameter.
    pub fn get_application_name(&self) -> Option<&str> {
        self.inner.get_application_name()
    }

    /// Adds a host to connect to.
    pub fn host(&mut self, host: impl Into<String>) -> &mut Config {
        self.inner.host(host);
        self
    }

    /// Gets the hosts.
    pub fn get_hosts(&self) -> &[Host] {
        self.inner.get_hosts()
    }

    /// Adds a port to connect to.
    pub fn port(&mut self, port: u16) -> &mut Config {
        self.inner.port(port);
        self
    }

    /// Gets the ports.
    pub fn get_ports(&self) -> &[u16] {
        self.inner.get_ports()
    }

    /// Sets the timeout for connection attempts.
    pub fn connect_timeout(&mut self, timeout: std::time::Duration) -> &mut Config {
        self.inner.connect_timeout(timeout);
        self
    }

    /// Gets the connection timeout.
    pub fn get_connect_timeout(&self) -> Option<&std::time::Duration> {
        self.inner.get_connect_timeout()
    }

    /// Sets a custom notice callback.
    pub fn notice_callback(
        &mut self,
        callback: Arc<dyn Fn(&str) + Send + Sync>,
    ) -> &mut Config {
        self.notice_callback = callback;
        self
    }

    /// Opens a connection to a PostgreSQL database.
    pub fn connect(&self, _tls: crate::tls::NoTls) -> Result<Client, Error> {
        use crate::socket::Socket;
        use std::net::{TcpStream, ToSocketAddrs};
        #[cfg(unix)]
        use std::os::unix::net::UnixStream;

        // Get connection parameters with defaults
        let host = self.inner.host.first().map(|h| match h {
            Host::Tcp(s) => s.as_str(),
            #[cfg(unix)]
            Host::Unix(_) => "/",
        }).unwrap_or("localhost");

        let port = *self.inner.port.first().unwrap_or(&5432);

        // Create socket
        let socket = match self.inner.host.first() {
            #[cfg(unix)]
            Some(Host::Unix(path)) => {
                let socket_path = path.join(format!(".s.PGSQL.{}", port));
                let stream = UnixStream::connect(socket_path).map_err(Error::io)?;
                Socket::unix(stream)
            }
            _ => {
                // TCP socket
                if let Some(timeout) = self.inner.connect_timeout {
                    // Connect with timeout
                    let addrs: Vec<_> = (host, port).to_socket_addrs().map_err(Error::io)?.collect();
                    let mut stream = None;
                    for addr in addrs {
                        match TcpStream::connect_timeout(&addr, timeout) {
                            Ok(s) => {
                                stream = Some(s);
                                break;
                            }
                            Err(_) => continue,
                        }
                    }
                    let stream = stream.ok_or_else(|| {
                        Error::io(std::io::Error::new(
                            std::io::ErrorKind::Other,
                            "failed to connect",
                        ))
                    })?;
                    Socket::tcp(stream)
                } else {
                    let stream = TcpStream::connect((host, port)).map_err(Error::io)?;
                    Socket::tcp(stream)
                }
            }
        };

        let connection = Connection::connect(socket, self, self.notice_callback.clone())?;
        Ok(Client::new(connection))
    }
}

impl FromStr for Config {
    type Err = Error;

    fn from_str(s: &str) -> Result<Config, Error> {
        let inner = s.parse::<postgres_config::Config>()?;
        Ok(Config {
            inner,
            notice_callback: Arc::new(|notice| {
                info!("NOTICE: {}", notice)
            }),
        })
    }
}
