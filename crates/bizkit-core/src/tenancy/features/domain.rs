//! Which features exist and how a change request is read.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use crate::app::ModuleInfo;
use crate::validate::FieldErrors;

/// One compiled-in module and whether the workspace has it on.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
pub(crate) struct Feature {
    /// The module name.
    pub name: String,
    /// What the module provides.
    pub description: String,
    /// False when an admin turned it off in this workspace.
    pub enabled: bool,
}

/// One change in `workspaces.features.put`.
#[derive(Debug, Clone, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct FeatureChange {
    /// The module name. Core is not a feature.
    pub name: String,
    /// On or off.
    pub enabled: bool,
}

/// Every module with its state, given the names that are off.
pub(super) fn describe(modules: &[ModuleInfo], disabled: &BTreeSet<String>) -> Vec<Feature> {
    modules
        .iter()
        .map(|module| Feature {
            name: module.name.to_owned(),
            description: module.description.to_owned(),
            enabled: !disabled.contains(module.name),
        })
        .collect()
}

/// Refuses names that no compiled-in module has.
pub(super) fn check_names(
    modules: &[ModuleInfo],
    changes: &[FeatureChange],
) -> Result<(), FieldErrors> {
    let mut errors = FieldErrors::default();
    for (index, change) in changes.iter().enumerate() {
        if !modules.iter().any(|module| module.name == change.name) {
            errors.add(
                format!("features.{index}.name"),
                format!("{:?} is not a feature of this server", change.name),
            );
        }
    }
    errors.into_result()
}

#[cfg(test)]
mod tests {
    use super::*;

    const MODULES: [ModuleInfo; 2] = [
        ModuleInfo { name: "forms", description: "Forms" },
        ModuleInfo { name: "feeds", description: "Feeds" },
    ];

    #[test]
    fn describe_marks_the_disabled_ones() {
        let disabled = BTreeSet::from(["feeds".to_owned()]);
        let got = describe(&MODULES, &disabled);
        assert_eq!(got.iter().map(|f| f.enabled).collect::<Vec<_>>(), [true, false]);
    }

    #[test]
    fn unknown_names_are_field_errors_and_core_is_not_a_feature() {
        let changes = vec![
            FeatureChange { name: "forms".into(), enabled: false },
            FeatureChange { name: "core".into(), enabled: false },
            FeatureChange { name: "nope".into(), enabled: true },
        ];
        let errors = check_names(&MODULES, &changes).unwrap_err();
        let fields: Vec<_> = errors.as_map().keys().map(String::as_str).collect();
        assert_eq!(fields, ["features.1.name", "features.2.name"]);
    }
}
