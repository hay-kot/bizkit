//! The public ingest route, `POST /in/{public_key}`.

mod ingest;

pub(crate) use self::ingest::{IngestDocs, router};
