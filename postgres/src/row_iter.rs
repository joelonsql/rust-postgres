use crate::Row;
use fallible_iterator::FallibleIterator;

/// An iterator over query results.
pub struct RowIter<'a> {
    _marker: std::marker::PhantomData<&'a ()>,
}

impl FallibleIterator for RowIter<'_> {
    type Item = Row;
    type Error = crate::Error;

    fn next(&mut self) -> Result<Option<Self::Item>, Self::Error> {
        Ok(None)
    }
}
