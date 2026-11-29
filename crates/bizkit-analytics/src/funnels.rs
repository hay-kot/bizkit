//! Funnels: saved step sequences and their results.
//!
//! A person enters with their first step-1 event in the range. Each later
//! step counts when it happens after the previous step and within the
//! funnel's window of the entry. Results read raw events by person key, so
//! cookieless sites link only same-day steps (the visitor hash rotates).

use std::cmp::Reverse;
use std::collections::BinaryHeap;
use std::sync::Arc;

use bizkit_core::ApiError;
use bizkit_core::ModuleContext;
use bizkit_core::ids::{ProjectId, WorkspaceId};
use bizkit_core::ops::{
    Access, Level, Method, NoContent, OpCtx, Operation, Scope as AccessScope, Success,
};
use bizkit_core::time::UnixMillis;
use bizkit_core::validate::{FieldErrors, Validate, check_name};
use futures::{Stream, TryStreamExt as _};
use serde::{Deserialize, Serialize};
use sqlx::{SqliteConnection, SqliteExecutor};
use utoipa::ToSchema;

use crate::api::{Day, FunnelId, GoalKind, PersonId};
use crate::explore::{EventItem, display_of, props_of};
use crate::files::Files;
use crate::names;
use crate::report::Scope;
use crate::stats::{check_range, site_scope};

const READ: Access = Access::Workspace(AccessScope::new("analytics", Level::Read));
const WRITE: Access = Access::Workspace(AccessScope::new("analytics", Level::Write));
const TAGS: &[&str] = &["analytics"];
/// Steps per funnel.
pub(crate) const STEPS: std::ops::RangeInclusive<usize> = 2..=8;
/// Days after entry when a funnel names none.
pub(crate) const DEFAULT_WINDOW_DAYS: i64 = 7;
const DAY_MS: i64 = 86_400_000;

pub(crate) fn register(cx: &mut ModuleContext<'_>, files: &Arc<Files>) -> anyhow::Result<()> {
    cx.op(FunnelsList)?;
    cx.op(FunnelsCreate)?;
    cx.op(FunnelsGet)?;
    cx.op(FunnelsUpdate)?;
    cx.op(FunnelsDelete)?;
    cx.op(FunnelsResults(Arc::clone(files)))?;
    cx.op(FunnelsDropoffs(Arc::clone(files)))
}

/// One funnel step.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Step {
    /// A pageview or a custom event.
    pub(crate) kind: GoalKind,
    /// A page path (exact, or a prefix ending in `*`) or an event name.
    #[serde(rename = "match")]
    pub(crate) matches: String,
}

impl Step {
    fn is_valid(&self) -> bool {
        match self.kind {
            GoalKind::Page => {
                let path = self.matches.strip_suffix('*').unwrap_or(&self.matches);
                names::is_goal_path(path)
            }
            GoalKind::Event => names::is_event_name(&self.matches),
        }
    }

    /// Whether an event matches: the rule [`slots`] puts into SQL, kept
    /// here as the tests' reference.
    #[cfg(test)]
    fn matches(&self, name: &str, path: Option<&str>) -> bool {
        match self.kind {
            GoalKind::Event => name == self.matches,
            GoalKind::Page => {
                name == crate::beacon::PAGEVIEW
                    && path.is_some_and(|path| {
                        self.matches
                            .strip_suffix('*')
                            .map_or_else(|| path == self.matches, |prefix| path.starts_with(prefix))
                    })
            }
        }
    }
}

/// A saved funnel.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub(crate) struct Funnel {
    /// The funnel ID.
    pub(crate) id: FunnelId,
    /// The project.
    pub(crate) project_id: ProjectId,
    /// The display name.
    pub(crate) name: String,
    /// 2 to 8 steps, in order.
    pub(crate) steps: Vec<Step>,
    /// Days after the first step in which the rest must happen.
    pub(crate) window_days: i64,
    /// When it was made.
    pub(crate) created_at: UnixMillis,
    /// When it last changed.
    pub(crate) updated_at: UnixMillis,
}

/// A project's funnels.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub(crate) struct FunnelList {
    /// Sorted by name.
    pub(crate) items: Vec<Funnel>,
}

/// One step's result.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub(crate) struct StepResult {
    /// The step.
    pub(crate) step: Step,
    /// People who reached it.
    pub(crate) people: i64,
    /// Share of the previous step's people, 0 to 1; 1 for the first step.
    pub(crate) from_previous: f64,
    /// Share of the first step's people, 0 to 1.
    pub(crate) from_first: f64,
}

/// A funnel's results over a range.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub(crate) struct FunnelResults {
    /// The funnel.
    pub(crate) funnel: Funnel,
    /// One entry per step.
    pub(crate) steps: Vec<StepResult>,
}

/// `name` under `at`, or bare when `at` is empty.
fn key(at: &str, name: &str) -> String {
    if at.is_empty() { name.to_owned() } else { format!("{at}.{name}") }
}

/// Adds errors for `steps` under `at` (empty for the funnel ops).
pub(crate) fn check_steps(errors: &mut FieldErrors, at: &str, steps: &[Step]) {
    if !STEPS.contains(&steps.len()) {
        errors.add(key(at, "steps"), "must have 2 to 8 steps");
    }
    for (n, step) in steps.iter().enumerate() {
        if !step.is_valid() {
            let rule = match step.kind {
                GoalKind::Page => "must be a path that starts with / and may end with *",
                GoalKind::Event => names::EVENT_NAME_RULE,
            };
            errors.add(key(at, &format!("steps[{n}].match")), rule);
        }
    }
}

/// Adds an error for `window_days` under `at` (empty for the funnel ops).
pub(crate) fn check_window(errors: &mut FieldErrors, at: &str, window_days: Option<i64>) {
    if window_days.is_some_and(|days| !(1..=90).contains(&days)) {
        errors.add(key(at, "window_days"), "must be 1 to 90");
    }
}

/// Which funnels to list.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct ListFunnels {
    /// The workspace.
    workspace_id: WorkspaceId,
    /// The project.
    project_id: ProjectId,
}
impl Validate for ListFunnels {}

/// A new funnel.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct CreateFunnel {
    /// The workspace.
    workspace_id: WorkspaceId,
    /// The project.
    project_id: ProjectId,
    /// The display name.
    name: String,
    /// 2 to 8 steps, in order.
    steps: Vec<Step>,
    /// Days after the first step in which the rest must happen, 1-90.
    /// Default 7.
    #[serde(default)]
    window_days: Option<i64>,
}

impl Validate for CreateFunnel {
    fn validate(&self) -> Result<(), FieldErrors> {
        let mut errors = FieldErrors::default();
        check_name(&mut errors, "name", &self.name);
        check_steps(&mut errors, "", &self.steps);
        check_window(&mut errors, "", self.window_days);
        errors.into_result()
    }
}

/// A funnel of a workspace.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct InFunnel {
    /// The workspace.
    workspace_id: WorkspaceId,
    /// The funnel.
    funnel_id: FunnelId,
}
impl Validate for InFunnel {}

/// Changes to a funnel. Absent fields stay as they are.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct UpdateFunnel {
    /// The workspace.
    workspace_id: WorkspaceId,
    /// The funnel.
    funnel_id: FunnelId,
    /// The display name.
    #[serde(default)]
    name: Option<String>,
    /// 2 to 8 steps, in order.
    #[serde(default)]
    steps: Option<Vec<Step>>,
    /// Days after the first step in which the rest must happen, 1-90.
    #[serde(default)]
    window_days: Option<i64>,
}

impl Validate for UpdateFunnel {
    fn validate(&self) -> Result<(), FieldErrors> {
        let mut errors = FieldErrors::default();
        if let Some(name) = &self.name {
            check_name(&mut errors, "name", name);
        }
        if let Some(steps) = &self.steps {
            check_steps(&mut errors, "", steps);
        }
        check_window(&mut errors, "", self.window_days);
        errors.into_result()
    }
}

/// A funnel's results over a range.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct FunnelRange {
    /// The workspace.
    workspace_id: WorkspaceId,
    /// The funnel.
    funnel_id: FunnelId,
    /// The first day people may enter, UTC.
    from: Day,
    /// The last day people may enter, UTC, inclusive.
    to: Day,
}

impl Validate for FunnelRange {
    fn validate(&self) -> Result<(), FieldErrors> {
        let mut errors = FieldErrors::default();
        check_range(&mut errors, self.from, self.to);
        errors.into_result()
    }
}

// ---------------------------------------------------------------- store

#[derive(Debug, Clone)]
pub(crate) struct FunnelRow {
    pub(crate) id: FunnelId,
    pub(crate) workspace_id: WorkspaceId,
    pub(crate) project_id: ProjectId,
    pub(crate) name: String,
    pub(crate) steps: String,
    pub(crate) window_days: i64,
    pub(crate) created_at: UnixMillis,
    pub(crate) updated_at: UnixMillis,
}

fn to_api(row: FunnelRow) -> Result<Funnel, ApiError> {
    let steps = serde_json::from_str(&row.steps).map_err(anyhow::Error::from)?;
    Ok(Funnel {
        id: row.id,
        project_id: row.project_id,
        name: row.name,
        steps,
        window_days: row.window_days,
        created_at: row.created_at,
        updated_at: row.updated_at,
    })
}

async fn find(
    exec: impl SqliteExecutor<'_>,
    workspace_id: WorkspaceId,
    funnel_id: FunnelId,
) -> Result<FunnelRow, ApiError> {
    sqlx::query_as!(
        FunnelRow,
        r#"SELECT id AS "id: FunnelId", workspace_id AS "workspace_id: WorkspaceId",
                  project_id AS "project_id: ProjectId", name, steps, window_days,
                  created_at AS "created_at: UnixMillis", updated_at AS "updated_at: UnixMillis"
           FROM analytics_funnels WHERE workspace_id = ? AND id = ?"#,
        workspace_id,
        funnel_id,
    )
    .fetch_optional(exec)
    .await?
    .ok_or(ApiError::NotFound)
}

pub(crate) async fn save(exec: impl SqliteExecutor<'_>, row: &FunnelRow) -> sqlx::Result<()> {
    sqlx::query!(
        "INSERT INTO analytics_funnels (id, workspace_id, project_id, name, steps, window_days, created_at, updated_at)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?)
         ON CONFLICT (id) DO UPDATE SET name = excluded.name, steps = excluded.steps,
           window_days = excluded.window_days, updated_at = excluded.updated_at",
        row.id,
        row.workspace_id,
        row.project_id,
        row.name,
        row.steps,
        row.window_days,
        row.created_at,
        row.updated_at,
    )
    .execute(exec)
    .await?;
    Ok(())
}

/// `steps` with page paths in the form ingest stores.
fn stored_steps(steps: &[Step]) -> Vec<Step> {
    steps
        .iter()
        .map(|step| Step {
            kind: step.kind,
            matches: match step.kind {
                GoalKind::Page => names::stored_path(&step.matches),
                GoalKind::Event => step.matches.clone(),
            },
        })
        .collect()
}

fn encode_steps(steps: &[Step]) -> Result<String, ApiError> {
    Ok(serde_json::to_string(&stored_steps(steps)).map_err(anyhow::Error::from)?)
}

// ---------------------------------------------------------------- ops

struct FunnelsList;
impl Operation for FunnelsList {
    type Input = ListFunnels;
    type Output = FunnelList;
    const ID: &'static str = "analytics.funnels.list";
    const METHOD: Method = Method::Get;
    const PATH: &'static str = "/workspaces/{workspace_id}/analytics/funnels";
    const ACCESS: Access = READ;
    const SUMMARY: &'static str = "List a project's funnels";
    const TAGS: &'static [&'static str] = TAGS;

    async fn call(&self, cx: OpCtx, input: ListFunnels) -> Result<FunnelList, ApiError> {
        let rows = sqlx::query_as!(
            FunnelRow,
            r#"SELECT id AS "id: FunnelId", workspace_id AS "workspace_id: WorkspaceId",
                      project_id AS "project_id: ProjectId", name, steps, window_days,
                      created_at AS "created_at: UnixMillis", updated_at AS "updated_at: UnixMillis"
               FROM analytics_funnels WHERE workspace_id = ? AND project_id = ? ORDER BY name, id"#,
            input.workspace_id,
            input.project_id,
        )
        .fetch_all(cx.platform().db().read())
        .await?;
        Ok(FunnelList { items: rows.into_iter().map(to_api).collect::<Result<_, _>>()? })
    }
}

struct FunnelsCreate;
impl Operation for FunnelsCreate {
    type Input = CreateFunnel;
    type Output = Funnel;
    const ID: &'static str = "analytics.funnels.create";
    const METHOD: Method = Method::Post;
    const PATH: &'static str = "/workspaces/{workspace_id}/analytics/funnels";
    const ACCESS: Access = WRITE;
    const SUMMARY: &'static str = "Save a funnel: 2 to 8 page or event steps";
    const SUCCESS: Success = Success::Created;
    const TAGS: &'static [&'static str] = TAGS;

    async fn call(&self, cx: OpCtx, input: CreateFunnel) -> Result<Funnel, ApiError> {
        site_scope(cx.platform().db(), input.workspace_id, input.project_id).await?;
        let now = cx.now();
        let row = FunnelRow {
            id: FunnelId::new(),
            workspace_id: input.workspace_id,
            project_id: input.project_id,
            name: input.name.trim().to_owned(),
            steps: encode_steps(&input.steps)?,
            window_days: input.window_days.unwrap_or(DEFAULT_WINDOW_DAYS),
            created_at: now,
            updated_at: now,
        };
        let mut tx = cx.write().await?;
        save(&mut *tx, &row).await?;
        tx.commit().await?;
        to_api(row)
    }
}

struct FunnelsGet;
impl Operation for FunnelsGet {
    type Input = InFunnel;
    type Output = Funnel;
    const ID: &'static str = "analytics.funnels.get";
    const METHOD: Method = Method::Get;
    const PATH: &'static str = "/workspaces/{workspace_id}/analytics/funnels/{funnel_id}";
    const ACCESS: Access = READ;
    const SUMMARY: &'static str = "Show a funnel";
    const TAGS: &'static [&'static str] = TAGS;

    async fn call(&self, cx: OpCtx, input: InFunnel) -> Result<Funnel, ApiError> {
        to_api(find(cx.platform().db().read(), input.workspace_id, input.funnel_id).await?)
    }
}

struct FunnelsUpdate;
impl Operation for FunnelsUpdate {
    type Input = UpdateFunnel;
    type Output = Funnel;
    const ID: &'static str = "analytics.funnels.update";
    const METHOD: Method = Method::Patch;
    const PATH: &'static str = "/workspaces/{workspace_id}/analytics/funnels/{funnel_id}";
    const ACCESS: Access = WRITE;
    const SUMMARY: &'static str = "Change a funnel";
    const TAGS: &'static [&'static str] = TAGS;

    async fn call(&self, cx: OpCtx, input: UpdateFunnel) -> Result<Funnel, ApiError> {
        let mut tx = cx.write().await?;
        let mut row = find(&mut *tx, input.workspace_id, input.funnel_id).await?;
        if let Some(name) = input.name {
            name.trim().clone_into(&mut row.name);
        }
        if let Some(steps) = input.steps {
            row.steps = encode_steps(&steps)?;
        }
        if let Some(days) = input.window_days {
            row.window_days = days;
        }
        row.updated_at = cx.now();
        save(&mut *tx, &row).await?;
        tx.commit().await?;
        to_api(row)
    }
}

struct FunnelsDelete;
impl Operation for FunnelsDelete {
    type Input = InFunnel;
    type Output = NoContent;
    const ID: &'static str = "analytics.funnels.delete";
    const METHOD: Method = Method::Delete;
    const PATH: &'static str = "/workspaces/{workspace_id}/analytics/funnels/{funnel_id}";
    const ACCESS: Access = WRITE;
    const SUMMARY: &'static str = "Delete a funnel";
    const SUCCESS: Success = Success::NoContent;
    const TAGS: &'static [&'static str] = TAGS;

    async fn call(&self, cx: OpCtx, input: InFunnel) -> Result<NoContent, ApiError> {
        let mut tx = cx.write().await?;
        let result = sqlx::query!(
            "DELETE FROM analytics_funnels WHERE workspace_id = ? AND id = ?",
            input.workspace_id,
            input.funnel_id,
        )
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        if result.rows_affected() == 1 { Ok(NoContent) } else { Err(ApiError::NotFound) }
    }
}

struct FunnelsResults(Arc<Files>);
impl Operation for FunnelsResults {
    type Input = FunnelRange;
    type Output = FunnelResults;
    const ID: &'static str = "analytics.funnels.results";
    const METHOD: Method = Method::Get;
    const PATH: &'static str = "/workspaces/{workspace_id}/analytics/funnels/{funnel_id}/results";
    const ACCESS: Access = READ;
    const SUMMARY: &'static str =
        "Count the people who reached each step of a funnel, with conversion between steps";
    const TAGS: &'static [&'static str] = TAGS;

    async fn call(&self, cx: OpCtx, input: FunnelRange) -> Result<FunnelResults, ApiError> {
        let db = cx.platform().db();
        let funnel = to_api(find(db.read(), input.workspace_id, input.funnel_id).await?)?;
        let scope = Scope { workspace_id: input.workspace_id, project_id: funnel.project_id };
        let file = self.0.for_op(cx.platform(), scope).await?;
        let mut conn = file.db.read().acquire().await?;
        let entries = (input.from, input.to);
        let steps =
            step_results(&mut conn, scope, &funnel.steps, funnel.window_days, entries).await?;
        Ok(FunnelResults { funnel, steps })
    }
}

/// Step counts for people entering on the `entries` days (from, to), shared by the
/// results op and funnel insights. Insight steps aren't stored through
/// [`encode_steps`], so their page paths are normalized here.
pub(crate) async fn step_results(
    db: &mut SqliteConnection,
    scope: Scope,
    steps: &[Step],
    window_days: i64,
    (from, to): (Day, Day),
) -> sqlx::Result<Vec<StepResult>> {
    let last = to.plus_days(window_days);
    let entry_end = to.next().start().0;
    let window = window_days * DAY_MS;
    let stored = stored_steps(steps);
    let mut counts = vec![0_i64; stored.len()];
    let mut events: Vec<StepEvent> = Vec::new();
    let mut rows = step_people(&mut *db, scope, from, last, &stored);
    while let Some(row) = rows.try_next().await? {
        parse_events(&row.events, &mut events);
        count_person(&mut counts, &events, entry_end, window);
    }
    Ok(results(&stored, &counts))
}

/// Which drop-offs to list.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct DropoffQuery {
    /// The workspace.
    workspace_id: WorkspaceId,
    /// The funnel.
    funnel_id: FunnelId,
    /// The first day people may enter, UTC.
    from: Day,
    /// The last day people may enter, UTC, inclusive.
    to: Day,
    /// The step they did not reach, 2 to the funnel's step count.
    step: u32,
    /// At most this many people, 1-100. Default 25.
    #[serde(default)]
    limit: Option<u32>,
}

impl Validate for DropoffQuery {
    fn validate(&self) -> Result<(), FieldErrors> {
        let mut errors = FieldErrors::default();
        check_range(&mut errors, self.from, self.to);
        if self.limit.is_some_and(|limit| !(1..=MAX_DROPOFFS).contains(&limit)) {
            errors.add("limit", format!("must be between 1 and {MAX_DROPOFFS}"));
        }
        errors.into_result()
    }
}

const DEFAULT_DROPOFFS: u32 = 25;
const MAX_DROPOFFS: u32 = 100;
/// Events shown per person who dropped off.
const DROPOFF_EVENTS: i64 = 20;

/// Someone who reached the step before and not the step.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub(crate) struct Dropoff {
    /// Set for identified people; their page has the full timeline.
    pub(crate) person_id: Option<PersonId>,
    /// The site's ID for the user, when identified.
    pub(crate) user_id: Option<String>,
    /// The `email` or `name` trait, when there is one.
    pub(crate) display: Option<String>,
    /// Their first step-1 event in the range.
    pub(crate) entered_at: UnixMillis,
    /// Their last reached step's event.
    pub(crate) last_step_at: UnixMillis,
    /// Their events from entry to the end of their window, oldest first, at
    /// most 20.
    pub(crate) events: Vec<EventItem>,
}

/// The people who dropped off before a step.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub(crate) struct DropoffPage {
    /// The latest entries first.
    pub(crate) items: Vec<Dropoff>,
    /// Everyone who dropped there; the drop between the two steps in the
    /// results.
    pub(crate) total: i64,
}

/// A kept drop-off: entry time first, so the heap orders by it.
type Kept = (i64, String, i64, i64);

struct FunnelsDropoffs(Arc<Files>);
impl Operation for FunnelsDropoffs {
    type Input = DropoffQuery;
    type Output = DropoffPage;
    const ID: &'static str = "analytics.funnels.dropoffs";
    const METHOD: Method = Method::Get;
    const PATH: &'static str = "/workspaces/{workspace_id}/analytics/funnels/{funnel_id}/dropoffs";
    const ACCESS: Access = READ;
    const SUMMARY: &'static str =
        "List the people who reached the step before a funnel step and stopped there";
    const TAGS: &'static [&'static str] = TAGS;

    async fn call(&self, cx: OpCtx, input: DropoffQuery) -> Result<DropoffPage, ApiError> {
        let db = cx.platform().db();
        let funnel = to_api(find(db.read(), input.workspace_id, input.funnel_id).await?)?;
        let steps = funnel.steps.len();
        let step = usize::try_from(input.step).unwrap_or(usize::MAX);
        if !(2..=steps).contains(&step) {
            let mut errors = FieldErrors::default();
            errors.add("step", format!("must be between 2 and {steps}"));
            return Err(ApiError::Validation(errors));
        }
        let scope = Scope { workspace_id: input.workspace_id, project_id: funnel.project_id };
        let file = self.0.for_op(cx.platform(), scope).await?;
        let last = input.to.plus_days(funnel.window_days);
        let entry_end = input.to.next().start().0;
        let window = funnel.window_days * DAY_MS;
        let limit = usize::try_from(input.limit.unwrap_or(DEFAULT_DROPOFFS)).unwrap_or(usize::MAX);
        let mut total = 0;
        let mut kept: BinaryHeap<Reverse<Kept>> = BinaryHeap::new();
        let mut keep = |person: String, events: &[StepEvent]| {
            let Some(walk) = walk(steps, events, entry_end, window) else { return };
            if walk.reached != step - 1 {
                return;
            }
            total += 1;
            kept.push(Reverse((walk.entered_at, person, walk.last_step_at, walk.deadline)));
            if kept.len() > limit {
                kept.pop();
            }
        };
        let mut events: Vec<StepEvent> = Vec::new();
        let mut rows = step_people(file.db.read(), scope, input.from, last, &funnel.steps);
        while let Some(row) = rows.try_next().await? {
            parse_events(&row.events, &mut events);
            keep(row.person, &events);
        }
        drop(rows);
        // Ascending `Reverse` is descending entry time.
        let kept: Vec<Kept> = kept.into_sorted_vec().into_iter().map(|Reverse(k)| k).collect();
        let items = dropoff_events(file.db.read(), scope, &kept).await?;
        Ok(DropoffPage { items, total })
    }
}

/// The kept people's events in their windows, in one query.
async fn dropoff_events(
    exec: impl SqliteExecutor<'_>,
    scope: Scope,
    kept: &[Kept],
) -> Result<Vec<Dropoff>, ApiError> {
    let keys: Vec<(&str, i64, i64)> = kept
        .iter()
        .map(|(entered, person, _, deadline)| (person.as_str(), *entered, *deadline))
        .collect();
    let keys = serde_json::to_string(&keys).map_err(anyhow::Error::from)?;
    let rows = sqlx::query!(
        r#"SELECT w.rank AS "rank!: i64", w.id AS "id!: i64", w.ts AS "ts!: UnixMillis",
                  w.name AS "name!: String", w.path AS "path?: String", w.props AS "props?: String",
                  w.source AS "source!: String", w.host AS "host?: String",
                  w.referrer_host AS "referrer_host?: String", w.country AS "country?: String",
                  w.device AS "device?: String", w.browser AS "browser?: String",
                  w.os AS "os?: String",
                  p.id AS "person_id?: PersonId", p.user_id AS "user_id?", p.traits AS "traits?"
           FROM (
             SELECT CAST(k.key AS INTEGER) AS rank, e.id, e.ts, e.name, e.path, e.props, e.source, e.person,
                    e.host, e.referrer_host, e.country, e.device, e.browser, e.os,
                    ROW_NUMBER() OVER (PARTITION BY k.key ORDER BY e.ts, e.id) AS seq
             FROM json_each(?) AS k
             JOIN analytics_events AS e
               ON e.workspace_id = ? AND e.project_id = ?
              AND e.person = json_extract(k.value, '$[0]')
              AND e.ts >= json_extract(k.value, '$[1]') AND e.ts <= json_extract(k.value, '$[2]')
           ) AS w
           LEFT JOIN analytics_people p
             ON p.id = substr(w.person, 3) AND substr(w.person, 1, 2) = 'p:'
            AND p.workspace_id = ? AND p.project_id = ?
           WHERE w.seq <= ?
           ORDER BY w.rank, w.ts, w.id"#,
        keys,
        scope.workspace_id,
        scope.project_id,
        scope.workspace_id,
        scope.project_id,
        DROPOFF_EVENTS,
    )
    .fetch_all(exec)
    .await?;
    let mut items: Vec<Dropoff> = kept
        .iter()
        .map(|(entered, _, last_step, _)| Dropoff {
            person_id: None,
            user_id: None,
            display: None,
            entered_at: UnixMillis(*entered),
            last_step_at: UnixMillis(*last_step),
            events: Vec::new(),
        })
        .collect();
    for row in rows {
        let Some(item) = usize::try_from(row.rank).ok().and_then(|rank| items.get_mut(rank)) else {
            continue;
        };
        if item.events.is_empty() {
            item.person_id = row.person_id;
            item.user_id.clone_from(&row.user_id);
            item.display = display_of(row.traits.as_deref());
        }
        item.events.push(EventItem {
            id: row.id,
            ts: row.ts,
            name: row.name,
            path: row.path,
            host: row.host,
            referrer_host: row.referrer_host,
            country: row.country,
            device: row.device,
            browser: row.browser,
            os: row.os,
            person_id: row.person_id,
            user_id: row.user_id,
            display: item.display.clone(),
            props: props_of(row.props),
            source: row.source,
        });
    }
    Ok(items)
}

/// One person's event that matches at least one step: bit `k` of `mask`
/// is set when it matches step `k`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct StepEvent {
    pub(crate) ts: i64,
    pub(crate) mask: u32,
}

/// One person's step events as `ts:mask` pairs, comma-separated, oldest
/// first.
struct PersonEvents {
    person: String,
    events: String,
}

/// The step slots [`step_people`] binds. Steps are 2 to 8.
const SLOTS: usize = 8;
const _: () = assert!(*STEPS.end() <= SLOTS, "every step needs a slot in step_people");

/// What one step matches, as [`step_people`] binds it: an event name, or
/// for a page an exact path or a prefix (a wildcard without its `*`).
/// Unused slots are all `None` and match nothing.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct Slot {
    event: Option<String>,
    exact: Option<String>,
    prefix: Option<String>,
}

fn slots(steps: &[Step]) -> [Slot; SLOTS] {
    let mut slots: [Slot; SLOTS] = Default::default();
    for (slot, step) in slots.iter_mut().zip(steps) {
        *slot = match (step.kind, step.matches.strip_suffix('*')) {
            (GoalKind::Event, _) => Slot { event: Some(step.matches.clone()), ..Slot::default() },
            (GoalKind::Page, Some(prefix)) => {
                Slot { prefix: Some(prefix.to_owned()), ..Slot::default() }
            }
            (GoalKind::Page, None) => Slot { exact: Some(step.matches.clone()), ..Slot::default() },
        };
    }
    slots
}

/// Every person with an event from `from` through `to` that matches a step,
/// with those events, as a stream: a busy site has too many people to hold
/// at once, so only one person's events are in memory. SQL matches the
/// steps (see [`Slot`]) and orders each person's events, so the rows carry
/// one string per person rather than one row per event: moving rows
/// through sqlx cost most of a funnel's time.
fn step_people<'e>(
    exec: impl SqliteExecutor<'e> + 'e,
    scope: Scope,
    from: Day,
    to: Day,
    steps: &[Step],
) -> impl Stream<Item = sqlx::Result<PersonEvents>> + 'e {
    let names: Vec<&str> = steps
        .iter()
        .map(|step| match step.kind {
            GoalKind::Page => crate::beacon::PAGEVIEW,
            GoalKind::Event => step.matches.as_str(),
        })
        .collect();
    let names = serde_json::to_string(&names).unwrap_or_else(|_| "[]".to_owned());
    let [s1, s2, s3, s4, s5, s6, s7, s8] = slots(steps);
    let (from, to) = (from.to_string(), to.to_string());
    sqlx::query_as!(
        PersonEvents,
        r#"SELECT person AS "person!: String",
                  group_concat(ts || ':' || mask, ',' ORDER BY ts, id) AS "events!: String"
           FROM (
             SELECT e.person, e.ts, e.id,
               (CASE WHEN e.name = ? OR (e.name = 'pageview' AND (e.path = ? OR instr(e.path, ?) = 1)) THEN 1 ELSE 0 END)
               | (CASE WHEN e.name = ? OR (e.name = 'pageview' AND (e.path = ? OR instr(e.path, ?) = 1)) THEN 2 ELSE 0 END)
               | (CASE WHEN e.name = ? OR (e.name = 'pageview' AND (e.path = ? OR instr(e.path, ?) = 1)) THEN 4 ELSE 0 END)
               | (CASE WHEN e.name = ? OR (e.name = 'pageview' AND (e.path = ? OR instr(e.path, ?) = 1)) THEN 8 ELSE 0 END)
               | (CASE WHEN e.name = ? OR (e.name = 'pageview' AND (e.path = ? OR instr(e.path, ?) = 1)) THEN 16 ELSE 0 END)
               | (CASE WHEN e.name = ? OR (e.name = 'pageview' AND (e.path = ? OR instr(e.path, ?) = 1)) THEN 32 ELSE 0 END)
               | (CASE WHEN e.name = ? OR (e.name = 'pageview' AND (e.path = ? OR instr(e.path, ?) = 1)) THEN 64 ELSE 0 END)
               | (CASE WHEN e.name = ? OR (e.name = 'pageview' AND (e.path = ? OR instr(e.path, ?) = 1)) THEN 128 ELSE 0 END)
                 AS mask
             FROM analytics_events AS e
             WHERE e.workspace_id = ? AND e.project_id = ? AND e.day >= ? AND e.day <= ?
               AND e.name IN (SELECT value FROM json_each(?))
           )
           WHERE mask <> 0
           GROUP BY person"#,
        s1.event,
        s1.exact,
        s1.prefix,
        s2.event,
        s2.exact,
        s2.prefix,
        s3.event,
        s3.exact,
        s3.prefix,
        s4.event,
        s4.exact,
        s4.prefix,
        s5.event,
        s5.exact,
        s5.prefix,
        s6.event,
        s6.exact,
        s6.prefix,
        s7.event,
        s7.exact,
        s7.prefix,
        s8.event,
        s8.exact,
        s8.prefix,
        scope.workspace_id,
        scope.project_id,
        from,
        to,
        names,
    )
    .fetch(exec)
}

/// Reads [`PersonEvents::events`] into `out`, replacing what it held. SQL
/// writes the text, so a pair that doesn't parse can't happen and is
/// skipped.
fn parse_events(text: &str, out: &mut Vec<StepEvent>) {
    out.clear();
    out.extend(text.split(',').filter_map(|pair| {
        let (ts, mask) = pair.split_once(':')?;
        Some(StepEvent { ts: ts.parse().ok()?, mask: mask.parse().ok()? })
    }));
}

/// Adds one person's events, sorted by time, to the step counts.
fn count_person(counts: &mut [i64], events: &[StepEvent], entry_end: i64, window: i64) {
    let reached = walk(counts.len(), events, entry_end, window).map_or(0, |walk| walk.reached);
    for count in counts.iter_mut().take(reached) {
        *count += 1;
    }
}

/// How far one person got through a funnel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Walk {
    /// Steps reached, at least 1.
    reached: usize,
    /// Their first step-1 event.
    entered_at: i64,
    /// Their last reached step's event.
    last_step_at: i64,
    /// The end of their window.
    deadline: i64,
}

/// Walks one person's events, sorted by time, through the steps. `None`
/// when they never entered before `entry_end`.
fn walk(steps: usize, events: &[StepEvent], entry_end: i64, window: i64) -> Option<Walk> {
    let matches = |event: &StepEvent, step: usize| {
        u32::try_from(step).ok().and_then(|bit| 1_u32.checked_shl(bit)).unwrap_or(0) & event.mask
            != 0
    };
    if steps == 0 {
        return None;
    }
    let entry = events.iter().position(|e| e.ts < entry_end && matches(e, 0))?;
    let entered_at = events.get(entry)?.ts;
    let deadline = entered_at.saturating_add(window);
    let mut walk = Walk { reached: 1, entered_at, last_step_at: entered_at, deadline };
    let mut after = entry;
    for step in 1..steps {
        let next = events
            .iter()
            .enumerate()
            .skip(after + 1)
            .take_while(|(_, e)| e.ts <= deadline)
            .find(|(_, e)| matches(e, step));
        let Some((at, event)) = next else { break };
        walk.reached += 1;
        walk.last_step_at = event.ts;
        after = at;
    }
    Some(walk)
}

fn share(part: i64, whole: i64) -> f64 {
    let as_f64 = |n: i64| f64::from(u32::try_from(n).unwrap_or(u32::MAX));
    if whole > 0 { as_f64(part) / as_f64(whole) } else { 0.0 }
}

fn results(steps: &[Step], reached: &[i64]) -> Vec<StepResult> {
    let first = reached.first().copied().unwrap_or(0);
    steps
        .iter()
        .zip(reached)
        .enumerate()
        .map(|(at, (step, &people))| {
            let previous = at.checked_sub(1).and_then(|i| reached.get(i)).copied();
            StepResult {
                step: step.clone(),
                people,
                from_previous: previous.map_or(1.0, |previous| share(people, previous)),
                from_first: share(people, first),
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// How many people reached each step. `events` are sorted by person and
    /// time; people enter on their first step-1 event before `entry_end`.
    fn reached(steps: &[Step], events: &[Seen], entry_end: i64, window: i64) -> Vec<i64> {
        let mut counts = vec![0_i64; steps.len()];
        for person in events.chunk_by(|a, b| a.person == b.person) {
            count_person(&mut counts, &hits(steps, person), entry_end, window);
        }
        counts
    }

    /// An event as the tests write it.
    struct Seen {
        person: String,
        ts: i64,
        name: String,
        path: Option<String>,
    }

    /// `events` with their step masks, as `step_people` reads them.
    fn hits(steps: &[Step], events: &[Seen]) -> Vec<StepEvent> {
        events
            .iter()
            .map(|e| StepEvent {
                ts: e.ts,
                mask: (0..steps.len())
                    .filter(|&k| steps[k].matches(&e.name, e.path.as_deref()))
                    .map(|k| 1 << k)
                    .sum(),
            })
            .filter(|e| e.mask != 0)
            .collect()
    }

    fn page(path: &str) -> Step {
        Step { kind: GoalKind::Page, matches: path.to_owned() }
    }

    fn event(name: &str) -> Step {
        Step { kind: GoalKind::Event, matches: name.to_owned() }
    }

    #[test]
    fn steps_fill_slots() {
        let owned = |text: &str| Some(text.to_owned());
        let slots = slots(&[page("/"), event("signup"), page("/docs/*"), page("*")]);
        assert_eq!(slots[0], Slot { exact: owned("/"), ..Slot::default() });
        assert_eq!(slots[1], Slot { event: owned("signup"), ..Slot::default() });
        assert_eq!(slots[2], Slot { prefix: owned("/docs/"), ..Slot::default() }, "a wildcard");
        assert_eq!(slots[3], Slot { prefix: owned(""), ..Slot::default() }, "every path");
        assert_eq!(slots[4], Slot::default(), "unused slots match nothing");
    }

    #[test]
    fn person_events_parse_in_order() {
        let mut out = vec![StepEvent { ts: 9, mask: 9 }];
        parse_events("5:1,7:3,9:4", &mut out);
        assert_eq!(
            out,
            [
                StepEvent { ts: 5, mask: 1 },
                StepEvent { ts: 7, mask: 3 },
                StepEvent { ts: 9, mask: 4 }
            ]
        );
    }

    fn at(person: &str, ts: i64, name: &str, path: Option<&str>) -> Seen {
        Seen { person: person.to_owned(), ts, name: name.to_owned(), path: path.map(str::to_owned) }
    }

    #[test]
    fn steps_must_follow_in_order_within_the_window() {
        let steps = [page("/pricing"), event("signup_started"), event("signup")];
        let events = [
            // a: all three in order.
            at("a", 1, "pageview", Some("/pricing")),
            at("a", 2, "signup_started", None),
            at("a", 3, "signup", None),
            // b: signup before signup_started counts only the first two.
            at("b", 1, "pageview", Some("/pricing")),
            at("b", 2, "signup", None),
            at("b", 3, "signup_started", None),
            // c: the second step comes after the window.
            at("c", 1, "pageview", Some("/pricing")),
            at("c", 200, "signup_started", None),
            // d: entered after the range.
            at("d", 500, "pageview", Some("/pricing")),
            at("d", 501, "signup_started", None),
        ];
        assert_eq!(reached(&steps, &events, 100, 100), [3, 2, 1]);
    }

    #[test]
    fn a_walk_records_entry_and_last_step() {
        let steps = [page("/pricing"), event("signup_started"), event("signup")];
        let events = [
            at("a", 5, "pageview", Some("/pricing")),
            at("a", 7, "pageview", Some("/pricing")),
            at("a", 9, "signup_started", None),
        ];
        let walked = walk(steps.len(), &hits(&steps, &events), 100, 50);
        assert_eq!(
            walked,
            Some(Walk { reached: 2, entered_at: 5, last_step_at: 9, deadline: 55 }),
            "a drop before step 3 is reached == 2"
        );
        assert_eq!(
            walk(steps.len(), &hits(&steps, &events), 5, 50),
            None,
            "entered at or after entry_end"
        );
        assert_eq!(walk(steps.len(), &hits(&steps, &events[2..]), 100, 50), None, "never entered");
    }

    #[test]
    fn page_steps_match_exactly_or_by_prefix() {
        assert!(page("/blog/*").matches("pageview", Some("/blog/launch")));
        assert!(!page("/blog/*").matches("pageview", Some("/pricing")));
        assert!(!page("/blog").matches("pageview", Some("/blog/launch")));
        assert!(!page("/blog").matches("blog", Some("/blog")), "only pageviews");
        assert!(page("/blog/*").is_valid());
        assert!(!page("/blog/*/x").is_valid());
    }

    #[test]
    fn shares() {
        let steps = [page("/"), event("a"), event("b")];
        let out = results(&steps, &[4, 2, 0]);
        assert_eq!(
            out.iter().map(|s| (s.people, s.from_previous, s.from_first)).collect::<Vec<_>>(),
            [(4, 1.0, 1.0), (2, 0.5, 0.5), (0, 0.0, 0.0)]
        );
    }
}
