//! Sample scripts for the dev stack's demo workspace.

use anyhow::Context as _;
use bizkit_core::DemoSeed;
use bizkit_core::db::Db;

use crate::api::{ScriptId, TestCase};
use crate::store::{self, ScriptRow};

/// A demo script's source and test cases, shared with the dev stack's
/// `OpenTofu` config (`dev/tofu/main.tf`), so both make the same scripts.
macro_rules! demo_script {
    ($name:literal) => {
        (
            include_str!(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/../../dev/tofu/scripts/",
                $name,
                ".js"
            )),
            include_str!(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/../../dev/tofu/scripts/",
                $name,
                ".tests.json"
            )),
        )
    };
}

const POST_TO_DISCORD: (&str, &str) = demo_script!("post-to-discord");
const BLOCK_CASINO: (&str, &str) = demo_script!("block-casino-spam");
const LOG_STRIPE: (&str, &str) = demo_script!("log-stripe-events");
const EMAIL_LEADS: (&str, &str) = demo_script!("email-new-leads");
const WELCOME_SIGNUPS: (&str, &str) = demo_script!("welcome-new-signups");

/// Seeds "Post to Discord" (after each submission, for every form),
/// "Block casino spam" (before validation, for the Contact form when the
/// forms seed made one), "Email new leads" (after each Contact
/// submission) and "Log Stripe events" (for the Stripe endpoint,
/// only when the webhooks seed made one) and "Welcome new signups" (for the
/// Signup goal, only when the analytics seed made one) in the `website` project. A script
/// that already exists by name is left alone, and so is a sync point whose
/// slot another script holds.
pub(crate) async fn seed(db: &Db, seed: &DemoSeed) -> anyhow::Result<()> {
    let Some(&project_id) = seed.project_ids.get("website") else { return Ok(()) };
    let contact = seed.entities.get(&("forms.form".to_owned(), "Contact".to_owned()));
    let stripe = seed.entities.get(&("webhooks.endpoint".to_owned(), "Stripe".to_owned()));
    let signup = seed.entities.get(&("analytics.goal".to_owned(), "Signup".to_owned()));
    let existing = store::list_scripts(db.read(), seed.workspace_id, Some(project_id))
        .await
        .context("listing the demo scripts")?;
    let scripts = [
        ("Post to Discord", "forms.submission_created", false, POST_TO_DISCORD, None),
        ("Block casino spam", "forms.pre_validate", true, BLOCK_CASINO, contact),
        ("Email new leads", "forms.submission_created", false, EMAIL_LEADS, contact),
        ("Log Stripe events", "webhooks.request_received", false, LOG_STRIPE, stripe),
        ("Welcome new signups", "analytics.goal_converted", false, WELCOME_SIGNUPS, signup),
    ];
    let mut tx = db.write().await.context("starting the seed transaction")?;
    for (name, hook, sync, (source, tests), target) in scripts {
        // Without the endpoint, the goal, or the Contact form for the leads
        // mail, the script would run for nothing, or for every form.
        let missing_target = (hook.starts_with("webhooks.")
            || hook.starts_with("analytics.")
            || name == "Email new leads")
            && target.is_none();
        if missing_target || existing.iter().any(|script| script.name == name) {
            continue;
        }
        let tests: Vec<TestCase> = serde_json::from_str(tests)
            .with_context(|| format!("parsing the {name} test cases"))?;
        let row = ScriptRow {
            id: ScriptId::new(),
            workspace_id: seed.workspace_id,
            project_id,
            hook: hook.to_owned(),
            sync,
            target_ids: target.into_iter().cloned().collect(),
            name: name.to_owned(),
            source: source.to_owned(),
            tests,
            enabled: true,
            created_at: seed.now,
            updated_at: seed.now,
        };
        if store::sync_conflict(&mut *tx, &row).await.context("checking the sync slot")?.is_some() {
            continue;
        }
        store::insert_script(&mut tx, &row)
            .await
            .with_context(|| format!("inserting the {name} script"))?;
    }
    tx.commit().await.context("committing the demo scripts")?;
    Ok(())
}
