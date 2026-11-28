//! Goals that a person reached, announced with the person's email address so
//! other modules can credit their own records without depending on the
//! module that tracks goals.

use serde::{Deserialize, Serialize};

use crate::ids::{ProjectId, WorkspaceId};
use crate::jobs::Event;
use crate::time::UnixMillis;

/// A person with an email address reached a goal. Analytics publishes it
/// for identified people whose `email` trait is a plausible address; an
/// anonymous visitor's goals publish nothing.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GoalReached {
    /// The workspace.
    pub workspace_id: WorkspaceId,
    /// The project the goal belongs to.
    pub project_id: ProjectId,
    /// The goal, as the `analytics.goal` hook target kind names it.
    pub goal_id: String,
    /// The person's address, normalized with [`crate::auth::normalize_email`].
    pub email: String,
    /// When the event that reached the goal arrived.
    pub at: UnixMillis,
}

impl Event for GoalReached {
    const NAME: &'static str = "conversions.goal_reached";
}
