//! Projects: the container a workspace's data belongs to.

mod domain;
mod ops;
mod store;

use crate::module::ModuleContext;

pub(crate) fn register(cx: &mut ModuleContext<'_>) -> anyhow::Result<()> {
    cx.op(ops::ProjectsList)?;
    cx.op(ops::ProjectsCreate)?;
    cx.op(ops::ProjectsGet)?;
    cx.op(ops::ProjectsUpdate)?;
    cx.op(ops::ProjectsDelete)
}
