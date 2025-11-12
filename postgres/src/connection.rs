use crate::codec::{BackendMessage, FrontendMessage, MessageReader, MessageWriter};
use crate::socket::{Socket, SharedSocket};
use crate::{Error, Notification};
use bytes::BytesMut;
use fallible_iterator::FallibleIterator;
use postgres_protocol::authentication;
use postgres_protocol::authentication::sasl;
use postgres_protocol::authentication::sasl::ScramSha256;
use postgres_protocol::message::backend::Message;
use postgres_protocol::message::frontend;
use std::collections::{HashMap, VecDeque};
use std::sync::Arc;

pub struct Connection {
    reader: MessageReader<SharedSocket>,
    writer: MessageWriter<SharedSocket>,
    socket: SharedSocket,  // Keep a reference to the socket for timeout control
    parameters: HashMap<String, String>,
    notifications: VecDeque<Notification>,
    notice_callback: Arc<dyn Fn(&str) + Sync + Send>,
    process_id: i32,
    secret_key: i32,
}

impl Connection {
    /// Establish a new connection to the PostgreSQL server
    pub fn connect(
        socket: Socket,
        config: &crate::Config,
        notice_callback: Arc<dyn Fn(&str) + Sync + Send>,
    ) -> Result<Connection, Error> {
        let shared = SharedSocket::new(socket);
        let reader = MessageReader::new(shared.clone());
        let writer = MessageWriter::new(shared.clone());

        let mut conn = Connection {
            reader,
            writer,
            socket: shared,
            parameters: HashMap::new(),
            notifications: VecDeque::new(),
            notice_callback,
            process_id: 0,
            secret_key: 0,
        };

        // Send startup message
        conn.startup(config)?;

        // Authenticate
        conn.authenticate(config)?;

        // Read backend information
        conn.read_info()?;

        Ok(conn)
    }

    fn startup(&mut self, config: &crate::Config) -> Result<(), Error> {
        let user = config
            .get_user()
            .ok_or_else(|| Error::config("user missing".into()))?;

        let mut params = vec![("client_encoding", "UTF8"), ("user", user)];

        if let Some(dbname) = config.get_dbname() {
            params.push(("database", dbname));
        }
        if let Some(application_name) = config.get_application_name() {
            params.push(("application_name", application_name));
        }
        if let Some(options) = config.get_options() {
            params.push(("options", options));
        }

        let mut buf = BytesMut::new();
        frontend::startup_message(params, &mut buf).map_err(Error::io)?;

        self.writer
            .write_message(FrontendMessage::Raw(buf.freeze()))
            .map_err(Error::io)?;

        Ok(())
    }

    fn authenticate(&mut self, config: &crate::Config) -> Result<(), Error> {
        let user = config
            .get_user()
            .ok_or_else(|| Error::config("user missing".into()))?;

        loop {
            let message = self.read_message()?;

            match message {
                Message::AuthenticationOk => return Ok(()),
                Message::AuthenticationCleartextPassword => {
                    let password = config
                        .get_password()
                        .ok_or_else(|| Error::config("password missing".into()))?;
                    self.send_password(password.as_bytes())?;
                }
                Message::AuthenticationMd5Password(body) => {
                    let password = config
                        .get_password()
                        .ok_or_else(|| Error::config("password missing".into()))?;
                    let output =
                        authentication::md5_hash(user.as_bytes(), password.as_bytes(), body.salt());
                    self.send_password(output.as_bytes())?;
                }
                Message::AuthenticationSasl(body) => {
                    let password = config
                        .get_password()
                        .ok_or_else(|| Error::config("password missing".into()))?;

                    // Check for SCRAM-SHA-256
                    let mut has_scram = false;
                    let mut mechanisms = body.mechanisms();
                    while let Some(mechanism) = mechanisms.next().map_err(|e| Error::parse(e))? {
                        if mechanism == sasl::SCRAM_SHA_256 {
                            has_scram = true;
                            break;
                        }
                    }

                    if !has_scram {
                        return Err(Error::authentication(
                            "unsupported SASL mechanism".into(),
                        ));
                    }

                    self.authenticate_sasl(password)?;
                }
                Message::ErrorResponse(body) => return Err(Error::db(body)),
                Message::AuthenticationKerberosV5
                | Message::AuthenticationScmCredential
                | Message::AuthenticationGss
                | Message::AuthenticationSspi => {
                    return Err(Error::authentication(
                        "unsupported authentication method".into(),
                    ))
                }
                _ => return Err(Error::unexpected_message()),
            }
        }
    }

    fn send_password(&mut self, password: &[u8]) -> Result<(), Error> {
        let mut buf = BytesMut::new();
        frontend::password_message(password, &mut buf).map_err(Error::io)?;
        self.writer
            .write_message(FrontendMessage::Raw(buf.freeze()))
            .map_err(Error::io)?;
        Ok(())
    }

    fn authenticate_sasl(&mut self, password: &str) -> Result<(), Error> {
        let channel_binding = sasl::ChannelBinding::unsupported();
        let mut scram = ScramSha256::new(password.as_bytes(), channel_binding);

        // Send initial response
        let mut buf = BytesMut::new();
        frontend::sasl_initial_response(sasl::SCRAM_SHA_256, scram.message(), &mut buf)
            .map_err(Error::io)?;
        self.writer
            .write_message(FrontendMessage::Raw(buf.freeze()))
            .map_err(Error::io)?;

        // Receive server-first-message
        let message = self.read_message()?;
        let body = match message {
            Message::AuthenticationSaslContinue(body) => body,
            Message::ErrorResponse(body) => return Err(Error::db(body)),
            _ => return Err(Error::unexpected_message()),
        };

        scram
            .update(body.data())
            .map_err(|e| Error::authentication(e.to_string().into()))?;

        // Send client-final-message
        let mut buf = BytesMut::new();
        frontend::sasl_response(scram.message(), &mut buf).map_err(Error::io)?;
        self.writer
            .write_message(FrontendMessage::Raw(buf.freeze()))
            .map_err(Error::io)?;

        // Receive server-final-message
        let message = self.read_message()?;
        let body = match message {
            Message::AuthenticationSaslFinal(body) => body,
            Message::ErrorResponse(body) => return Err(Error::db(body)),
            _ => return Err(Error::unexpected_message()),
        };

        scram
            .finish(body.data())
            .map_err(|e| Error::authentication(e.to_string().into()))?;

        // Receive AuthenticationOk
        let message = self.read_message()?;
        match message {
            Message::AuthenticationOk => Ok(()),
            Message::ErrorResponse(body) => Err(Error::db(body)),
            _ => Err(Error::unexpected_message()),
        }
    }

    fn read_info(&mut self) -> Result<(), Error> {
        loop {
            let message = self.read_message()?;

            match message {
                Message::BackendKeyData(body) => {
                    self.process_id = body.process_id();
                    self.secret_key = body.secret_key();
                }
                Message::ParameterStatus(body) => {
                    self.parameters.insert(
                        body.name().map_err(|e| Error::parse(e))?.to_string(),
                        body.value().map_err(|e| Error::parse(e))?.to_string(),
                    );
                }
                Message::ReadyForQuery(_) => return Ok(()),
                Message::ErrorResponse(body) => return Err(Error::db(body)),
                Message::NoticeResponse(body) => {
                    if let Ok(fields) = body.fields().collect::<Vec<_>>() {
                        for field in fields {
                            if field.type_() == b'M' {
                                if let Ok(msg) = std::str::from_utf8(field.value_bytes()) {
                                    (self.notice_callback)(msg);
                                }
                            }
                        }
                    }
                }
                _ => {}
            }
        }
    }

    fn handle_async_message(&mut self, msg: Message) -> Result<(), Error> {
        match msg {
            Message::NoticeResponse(ref body) => {
                if let Ok(fields) = body.fields().collect::<Vec<_>>() {
                    for field in fields {
                        if field.type_() == b'M' {
                            if let Ok(msg) = std::str::from_utf8(field.value_bytes()) {
                                (self.notice_callback)(msg);
                            }
                        }
                    }
                }
            }
            Message::NotificationResponse(body) => {
                let notification = Notification::new(
                    body.process_id(),
                    body.channel().map_err(|e| Error::parse(e))?.to_string(),
                    body.message().map_err(|e| Error::parse(e))?.to_string(),
                );
                self.notifications.push_back(notification);
            }
            Message::ParameterStatus(body) => {
                self.parameters.insert(
                    body.name().map_err(|e| Error::parse(e))?.to_string(),
                    body.value().map_err(|e| Error::parse(e))?.to_string(),
                );
            }
            _ => {}
        }
        Ok(())
    }

    pub(crate) fn read_message(&mut self) -> Result<Message, Error> {
        loop {
            let backend_msg = self.reader.read_message().map_err(Error::io)?;

            match backend_msg {
                BackendMessage::Normal { mut messages } => {
                    // Return the first message
                    if let Some(msg) = messages.next().map_err(Error::parse)? {
                        return Ok(msg);
                    }
                }
                BackendMessage::Async(msg) => {
                    self.handle_async_message(msg)?;
                }
            }
        }
    }

    pub(crate) fn send_message(&mut self, message: FrontendMessage) -> Result<(), Error> {
        self.writer.write_message(message).map_err(Error::io)
    }

    pub(crate) fn notifications_mut(&mut self) -> &mut VecDeque<Notification> {
        &mut self.notifications
    }

    pub fn process_id(&self) -> i32 {
        self.process_id
    }

    pub fn secret_key(&self) -> i32 {
        self.secret_key
    }

    /// Reads messages from the connection until a notification is received or an error occurs.
    /// This is used for blocking notification iterators.
    pub(crate) fn read_until_notification(&mut self, timeout: Option<std::time::Duration>) -> Result<(), Error> {
        // Set read timeout if specified
        if let Some(timeout) = timeout {
            self.socket.set_read_timeout(Some(timeout)).map_err(Error::io)?;
        }

        let result = loop {
            let backend_msg = match self.reader.read_message() {
                Ok(msg) => msg,
                Err(e) => {
                    // Check if this is a timeout error
                    if e.kind() == std::io::ErrorKind::WouldBlock || e.kind() == std::io::ErrorKind::TimedOut {
                        // Timeout reached, no notification received
                        break Ok(());
                    } else {
                        break Err(Error::io(e));
                    }
                }
            };

            match backend_msg {
                BackendMessage::Async(msg) => {
                    self.handle_async_message(msg)?;
                    // Check if we got a notification
                    if !self.notifications.is_empty() {
                        break Ok(());
                    }
                }
                BackendMessage::Normal { .. } => {
                    // Unexpected normal message when waiting for notifications
                    // Just continue reading
                }
            }
        };

        // Reset timeout to None (blocking)
        if timeout.is_some() {
            let _ = self.socket.set_read_timeout(None);
        }

        result
    }
}
