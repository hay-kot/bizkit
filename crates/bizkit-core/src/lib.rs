//! The bizkit platform: config, the database, the operation registry that
//! turns each operation into a JSON route, an OpenAPI entry and an MCP tool,
//! and the module seam feature crates plug into.
//!
//! Feature modules implement [`Module`] and pass to [`App::build`].

mod app;
pub mod auth;
pub mod build_info;
pub mod config;
pub mod contacts;
mod core_module;
pub mod db;
pub mod egress;
pub mod error;
pub mod hooks;
pub mod ids;
pub mod jobs;
pub mod limit;
pub mod mail;
mod module;
pub mod net;
pub mod ops;
pub mod records;
pub mod secrets;
#[cfg(feature = "test-hooks")]
pub mod seed;
mod tenancy;
#[cfg(feature = "test-hooks")]
mod test_sink;
pub mod time;
pub mod validate;

pub use crate::app::{App, AppOptions, ModuleInfo, Platform, migrators, openapi};
pub use crate::config::Config;
pub use crate::core_module::Meta;
pub use crate::error::ApiError;
pub use crate::module::{Module, ModuleContext, PublicOwner, PublicResolver, PublicTarget};
pub use crate::tenancy::{OpenedSecrets, ProjectSecrets, SecretValue};

#[cfg(test)]
mod testing;

#[doc(hidden)]
pub mod __private {
    pub use {serde, sqlx, utoipa, uuid};
}
