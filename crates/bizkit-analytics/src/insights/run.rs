//! Runs an [`InsightQuery`] against a project file.
//!
//! Every query is static SQL. Filters travel as one JSON array (see
//! [`encode_filters`]) matched with `json_each`, and choices such as the
//! breakdown source are `CASE` branches on a parameter, so sqlx checks all
//! of it at compile time and nothing in a query object reaches SQL text.
//!
//! Person keys: `p:` identified (or aliased to an identified person), `a:`
//! an anonymous ID with no identify yet, `v:` a cookieless visitor, which
//! changes every day. `users` counts every key, as the explorer does;
//! `share` and `per_user` leave `v:` out, as retention does, because a
//! cookieless visitor can't be followed across days.

use std::collections::HashMap;

use bizkit_core::time::UnixMillis;
use sqlx::{SqliteConnection, SqlitePool};

use super::lifecycle;
use super::query::{
    BreakdownBy, BreakdownSource, InsightKind, InsightPoint, InsightQuery, InsightResult,
    InsightRow, Measure, Previous, TIMES_CAP, TOP_VALUES, TimesBucket, encode_filters,
};
use crate::api::{Day, Interval};
use crate::funnels;
use crate::people::{self, monday};
use crate::report::Scope;

const HOUR_MS: i64 = 3_600_000;

/// The longest range, in days, that takes hourly points.
pub(crate) const MAX_HOURLY_DAYS: i64 = 7;

/// The range an insight runs over.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Range {
    pub(crate) from: Day,
    pub(crate) to: Day,
    /// The oldest day raw events may still have; earlier ones are pruned.
    pub(crate) oldest_raw: Day,
    pub(crate) interval: Interval,
}

impl Range {
    /// The range with `interval`, or the one its length calls for when
    /// it's none, or `hour` over a range longer than [`MAX_HOURLY_DAYS`].
    pub(crate) fn new(from: Day, to: Day, oldest_raw: Day, interval: Option<Interval>) -> Self {
        let days = from.days_until(to) + 1;
        let interval = interval.filter(|&i| i != Interval::Hour || days <= MAX_HOURLY_DAYS);
        let interval = interval.unwrap_or(match days {
            ..=1 => Interval::Hour,
            2..=31 => Interval::Day,
            32..=180 => Interval::Week,
            _ => Interval::Month,
        });
        Self { from, to, oldest_raw, interval }
    }

    /// The same number of days, with the same interval, ending the day
    /// before `end`.
    fn before(self, end: Day) -> Self {
        let days = self.from.days_until(self.to) + 1;
        Self { from: end.plus_days(-days), to: end.previous(), ..self }
    }

    /// The first bucket's calendar start, on or before `from`.
    fn first_start(self) -> Day {
        match self.interval {
            Interval::Hour | Interval::Day => self.from,
            Interval::Week => monday(self.from),
            Interval::Month => self.from.month_start(),
        }
    }

    pub(super) fn raw_since(self) -> Option<Day> {
        (self.from < self.oldest_raw).then_some(self.oldest_raw)
    }

    /// Every bucket start in the range: calendar starts, so the first
    /// week or month may start before `from`.
    pub(super) fn starts(self) -> Vec<UnixMillis> {
        let step: fn(Day) -> Day = match self.interval {
            Interval::Hour | Interval::Day => Day::next,
            Interval::Week => |day| day.plus_days(7),
            Interval::Month => |day| day.plus_days(31).month_start(),
        };
        let mut starts = Vec::new();
        let mut day = self.first_start();
        while day <= self.to {
            if self.interval == Interval::Hour {
                starts.extend((0..24).map(|hour| UnixMillis(day.start().0 + hour * HOUR_MS)));
            } else {
                starts.push(day.start());
            }
            let next = step(day);
            if next == day {
                break;
            }
            day = next;
        }
        starts
    }
}

/// One events query's bound values.
pub(super) struct Ask<'a> {
    pub(super) scope: Scope,
    pub(super) from: String,
    pub(super) to: String,
    pub(super) event: &'a str,
    pub(super) filters: String,
}

/// Runs `query` over `range`, and with `compare` the headline of a view
/// that has a change over the same number of days just before it.
pub(crate) async fn run(
    pool: &SqlitePool,
    scope: Scope,
    (range, compare): (Range, bool),
    query: &InsightQuery,
    now: UnixMillis,
) -> sqlx::Result<InsightResult> {
    // One read transaction, so every read of a result sees one snapshot,
    // even while the buffered writer commits: a share per bucket must not
    // divide people of one snapshot by active people of another, and a
    // change must not compare two snapshots.
    let mut tx = pool.begin().await?;
    let mut result = view(&mut tx, scope, range, query, now).await?;
    if compare && result.previous_mut().is_some() {
        // Lifecycle counts whole calendar periods at the ends, so its earlier
        // range ends before the first one, or both would count that period.
        let lifecycle = matches!(result, InsightResult::Lifecycle { .. });
        let earlier = range.before(if lifecycle { range.first_start() } else { range.from });
        let value = if earlier.raw_since().is_some() {
            None
        } else {
            // A lifecycle range can start inside raw retention and still drop
            // buckets whose previous bucket doesn't, so its own `raw_since`
            // decides.
            let then = view(&mut tx, scope, earlier, query, now).await?;
            if then.raw_since().is_some() { None } else { then.headline() }
        };
        if let Some(slot) = result.previous_mut() {
            *slot = Some(Previous { from: earlier.from, to: earlier.to, value });
        }
    }
    Ok(result)
}

impl InsightResult {
    /// Where a change's previous period goes: none for the views without
    /// one (people, funnel, retention).
    const fn previous_mut(&mut self) -> Option<&mut Option<Previous>> {
        match self {
            Self::Series { previous, .. }
            | Self::Breakdown { measure: Some(_), previous, .. }
            | Self::Distribution { previous, .. }
            | Self::Lifecycle { previous, .. } => Some(previous),
            Self::Breakdown { measure: None, .. }
            | Self::Funnel { .. }
            | Self::Retention { .. }
            | Self::Count { .. } => None,
        }
    }

    /// Set when the numbers are short, because part of the range is
    /// before raw retention.
    const fn raw_since(&self) -> Option<Day> {
        match self {
            Self::Series { raw_since, .. }
            | Self::Breakdown { raw_since, .. }
            | Self::Distribution { raw_since, .. }
            | Self::Lifecycle { raw_since, .. }
            | Self::Funnel { raw_since, .. }
            | Self::Retention { raw_since, .. } => *raw_since,
            Self::Count { .. } => None,
        }
    }

    /// The number a change compares.
    fn headline(&self) -> Option<f64> {
        match self {
            Self::Series { value, .. }
            | Self::Breakdown { measure: Some(_), value, .. }
            | Self::Lifecycle { value, .. } => Some(*value),
            Self::Distribution { users, .. } => Some(as_f64(*users)),
            Self::Breakdown { measure: None, .. }
            | Self::Funnel { .. }
            | Self::Retention { .. }
            | Self::Count { .. } => None,
        }
    }
}

async fn view(
    db: &mut SqliteConnection,
    scope: Scope,
    range: Range,
    query: &InsightQuery,
    now: UnixMillis,
) -> sqlx::Result<InsightResult> {
    let ask = Ask {
        scope,
        from: range.from.to_string(),
        to: range.to.to_string(),
        event: query.event.as_deref().unwrap_or_default(),
        filters: encode_filters(&query.filters),
    };
    match (query.kind, query.measure(), &query.breakdown) {
        (InsightKind::People, _, None) => people_count(db, &ask).await,
        (InsightKind::People, _, Some(by)) => people_breakdown(db, &ask, by).await,
        (InsightKind::Events, Measure::PerUser, _) => distribution(db, &ask, range).await,
        (InsightKind::Events, Measure::Lifecycle, _) => {
            lifecycle::lifecycle(db, &ask, query.event.as_deref(), range, now).await
        }
        (InsightKind::Events, Measure::Share, None) => share_series(db, &ask, range).await,
        (InsightKind::Events, measure, None) => series(db, &ask, range, measure).await,
        (InsightKind::Events, measure, Some(by)) => {
            events_breakdown(db, &ask, range, measure, by).await
        }
        (InsightKind::Funnel, _, _) => funnel(db, scope, query, range).await,
        (InsightKind::Retention, _, _) => retention(db, scope, query, range, now).await,
    }
}

/// A funnel over people entering in the range, as the funnel results op
/// counts it.
async fn funnel(
    db: &mut SqliteConnection,
    scope: Scope,
    query: &InsightQuery,
    range: Range,
) -> sqlx::Result<InsightResult> {
    let window_days = query.window_days.unwrap_or(funnels::DEFAULT_WINDOW_DAYS);
    let entries = (range.from, range.to);
    let steps = funnels::step_results(db, scope, &query.steps, window_days, entries).await?;
    Ok(InsightResult::Funnel { steps, window_days, raw_since: range.raw_since() })
}

/// Retention cohorts, as the retention op builds them. The first cohort
/// week starts on the Monday on or before `from`, so that Monday decides
/// `raw_since`.
async fn retention(
    db: &mut SqliteConnection,
    scope: Scope,
    query: &InsightQuery,
    range: Range,
    now: UnixMillis,
) -> sqlx::Result<InsightResult> {
    let today = Day::of(now);
    let cohort_days = (range.from, range.to);
    let event = query.event.as_deref();
    let cohorts = people::retention_cohorts(db, scope, event, cohort_days, today).await?;
    let first_week = monday(range.from);
    Ok(InsightResult::Retention {
        cohorts,
        raw_since: (first_week < range.oldest_raw).then_some(range.oldest_raw),
        history_since: range.oldest_raw,
    })
}

pub(super) fn as_f64(n: i64) -> f64 {
    f64::from(i32::try_from(n).unwrap_or(i32::MAX))
}

fn ratio(part: i64, whole: i64) -> f64 {
    if whole == 0 { 0.0 } else { as_f64(part) / as_f64(whole) }
}

/// Matching events and distinct people per bucket, and over the range.
async fn series(
    db: &mut SqliteConnection,
    ask: &Ask<'_>,
    range: Range,
    measure: Measure,
) -> sqlx::Result<InsightResult> {
    let interval = range.interval.as_str();
    let rows = sqlx::query!(
        r#"SELECT CASE ? WHEN 'hour' THEN ts - ts % 3600000 WHEN 'day' THEN ts - ts % 86400000
                  WHEN 'week' THEN ts - (ts - 345600000) % 604800000
                  ELSE unixepoch(ts / 1000, 'unixepoch', 'start of month') * 1000 END AS "start!: i64", COUNT(*) AS "count!: i64",
                  COUNT(DISTINCT person) AS "users!: i64"
           FROM analytics_events e
           WHERE workspace_id = ? AND project_id = ? AND day >= ? AND day <= ? AND name = ?
             AND NOT EXISTS (SELECT 1 FROM json_each(?) f WHERE NOT (
               CASE json_extract(f.value, '$.op')
               WHEN 'is_not' THEN NOT EXISTS (SELECT 1 FROM json_each(COALESCE(e.props, '{}')) x
                 WHERE x.key = json_extract(f.value, '$.k')
                   AND (CASE WHEN x.type IN ('integer', 'real') AND json_extract(f.value, '$.n') IS NOT NULL
                         THEN x.atom = json_extract(f.value, '$.n')
                         ELSE (CASE x.type WHEN 'true' THEN 'true' WHEN 'false' THEN 'false'
                               ELSE CAST(x.atom AS TEXT) END) = json_extract(f.value, '$.v') END))
               ELSE EXISTS (SELECT 1 FROM json_each(COALESCE(e.props, '{}')) x
                 WHERE x.key = json_extract(f.value, '$.k') AND CASE json_extract(f.value, '$.op')
                   WHEN 'is' THEN (CASE WHEN x.type IN ('integer', 'real') AND json_extract(f.value, '$.n') IS NOT NULL
                         THEN x.atom = json_extract(f.value, '$.n')
                         ELSE (CASE x.type WHEN 'true' THEN 'true' WHEN 'false' THEN 'false'
                               ELSE CAST(x.atom AS TEXT) END) = json_extract(f.value, '$.v') END)
                   WHEN 'gt' THEN x.type IN ('integer', 'real') AND x.atom > json_extract(f.value, '$.n')
                   WHEN 'lt' THEN x.type IN ('integer', 'real') AND x.atom < json_extract(f.value, '$.n')
                   ELSE x.type <> 'null' END)
               END))
           GROUP BY 1"#,
        interval,
        ask.scope.workspace_id,
        ask.scope.project_id,
        ask.from,
        ask.to,
        ask.event,
        ask.filters,
    )
    .fetch_all(&mut *db)
    .await?;
    let (total, users) = totals(&mut *db, ask).await?;
    let points = range
        .starts()
        .into_iter()
        .map(|start| {
            let row = rows.iter().find(|row| row.start == start.0);
            let value =
                row.map_or(0, |row| if measure == Measure::Users { row.users } else { row.count });
            InsightPoint { start, value: as_f64(value) }
        })
        .collect();
    let value = if measure == Measure::Users { users } else { total };
    Ok(InsightResult::Series {
        measure,
        interval: range.interval,
        value: as_f64(value),
        active: None,
        points,
        raw_since: range.raw_since(),
        previous: None,
    })
}

/// Matching events and distinct people over the range.
async fn totals(db: &mut SqliteConnection, ask: &Ask<'_>) -> sqlx::Result<(i64, i64)> {
    let row = sqlx::query!(
        r#"SELECT COUNT(*) AS "count!: i64", COUNT(DISTINCT person) AS "users!: i64"
           FROM analytics_events e
           WHERE workspace_id = ? AND project_id = ? AND day >= ? AND day <= ? AND name = ?
             AND NOT EXISTS (SELECT 1 FROM json_each(?) f WHERE NOT (
               CASE json_extract(f.value, '$.op')
               WHEN 'is_not' THEN NOT EXISTS (SELECT 1 FROM json_each(COALESCE(e.props, '{}')) x
                 WHERE x.key = json_extract(f.value, '$.k')
                   AND (CASE WHEN x.type IN ('integer', 'real') AND json_extract(f.value, '$.n') IS NOT NULL
                         THEN x.atom = json_extract(f.value, '$.n')
                         ELSE (CASE x.type WHEN 'true' THEN 'true' WHEN 'false' THEN 'false'
                               ELSE CAST(x.atom AS TEXT) END) = json_extract(f.value, '$.v') END))
               ELSE EXISTS (SELECT 1 FROM json_each(COALESCE(e.props, '{}')) x
                 WHERE x.key = json_extract(f.value, '$.k') AND CASE json_extract(f.value, '$.op')
                   WHEN 'is' THEN (CASE WHEN x.type IN ('integer', 'real') AND json_extract(f.value, '$.n') IS NOT NULL
                         THEN x.atom = json_extract(f.value, '$.n')
                         ELSE (CASE x.type WHEN 'true' THEN 'true' WHEN 'false' THEN 'false'
                               ELSE CAST(x.atom AS TEXT) END) = json_extract(f.value, '$.v') END)
                   WHEN 'gt' THEN x.type IN ('integer', 'real') AND x.atom > json_extract(f.value, '$.n')
                   WHEN 'lt' THEN x.type IN ('integer', 'real') AND x.atom < json_extract(f.value, '$.n')
                   ELSE x.type <> 'null' END)
               END))"#,
        ask.scope.workspace_id,
        ask.scope.project_id,
        ask.from,
        ask.to,
        ask.event,
        ask.filters,
    )
    .fetch_one(&mut *db)
    .await?;
    Ok((row.count, row.users))
}

/// People with a stored ID who did it, and active ones, per bucket
/// (`start` set) and over the range (`start` none).
struct ShareRow {
    start: Option<i64>,
    users: i64,
    active: i64,
}

impl ShareRow {
    fn of_range(rows: &[Self]) -> (i64, i64) {
        rows.iter().find(|row| row.start.is_none()).map_or((0, 0), |row| (row.users, row.active))
    }
}

/// One scan fills a row per person and bucket; SQL counts it twice, by
/// bucket and over the range, and only those counts come back.
async fn share_rows(
    db: &mut SqliteConnection,
    ask: &Ask<'_>,
    range: Range,
) -> sqlx::Result<Vec<ShareRow>> {
    let interval = range.interval.as_str();
    sqlx::query_as!(
        ShareRow,
        r#"WITH b AS MATERIALIZED (
             SELECT CASE ? WHEN 'hour' THEN ts - ts % 3600000 WHEN 'day' THEN ts - ts % 86400000
                  WHEN 'week' THEN ts - (ts - 345600000) % 604800000
                  ELSE unixepoch(ts / 1000, 'unixepoch', 'start of month') * 1000 END AS start, person,
                  MAX(name = ? AND NOT EXISTS (SELECT 1 FROM json_each(?) f WHERE NOT (
               CASE json_extract(f.value, '$.op')
               WHEN 'is_not' THEN NOT EXISTS (SELECT 1 FROM json_each(COALESCE(e.props, '{}')) x
                 WHERE x.key = json_extract(f.value, '$.k')
                   AND (CASE WHEN x.type IN ('integer', 'real') AND json_extract(f.value, '$.n') IS NOT NULL
                         THEN x.atom = json_extract(f.value, '$.n')
                         ELSE (CASE x.type WHEN 'true' THEN 'true' WHEN 'false' THEN 'false'
                               ELSE CAST(x.atom AS TEXT) END) = json_extract(f.value, '$.v') END))
               ELSE EXISTS (SELECT 1 FROM json_each(COALESCE(e.props, '{}')) x
                 WHERE x.key = json_extract(f.value, '$.k') AND CASE json_extract(f.value, '$.op')
                   WHEN 'is' THEN (CASE WHEN x.type IN ('integer', 'real') AND json_extract(f.value, '$.n') IS NOT NULL
                         THEN x.atom = json_extract(f.value, '$.n')
                         ELSE (CASE x.type WHEN 'true' THEN 'true' WHEN 'false' THEN 'false'
                               ELSE CAST(x.atom AS TEXT) END) = json_extract(f.value, '$.v') END)
                   WHEN 'gt' THEN x.type IN ('integer', 'real') AND x.atom > json_extract(f.value, '$.n')
                   WHEN 'lt' THEN x.type IN ('integer', 'real') AND x.atom < json_extract(f.value, '$.n')
                   ELSE x.type <> 'null' END)
               END))) AS did
           FROM analytics_events e
           WHERE workspace_id = ? AND project_id = ? AND day >= ? AND day <= ?
             AND substr(person, 1, 2) <> 'v:'
           GROUP BY 1, 2)
           SELECT start AS "start?: i64", SUM(did) AS "users!: i64", COUNT(*) AS "active!: i64"
           FROM b GROUP BY start
           UNION ALL
           SELECT NULL, COUNT(DISTINCT CASE WHEN did THEN person END), COUNT(DISTINCT person) FROM b"#,
        interval,
        ask.event,
        ask.filters,
        ask.scope.workspace_id,
        ask.scope.project_id,
        ask.from,
        ask.to,
    )
    .fetch_all(&mut *db)
    .await
}

/// The share of active people who did it, per bucket and over the range.
async fn share_series(
    db: &mut SqliteConnection,
    ask: &Ask<'_>,
    range: Range,
) -> sqlx::Result<InsightResult> {
    let rows = share_rows(&mut *db, ask, range).await?;
    let (users, active) = ShareRow::of_range(&rows);
    let points = range
        .starts()
        .into_iter()
        .map(|start| {
            let row = rows.iter().find(|row| row.start == Some(start.0));
            InsightPoint { start, value: row.map_or(0.0, |row| ratio(row.users, row.active)) }
        })
        .collect();
    Ok(InsightResult::Series {
        measure: Measure::Share,
        interval: range.interval,
        value: ratio(users, active),
        active: Some(active),
        points,
        raw_since: range.raw_since(),
        previous: None,
    })
}

/// People with a stored ID by how many times they did it.
async fn distribution(
    db: &mut SqliteConnection,
    ask: &Ask<'_>,
    range: Range,
) -> sqlx::Result<InsightResult> {
    let rows = sqlx::query!(
        r#"SELECT MIN(n, ?) AS "times!: i64", COUNT(*) AS "users!: i64"
           FROM (SELECT COUNT(*) AS n FROM analytics_events e
             WHERE workspace_id = ? AND project_id = ? AND day >= ? AND day <= ? AND name = ?
               AND substr(person, 1, 2) <> 'v:'
               AND NOT EXISTS (SELECT 1 FROM json_each(?) f WHERE NOT (
                 CASE json_extract(f.value, '$.op')
                 WHEN 'is_not' THEN NOT EXISTS (SELECT 1 FROM json_each(COALESCE(e.props, '{}')) x
                   WHERE x.key = json_extract(f.value, '$.k')
                     AND (CASE WHEN x.type IN ('integer', 'real') AND json_extract(f.value, '$.n') IS NOT NULL
                         THEN x.atom = json_extract(f.value, '$.n')
                         ELSE (CASE x.type WHEN 'true' THEN 'true' WHEN 'false' THEN 'false'
                               ELSE CAST(x.atom AS TEXT) END) = json_extract(f.value, '$.v') END))
                 ELSE EXISTS (SELECT 1 FROM json_each(COALESCE(e.props, '{}')) x
                   WHERE x.key = json_extract(f.value, '$.k') AND CASE json_extract(f.value, '$.op')
                     WHEN 'is' THEN (CASE WHEN x.type IN ('integer', 'real') AND json_extract(f.value, '$.n') IS NOT NULL
                         THEN x.atom = json_extract(f.value, '$.n')
                         ELSE (CASE x.type WHEN 'true' THEN 'true' WHEN 'false' THEN 'false'
                               ELSE CAST(x.atom AS TEXT) END) = json_extract(f.value, '$.v') END)
                     WHEN 'gt' THEN x.type IN ('integer', 'real') AND x.atom > json_extract(f.value, '$.n')
                     WHEN 'lt' THEN x.type IN ('integer', 'real') AND x.atom < json_extract(f.value, '$.n')
                     ELSE x.type <> 'null' END)
                 END))
             GROUP BY person)
           GROUP BY 1"#,
        TIMES_CAP,
        ask.scope.workspace_id,
        ask.scope.project_id,
        ask.from,
        ask.to,
        ask.event,
        ask.filters,
    )
    .fetch_all(&mut *db)
    .await?;
    let buckets = (1..=TIMES_CAP)
        .map(|times| TimesBucket {
            times,
            or_more: times == TIMES_CAP,
            users: rows.iter().find(|row| row.times == times).map_or(0, |row| row.users),
        })
        .collect();
    Ok(InsightResult::Distribution {
        users: rows.iter().map(|row| row.users).sum(),
        buckets,
        raw_since: range.raw_since(),
        previous: None,
    })
}

/// A breakdown query's row: a top value (none is "not set"), or the rest,
/// over the range (`start` none) or one bucket.
struct Grouped {
    start: Option<i64>,
    in_top: bool,
    value: Option<String>,
    count: i64,
    users: i64,
}

/// The top values and the rest, in the measure's order.
fn split_rows(
    grouped: Vec<Grouped>,
    result: impl Fn(&Grouped) -> f64,
) -> (Vec<InsightRow>, Option<InsightRow>) {
    let mut rows = Vec::new();
    let mut other = None;
    for group in grouped {
        let row = InsightRow { result: result(&group), value: group.value, points: Vec::new() };
        if group.in_top { rows.push(row) } else { other = Some(row) }
    }
    // Largest first; on a tie, values by name and "not set" last.
    rows.sort_by(|a, b| {
        b.result
            .total_cmp(&a.result)
            .then_with(|| a.value.is_none().cmp(&b.value.is_none()))
            .then_with(|| a.value.cmp(&b.value))
    });
    (rows, other)
}

/// A bucket row's key: in the top values, the value, the bucket start.
type BucketKey<'a> = (bool, Option<&'a str>, i64);

/// Zero-filled points of one value (`in_top` and `value`; any value of
/// the rest) from the bucket rows.
fn row_points(
    range: Range,
    buckets: &HashMap<BucketKey<'_>, &Grouped>,
    in_top: bool,
    value: Option<&str>,
    point: impl Fn(i64, &Grouped) -> f64,
) -> Vec<InsightPoint> {
    let value = if in_top { value } else { None };
    range
        .starts()
        .into_iter()
        .map(|start| InsightPoint {
            start,
            value: buckets
                .get(&(in_top, value, start.0))
                .map_or(0.0, |group| point(start.0, group)),
        })
        .collect()
}

/// Events split by a property or the person's trait, over the range and
/// per bucket.
async fn events_breakdown(
    db: &mut SqliteConnection,
    ask: &Ask<'_>,
    range: Range,
    measure: Measure,
    by: &BreakdownBy,
) -> sqlx::Result<InsightResult> {
    let groups = breakdown_groups(&mut *db, ask, range, measure, by).await?;
    let (value, active, shares) = breakdown_value(&mut *db, ask, range, measure).await?;
    let (ranged, bucketed): (Vec<_>, Vec<_>) =
        groups.into_iter().partition(|group| group.start.is_none());
    let active_at =
        |start: i64| shares.iter().find(|row| row.start == Some(start)).map_or(0, |row| row.active);
    let point = |start: i64, group: &Grouped| measure_of(measure, group, Some(active_at(start)));
    let buckets: HashMap<BucketKey<'_>, &Grouped> = bucketed
        .iter()
        .filter_map(|group| Some(((group.in_top, group.value.as_deref(), group.start?), group)))
        .collect();
    let (mut rows, mut other) = split_rows(ranged, |group| measure_of(measure, group, active));
    for row in &mut rows {
        row.points = row_points(range, &buckets, true, row.value.as_deref(), point);
    }
    if let Some(row) = &mut other {
        row.points = row_points(range, &buckets, false, None, point);
    }
    Ok(InsightResult::Breakdown {
        measure: Some(measure),
        value,
        active,
        rows,
        other,
        raw_since: range.raw_since(),
        interval: Some(range.interval),
        previous: None,
    })
}

/// A breakdown's measure over everything matched, its active people for
/// `share`, and the share rows for each bucket's active people.
async fn breakdown_value(
    db: &mut SqliteConnection,
    ask: &Ask<'_>,
    range: Range,
    measure: Measure,
) -> sqlx::Result<(f64, Option<i64>, Vec<ShareRow>)> {
    if measure == Measure::Share {
        let shares = share_rows(&mut *db, ask, range).await?;
        let (users, active) = ShareRow::of_range(&shares);
        return Ok((ratio(users, active), Some(active), shares));
    }
    let (total, users) = totals(&mut *db, ask).await?;
    Ok((as_f64(if measure == Measure::Total { total } else { users }), None, Vec::new()))
}

/// A group's measure; `active` is the share's denominator.
fn measure_of(measure: Measure, group: &Grouped, active: Option<i64>) -> f64 {
    match measure {
        Measure::Total => as_f64(group.count),
        Measure::Share => ratio(group.users, active.unwrap_or(0)),
        // Lifecycle has no breakdown; users is the nearest count.
        Measure::Users | Measure::PerUser | Measure::Lifecycle => as_f64(group.users),
    }
}

/// The top values and the rest, over the range and per bucket, in one
/// scan; the values are ranked over the range. `t` is materialized because
/// both halves of the union read it: inlined, SQLite builds it twice and
/// the query takes half as long again.
async fn breakdown_groups(
    db: &mut SqliteConnection,
    ask: &Ask<'_>,
    range: Range,
    measure: Measure,
    by: &BreakdownBy,
) -> sqlx::Result<Vec<Grouped>> {
    let by_trait = by.source == BreakdownSource::Trait;
    let by_events = measure == Measure::Total;
    let stored_ids_only = measure == Measure::Share;
    let interval = range.interval.as_str();
    sqlx::query_as!(
        Grouped,
        r#"WITH m AS (
             SELECT CASE WHEN ? THEN
                 (SELECT CASE t.type WHEN 'true' THEN 'true' WHEN 'false' THEN 'false'
                         ELSE CAST(t.atom AS TEXT) END
                  FROM analytics_people pp, json_each(pp.traits) t
                  WHERE substr(e.person, 1, 2) = 'p:' AND pp.id = substr(e.person, 3)
                    AND pp.workspace_id = e.workspace_id AND pp.project_id = e.project_id
                    AND t.key = ? AND t.type <> 'null')
               ELSE
                 (SELECT CASE x.type WHEN 'true' THEN 'true' WHEN 'false' THEN 'false'
                         ELSE CAST(x.atom AS TEXT) END
                  FROM json_each(COALESCE(e.props, '{}')) x WHERE x.key = ? AND x.type <> 'null')
               END AS value, e.person AS person,
               CASE ? WHEN 'hour' THEN ts - ts % 3600000 WHEN 'day' THEN ts - ts % 86400000
                 WHEN 'week' THEN ts - (ts - 345600000) % 604800000
                 ELSE unixepoch(ts / 1000, 'unixepoch', 'start of month') * 1000 END AS start
             FROM analytics_events e
             WHERE workspace_id = ? AND project_id = ? AND day >= ? AND day <= ? AND name = ?
               AND (NOT ? OR substr(person, 1, 2) <> 'v:')
               AND NOT EXISTS (SELECT 1 FROM json_each(?) f WHERE NOT (
                 CASE json_extract(f.value, '$.op')
                 WHEN 'is_not' THEN NOT EXISTS (SELECT 1 FROM json_each(COALESCE(e.props, '{}')) x
                   WHERE x.key = json_extract(f.value, '$.k')
                     AND (CASE WHEN x.type IN ('integer', 'real') AND json_extract(f.value, '$.n') IS NOT NULL
                         THEN x.atom = json_extract(f.value, '$.n')
                         ELSE (CASE x.type WHEN 'true' THEN 'true' WHEN 'false' THEN 'false'
                               ELSE CAST(x.atom AS TEXT) END) = json_extract(f.value, '$.v') END))
                 ELSE EXISTS (SELECT 1 FROM json_each(COALESCE(e.props, '{}')) x
                   WHERE x.key = json_extract(f.value, '$.k') AND CASE json_extract(f.value, '$.op')
                     WHEN 'is' THEN (CASE WHEN x.type IN ('integer', 'real') AND json_extract(f.value, '$.n') IS NOT NULL
                         THEN x.atom = json_extract(f.value, '$.n')
                         ELSE (CASE x.type WHEN 'true' THEN 'true' WHEN 'false' THEN 'false'
                               ELSE CAST(x.atom AS TEXT) END) = json_extract(f.value, '$.v') END)
                     WHEN 'gt' THEN x.type IN ('integer', 'real') AND x.atom > json_extract(f.value, '$.n')
                     WHEN 'lt' THEN x.type IN ('integer', 'real') AND x.atom < json_extract(f.value, '$.n')
                     ELSE x.type <> 'null' END)
                 END))
           ),
           top AS (
             SELECT value FROM m GROUP BY value
             ORDER BY CASE WHEN ? THEN COUNT(*) ELSE COUNT(DISTINCT person) END DESC, value IS NULL, value
             LIMIT ?
           ),
           t AS MATERIALIZED (SELECT value, person, start,
                        EXISTS (SELECT 1 FROM top WHERE top.value IS m.value) AS in_top FROM m)
           SELECT start AS "start?: i64", in_top AS "in_top!: bool",
                  CASE WHEN in_top THEN value END AS "value?: String",
                  COUNT(*) AS "count!: i64", COUNT(DISTINCT person) AS "users!: i64"
           FROM t GROUP BY 1, 2, 3
           UNION ALL
           SELECT NULL, in_top, CASE WHEN in_top THEN value END, COUNT(*), COUNT(DISTINCT person)
           FROM t GROUP BY 2, 3"#,
        by_trait,
        by.key,
        by.key,
        interval,
        ask.scope.workspace_id,
        ask.scope.project_id,
        ask.from,
        ask.to,
        ask.event,
        stored_ids_only,
        ask.filters,
        by_events,
        TOP_VALUES,
    )
    .fetch_all(&mut *db)
    .await
}

/// People matching the trait filters, and everyone known.
async fn people_count(db: &mut SqliteConnection, ask: &Ask<'_>) -> sqlx::Result<InsightResult> {
    let row = sqlx::query!(
        r#"SELECT COUNT(*) AS "known!: i64",
                  COALESCE(SUM(NOT EXISTS (SELECT 1 FROM json_each(?) f WHERE NOT (
                    CASE json_extract(f.value, '$.op')
                    WHEN 'is_not' THEN NOT EXISTS (SELECT 1 FROM json_each(p.traits) x
                      WHERE x.key = json_extract(f.value, '$.k')
                        AND (CASE WHEN x.type IN ('integer', 'real') AND json_extract(f.value, '$.n') IS NOT NULL
                         THEN x.atom = json_extract(f.value, '$.n')
                         ELSE (CASE x.type WHEN 'true' THEN 'true' WHEN 'false' THEN 'false'
                               ELSE CAST(x.atom AS TEXT) END) = json_extract(f.value, '$.v') END))
                    ELSE EXISTS (SELECT 1 FROM json_each(p.traits) x
                      WHERE x.key = json_extract(f.value, '$.k') AND CASE json_extract(f.value, '$.op')
                        WHEN 'is' THEN (CASE WHEN x.type IN ('integer', 'real') AND json_extract(f.value, '$.n') IS NOT NULL
                         THEN x.atom = json_extract(f.value, '$.n')
                         ELSE (CASE x.type WHEN 'true' THEN 'true' WHEN 'false' THEN 'false'
                               ELSE CAST(x.atom AS TEXT) END) = json_extract(f.value, '$.v') END)
                        WHEN 'gt' THEN x.type IN ('integer', 'real') AND x.atom > json_extract(f.value, '$.n')
                        WHEN 'lt' THEN x.type IN ('integer', 'real') AND x.atom < json_extract(f.value, '$.n')
                        ELSE x.type <> 'null' END)
                    END))), 0) AS "people!: i64"
           FROM analytics_people p
           WHERE workspace_id = ? AND project_id = ?"#,
        ask.filters,
        ask.scope.workspace_id,
        ask.scope.project_id,
    )
    .fetch_one(&mut *db)
    .await?;
    Ok(InsightResult::Count { people: row.people, known: row.known })
}

/// Matching people split by a trait.
async fn people_breakdown(
    db: &mut SqliteConnection,
    ask: &Ask<'_>,
    by: &BreakdownBy,
) -> sqlx::Result<InsightResult> {
    let found = sqlx::query!(
        r#"WITH m AS (
             SELECT (SELECT CASE t.type WHEN 'true' THEN 'true' WHEN 'false' THEN 'false'
                             ELSE CAST(t.atom AS TEXT) END
                      FROM json_each(p.traits) t WHERE t.key = ? AND t.type <> 'null') AS value
             FROM analytics_people p
             WHERE workspace_id = ? AND project_id = ?
               AND NOT EXISTS (SELECT 1 FROM json_each(?) f WHERE NOT (
                 CASE json_extract(f.value, '$.op')
                 WHEN 'is_not' THEN NOT EXISTS (SELECT 1 FROM json_each(p.traits) x
                   WHERE x.key = json_extract(f.value, '$.k')
                     AND (CASE WHEN x.type IN ('integer', 'real') AND json_extract(f.value, '$.n') IS NOT NULL
                         THEN x.atom = json_extract(f.value, '$.n')
                         ELSE (CASE x.type WHEN 'true' THEN 'true' WHEN 'false' THEN 'false'
                               ELSE CAST(x.atom AS TEXT) END) = json_extract(f.value, '$.v') END))
                 ELSE EXISTS (SELECT 1 FROM json_each(p.traits) x
                   WHERE x.key = json_extract(f.value, '$.k') AND CASE json_extract(f.value, '$.op')
                     WHEN 'is' THEN (CASE WHEN x.type IN ('integer', 'real') AND json_extract(f.value, '$.n') IS NOT NULL
                         THEN x.atom = json_extract(f.value, '$.n')
                         ELSE (CASE x.type WHEN 'true' THEN 'true' WHEN 'false' THEN 'false'
                               ELSE CAST(x.atom AS TEXT) END) = json_extract(f.value, '$.v') END)
                     WHEN 'gt' THEN x.type IN ('integer', 'real') AND x.atom > json_extract(f.value, '$.n')
                     WHEN 'lt' THEN x.type IN ('integer', 'real') AND x.atom < json_extract(f.value, '$.n')
                     ELSE x.type <> 'null' END)
                 END))
           ),
           top AS (SELECT value FROM m GROUP BY value ORDER BY COUNT(*) DESC, value IS NULL, value LIMIT ?),
           t AS (SELECT value, EXISTS (SELECT 1 FROM top WHERE top.value IS m.value) AS in_top FROM m)
           SELECT in_top AS "in_top!: bool", CASE WHEN in_top THEN value END AS "value?: String",
                  COUNT(*) AS "count!: i64"
           FROM t GROUP BY 1, 2"#,
        by.key,
        ask.scope.workspace_id,
        ask.scope.project_id,
        ask.filters,
        TOP_VALUES,
    )
    .fetch_all(&mut *db)
    .await?;
    let grouped: Vec<Grouped> = found
        .into_iter()
        .map(|row| Grouped {
            start: None,
            in_top: row.in_top,
            value: row.value,
            count: row.count,
            users: row.count,
        })
        .collect();
    let matched = grouped.iter().map(|group| group.count).sum();
    let known = known_people(&mut *db, ask.scope).await?;
    let (rows, other) = split_rows(grouped, |group| as_f64(group.count));
    Ok(InsightResult::Breakdown {
        measure: None,
        value: as_f64(matched),
        active: Some(known),
        rows,
        other,
        raw_since: None,
        interval: None,
        previous: None,
    })
}

async fn known_people(db: &mut SqliteConnection, scope: Scope) -> sqlx::Result<i64> {
    sqlx::query_scalar!(
        r#"SELECT COUNT(*) AS "n!: i64" FROM analytics_people WHERE workspace_id = ? AND project_id = ?"#,
        scope.workspace_id,
        scope.project_id,
    )
    .fetch_one(&mut *db)
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    fn day(text: &str) -> Day {
        text.parse().unwrap()
    }

    fn range(from: &str, to: &str, interval: Option<Interval>) -> Range {
        Range::new(day(from), day(to), day("2000-01-01"), interval)
    }

    fn days_of(range: Range) -> Vec<String> {
        range.starts().into_iter().map(|start| Day::of(start).to_string()).collect()
    }

    #[test]
    fn auto_picks_by_length() {
        let pick = |to: &str| range("2026-01-01", to, None).interval;
        assert_eq!(pick("2026-01-01"), Interval::Hour);
        assert_eq!(pick("2026-01-02"), Interval::Day);
        assert_eq!(pick("2026-01-31"), Interval::Day, "31 days");
        assert_eq!(pick("2026-02-01"), Interval::Week, "32 days");
        assert_eq!(pick("2026-06-29"), Interval::Week, "180 days");
        assert_eq!(pick("2026-06-30"), Interval::Month, "181 days");
        assert_eq!(
            range("2026-01-01", "2026-01-01", Some(Interval::Month)).interval,
            Interval::Month
        );
        assert_eq!(
            range("2026-01-01", "2026-01-07", Some(Interval::Hour)).interval,
            Interval::Hour
        );
        assert_eq!(
            range("2026-01-01", "2026-01-08", Some(Interval::Hour)).interval,
            Interval::Day,
            "hours over 8 days fall back to the pick"
        );
    }

    #[test]
    fn hours_cover_every_day() {
        let starts = range("2026-01-01", "2026-01-07", Some(Interval::Hour)).starts();
        assert_eq!(starts.len(), 7 * 24);
        assert_eq!(starts[25].0 - starts[24].0, HOUR_MS);
        assert_eq!(Day::of(starts[24]), day("2026-01-02"));
    }

    #[test]
    fn weeks_start_on_the_monday_before() {
        assert_eq!(
            days_of(range("2026-01-01", "2026-01-19", Some(Interval::Week))),
            ["2025-12-29", "2026-01-05", "2026-01-12", "2026-01-19"],
            "a Thursday to a Monday"
        );
    }

    #[test]
    fn months_follow_the_calendar() {
        assert_eq!(
            days_of(range("2025-11-15", "2026-03-01", Some(Interval::Month))),
            ["2025-11-01", "2025-12-01", "2026-01-01", "2026-02-01", "2026-03-01"],
        );
        assert_eq!(
            days_of(range("2024-01-31", "2024-03-31", Some(Interval::Month))),
            ["2024-01-01", "2024-02-01", "2024-03-01"],
            "a leap February"
        );
    }
}
