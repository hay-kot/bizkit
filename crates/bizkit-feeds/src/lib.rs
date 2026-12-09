//! The bizkit feeds module: webhook feeds. A feed has an ingest URL, a
//! verifier that checks each delivery, and an ordered list of stored events
//! that token holders read.

mod domain;
mod events;
mod hooks;
mod module;
mod ops;
mod public;
mod resolve;
mod store;

pub use crate::module::FeedsModule;

/// The tables that hold tenant data.
const TABLES: [&str; 3] = ["feeds", "feed_events", "feed_rejections"];
