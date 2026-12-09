//! The bizkit feeds module: webhook feeds. A feed has an ingest URL, a
//! verifier that checks each delivery, and an ordered list of stored events
//! that token holders read.

mod domain;
mod events;
mod hooks;
mod hub;
mod mirror;
mod module;
mod ops;
mod public;
mod resolve;
mod retention;
#[cfg(feature = "test-hooks")]
mod seed;
mod store;

pub use crate::module::FeedsModule;

/// The tables that hold tenant data.
const TABLES: [&str; 5] =
    ["feeds", "feed_events", "feed_rejections", "feed_cursors", "feed_sources"];
