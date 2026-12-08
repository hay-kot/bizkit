//! Workspaces: the unit of tenancy.

mod domain;
mod ops;
mod store;

pub(super) use self::ops::user_id;

use crate::module::ModuleContext;

pub(crate) fn register(cx: &mut ModuleContext<'_>) -> anyhow::Result<()> {
    cx.op(ops::WorkspacesList)?;
    cx.op(ops::WorkspacesCreate)?;
    cx.op(ops::WorkspacesGet)?;
    cx.op(ops::WorkspacesUpdate)?;
    cx.op(ops::WorkspacesDelete)
}
