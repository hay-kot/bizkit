//! Project secrets: named values sealed with the instance key. Operations
//! list names and write values; only [`ProjectSecrets`] opens them, for
//! modules.

mod domain;
mod ops;
mod service;
mod store;

use crate::module::ModuleContext;

pub use self::domain::SecretValue;
pub use self::service::{OpenedSecrets, ProjectSecrets};

pub(crate) fn register(cx: &mut ModuleContext<'_>) -> anyhow::Result<()> {
    cx.op(ops::SecretsList)?;
    cx.op(ops::SecretsPut)?;
    cx.op(ops::SecretsDelete)
}
