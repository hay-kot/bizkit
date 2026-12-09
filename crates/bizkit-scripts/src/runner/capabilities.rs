//! The registered script capabilities a run gets.

use bizkit_core::Platform;
use bizkit_core::hooks::{HookPoint, HookTarget};

use crate::CapabilityGrant;

/// The capabilities core gives a script of `target` on `point`, or `None`
/// when it gets none. Core already leaves out those the point refuses and
/// those whose module is off in the workspace.
pub(super) async fn grant(
    platform: &Platform,
    point: &HookPoint,
    target: &HookTarget,
) -> anyhow::Result<Option<CapabilityGrant>> {
    let capabilities = platform.script_capabilities(point, target.scope.workspace_id()).await?;
    Ok((!capabilities.is_empty()).then(|| CapabilityGrant {
        platform: platform.clone(),
        target: target.clone(),
        point: *point,
        capabilities,
    }))
}
