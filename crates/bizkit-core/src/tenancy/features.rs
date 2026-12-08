//! Feature toggles: an admin turns a compiled-in module off per workspace.

mod domain;
mod ops;
mod store;

use crate::module::ModuleContext;

pub(crate) fn register(cx: &mut ModuleContext<'_>) -> anyhow::Result<()> {
    cx.op(ops::FeaturesGet)?;
    cx.op(ops::FeaturesPut)
}
