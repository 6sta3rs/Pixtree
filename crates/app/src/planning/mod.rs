//! Plan zmian: dopisywanie do niego i wykonanie.
mod edit;
pub mod eta;
mod execute;
mod junk;
pub mod library;
pub mod problems;
mod start;

pub use edit::{gone_text, retarget};
#[cfg(test)]
mod library_tests;
