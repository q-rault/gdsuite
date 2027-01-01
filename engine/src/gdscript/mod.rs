//! A GDScript interpreter. It runs the tree gdanalyzer builds, which already
//! carries types and resolved names. Anything it doesn't know is an error.
mod builtins;
mod colors;
mod object;
mod ops;
mod random;
mod value;
mod vm;

pub use vm::test;
