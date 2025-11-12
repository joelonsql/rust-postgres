use std::io::{self, Write};

/// A writer for COPY FROM STDIN operations.
pub struct CopyInWriter<'a> {
    _marker: std::marker::PhantomData<&'a ()>,
}

impl Write for CopyInWriter<'_> {
    fn write(&mut self, _buf: &[u8]) -> io::Result<usize> {
        unimplemented!("copy_in not yet implemented")
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}
