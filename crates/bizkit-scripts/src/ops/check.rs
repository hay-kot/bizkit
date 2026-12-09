//! Checks that need the platform: the hook point, the source and the owner.

use bizkit_core::ApiError;
use bizkit_core::Platform;
use bizkit_core::db::ProjectScope;
use bizkit_core::hooks::HookPoint;
use bizkit_core::validate::FieldErrors;

use crate::runner::ScriptsRunner;

pub(super) fn field_error(field: &str, message: impl Into<String>) -> ApiError {
    let mut errors = FieldErrors::default();
    errors.add(field, message);
    ApiError::Validation(errors)
}

pub(super) fn known_point<'a>(
    platform: &'a Platform,
    hook: &str,
) -> Result<&'a HookPoint, ApiError> {
    platform
        .hook_point(hook)
        .ok_or_else(|| field_error("hook", format!("unknown hook point {hook}")))
}

/// The source must load and export a default function. The sandbox says why
/// not.
pub(super) async fn check_loads(
    runner: &ScriptsRunner,
    platform: &Platform,
    source: &str,
) -> Result<(), ApiError> {
    runner
        .sandbox(platform)
        .check(source.into())
        .await
        .map_err(|message| field_error("source", message))
}

/// Checks that the hook point belongs to `target_kind` and that the item
/// exists in the project. Returns the item's canonical ID, as its resolver
/// spells it.
pub(super) async fn resolve_owner(
    platform: &Platform,
    scope: &ProjectScope,
    point: &HookPoint,
    (target_kind, target_id): (&str, &str),
) -> Result<String, ApiError> {
    if point.target.map(|kind| kind.id) != Some(target_kind) {
        return Err(field_error(
            "target_kind",
            format!("hook point {} belongs to {}, not {target_kind}", point.id, kind_of(point)),
        ));
    }
    let (kind, resolver) = platform.hook_target_kind(target_kind).ok_or_else(|| {
        ApiError::Internal(anyhow::anyhow!("target kind {target_kind} has no resolver"))
    })?;
    let id = target_id.trim();
    let found = resolver.find(platform, &scope.workspace(), &[id.to_owned()]).await?;
    found
        .into_iter()
        .find(|entity| entity.project_id == scope.project_id())
        .map(|entity| entity.id)
        .ok_or_else(|| {
            field_error("target_id", format!("no {} in this project with ID {id}", kind.noun))
        })
}

fn kind_of(point: &HookPoint) -> &'static str {
    point.target.map_or("no item", |kind| kind.id)
}
