//! Identified people, their timelines, and weekly retention cohorts.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;

use bizkit_core::ApiError;
use bizkit_core::ModuleContext;
use bizkit_core::ids::{ProjectId, WorkspaceId};
use bizkit_core::ops::{Access, Level, Method, OpCtx, Operation, Scope as AccessScope};
use bizkit_core::time::UnixMillis;
use bizkit_core::validate::{FieldErrors, Validate};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use sqlx::SqliteConnection;
use utoipa::ToSchema;

use crate::api::{Day, PersonId};
use crate::explore::{EventItem, props_of};
use crate::files::Files;
use crate::names;
use crate::report::Scope;
use crate::stats::{check_range, site_scope};
use crate::store;

const READ: Access = Access::Workspace(AccessScope::new("analytics", Level::Read));
const TAGS: &[&str] = &["analytics"];
const DEFAULT_PAGE: u32 = 50;
const MAX_PAGE: u32 = 200;
/// Weeks after the cohort week that retention reports.
pub(crate) const RETENTION_WEEKS: usize = 8;

pub(crate) fn register(cx: &mut ModuleContext<'_>, files: &Arc<Files>) -> anyhow::Result<()> {
    cx.op(PeopleList(Arc::clone(files)))?;
    cx.op(PeopleGet(Arc::clone(files)))?;
    cx.op(Retention(Arc::clone(files)))
}

fn check_limit(errors: &mut FieldErrors, limit: Option<u32>) {
    if limit.is_some_and(|limit| !(1..=MAX_PAGE).contains(&limit)) {
        errors.add("limit", format!("must be between 1 and {MAX_PAGE}"));
    }
}

/// A known person, as a list row.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub(crate) struct PersonSummary {
    /// The person ID.
    pub(crate) id: PersonId,
    /// The site's ID for the user.
    pub(crate) user_id: String,
    /// The `email` or `name` trait, when there is one.
    pub(crate) display: Option<String>,
    /// When their first event or identify arrived.
    pub(crate) first_seen: UnixMillis,
    /// When their latest one arrived.
    pub(crate) last_seen: UnixMillis,
    /// Stored events under this person.
    pub(crate) events: i64,
}

/// A page of people, newest first.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub(crate) struct PersonPage {
    /// The people.
    pub(crate) items: Vec<PersonSummary>,
    /// Pass as `before` for the next page; none on the last page.
    pub(crate) next_before: Option<PersonId>,
}

/// Which people to list.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct ListPeople {
    /// The workspace.
    workspace_id: WorkspaceId,
    /// The project.
    project_id: ProjectId,
    /// Text to find in the user ID or traits.
    #[serde(default)]
    q: Option<String>,
    /// People older than this one, from `next_before`.
    #[serde(default)]
    before: Option<PersonId>,
    /// At most this many, 1-200. Default 50.
    #[serde(default)]
    limit: Option<u32>,
}

impl Validate for ListPeople {
    fn validate(&self) -> Result<(), FieldErrors> {
        let mut errors = FieldErrors::default();
        check_limit(&mut errors, self.limit);
        if self.q.as_ref().is_some_and(|q| q.chars().count() > 128) {
            errors.add("q", "must be at most 128 characters");
        }
        errors.into_result()
    }
}

pub(crate) fn display(traits: &Map<String, Value>) -> Option<String> {
    ["email", "name"].iter().find_map(|key| traits.get(*key)?.as_str().map(str::to_owned))
}

pub(crate) fn like_pattern(q: &str) -> String {
    let mut pattern = String::from("%");
    for c in q.trim().chars() {
        if matches!(c, '%' | '_' | '\\') {
            pattern.push('\\');
        }
        pattern.push(c);
    }
    pattern.push('%');
    pattern
}

struct PeopleList(Arc<Files>);
impl Operation for PeopleList {
    type Input = ListPeople;
    type Output = PersonPage;
    const ID: &'static str = "analytics.people.list";
    const METHOD: Method = Method::Get;
    const PATH: &'static str = "/workspaces/{workspace_id}/analytics/people";
    const ACCESS: Access = READ;
    const SUMMARY: &'static str = "List identified people, newest first";
    const TAGS: &'static [&'static str] = TAGS;

    async fn call(&self, cx: OpCtx, input: ListPeople) -> Result<PersonPage, ApiError> {
        let scope = Scope { workspace_id: input.workspace_id, project_id: input.project_id };
        let Some(file) = self.0.get(cx.platform(), scope).await? else {
            return Ok(PersonPage { items: Vec::new(), next_before: None });
        };
        let limit = input.limit.unwrap_or(DEFAULT_PAGE);
        let pattern = input.q.as_deref().filter(|q| !q.trim().is_empty()).map(like_pattern);
        let fetch = i64::from(limit) + 1;
        let rows = sqlx::query!(
            r#"SELECT id AS "id: PersonId", user_id, traits, first_seen AS "first_seen: UnixMillis",
                      last_seen AS "last_seen: UnixMillis",
                      (SELECT COUNT(*) FROM analytics_events e
                       WHERE e.project_id = p.project_id AND e.person = 'p:' || p.id) AS "events!: i64"
               FROM analytics_people p
               WHERE workspace_id = ? AND project_id = ? AND (? IS NULL OR id < ?)
                 AND (? IS NULL OR user_id LIKE ? ESCAPE '\' OR traits LIKE ? ESCAPE '\')
               ORDER BY id DESC LIMIT ?"#,
            input.workspace_id,
            input.project_id,
            input.before,
            input.before,
            pattern,
            pattern,
            pattern,
            fetch,
        )
        .fetch_all(file.db.read())
        .await?;
        let mut items: Vec<PersonSummary> = rows
            .into_iter()
            .map(|row| {
                let traits: Map<String, Value> =
                    serde_json::from_str(&row.traits).unwrap_or_default();
                PersonSummary {
                    id: row.id,
                    user_id: row.user_id,
                    display: display(&traits),
                    first_seen: row.first_seen,
                    last_seen: row.last_seen,
                    events: row.events,
                }
            })
            .collect();
        let limit = usize::try_from(limit).unwrap_or(usize::MAX);
        let more = items.len() > limit;
        items.truncate(limit);
        let next_before = if more { items.last().map(|item| item.id) } else { None };
        Ok(PersonPage { items, next_before })
    }
}

/// A person with a page of their timeline.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct InPerson {
    /// The workspace.
    workspace_id: WorkspaceId,
    /// The person.
    person_id: PersonId,
    /// Events older than this one, from `next_before`.
    #[serde(default)]
    before: Option<i64>,
    /// At most this many events, 1-200. Default 50.
    #[serde(default)]
    limit: Option<u32>,
}

impl Validate for InPerson {
    fn validate(&self) -> Result<(), FieldErrors> {
        let mut errors = FieldErrors::default();
        check_limit(&mut errors, self.limit);
        errors.into_result()
    }
}

/// A person, their traits and a page of their events, newest first.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub(crate) struct PersonDetail {
    /// The person ID.
    pub(crate) id: PersonId,
    /// The project.
    pub(crate) project_id: ProjectId,
    /// The site's ID for the user.
    pub(crate) user_id: String,
    /// Traits from `identify`.
    #[schema(value_type = Object)]
    pub(crate) traits: Map<String, Value>,
    /// When their first event or identify arrived.
    pub(crate) first_seen: UnixMillis,
    /// When their latest one arrived.
    pub(crate) last_seen: UnixMillis,
    /// Their events, newest first.
    pub(crate) events: Vec<EventItem>,
    /// Pass as `before` for the next page; none on the last page.
    pub(crate) next_before: Option<i64>,
}

struct PeopleGet(Arc<Files>);
impl Operation for PeopleGet {
    type Input = InPerson;
    type Output = PersonDetail;
    const ID: &'static str = "analytics.people.get";
    const METHOD: Method = Method::Get;
    const PATH: &'static str = "/workspaces/{workspace_id}/analytics/people/{person_id}";
    const ACCESS: Access = READ;
    const SUMMARY: &'static str = "Show a person's traits and event timeline";
    const TAGS: &'static [&'static str] = TAGS;

    async fn call(&self, cx: OpCtx, input: InPerson) -> Result<PersonDetail, ApiError> {
        let platform = cx.platform();
        // The input has no project, so look in each site's file; a
        // workspace has few sites.
        let projects = store::list_site_projects(platform.db().read(), input.workspace_id).await?;
        let mut found = None;
        for project_id in projects {
            let scope = Scope { workspace_id: input.workspace_id, project_id };
            let Some(file) = self.0.get(platform, scope).await? else { continue };
            let person = sqlx::query!(
                r#"SELECT project_id AS "project_id: ProjectId", user_id, traits,
                          first_seen AS "first_seen: UnixMillis", last_seen AS "last_seen: UnixMillis"
                   FROM analytics_people WHERE workspace_id = ? AND id = ?"#,
                input.workspace_id,
                input.person_id,
            )
            .fetch_optional(file.db.read())
            .await?;
            if let Some(person) = person {
                found = Some((file, person));
                break;
            }
        }
        let (file, person) = found.ok_or(ApiError::NotFound)?;
        let limit = input.limit.unwrap_or(DEFAULT_PAGE);
        let key = format!("p:{}", input.person_id);
        let before = input.before.unwrap_or(i64::MAX);
        let fetch = i64::from(limit) + 1;
        // The cursor is the row ID, so the order must be too: concurrent
        // ingests can commit a later ts under a lower ID.
        let rows = sqlx::query!(
            r#"SELECT id AS "id!: i64", ts AS "ts: UnixMillis", name, path, host, referrer_host,
                      country, device, browser, os, props, source
               FROM analytics_events
               WHERE workspace_id = ? AND project_id = ? AND person = ? AND id < ?
               ORDER BY id DESC LIMIT ?"#,
            input.workspace_id,
            person.project_id,
            key,
            before,
            fetch,
        )
        .fetch_all(file.db.read())
        .await?;
        let traits: Map<String, Value> = serde_json::from_str(&person.traits).unwrap_or_default();
        let shown = display(&traits);
        let mut events: Vec<EventItem> = rows
            .into_iter()
            .map(|row| EventItem {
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
                person_id: Some(input.person_id),
                user_id: Some(person.user_id.clone()),
                display: shown.clone(),
                props: props_of(row.props),
                source: row.source,
            })
            .collect();
        let limit = usize::try_from(limit).unwrap_or(usize::MAX);
        let more = events.len() > limit;
        events.truncate(limit);
        let next_before = if more { events.last().map(|event| event.id) } else { None };
        Ok(PersonDetail {
            id: input.person_id,
            project_id: person.project_id,
            user_id: person.user_id,
            traits,
            first_seen: person.first_seen,
            last_seen: person.last_seen,
            events,
            next_before,
        })
    }
}

/// Retention cohorts.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct RetentionQuery {
    /// The workspace.
    workspace_id: WorkspaceId,
    /// The project.
    project_id: ProjectId,
    /// The first day a cohort may start, UTC.
    from: Day,
    /// The last day a cohort may start, UTC, inclusive.
    to: Day,
    /// The event that counts as a return; default any event.
    #[serde(default)]
    return_event: Option<String>,
}

impl Validate for RetentionQuery {
    fn validate(&self) -> Result<(), FieldErrors> {
        let mut errors = FieldErrors::default();
        check_range(&mut errors, self.from, self.to);
        if self
            .return_event
            .as_deref()
            .is_some_and(|name| name != crate::beacon::PAGEVIEW && !names::is_event_name(name))
        {
            errors.add("return_event", names::EVENT_NAME_RULE);
        }
        errors.into_result()
    }
}

/// People first seen in one week, and who came back.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub(crate) struct Cohort {
    /// The Monday the week starts, UTC.
    pub(crate) week: Day,
    /// People first seen that week.
    pub(crate) people: i64,
    /// For weeks 0 to 8 after: the share of the cohort with a return event
    /// that week, 0 to 1. Null for weeks that haven't begun.
    pub(crate) weeks: Vec<Option<f64>>,
}

/// Weekly retention cohorts, oldest first.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub(crate) struct RetentionTable {
    /// The cohorts.
    pub(crate) cohorts: Vec<Cohort>,
}

struct Retention(Arc<Files>);
impl Operation for Retention {
    type Input = RetentionQuery;
    type Output = RetentionTable;
    const ID: &'static str = "analytics.retention";
    const METHOD: Method = Method::Get;
    const PATH: &'static str = "/workspaces/{workspace_id}/analytics/retention";
    const ACCESS: Access = READ;
    const SUMMARY: &'static str =
        "Show weekly retention: of the people first seen each week, the share who came back";
    const TAGS: &'static [&'static str] = TAGS;

    async fn call(&self, cx: OpCtx, input: RetentionQuery) -> Result<RetentionTable, ApiError> {
        let platform = cx.platform();
        let (scope, _) = site_scope(platform.db(), input.workspace_id, input.project_id).await?;
        let file = self.0.for_op(platform, scope).await?;
        let mut conn = file.db.read().acquire().await?;
        let today = Day::of(cx.now());
        let event = input.return_event.as_deref();
        let cohorts =
            retention_cohorts(&mut conn, scope, event, (input.from, input.to), today).await?;
        Ok(RetentionTable { cohorts })
    }
}

/// Weekly cohorts of people first seen on the `cohort_days` (from, to), shared by
/// the retention op and retention insights.
pub(crate) async fn retention_cohorts(
    db: &mut SqliteConnection,
    scope: Scope,
    return_event: Option<&str>,
    (from, to): (Day, Day),
    today: Day,
) -> sqlx::Result<Vec<Cohort>> {
    let first_week = monday(from);
    let weeks = i64::try_from(RETENTION_WEEKS).unwrap_or(8);
    let end = monday(to).plus_days(7 * (weeks + 1) - 1).min(today);
    let (first, last) = (first_week.to_string(), end.to_string());
    let rows = sqlx::query!(
        r#"SELECT person AS "person!: String", day AS "day!: String", MAX(? IS NULL OR name = ?) AS "returned!: bool"
           FROM analytics_events
           WHERE workspace_id = ? AND project_id = ? AND day >= ? AND day <= ?
             AND substr(person, 1, 2) <> 'v:'
           GROUP BY person, day"#,
        return_event,
        return_event,
        scope.workspace_id,
        scope.project_id,
        first,
        last,
    )
    .fetch_all(&mut *db)
    .await?;
    let rows: Vec<(String, Day, bool)> = rows
        .into_iter()
        .filter_map(|row| Some((row.person, row.day.parse().ok()?, row.returned)))
        .collect();
    let seen_before = seen_before(db, scope, &rows, (from, to), first_week).await?;
    let days: Vec<(String, Day, bool)> =
        rows.into_iter().filter(|(person, _, _)| !seen_before.contains(person)).collect();
    Ok(cohorts(&days, from, to, today))
}

/// The people who could start a cohort (their first day in `rows` is in
/// `from..=to`) but had an event before `since`, so they aren't new. One
/// seek each on the person index, rather than a read of all history: a
/// person's first event is their first row by `ts`, and `day` is always
/// the UTC day of `ts`, so `ts < since` matches `day < since`.
async fn seen_before(
    db: &mut SqliteConnection,
    scope: Scope,
    rows: &[(String, Day, bool)],
    (from, to): (Day, Day),
    since: Day,
) -> sqlx::Result<HashSet<String>> {
    let mut first: HashMap<&str, Day> = HashMap::new();
    for (person, day, _) in rows {
        let seen = first.entry(person).or_insert(*day);
        *seen = (*seen).min(*day);
    }
    let candidates: Vec<&str> = first
        .into_iter()
        .filter(|(_, day)| (from..=to).contains(day))
        .map(|(person, _)| person)
        .collect();
    if candidates.is_empty() {
        return Ok(HashSet::new());
    }
    let candidates = serde_json::to_string(&candidates).unwrap_or_else(|_| "[]".to_owned());
    let since = since.start().0;
    let found = sqlx::query_scalar!(
        r#"WITH c(person) AS (SELECT CAST(value AS TEXT) FROM json_each(?))
           SELECT c.person AS "person!: String" FROM c
           WHERE EXISTS (SELECT 1 FROM analytics_events AS e
                         WHERE e.project_id = ? AND e.person = c.person AND e.ts < ?
                           AND e.workspace_id = ?)"#,
        candidates,
        scope.project_id,
        since,
        scope.workspace_id,
    )
    .fetch_all(&mut *db)
    .await?;
    Ok(found.into_iter().collect())
}

/// The Monday on or before `day`.
pub(crate) fn monday(day: Day) -> Day {
    let since = Day::of(UnixMillis(0)).days_until(day);
    // 1970-01-01 was a Thursday, three days after a Monday.
    day.plus_days(-(since + 3).rem_euclid(7))
}

/// Builds cohorts from each person's active days. A person joins the cohort
/// of the week of their first day in the data, when that day is in
/// `from..=to`. `days` must leave out people active before the data starts.
pub(crate) fn cohorts(days: &[(String, Day, bool)], from: Day, to: Day, today: Day) -> Vec<Cohort> {
    let mut first: HashMap<&str, Day> = HashMap::new();
    for (person, day, _) in days {
        let seen = first.entry(person).or_insert(*day);
        *seen = (*seen).min(*day);
    }
    let mut cohorts: BTreeMap<Day, (i64, Vec<i64>)> = BTreeMap::new();
    let mut returns: HashSet<(&str, usize)> = HashSet::new();
    for (person, day, returned) in days {
        let Some(start) = first.get(person.as_str()).copied().filter(|d| (from..=to).contains(d))
        else {
            continue;
        };
        let week = usize::try_from(monday(start).days_until(*day) / 7).unwrap_or(usize::MAX);
        if *returned && week <= RETENTION_WEEKS {
            returns.insert((person, week));
        }
    }
    for start in first.values().filter(|start| (from..=to).contains(*start)) {
        cohorts.entry(monday(*start)).or_insert_with(|| (0, vec![0; RETENTION_WEEKS + 1])).0 += 1;
    }
    for (person, week) in &returns {
        if let Some(start) = first.get(person)
            && let Some((_, weeks)) = cohorts.get_mut(&monday(*start))
            && let Some(count) = weeks.get_mut(*week)
        {
            *count += 1;
        }
    }
    let as_f64 = |n: i64| f64::from(u32::try_from(n).unwrap_or(u32::MAX));
    cohorts
        .into_iter()
        .map(|(week, (people, counts))| Cohort {
            week,
            people,
            weeks: counts
                .iter()
                .enumerate()
                .map(|(n, &count)| {
                    let begins = week.plus_days(7 * i64::try_from(n).unwrap_or(0));
                    (begins <= today).then(|| as_f64(count) / as_f64(people))
                })
                .collect(),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn day(text: &str) -> Day {
        text.parse().unwrap()
    }

    #[test]
    fn mondays() {
        assert_eq!(monday(day("2026-01-01")), day("2025-12-29"), "a Thursday");
        assert_eq!(monday(day("2025-12-29")), day("2025-12-29"), "a Monday");
        assert_eq!(monday(day("2026-01-04")), day("2025-12-29"), "a Sunday");
    }

    #[test]
    fn cohorts_by_first_week() {
        let row = |p: &str, d: &str, r: bool| (p.to_owned(), day(d), r);
        let days = [
            row("p:a", "2026-01-05", true),
            row("p:a", "2026-01-13", true),
            row("p:b", "2026-01-06", true),
            row("p:b", "2026-01-20", false),
            row("p:c", "2026-01-12", true),
        ];
        let out = cohorts(&days, day("2026-01-05"), day("2026-01-18"), day("2026-01-21"));
        assert_eq!(out.len(), 2);
        assert_eq!(out[0].week, day("2026-01-05"));
        assert_eq!(out[0].people, 2);
        assert_eq!(&out[0].weeks[..4], [Some(1.0), Some(0.5), Some(0.0), None]);
        assert_eq!(out[1].week, day("2026-01-12"));
        assert_eq!(&out[1].weeks[..3], [Some(1.0), Some(0.0), None]);
    }
}
