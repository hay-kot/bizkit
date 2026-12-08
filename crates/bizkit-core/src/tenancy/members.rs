//! Members: who belongs to a workspace and with which role.

mod domain;
mod ops;
mod store;

use crate::module::ModuleContext;

pub(crate) fn register(cx: &mut ModuleContext<'_>) -> anyhow::Result<()> {
    cx.op(ops::MembersList)?;
    cx.op(ops::MembersUpdate)?;
    cx.op(ops::MembersRemove)?;
    cx.op(ops::MembersLeave)
}
