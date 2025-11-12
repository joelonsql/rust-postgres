//! Asynchronous notifications.

use crate::{Client, Notification};
use fallible_iterator::FallibleIterator;
use std::time::Duration;

/// An iterator over asynchronous notifications.
pub struct Notifications<'a> {
    client: &'a mut Client,
}

impl<'a> Notifications<'a> {
    pub(crate) fn new(client: &'a mut Client) -> Notifications<'a> {
        Notifications { client }
    }

    /// Returns a non-blocking iterator over buffered notifications.
    pub fn iter(&mut self) -> NotificationIter<'_> {
        NotificationIter {
            client: self.client,
            blocking: false,
            timeout: None,
        }
    }

    /// Returns a blocking iterator that waits for notifications.
    pub fn blocking_iter(&mut self) -> NotificationIter<'_> {
        NotificationIter {
            client: self.client,
            blocking: true,
            timeout: None,
        }
    }

    /// Returns an iterator that waits for notifications with a timeout.
    pub fn timeout_iter(&mut self, timeout: Duration) -> NotificationIter<'_> {
        NotificationIter {
            client: self.client,
            blocking: true,
            timeout: Some(timeout),
        }
    }
}

/// Iterator over notifications.
pub struct NotificationIter<'a> {
    client: &'a mut Client,
    blocking: bool,
    timeout: Option<Duration>,
}

impl FallibleIterator for NotificationIter<'_> {
    type Item = Notification;
    type Error = crate::Error;

    fn next(&mut self) -> Result<Option<Self::Item>, Self::Error> {
        // First check if there's a buffered notification
        if let Some(notification) = self.client.connection().notifications_mut().pop_front() {
            return Ok(Some(notification));
        }

        // If non-blocking, return None
        if !self.blocking {
            return Ok(None);
        }

        // For blocking mode, read from the connection until we get a notification (or timeout)
        self.client.connection().read_until_notification(self.timeout)?;

        // Now there might be a notification in the buffer (or we timed out)
        Ok(self.client.connection().notifications_mut().pop_front())
    }
}
