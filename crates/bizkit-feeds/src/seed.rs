//! Sample data for `bizkit dev seed`: one feed and the script it asks for.

use anyhow::Context as _;
use bizkit_core::db::Db;
use bizkit_core::seed::{ScriptRequest, Seed};
use serde_json::json;

use crate::domain::{DEFAULT_MAX_BODY_BYTES, Verifier, new_public_key};
use crate::hooks::{EVENT_RECEIVED, FEED};
use crate::module::FEATURE;
use crate::store::{self, NewFeed};

const FEED_NAME: &str = "Webhooks";

fn event_received_source(sink_url: &str) -> anyhow::Result<String> {
    let url = serde_json::to_string(sink_url)?;
    Ok(format!(
        "export default async function (input, ctx) {{
  await ctx.fetch({url}, {{
    method: 'POST',
    json: {{ feed: input.feed.name, seq: input.event.seq, body: input.event.body }},
  }});
}}
"
    ))
}

pub(crate) async fn seed(db: &Db, seed: &mut Seed) -> anyhow::Result<()> {
    let scope = seed.project_scope();
    let public_key = new_public_key();
    // A secret-free verifier: the seed runs without BIZKIT_SECRETS_KEY.
    let new = NewFeed {
        name: FEED_NAME,
        public_key: &public_key,
        enabled: true,
        verifier: &Verifier::None,
        event_id_from: None,
        max_body_bytes: DEFAULT_MAX_BODY_BYTES,
        retention_days: None,
        retention_count: None,
    };
    let mut tx = db.write().await?;
    let id = store::create_feed(&mut tx, &scope, &new, seed.now())
        .await
        .context("creating the seeded feed")?;
    tx.commit().await?;

    let ns = &seed.team().ns;
    let sink_name = format!("seed-{ns}-feed");
    let sink_url = format!("{}/__test/sink/{sink_name}", seed.base_url());
    seed.request_script(ScriptRequest {
        target_kind: FEED.id.to_owned(),
        target_id: id.to_string(),
        hook: EVENT_RECEIVED.id.to_owned(),
        name: "Post to the sink".to_owned(),
        source: event_received_source(&sink_url)?,
    });
    let ingest_url = format!("{}/in/{public_key}", seed.base_url());
    seed.record(
        FEATURE,
        json!({
            "feed": { "id": id, "name": FEED_NAME, "public_key": public_key },
            "ingest_url": ingest_url,
            "sink": { "name": sink_name, "url": sink_url },
        }),
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sink_url_is_a_js_string_literal() {
        let source = event_received_source("http://x.test/a\"b").unwrap();
        assert!(source.contains(r#"ctx.fetch("http://x.test/a\"b", {"#), "{source}");
    }
}
