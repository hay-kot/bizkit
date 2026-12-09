//! The public ingest route static sites post to, nested at `/f`.

mod ingest;
mod parse;
mod respond;

pub(crate) use self::ingest::{FormKeys, IngestDocs, router};
