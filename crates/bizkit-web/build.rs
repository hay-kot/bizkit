//! Embeds the web app (`web/dist`, built by `mise run web:build`) into the
//! binary. Release builds serve only this copy. Debug builds serve the
//! checkout's dist from disk instead when it exists (`src/dev_web.rs`), so a
//! rebuilt web app shows without rebuilding the server.

use std::path::PathBuf;

const PLACEHOLDER: &str = "<!doctype html>\n<html lang=\"en\"><head><meta charset=\"utf-8\"><title>bizkit</title></head>\n<body><p>This bizkit was built without its web app. Run <code>mise run web:build</code>, then build the server again.</p></body></html>\n";

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let manifest = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR")?);
    let dist = manifest.join("../../web/dist");
    println!("cargo::rerun-if-changed={}", dist.display());
    // `cargo check` and `cargo test` must work in a checkout that never ran
    // bun, so a missing build gets a page that says how to make one.
    let dir = if dist.join("index.html").is_file() {
        dist
    } else {
        let placeholder = PathBuf::from(std::env::var("OUT_DIR")?).join("web-not-built");
        std::fs::create_dir_all(&placeholder)?;
        std::fs::write(placeholder.join("index.html"), PLACEHOLDER)?;
        placeholder
    };
    memory_serve::load_directory(dir);
    Ok(())
}
