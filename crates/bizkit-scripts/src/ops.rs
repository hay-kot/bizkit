//! The scripts operations, under
//! `/workspaces/{workspace_id}/projects/{project_id}/scripts`.

mod check;
mod hooks;
mod runs;
mod scripts;
mod tests;

use bizkit_core::ModuleContext;

use crate::runner::ScriptsRunner;

pub(crate) fn register(cx: &mut ModuleContext<'_>, runner: &ScriptsRunner) -> anyhow::Result<()> {
    cx.op(hooks::HooksList)?;
    cx.op(scripts::ScriptsList)?;
    cx.op(scripts::ScriptsGet)?;
    cx.op(scripts::ScriptsCreate(runner.clone()))?;
    cx.op(scripts::ScriptsUpdate(runner.clone()))?;
    cx.op(scripts::ScriptsDelete)?;
    cx.op(runs::RunsList)?;
    cx.op(runs::RunsGet)?;
    cx.op(tests::TestsList)?;
    cx.op(tests::TestsPut)?;
    cx.op(tests::ScriptsTest(runner.clone()))
}
