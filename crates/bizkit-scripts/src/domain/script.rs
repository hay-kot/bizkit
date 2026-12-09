//! Scripts: their names, sources and the entities they bind to.

use bizkit_core::id_type;
use bizkit_core::time::UnixMillis;
use bizkit_core::validate::FieldErrors;
use serde::Serialize;
use utoipa::ToSchema;

use crate::MAX_SOURCE_BYTES;

id_type!(ScriptId, "The ID of a script.");

/// The target ID that means every entity of the hook point's target kind.
pub(crate) const ANY_ENTITY: &str = "*";

/// The most targets one script binds to.
const MAX_TARGETS: usize = 50;

/// The longest target ID, in bytes. Resolvers decide what an ID looks like;
/// this only bounds what the database holds.
const MAX_TARGET_BYTES: usize = 200;

/// A script as the API shows it.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub(crate) struct Script {
    /// The script ID.
    pub id: ScriptId,
    /// The hook point it runs on, such as `forms.submission_created`. Fixed
    /// after create.
    pub hook: String,
    /// A display name.
    pub name: String,
    /// The JavaScript module. Its default export runs.
    pub source: String,
    /// Whether the script runs. A disabled script keeps its place on a sync
    /// hook point, so enabling it again can't clash with a newer script.
    pub enabled: bool,
    /// The entities it runs for: IDs of the hook point's target kind, or
    /// `*` for every entity.
    pub targets: Vec<String>,
    /// When it was created.
    pub created_at: UnixMillis,
    /// When it last changed.
    pub updated_at: UnixMillis,
}

/// A script in a list: everything but the source.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub(crate) struct ScriptSummary {
    /// The script ID.
    pub id: ScriptId,
    /// The hook point it runs on.
    pub hook: String,
    /// A display name.
    pub name: String,
    /// Whether the script runs.
    pub enabled: bool,
    /// The entities it runs for, or `*` for every entity.
    pub targets: Vec<String>,
    /// When it was created.
    pub created_at: UnixMillis,
    /// When it last changed.
    pub updated_at: UnixMillis,
}

impl From<Script> for ScriptSummary {
    fn from(script: Script) -> Self {
        Self {
            id: script.id,
            hook: script.hook,
            name: script.name,
            enabled: script.enabled,
            targets: script.targets,
            created_at: script.created_at,
            updated_at: script.updated_at,
        }
    }
}

/// Checks the source's size. Whether it loads is the sandbox's call.
pub(crate) fn check_source(errors: &mut FieldErrors, source: &str) {
    if source.trim().is_empty() {
        errors.add("source", "must not be empty");
    } else if source.len() > MAX_SOURCE_BYTES {
        errors.add("source", format!("must be at most {} KiB", MAX_SOURCE_BYTES >> 10));
    }
}

/// Trims and checks a script's targets. `binds_entities` is whether the hook
/// point has a target kind; without one only `*` makes sense. `*` stands for
/// every entity, so it can't sit beside specific IDs.
///
/// # Errors
///
/// The first problem, worded for the `targets` field.
pub(crate) fn clean_targets(
    raw: &[String],
    binds_entities: bool,
    hook: &str,
) -> Result<Vec<String>, String> {
    let mut targets: Vec<String> = Vec::with_capacity(raw.len());
    for target in raw.iter().map(|target| target.trim()) {
        if target.is_empty() {
            return Err("an ID must not be empty".to_owned());
        }
        if target.len() > MAX_TARGET_BYTES {
            return Err(format!("an ID must be at most {MAX_TARGET_BYTES} bytes"));
        }
        if !targets.iter().any(|seen| seen == target) {
            targets.push(target.to_owned());
        }
    }
    if targets.is_empty() {
        return Err(format!(
            "must name at least one target; use [\"{ANY_ENTITY}\"] for every entity"
        ));
    }
    if targets.len() > MAX_TARGETS {
        return Err(format!("must have at most {MAX_TARGETS} targets"));
    }
    let any = targets.iter().any(|target| target == ANY_ENTITY);
    if any && targets.len() > 1 {
        return Err(format!("\"{ANY_ENTITY}\" means every entity, so it can't go with other IDs"));
    }
    if !binds_entities && !any {
        return Err(format!(
            "hook point {hook} has no target kind, so only \"{ANY_ENTITY}\" is allowed"
        ));
    }
    Ok(targets)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn clean(targets: &[&str], binds: bool) -> Result<Vec<String>, String> {
        let owned: Vec<String> = targets.iter().map(|target| (*target).to_owned()).collect();
        clean_targets(&owned, binds, "x.y")
    }

    #[test]
    fn targets_are_trimmed_and_deduplicated() {
        assert_eq!(clean(&[" a ", "b", "a"], true).unwrap(), ["a", "b"]);
        assert_eq!(clean(&["*"], false).unwrap(), ["*"]);
    }

    #[test]
    fn bad_targets_say_why() {
        assert!(clean(&[], true).unwrap_err().contains("at least one"));
        assert!(clean(&[" "], true).unwrap_err().contains("empty"));
        assert!(clean(&["*", "a"], true).unwrap_err().contains("every entity"));
        assert!(clean(&["a"], false).unwrap_err().contains("no target kind"));
        assert!(clean(&[&"a".repeat(201)], true).unwrap_err().contains("200 bytes"));
        let many: Vec<String> = (0..51).map(|n| format!("t{n}")).collect();
        let many: Vec<&str> = many.iter().map(String::as_str).collect();
        assert!(clean(&many, true).unwrap_err().contains("at most 50"));
    }

    #[test]
    fn sources_are_checked_for_size() {
        let mut errors = FieldErrors::default();
        check_source(&mut errors, "export default () => 1");
        assert!(errors.is_empty());
        check_source(&mut errors, "  ");
        check_source(&mut errors, &"x".repeat(MAX_SOURCE_BYTES + 1));
        assert_eq!(errors.as_map()["source"].len(), 2);
    }
}
