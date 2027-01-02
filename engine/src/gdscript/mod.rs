//! A GDScript interpreter, and the scene tree that runs projects on it. It
//! runs the tree gdanalyzer builds, which already carries types and resolved
//! names. Anything it doesn't know is an error.
mod binary;
mod builtins;
mod bytes;
mod cache;
mod callables;
mod canvas;
mod chars;
mod classdb;
mod colors;
mod compression;
mod container;
mod dictionaries;
mod event;
mod extension;
mod faults;
mod grisu;
mod hash;
mod input;
pub mod keys;
mod libm;
mod lists;
mod main_loop;
mod marshalls;
mod members;
mod multibyte;
mod object;
mod ok_color;
mod ops;
mod pack;
mod random;
mod reader;
mod resource;
mod saver;
mod scalars;
mod settings;
mod singletons;
mod sorting;
mod space;
mod spatial;
mod state;
mod strings;
mod system;
mod tree;
mod typing;
mod value;
mod vectors;
mod vm;
mod window;
mod writer;

pub use builtins::bytes;
pub use main_loop::{Options, Output, run};
#[cfg(test)]
pub use value::text;
pub use value::{Value, packed_ints};
pub use vm::test;
