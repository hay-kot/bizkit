//! Module crates talk through core, never to each other.

#[cfg(test)]
mod modules {
    use std::collections::BTreeSet;
    use std::process::Command;

    use serde_json::{Value, json};

    /// Workspace crates that are the platform, not feature modules.
    const PLATFORM: [&str; 4] = ["bizkit", "bizkit-core", "bizkit-testkit", "bizkit-web"];

    /// One line per dependency of a module crate on another module crate.
    fn violations(metadata: &Value) -> Vec<String> {
        let empty = Vec::new();
        let packages = metadata["packages"].as_array().unwrap_or(&empty);
        let name_of = |package: &Value| package["name"].as_str().unwrap_or_default().to_owned();
        let modules: BTreeSet<String> = packages
            .iter()
            .map(name_of)
            .filter(|name| !PLATFORM.contains(&name.as_str()))
            .collect();
        let mut found = Vec::new();
        for package in packages {
            let name = name_of(package);
            if !modules.contains(&name) {
                continue;
            }
            for dependency in package["dependencies"].as_array().unwrap_or(&empty) {
                let target = dependency["name"].as_str().unwrap_or_default();
                if modules.contains(target) {
                    let kind = dependency["kind"].as_str().unwrap_or("normal");
                    found.push(format!("{name} depends on module {target} ({kind})"));
                }
            }
        }
        found
    }

    /// A crate name and its dependencies, each with an optional kind.
    type Crate<'a> = (&'a str, &'a [(&'a str, Option<&'a str>)]);

    fn fixture(crates: &[Crate<'_>]) -> Value {
        let packages: Vec<Value> = crates
            .iter()
            .map(|(name, dependencies)| {
                let dependencies: Vec<Value> = dependencies
                    .iter()
                    .map(|(dep, kind)| json!({"name": dep, "kind": kind}))
                    .collect();
                json!({"name": name, "dependencies": dependencies})
            })
            .collect();
        json!({"packages": packages})
    }

    #[test]
    fn no_module_crate_in_this_workspace_depends_on_another() {
        let output = Command::new(env!("CARGO"))
            .args(["metadata", "--format-version", "1", "--no-deps", "--offline"])
            .current_dir(env!("CARGO_MANIFEST_DIR"))
            .output()
            .unwrap();
        assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
        let metadata: Value = serde_json::from_slice(&output.stdout).unwrap();
        assert!(!metadata["packages"].as_array().unwrap().is_empty(), "the workspace has crates");
        assert_eq!(violations(&metadata), Vec::<String>::new());
    }

    #[test]
    fn a_module_depending_on_a_module_is_found() {
        let metadata = fixture(&[
            ("bizkit-core", &[]),
            ("bizkit-forms", &[("bizkit-core", None)]),
            ("bizkit-mailing", &[("bizkit-core", None), ("bizkit-forms", None)]),
            ("bizkit-feeds", &[("bizkit-core", None), ("bizkit-mailing", Some("dev"))]),
        ]);
        assert_eq!(
            violations(&metadata),
            vec![
                "bizkit-mailing depends on module bizkit-forms (normal)".to_owned(),
                "bizkit-feeds depends on module bizkit-mailing (dev)".to_owned(),
            ]
        );
    }

    #[test]
    fn the_platform_may_depend_on_modules_and_modules_on_core() {
        let metadata = fixture(&[
            ("bizkit", &[("bizkit-core", None), ("bizkit-forms", None)]),
            ("bizkit-core", &[]),
            ("bizkit-testkit", &[("bizkit-core", None)]),
            ("bizkit-forms", &[("bizkit-core", None), ("bizkit-testkit", Some("dev"))]),
        ]);
        assert_eq!(violations(&metadata), Vec::<String>::new());
    }
}
