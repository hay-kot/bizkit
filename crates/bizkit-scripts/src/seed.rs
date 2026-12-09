//! Sample data for `bizkit dev seed`: the scripts other modules asked for.

use anyhow::Context as _;
use bizkit_core::db::Db;
use bizkit_core::seed::Seed;
use serde_json::json;

use crate::runner::FEATURE;
use crate::store::{self, NewScript, Owner};

/// Creates every requested script. The scripts module must seed after the
/// modules that request scripts, which the module list guarantees by
/// putting it last.
pub(crate) async fn seed(db: &Db, seed: &mut Seed) -> anyhow::Result<()> {
    let scope = seed.project_scope();
    let now = seed.now();
    let mut created = Vec::new();
    let mut tx = db.write().await?;
    for request in seed.take_scripts() {
        let new = NewScript {
            owner: Owner { kind: &request.target_kind, id: &request.target_id },
            hook: &request.hook,
            name: &request.name,
            source: &request.source,
            enabled: true,
        };
        let id = store::create_script(&mut tx, &scope, &new, now)
            .await
            .map_err(|err| anyhow::anyhow!("{err:?}"))
            .with_context(|| format!("creating the {} script", request.hook))?;
        created.push(json!({
            "id": id,
            "name": request.name,
            "target_kind": request.target_kind,
            "target_id": request.target_id,
            "hook": request.hook,
        }));
    }
    tx.commit().await?;
    seed.record(FEATURE, json!({ "scripts": created }));
    Ok(())
}
