//! The public ingest route, `POST /in/{public_key}`.

mod delivery;
mod ingest;
mod script_verify;

pub(crate) use self::ingest::{IngestDocs, router};
