//! Sequence conversion: a sequence names an analytics goal, and a run
//! converts when its contact reaches that goal within the sequence's window.
//! Mailing doesn't depend on analytics: goals come through the
//! `analytics.goal` hook target kind, and conversions through the core
//! [`GoalReached`] event, matched to contacts by address.

use anyhow::Context as _;
use bizkit_core::auth::normalize_email;
use bizkit_core::conversions::GoalReached;
use bizkit_core::ids::{ProjectId, WorkspaceId};
use bizkit_core::jobs::{JobCtx, Subscriber};
use bizkit_core::{ApiError, Platform};

use crate::ops::field_error;
use crate::send::MAILING;
use crate::store;

/// The hook target kind analytics declares for its goals.
const GOAL_KIND: &str = "analytics.goal";

/// The window a sequence gets when none is given, in days.
pub(crate) const DEFAULT_WINDOW_DAYS: u32 = 30;
/// The longest window, in days.
pub(crate) const MAX_WINDOW_DAYS: u32 = 90;

/// The canonical ID of `goal_id` when it is a goal of `project_id`, else a
/// 400 on `goal_id`.
pub(crate) async fn check_goal(
    platform: &Platform,
    workspace_id: WorkspaceId,
    project_id: ProjectId,
    goal_id: &str,
) -> Result<String, ApiError> {
    let Some((_, resolver)) = platform.hook_target_kind(GOAL_KIND) else {
        return Err(field_error("goal_id", "needs the analytics module"));
    };
    let found = resolver
        .find(platform, workspace_id, &[goal_id.to_owned()])
        .await
        .context("finding the goal")?;
    found
        .into_iter()
        .find(|goal| goal.project_id == project_id)
        .map(|goal| goal.id)
        .ok_or_else(|| field_error("goal_id", "is not an analytics goal of the list's project"))
}

/// Records [`GoalReached`] as conversions of the runs it falls in.
#[derive(Debug, Clone, Copy)]
pub(crate) struct ConversionSubscriber;

impl Subscriber<GoalReached> for ConversionSubscriber {
    const NAME: &'static str = "mailing.conversions";
    const LANE: bizkit_core::jobs::Lane = MAILING;

    async fn handle(&self, cx: JobCtx, event: GoalReached) -> anyhow::Result<()> {
        let platform = &cx.platform;
        // Mailing records nothing while it is off, so a goal reached then
        // credits no run, even after mailing is back on.
        if !platform.feature_enabled(event.workspace_id, "mailing").await? {
            return Ok(());
        }
        let reached = GoalReached { email: normalize_email(&event.email), ..event };
        let mut tx = platform.db().write().await?;
        store::insert_conversions(&mut *tx, &reached).await.context("recording conversions")?;
        tx.commit().await
    }
}
