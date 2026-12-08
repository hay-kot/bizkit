//! The `openapi` command.

use std::io::Write;

use anyhow::Context as _;

use crate::modules::modules;

/// Writes the OpenAPI document. It needs no config or database: the spec
/// comes from module registration alone.
pub(crate) fn run(out: &mut impl Write) -> anyhow::Result<()> {
    let spec = bizkit_core::openapi(&modules())?;
    let json = serde_json::to_string_pretty(&spec).context("serializing the spec")?;
    writeln!(out, "{json}")?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_the_spec_with_the_crate_version() {
        let mut out = Vec::new();
        run(&mut out).unwrap();
        let spec: serde_json::Value = serde_json::from_slice(&out).unwrap();
        assert_eq!(spec["openapi"], "3.1.0", "an OpenAPI 3.1 document");
        assert_eq!(spec["info"]["version"], env!("CARGO_PKG_VERSION"), "info.version");
        assert!(spec["paths"]["/api/v1/meta"]["get"].is_object(), "core operations are documented");
    }

    #[test]
    fn ends_with_a_newline_so_redirects_make_clean_files() {
        let mut out = Vec::new();
        run(&mut out).unwrap();
        assert_eq!(out.last(), Some(&b'\n'), "trailing newline");
    }
}
