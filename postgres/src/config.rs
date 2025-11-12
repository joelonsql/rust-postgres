///! Connection configuration.

use crate::connection::Connection;
use crate::socket::Socket;
use crate::{Client, Error};
use log::info;
use std::fmt;
use std::net::{TcpStream, ToSocketAddrs};
use std::str::FromStr;
use std::sync::Arc;
use std::time::Duration;

#[cfg(unix)]
use std::os::unix::net::UnixStream;
#[cfg(unix)]
use std::path::PathBuf;

/// Connection configuration.
#[derive(Clone)]
pub struct Config {
    user: Option<String>,
    password: Option<String>,
    dbname: Option<String>,
    options: Option<String>,
    application_name: Option<String>,
    host: Vec<String>,
    port: Vec<u16>,
    connect_timeout: Option<Duration>,
    notice_callback: Arc<dyn Fn(&str) + Send + Sync>,
}

impl fmt::Debug for Config {
    fn fmt(&self, fmt: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt.debug_struct("Config")
            .field("user", &self.user)
            .field("dbname", &self.dbname)
            .field("host", &self.host)
            .field("port", &self.port)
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
            user: None,
            password: None,
            dbname: None,
            options: None,
            application_name: None,
            host: vec![],
            port: vec![],
            connect_timeout: None,
            notice_callback: Arc::new(|notice| {
                info!("NOTICE: {}", notice)
            }),
        }
    }

    /// Sets the user to authenticate with.
    pub fn user(&mut self, user: &str) -> &mut Config {
        self.user = Some(user.to_string());
        self
    }

    /// Gets the user.
    pub fn get_user(&self) -> Option<&str> {
        self.user.as_deref()
    }

    /// Sets the password to authenticate with.
    pub fn password(&mut self, password: impl AsRef<str>) -> &mut Config {
        self.password = Some(password.as_ref().to_string());
        self
    }

    /// Gets the password.
    pub fn get_password(&self) -> Option<&str> {
        self.password.as_deref()
    }

    /// Sets the name of the database to connect to.
    pub fn dbname(&mut self, dbname: &str) -> &mut Config {
        self.dbname = Some(dbname.to_string());
        self
    }

    /// Gets the name of the database.
    pub fn get_dbname(&self) -> Option<&str> {
        self.dbname.as_deref()
    }

    /// Sets command line options used to configure the server.
    pub fn options(&mut self, options: &str) -> &mut Config {
        self.options = Some(options.to_string());
        self
    }

    /// Gets the options.
    pub fn get_options(&self) -> Option<&str> {
        self.options.as_deref()
    }

    /// Sets the application name.
    pub fn application_name(&mut self, application_name: &str) -> &mut Config {
        self.application_name = Some(application_name.to_string());
        self
    }

    /// Gets the application name.
    pub fn get_application_name(&self) -> Option<&str> {
        self.application_name.as_deref()
    }

    /// Adds a host to connect to.
    pub fn host(&mut self, host: &str) -> &mut Config {
        self.host.push(host.to_string());
        self
    }

    /// Gets the hosts.
    pub fn get_hosts(&self) -> &[String] {
        &self.host
    }

    /// Sets a Unix socket path to connect to.
    #[cfg(unix)]
    pub fn host_path(&mut self, path: impl Into<PathBuf>) -> &mut Config {
        let path: PathBuf = path.into();
        self.host.push(path.to_string_lossy().to_string());
        self
    }

    /// Adds a port to connect to.
    pub fn port(&mut self, port: u16) -> &mut Config {
        self.port.push(port);
        self
    }

    /// Gets the ports.
    pub fn get_ports(&self) -> &[u16] {
        &self.port
    }

    /// Sets the timeout applied to socket-level connection attempts.
    pub fn connect_timeout(&mut self, connect_timeout: Duration) -> &mut Config {
        self.connect_timeout = Some(connect_timeout);
        self
    }

    /// Gets the connection timeout.
    pub fn get_connect_timeout(&self) -> Option<&Duration> {
        self.connect_timeout.as_ref()
    }

    /// Sets the notice callback.
    pub fn notice_callback<F>(&mut self, f: F) -> &mut Config
    where
        F: Fn(&str) + Send + Sync + 'static,
    {
        self.notice_callback = Arc::new(f);
        self
    }

    /// Opens a connection to a PostgreSQL database.
    pub fn connect(&self, _tls: crate::tls::NoTls) -> Result<Client, Error> {
        // Get connection parameters
        let _user = self.user.as_deref().unwrap_or(&whoami::username());
        let host = self.host.first().map(|s| s.as_str()).unwrap_or("localhost");
        let port = *self.port.first().unwrap_or(&5432);

        // Create socket
        let socket = if host.starts_with('/') {
            // Unix socket
            #[cfg(unix)]
            {
                let path = format!("{}/.s.PGSQL.{}", host, port);
                let stream = UnixStream::connect(path).map_err(Error::io)?;
                Socket::unix(stream)
            }
            #[cfg(not(unix))]
            {
                return Err(Error::config("Unix sockets not supported on this platform".into()));
            }
        } else {
            // TCP socket
            if let Some(timeout) = self.connect_timeout {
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
                let stream = stream.ok_or_else(|| Error::io(std::io::Error::new(
                    std::io::ErrorKind::Other,
                    "failed to connect",
                )))?;
                Socket::tcp(stream)
            } else {
                let stream = TcpStream::connect((host, port)).map_err(Error::io)?;
                Socket::tcp(stream)
            }
        };

        // Establish connection
        let connection = Connection::connect(socket, self, self.notice_callback.clone())?;
        Ok(Client::new(connection))
    }
}

impl FromStr for Config {
    type Err = Error;

    fn from_str(s: &str) -> Result<Config, Error> {
        // Simple parser for connection strings
        // Format: "host=localhost port=5432 user=postgres password=secret dbname=mydb"
        let mut config = Config::new();

        for part in s.split_whitespace() {
            if let Some((key, value)) = part.split_once('=') {
                // Strip surrounding single quotes if present
                let value = value.trim_matches('\'');

                match key {
                    "host" => {
                        config.host(value);
                    }
                    "port" => {
                        if let Ok(port) = value.parse() {
                            config.port(port);
                        }
                    }
                    "user" => {
                        config.user(value);
                    }
                    "password" => {
                        config.password(value);
                    }
                    "dbname" | "database" => {
                        config.dbname(value);
                    }
                    "application_name" => {
                        config.application_name(value);
                    }
                    "options" => {
                        config.options(value);
                    }
                    "connect_timeout" => {
                        if let Ok(secs) = value.parse::<u64>() {
                            config.connect_timeout(Duration::from_secs(secs));
                        }
                    }
                    _ => {} // Ignore unknown keys
                }
            }
        }

        Ok(config)
    }
}
