//! Asks the feed's `feeds.verify` script whether a delivery is genuine.

use bizkit_core::hooks::{HookResult, HookTarget};

use super::delivery::Delivery;
use crate::domain::{Verdict, verify_input};
use crate::hooks::VERIFY;

/// What the script decided.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Decision {
    /// Take the delivery, with the sender's event ID if the script found it.
    Accepted { event_id: Option<String> },
    /// The script said no, with its reason.
    Rejected(String),
    /// No answer: no script attached, or it failed. Fails closed.
    Failed(String),
}

pub(super) async fn decide(delivery: &Delivery<'_>) -> Decision {
    let Delivery { platform, scope, feed, query, headers, body } = *delivery;
    let target = HookTarget { scope: *scope, entity: Some(feed.id.to_string()) };
    let input = verify_input(feed, query, headers, body);
    match platform.call_sync_hook(VERIFY.id, target, &input).await {
        HookResult::Returned(value) => match Verdict::parse(&value) {
            Ok(verdict) if verdict.accept => {
                Decision::Accepted { event_id: verdict.provider_event_id() }
            }
            Ok(verdict) => Decision::Rejected(
                verdict
                    .reason
                    .unwrap_or_else(|| "the verifier script rejected the delivery".to_owned()),
            ),
            Err(message) => Decision::Failed(format!("the verifier script's answer: {message}")),
        },
        // No script attached, or the feature is off: nothing can vouch.
        HookResult::Continue => {
            Decision::Failed("no verifier script is attached to this feed".to_owned())
        }
        HookResult::Rejected { status, message } => {
            Decision::Failed(format!("the verifier script failed ({status}): {message}"))
        }
    }
}
