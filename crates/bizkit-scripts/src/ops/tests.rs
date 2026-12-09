//! Test cases: saved on a script, and run against saved or unsaved source.

use bizkit_core::ApiError;
use bizkit_core::hooks::HookPoint;
use bizkit_core::ids::{ProjectId, WorkspaceId};
use bizkit_core::ops::{Access, Level, Method, OpCtx, Operation};
use bizkit_core::validate::{FieldErrors, Validate};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use super::check::{check_loads, field_error, known_point};
use crate::domain::{CaseResult, ScriptId, TestCase, check_cases, check_source};
use crate::runner::ScriptsRunner;
use crate::store;

/// Checks the cases against the hook point: its return value only counts
/// on a sync point.
fn check_for_point(cases: &[TestCase], point: &HookPoint) -> Result<(), ApiError> {
    let mut errors = FieldErrors::default();
    check_cases(&mut errors, "cases", cases, point.is_sync());
    errors.into_result().map_err(ApiError::Validation)
}

/// The saved test cases of one script.
#[derive(Debug, Serialize, ToSchema)]
pub(crate) struct TestCaseList {
    /// In the order they run.
    pub items: Vec<TestCase>,
}

/// The input of `scripts.tests.list`.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
#[expect(clippy::struct_field_names, reason = "the fields are path params")]
pub(crate) struct ListTests {
    /// The workspace.
    #[expect(dead_code, reason = "path param; authorization reads it for the scope")]
    pub workspace_id: WorkspaceId,
    /// The project.
    #[expect(dead_code, reason = "path param; authorization reads it for the scope")]
    pub project_id: ProjectId,
    /// The script.
    pub script_id: ScriptId,
}

impl Validate for ListTests {}

/// `GET /workspaces/{workspace_id}/projects/{project_id}/scripts/{script_id}/tests`
pub(crate) struct TestsList;

impl Operation for TestsList {
    type Input = ListTests;
    type Output = TestCaseList;
    const ID: &'static str = "scripts.tests.list";
    const METHOD: Method = Method::Get;
    const PATH: &'static str =
        "/workspaces/{workspace_id}/projects/{project_id}/scripts/{script_id}/tests";
    const ACCESS: Access = Access::Project(Level::Read);
    const SUMMARY: &'static str = "List the saved test cases of a script";
    const TAGS: &'static [&'static str] = &["scripts"];

    async fn call(&self, cx: OpCtx, input: ListTests) -> Result<TestCaseList, ApiError> {
        let items = store::get_cases(cx.platform().db(), cx.project_scope()?, input.script_id)
            .await
            .map_err(ApiError::Internal)?
            .ok_or(ApiError::NotFound)?;
        Ok(TestCaseList { items })
    }
}

/// The input of `scripts.tests.put`.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct PutTests {
    /// The workspace.
    #[expect(dead_code, reason = "path param; authorization reads it for the scope")]
    pub workspace_id: WorkspaceId,
    /// The project.
    #[expect(dead_code, reason = "path param; authorization reads it for the scope")]
    pub project_id: ProjectId,
    /// The script.
    pub script_id: ScriptId,
    /// The whole list of cases, at most 20 and 256 KiB. It replaces the
    /// saved list.
    pub cases: Vec<TestCase>,
}

impl Validate for PutTests {
    fn validate(&self) -> Result<(), FieldErrors> {
        let mut errors = FieldErrors::default();
        check_cases(&mut errors, "cases", &self.cases, true);
        errors.into_result()
    }
}

/// `PUT /workspaces/{workspace_id}/projects/{project_id}/scripts/{script_id}/tests`
pub(crate) struct TestsPut;

impl Operation for TestsPut {
    type Input = PutTests;
    type Output = TestCaseList;
    const ID: &'static str = "scripts.tests.put";
    const METHOD: Method = Method::Put;
    const PATH: &'static str =
        "/workspaces/{workspace_id}/projects/{project_id}/scripts/{script_id}/tests";
    const ACCESS: Access = Access::Project(Level::Write);
    const SUMMARY: &'static str = "Replace the saved test cases of a script";
    const TAGS: &'static [&'static str] = &["scripts"];

    async fn call(&self, cx: OpCtx, input: PutTests) -> Result<TestCaseList, ApiError> {
        let platform = cx.platform();
        let scope = cx.project_scope()?;
        let script = store::get_script(platform.db(), scope, input.script_id)
            .await?
            .ok_or(ApiError::NotFound)?;
        check_for_point(&input.cases, known_point(platform, &script.hook)?)?;
        let mut tx = cx.write().await?;
        let found = store::put_cases(&mut tx, scope, input.script_id, (&input.cases, cx.now()))
            .await
            .map_err(ApiError::Internal)?;
        if !found {
            return Err(ApiError::NotFound);
        }
        tx.commit().await?;
        Ok(TestCaseList { items: input.cases })
    }
}

/// The input of `scripts.test`.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct TestScript {
    /// The workspace.
    #[expect(dead_code, reason = "path param; authorization reads it for the scope")]
    pub workspace_id: WorkspaceId,
    /// The project.
    #[expect(dead_code, reason = "path param; authorization reads it for the scope")]
    pub project_id: ProjectId,
    /// A saved script. Its hook point, source and saved cases are the
    /// defaults for the fields below.
    pub script_id: Option<ScriptId>,
    /// The hook point to run on. Required without `script_id`; with it, it
    /// must be the script's.
    pub hook: Option<String>,
    /// The source to run, saved or not, with the same limits as on create.
    /// Required without `script_id`.
    pub source: Option<String>,
    /// The cases to run, saved or not. The script's saved cases when left
    /// out. Required without `script_id`.
    pub cases: Option<Vec<TestCase>>,
}

impl Validate for TestScript {
    fn validate(&self) -> Result<(), FieldErrors> {
        let mut errors = FieldErrors::default();
        if let Some(source) = &self.source {
            check_source(&mut errors, source);
        }
        if let Some(cases) = &self.cases {
            check_cases(&mut errors, "cases", cases, true);
        }
        if self.script_id.is_none() {
            for (field, given) in [
                ("hook", self.hook.is_some()),
                ("source", self.source.is_some()),
                ("cases", self.cases.is_some()),
            ] {
                if !given {
                    errors.add(field, "is required when script_id is left out");
                }
            }
        }
        errors.into_result()
    }
}

/// The results of a test run.
#[derive(Debug, Serialize, ToSchema)]
pub(crate) struct TestRun {
    /// The hook point the cases ran on.
    pub hook: String,
    /// One result per case, in order.
    pub results: Vec<CaseResult>,
}

/// `POST /workspaces/{workspace_id}/projects/{project_id}/scripts/test`
pub(crate) struct ScriptsTest(pub(super) ScriptsRunner);

impl Operation for ScriptsTest {
    type Input = TestScript;
    type Output = TestRun;
    const ID: &'static str = "scripts.test";
    const METHOD: Method = Method::Post;
    const PATH: &'static str = "/workspaces/{workspace_id}/projects/{project_id}/scripts/test";
    // Unsaved source is code execution, so a read token can't run it.
    const ACCESS: Access = Access::Project(Level::Write);
    const SUMMARY: &'static str = "Run test cases against saved or unsaved script source, with fetch stubbed and secrets as placeholders; nothing is sent or recorded";
    const TAGS: &'static [&'static str] = &["scripts"];

    async fn call(&self, cx: OpCtx, input: TestScript) -> Result<TestRun, ApiError> {
        let platform = cx.platform();
        let scope = cx.project_scope()?;
        let (hook, source, cases) = match input.script_id {
            Some(id) => {
                let script =
                    store::get_script(platform.db(), scope, id).await?.ok_or(ApiError::NotFound)?;
                if input.hook.as_ref().is_some_and(|hook| *hook != script.hook) {
                    return Err(field_error("hook", "is not the script's hook point"));
                }
                let cases = match input.cases {
                    Some(cases) => cases,
                    None => store::get_cases(platform.db(), scope, id)
                        .await
                        .map_err(ApiError::Internal)?
                        .ok_or(ApiError::NotFound)?,
                };
                (script.hook, input.source.unwrap_or(script.source), cases)
            }
            None => match (input.hook, input.source, input.cases) {
                (Some(hook), Some(source), Some(cases)) => (hook, source, cases),
                _ => {
                    return Err(field_error(
                        "script_id",
                        "is required without hook, source and cases",
                    ));
                }
            },
        };
        let point = known_point(platform, &hook)?;
        check_for_point(&cases, point)?;
        check_loads(&self.0, platform, &source).await?;
        let results = self
            .0
            .run_cases(platform, scope, (point, &source), &cases)
            .await
            .map_err(ApiError::Internal)?;
        Ok(TestRun { hook, results })
    }
}
