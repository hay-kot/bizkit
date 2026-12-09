//! Sources: the entities whose captured records a feed mirrors, and how a
//! record becomes an event body.

use bizkit_core::records::RecordCaptured;
use serde::Serialize;
use serde_json::json;
use utoipa::ToSchema;

use super::FeedId;

/// What `verified_by` says for a mirrored record: the platform captured it
/// itself, so no verifier ran.
pub(crate) const SOURCE_VERIFIER: &str = "source";

/// The header that names the source of a mirrored event.
const SOURCE_HEADER: &str = "x-bizkit-source";

/// A feed and one source it mirrors.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
pub(crate) struct FeedSource {
    /// The feed that stores the source's records.
    pub feed_id: FeedId,
    /// The source's kind, such as `forms.form`.
    pub source_kind: String,
    /// The source's ID.
    pub source_id: String,
}

/// A captured record as the feed stores it.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct MirroredRecord {
    /// `<kind>:<id>`, for the event's `origin` and its source header.
    pub origin: String,
    /// The event's request headers.
    pub headers: Vec<(String, String)>,
    /// The JSON body.
    pub body: Vec<u8>,
}

impl MirroredRecord {
    pub(crate) const CONTENT_TYPE: &'static str = "application/json";

    /// The event body is `{ source: {kind, id}, record_id, at, data }`, with
    /// the publisher's payload as `data` and `at` as RFC 3339, like the API's
    /// own times.
    pub(crate) fn new(record: &RecordCaptured) -> anyhow::Result<Self> {
        let origin = format!("{}:{}", record.source.kind, record.source.id);
        let body = serde_json::to_vec(&json!({
            "source": { "kind": record.source.kind, "id": record.source.id },
            "record_id": record.record_id,
            "at": record.at.to_rfc3339()?,
            "data": record.payload,
        }))?;
        Ok(Self { headers: vec![(SOURCE_HEADER.to_owned(), origin.clone())], origin, body })
    }
}

#[cfg(test)]
mod tests {
    use bizkit_core::db::ProjectScope;
    use bizkit_core::ids::{ProjectId, WorkspaceId};
    use bizkit_core::records::SourceRef;
    use bizkit_core::time::UnixMillis;
    use serde_json::Value;

    use super::*;

    #[test]
    fn a_record_becomes_a_json_body_with_its_source_in_a_header() {
        let record = RecordCaptured {
            scope: ProjectScope::for_tests(WorkspaceId::new(), ProjectId::new()),
            source: SourceRef { kind: "forms.form".to_owned(), id: "f-1".to_owned() },
            record_id: "s-9".to_owned(),
            at: UnixMillis(1_796_688_000_000),
            payload: json!({ "fields": { "name": "Ada" } }),
        };
        let mirrored = MirroredRecord::new(&record).unwrap();
        assert_eq!(mirrored.origin, "forms.form:f-1");
        assert_eq!(
            mirrored.headers,
            vec![("x-bizkit-source".to_owned(), "forms.form:f-1".to_owned())]
        );
        let body: Value = serde_json::from_slice(&mirrored.body).unwrap();
        assert_eq!(
            body,
            json!({
                "source": { "kind": "forms.form", "id": "f-1" },
                "record_id": "s-9",
                "at": "2026-12-08T00:00:00Z",
                "data": { "fields": { "name": "Ada" } },
            })
        );
    }
}
