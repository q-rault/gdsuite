//! A GDScript interpreter, and the scene tree that runs projects on it. It
//! runs the tree gdanalyzer builds, which already carries types and resolved
//! names. Anything it doesn't know is an error.
mod binary;
mod builtins;
mod canvas;
mod classdb;
mod colors;
mod container;
mod faults;
mod hash;
mod main_loop;
mod members;
mod object;
mod ops;
mod random;
mod resource;
mod space;
mod system;
mod tree;
mod typing;
mod value;
mod vm;

pub use builtins::bytes;
pub use main_loop::{Options, Output, run};
#[cfg(test)]
pub use value::text;
pub use value::{Value, packed_ints};
pub use vm::test;
