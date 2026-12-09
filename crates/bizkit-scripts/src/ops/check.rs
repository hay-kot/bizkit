//! Checks that need the platform: the hook point, the source and the
//! targets.

use bizkit_core::ApiError;
use bizkit_core::Platform;
use bizkit_core::db::ProjectScope;
use bizkit_core::hooks::HookPoint;
use bizkit_core::validate::FieldErrors;

use crate::domain::{ANY_ENTITY, clean_targets};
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

/// Cleans the targets and asks the target kind's resolver about each ID.
/// The result holds canonical IDs, as the resolver spells them.
pub(super) async fn resolve_targets(
    platform: &Platform,
    scope: &ProjectScope,
    point: &HookPoint,
    raw: &[String],
) -> Result<Vec<String>, ApiError> {
    let cleaned = clean_targets(raw, point.target.is_some(), point.id)
        .map_err(|message| field_error("targets", message))?;
    let Some(kind) = point.target else { return Ok(cleaned) };
    let (_, entities) = platform.hook_target_kind(kind.id).ok_or_else(|| {
        ApiError::Internal(anyhow::anyhow!("target kind {} has no resolver", kind.id))
    })?;
    let mut resolved: Vec<String> = Vec::with_capacity(cleaned.len());
    let mut unknown = Vec::new();
    for id in cleaned {
        if id == ANY_ENTITY {
            resolved.push(id);
            continue;
        }
        let found = entities.find(platform, &scope.workspace(), std::slice::from_ref(&id)).await?;
        match found.into_iter().find(|entity| entity.project_id == scope.project_id()) {
            Some(entity) if !resolved.contains(&entity.id) => resolved.push(entity.id),
            Some(_) => {}
            None => unknown.push(id),
        }
    }
    if unknown.is_empty() {
        Ok(resolved)
    } else {
        Err(field_error(
            "targets",
            format!("no {} in this project with ID {}", kind.noun, unknown.join(", ")),
        ))
    }
}
