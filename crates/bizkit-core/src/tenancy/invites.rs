//! Invites: single- or multi-use links that add a signed-in user to a
//! workspace.

mod domain;
mod ops;
mod store;

use crate::module::ModuleContext;

#[cfg(feature = "test-hooks")]
pub(crate) use self::domain::new_token;

pub(crate) fn register(cx: &mut ModuleContext<'_>) -> anyhow::Result<()> {
    cx.op(ops::InvitesList)?;
    cx.op(ops::InvitesCreate)?;
    cx.op(ops::InvitesRevoke)?;
    cx.op(ops::InvitesPreview)?;
    cx.op(ops::InvitesAccept)
}
