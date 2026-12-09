//! The compiled-in feature modules, in registration order.

use bizkit_core::Module;

/// The modules this binary serves. Each feature crate adds one line.
pub(crate) fn modules() -> Vec<Box<dyn Module>> {
    vec![
        Box::new(bizkit_feeds::FeedsModule::new()),
        Box::new(bizkit_forms::FormsModule::new()),
        Box::new(bizkit_scripts::ScriptsModule::new()),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn module_names_are_unique() {
        let modules = modules();
        let mut names: Vec<_> = modules.iter().map(|module| module.name()).collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), modules.len(), "no module is listed twice");
    }
}
