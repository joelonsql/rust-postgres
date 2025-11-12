/// A token that can be used to cancel a query.
#[derive(Debug, Clone)]
pub struct CancelToken {
    process_id: i32,
    secret_key: i32,
}

impl CancelToken {
    pub(crate) fn new(process_id: i32, secret_key: i32) -> CancelToken {
        CancelToken {
            process_id,
            secret_key,
        }
    }

    /// Returns the process ID.
    pub fn process_id(&self) -> i32 {
        self.process_id
    }

    /// Returns the secret key.
    pub fn secret_key(&self) -> i32 {
        self.secret_key
    }
}
