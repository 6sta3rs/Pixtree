//! Plan zmian: dopisywanie do niego i wykonanie.
mod edit;
mod execute;
mod junk;
pub mod library;

pub use edit::retarget;
#[cfg(test)]
mod library_tests;
