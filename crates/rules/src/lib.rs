//! Classifies a scanned tree. Order: protected paths, then rules, then unclassified.
//! This crate only reads. Nothing here deletes.

pub mod engine;
pub mod env;
pub mod maven;
pub mod paths;
pub mod protected;
pub mod rule;
pub mod winapp2;

pub use engine::{classify, Hit, RuleSet};
pub use env::Env;
pub use protected::{Guard, Protected};
pub use rule::{Rule, Verdict};
