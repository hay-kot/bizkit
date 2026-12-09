//! Create, read, change and delete forms.

use bizkit_core::ApiError;
use bizkit_core::ids::{ProjectId, WorkspaceId};
use bizkit_core::ops::{Access, Level, Method, NoContent, OpCtx, Operation, Success};
use bizkit_core::validate::{FieldErrors, Validate, check_name};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use crate::domain::{
    BotCheck, DEFAULT_MIN_FILL_MS, FieldDef, Form, FormId, FormStats, MAX_MIN_FILL_MS, check_defs,
    clean_redirect_url,
};
use crate::store::{self, FormPatch, NewForm};

fn show(cx: &OpCtx, form: crate::domain::StoredForm, stats: FormStats) -> Form {
    Form::new(form, stats, cx.platform().config().public_url.as_ref())
}

/// The form as the API shows it, with its submission counts.
async fn show_one(cx: &OpCtx, form: crate::domain::StoredForm) -> Result<Form, ApiError> {
    let mut stats =
        store::form_stats(cx.platform().db(), cx.project_scope()?, Some(form.id)).await?;
    let stats = stats.remove(&form.id).unwrap_or_default();
    Ok(show(cx, form, stats))
}

/// The input of the operations that name only the project.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct FormsInProject {
    /// The workspace.
    #[expect(dead_code, reason = "path param; authorization reads it for the scope")]
    pub workspace_id: WorkspaceId,
    /// The project.
    #[expect(dead_code, reason = "path param; authorization reads it for the scope")]
    pub project_id: ProjectId,
}

impl Validate for FormsInProject {}

/// The forms of a project.
#[derive(Debug, Serialize, ToSchema)]
pub(crate) struct FormList {
    /// By name.
    pub items: Vec<Form>,
}

/// `GET /workspaces/{workspace_id}/projects/{project_id}/forms`
pub(crate) struct FormsList;

impl Operation for FormsList {
    type Input = FormsInProject;
    type Output = FormList;
    const ID: &'static str = "forms.list";
    const METHOD: Method = Method::Get;
    const PATH: &'static str = "/workspaces/{workspace_id}/projects/{project_id}/forms";
    const ACCESS: Access = Access::Project(Level::Read);
    const SUMMARY: &'static str = "List the project's forms with their submission counts";
    const TAGS: &'static [&'static str] = &["forms"];

    async fn call(&self, cx: OpCtx, _input: FormsInProject) -> Result<FormList, ApiError> {
        let scope = cx.project_scope()?;
        let forms = store::list_forms(cx.platform().db(), scope).await?;
        let mut stats = store::form_stats(cx.platform().db(), scope, None).await?;
        let items = forms
            .into_iter()
            .map(|form| {
                let stats = stats.remove(&form.id).unwrap_or_default();
                show(&cx, form, stats)
            })
            .collect();
        Ok(FormList { items })
    }
}

/// The input of the operations that name one form.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
#[expect(clippy::struct_field_names, reason = "the fields are path params")]
pub(crate) struct FormPath {
    /// The workspace.
    #[expect(dead_code, reason = "path param; authorization reads it for the scope")]
    pub workspace_id: WorkspaceId,
    /// The project.
    #[expect(dead_code, reason = "path param; authorization reads it for the scope")]
    pub project_id: ProjectId,
    /// The form.
    pub form_id: FormId,
}

impl Validate for FormPath {}

/// `GET /workspaces/{workspace_id}/projects/{project_id}/forms/{form_id}`
pub(crate) struct FormsGet;

impl Operation for FormsGet {
    type Input = FormPath;
    type Output = Form;
    const ID: &'static str = "forms.get";
    const METHOD: Method = Method::Get;
    const PATH: &'static str = "/workspaces/{workspace_id}/projects/{project_id}/forms/{form_id}";
    const ACCESS: Access = Access::Project(Level::Read);
    const SUMMARY: &'static str = "Get a form with its public key and endpoint";
    const TAGS: &'static [&'static str] = &["forms"];

    async fn call(&self, cx: OpCtx, input: FormPath) -> Result<Form, ApiError> {
        let form = store::get_form(cx.platform().db(), cx.project_scope()?, input.form_id)
            .await?
            .ok_or(ApiError::NotFound)?;
        show_one(&cx, form).await
    }
}

/// The input of `forms.create`.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct CreateForm {
    /// The workspace.
    #[expect(dead_code, reason = "path param; authorization reads it for the scope")]
    pub workspace_id: WorkspaceId,
    /// The project.
    #[expect(dead_code, reason = "path param; authorization reads it for the scope")]
    pub project_id: ProjectId,
    /// A display name, 1 to 120 characters.
    pub name: String,
    /// Where a browser goes after a plain form post: an absolute http or
    /// https URL of at most 2,000 characters. Left out: a thank-you page.
    pub redirect_url: Option<String>,
    /// Whether the form takes submissions. On when left out.
    pub enabled: Option<bool>,
    /// The fields the form accepts, at most 50. Left out or empty: every
    /// field a submission carries is kept.
    pub fields: Option<Vec<FieldDef>>,
    /// `honeypot` (default) or `challenge`, which adds an ALTCHA
    /// proof-of-work and the minimum fill time.
    pub bot_check: Option<BotCheck>,
    /// With `challenge`: the least time in ms between loading the challenge
    /// and submitting, at most 600,000. Default 2,000.
    pub min_fill_ms: Option<u32>,
}

fn check_settings(errors: &mut FieldErrors, fields: Option<&[FieldDef]>, min_fill_ms: Option<u32>) {
    if let Some(defs) = fields {
        check_defs(errors, "fields", defs);
    }
    if min_fill_ms.is_some_and(|ms| ms > MAX_MIN_FILL_MS) {
        errors.add("min_fill_ms", format!("must be at most {MAX_MIN_FILL_MS}"));
    }
}

impl Validate for CreateForm {
    fn validate(&self) -> Result<(), FieldErrors> {
        let mut errors = FieldErrors::default();
        check_name(&mut errors, "name", &self.name);
        clean_redirect_url(&mut errors, self.redirect_url.as_deref());
        check_settings(&mut errors, self.fields.as_deref(), self.min_fill_ms);
        errors.into_result()
    }
}

/// `POST /workspaces/{workspace_id}/projects/{project_id}/forms`
pub(crate) struct FormsCreate;

impl Operation for FormsCreate {
    type Input = CreateForm;
    type Output = Form;
    const ID: &'static str = "forms.create";
    const METHOD: Method = Method::Post;
    const PATH: &'static str = "/workspaces/{workspace_id}/projects/{project_id}/forms";
    const ACCESS: Access = Access::Project(Level::Write);
    const SUMMARY: &'static str = "Create a form and its public endpoint";
    const SUCCESS: Success = Success::Created;
    const TAGS: &'static [&'static str] = &["forms"];

    async fn call(&self, cx: OpCtx, input: CreateForm) -> Result<Form, ApiError> {
        let scope = cx.project_scope()?;
        let redirect_url =
            clean_redirect_url(&mut FieldErrors::default(), input.redirect_url.as_deref());
        let new = NewForm {
            name: input.name.trim(),
            enabled: input.enabled.unwrap_or(true),
            redirect_url: redirect_url.as_deref(),
            fields: input.fields.as_deref().unwrap_or_default(),
            bot_check: input.bot_check.unwrap_or_default(),
            min_fill_ms: input.min_fill_ms.unwrap_or(DEFAULT_MIN_FILL_MS),
        };
        let mut tx = cx.write().await?;
        let id = store::create_form(&mut tx, scope, &new, cx.now()).await?;
        tx.commit().await?;
        let form =
            store::get_form(cx.platform().db(), scope, id).await?.ok_or(ApiError::NotFound)?;
        show_one(&cx, form).await
    }
}

/// The input of `forms.update`.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct UpdateForm {
    /// The workspace.
    #[expect(dead_code, reason = "path param; authorization reads it for the scope")]
    pub workspace_id: WorkspaceId,
    /// The project.
    #[expect(dead_code, reason = "path param; authorization reads it for the scope")]
    pub project_id: ProjectId,
    /// The form.
    pub form_id: FormId,
    /// A new display name, 1 to 120 characters.
    pub name: Option<String>,
    /// A new redirect URL, checked like on create. An empty text removes it.
    pub redirect_url: Option<String>,
    /// Turns the form on or off.
    pub enabled: Option<bool>,
    /// New field definitions, replacing the old ones. An empty list keeps
    /// every field.
    pub fields: Option<Vec<FieldDef>>,
    /// A new bot check.
    pub bot_check: Option<BotCheck>,
    /// A new minimum fill time in ms, at most 600,000.
    pub min_fill_ms: Option<u32>,
}

impl Validate for UpdateForm {
    fn validate(&self) -> Result<(), FieldErrors> {
        let mut errors = FieldErrors::default();
        if let Some(name) = &self.name {
            check_name(&mut errors, "name", name);
        }
        clean_redirect_url(&mut errors, self.redirect_url.as_deref());
        check_settings(&mut errors, self.fields.as_deref(), self.min_fill_ms);
        errors.into_result()
    }
}

/// `PATCH /workspaces/{workspace_id}/projects/{project_id}/forms/{form_id}`
pub(crate) struct FormsUpdate;

impl Operation for FormsUpdate {
    type Input = UpdateForm;
    type Output = Form;
    const ID: &'static str = "forms.update";
    const METHOD: Method = Method::Patch;
    const PATH: &'static str = "/workspaces/{workspace_id}/projects/{project_id}/forms/{form_id}";
    const ACCESS: Access = Access::Project(Level::Write);
    const SUMMARY: &'static str =
        "Change a form's name, fields, bot check, redirect URL or whether it takes submissions";
    const TAGS: &'static [&'static str] = &["forms"];

    async fn call(&self, cx: OpCtx, input: UpdateForm) -> Result<Form, ApiError> {
        let scope = cx.project_scope()?;
        let redirect_url = input.redirect_url.as_deref().map(|raw| {
            clean_redirect_url(&mut FieldErrors::default(), Some(raw)).unwrap_or_default()
        });
        let patch = FormPatch {
            name: input.name.as_deref().map(str::trim),
            enabled: input.enabled,
            redirect_url: redirect_url.as_deref(),
            fields: input.fields.as_deref(),
            bot_check: input.bot_check,
            min_fill_ms: input.min_fill_ms,
        };
        let mut tx = cx.write().await?;
        if !store::update_form(&mut tx, scope, input.form_id, &patch, cx.now()).await? {
            return Err(ApiError::NotFound);
        }
        tx.commit().await?;
        let form = store::get_form(cx.platform().db(), scope, input.form_id)
            .await?
            .ok_or(ApiError::NotFound)?;
        show_one(&cx, form).await
    }
}

/// `DELETE /workspaces/{workspace_id}/projects/{project_id}/forms/{form_id}`
pub(crate) struct FormsDelete;

impl Operation for FormsDelete {
    type Input = FormPath;
    type Output = NoContent;
    const ID: &'static str = "forms.delete";
    const METHOD: Method = Method::Delete;
    const PATH: &'static str = "/workspaces/{workspace_id}/projects/{project_id}/forms/{form_id}";
    const ACCESS: Access = Access::Project(Level::Write);
    const SUMMARY: &'static str = "Delete a form with its submissions and scripts";
    const SUCCESS: Success = Success::NoContent;
    const TAGS: &'static [&'static str] = &["forms"];

    async fn call(&self, cx: OpCtx, input: FormPath) -> Result<NoContent, ApiError> {
        let scope = cx.project_scope()?;
        let mut tx = cx.write().await?;
        if !store::delete_form(&mut tx, scope, input.form_id).await? {
            return Err(ApiError::NotFound);
        }
        let form_id = input.form_id.to_string();
        cx.platform().hook_target_deleted(&mut tx, &crate::hooks::FORM, scope, &form_id).await?;
        tx.commit().await?;
        Ok(NoContent)
    }
}
