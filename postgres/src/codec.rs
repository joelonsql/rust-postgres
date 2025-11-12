use bytes::{Bytes, BytesMut};
use fallible_iterator::FallibleIterator;
use postgres_protocol::message::backend;
use std::io::{self, Read, Write};

const DEFAULT_BUFFER_SIZE: usize = 8192;

pub enum FrontendMessage {
    Raw(Bytes),
}

pub enum BackendMessage {
    Normal {
        messages: BackendMessages,
    },
    Async(backend::Message),
}

pub struct BackendMessages(BytesMut);

impl FallibleIterator for BackendMessages {
    type Item = backend::Message;
    type Error = io::Error;

    fn next(&mut self) -> io::Result<Option<backend::Message>> {
        backend::Message::parse(&mut self.0)
    }
}

/// Reads and frames PostgreSQL protocol messages from a stream.
pub struct MessageReader<R> {
    stream: R,
    read_buf: BytesMut,
}

impl<R: Read> MessageReader<R> {
    pub fn new(stream: R) -> Self {
        MessageReader {
            stream,
            read_buf: BytesMut::with_capacity(DEFAULT_BUFFER_SIZE),
        }
    }

    /// Reads a complete backend message from the stream.
    pub fn read_message(&mut self) -> io::Result<BackendMessage> {
        loop {
            // Try to decode a message from the buffer
            if let Some(message) = self.try_decode()? {
                return Ok(message);
            }

            // Need more data - read from stream
            let mut temp_buf = vec![0u8; DEFAULT_BUFFER_SIZE];
            let n = self.stream.read(&mut temp_buf)?;
            if n == 0 {
                return Err(io::Error::new(
                    io::ErrorKind::UnexpectedEof,
                    "connection closed",
                ));
            }

            self.read_buf.extend_from_slice(&temp_buf[..n]);
        }
    }

    fn try_decode(&mut self) -> io::Result<Option<BackendMessage>> {
        // Check if we have at least one complete message header
        if let Some(header) = backend::Header::parse(&self.read_buf)? {
            let len = header.len() as usize + 1;

            // Check if we have the complete message
            if self.read_buf.len() < len {
                return Ok(None);
            }

            // Check for async messages (notices, notifications, parameter status)
            match header.tag() {
                backend::NOTICE_RESPONSE_TAG
                | backend::NOTIFICATION_RESPONSE_TAG
                | backend::PARAMETER_STATUS_TAG => {
                    let message = backend::Message::parse(&mut self.read_buf)?.unwrap();
                    return Ok(Some(BackendMessage::Async(message)));
                }
                _ => {}
            }

            // For normal messages, parse and extract ONE message
            let message_bytes = self.read_buf.split_to(len);

            // Return this one message wrapped in BackendMessages
            Ok(Some(BackendMessage::Normal {
                messages: BackendMessages(message_bytes),
            }))
        } else {
            Ok(None)
        }
    }
}

/// Writes PostgreSQL protocol messages to a stream.
pub struct MessageWriter<W> {
    stream: W,
}

impl<W: Write> MessageWriter<W> {
    pub fn new(stream: W) -> Self {
        MessageWriter { stream }
    }

    pub fn write_message(&mut self, message: FrontendMessage) -> io::Result<()> {
        match message {
            FrontendMessage::Raw(buf) => {
                self.stream.write_all(&buf)?;
                self.stream.flush()?;
            }
        }
        Ok(())
    }
}
