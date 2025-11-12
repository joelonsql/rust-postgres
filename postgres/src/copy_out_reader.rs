use std::io::{self, Read};

/// A reader for COPY TO STDOUT operations.
pub struct CopyOutReader<'a> {
    _marker: std::marker::PhantomData<&'a ()>,
}

impl Read for CopyOutReader<'_> {
    fn read(&mut self, _buf: &mut [u8]) -> io::Result<usize> {
        unimplemented!("copy_out not yet implemented")
    }
}
