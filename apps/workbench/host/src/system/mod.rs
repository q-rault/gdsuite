//! What the editor asks of macOS, in one place: another system would have its own
//! module behind the same functions.

mod macos;
pub(crate) use macos::*;

mod unix;
pub(crate) use unix::*;
