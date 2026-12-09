//! The forms operations, under
//! `/workspaces/{workspace_id}/projects/{project_id}/forms`.

mod forms;
mod submissions;

use bizkit_core::ModuleContext;

pub(crate) fn register(cx: &mut ModuleContext<'_>) -> anyhow::Result<()> {
    cx.op(forms::FormsList)?;
    cx.op(forms::FormsGet)?;
    cx.op(forms::FormsCreate)?;
    cx.op(forms::FormsUpdate)?;
    cx.op(forms::FormsDelete)?;
    cx.op(submissions::SubmissionsList)?;
    cx.op(submissions::SubmissionsGet)?;
    cx.op(submissions::SubmissionsUpdate)?;
    cx.op(submissions::SubmissionsDelete)
}
