//! The lifecycle measure: people with a stored ID per bucket as new,
//! returning, resurrected or dormant.
//!
//! A state compares a person's buckets, so the query reads every raw event
//! since the oldest raw day, whatever the range: "new" means no activity
//! since then. The read stops at that day even when older rows are still
//! there, so a result doesn't change with when the prune last ran. A bucket
//! whose previous bucket starts before it can't tell returning from
//! resurrected, so it is left out. The first and last buckets count their
//! whole calendar periods, unlike other measures: a clipped first week
//! would read people active on its Monday as absent, and a clipped last
//! week would read people back on its Friday as dormant. `value` counts the
//! same span, so the headline and the points agree.

use bizkit_core::time::UnixMillis;
use sqlx::SqliteConnection;

use super::query::{InsightResult, LifecyclePoint};
use super::run::{Ask, Range, as_f64};
use crate::api::{Day, Interval};

const HOUR_MS: i64 = 3_600_000;
const DAY_MS: i64 = 86_400_000;

/// A state's people in one bucket, or (`start` none) the people active in
/// the classified buckets.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct LifecycleRow {
    pub(super) start: Option<i64>,
    pub(super) state: Option<String>,
    pub(super) people: i64,
}

/// The bucket start `step` buckets after `start` (before, when negative).
fn shift(interval: Interval, start: UnixMillis, step: i64) -> UnixMillis {
    let fixed = |width: i64| UnixMillis(start.0 + step * width);
    match interval {
        Interval::Hour => fixed(HOUR_MS),
        Interval::Day => fixed(DAY_MS),
        Interval::Week => fixed(7 * DAY_MS),
        Interval::Month => {
            let day = Day::of(start).month_start();
            let moved = if step < 0 {
                (0..-step).fold(day, |day, _| day.plus_days(-1).month_start())
            } else {
                (0..step).fold(day, |day, _| day.plus_days(31).month_start())
            };
            moved.start()
        }
    }
}

/// The buckets the raw events can classify: those whose previous bucket
/// starts on or after the oldest raw day.
fn classifiable(range: Range) -> (Vec<UnixMillis>, bool) {
    let starts = range.starts();
    let oldest = range.oldest_raw.start();
    let kept: Vec<UnixMillis> = starts
        .iter()
        .copied()
        .filter(|&start| shift(range.interval, start, -1) >= oldest)
        .collect();
    let dropped = kept.len() < starts.len();
    (kept, dropped)
}

/// Zero-filled points for `starts` from the rows. Dormant past the last
/// start drops out; a bucket that hasn't ended at `now` has no dormant yet,
/// because its people may still come back.
pub(super) fn lifecycle_points(
    interval: Interval,
    starts: &[UnixMillis],
    rows: &[LifecycleRow],
    now: UnixMillis,
) -> Vec<LifecyclePoint> {
    let count = |start: UnixMillis, state: &str| {
        rows.iter()
            .find(|row| row.start == Some(start.0) && row.state.as_deref() == Some(state))
            .map_or(0, |row| row.people)
    };
    starts
        .iter()
        .map(|&start| {
            let ended = shift(interval, start, 1) <= now;
            LifecyclePoint {
                start,
                new: count(start, "new"),
                returning: count(start, "returning"),
                resurrected: count(start, "resurrected"),
                dormant: ended.then(|| count(start, "dormant")),
            }
        })
        .collect()
}

/// People with a stored ID per bucket by lifecycle state.
pub(super) async fn lifecycle(
    db: &mut SqliteConnection,
    ask: &Ask<'_>,
    event: Option<&str>,
    range: Range,
    now: UnixMillis,
) -> sqlx::Result<InsightResult> {
    let (starts, dropped) = classifiable(range);
    let first = starts.first().map_or(i64::MAX, |start| start.0);
    let last_day = starts.last().map_or_else(
        || ask.to.clone(),
        |&last| Day::of(UnixMillis(shift(range.interval, last, 1).0 - 1)).to_string(),
    );
    let span = Span { first, last_day: &last_day };
    let rows = lifecycle_rows(db, ask, event, range, span).await?;
    let value = rows.iter().find(|row| row.start.is_none()).map_or(0, |row| row.people);
    Ok(InsightResult::Lifecycle {
        interval: range.interval,
        value: as_f64(value),
        points: lifecycle_points(range.interval, &starts, &rows, now),
        raw_since: (dropped || range.raw_since().is_some()).then_some(range.oldest_raw),
        history_since: range.oldest_raw,
        previous: None,
    })
}

/// The classified buckets: the first one's start and the last one's last
/// day.
#[derive(Debug, Clone, Copy)]
struct Span<'a> {
    first: i64,
    last_day: &'a str,
}

/// One row per state and bucket from `span.first` on, then the people
/// active in the span. `b` is materialized because both
/// halves of the union read it.
async fn lifecycle_rows(
    db: &mut SqliteConnection,
    ask: &Ask<'_>,
    event: Option<&str>,
    range: Range,
    span: Span<'_>,
) -> sqlx::Result<Vec<LifecycleRow>> {
    let interval = range.interval.as_str();
    let oldest = range.oldest_raw.to_string();
    sqlx::query_as!(
        LifecycleRow,
        r#"WITH b AS MATERIALIZED (
             SELECT CASE ? WHEN 'hour' THEN ts - ts % 3600000 WHEN 'day' THEN ts - ts % 86400000
                  WHEN 'week' THEN ts - (ts - 345600000) % 604800000
                  ELSE unixepoch(ts / 1000, 'unixepoch', 'start of month') * 1000 END AS start,
                  person
           FROM analytics_events e
           WHERE workspace_id = ? AND project_id = ? AND day >= ? AND day <= ?
             AND (? IS NULL OR name = ?)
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
           GROUP BY 1, 2),
           w AS (
             SELECT start, person, LAG(start) OVER p AS before, LEAD(start) OVER p AS after,
                    MIN(start) OVER (PARTITION BY person) AS first_start,
                    CASE ? WHEN 'hour' THEN start - 3600000 WHEN 'day' THEN start - 86400000
                      WHEN 'week' THEN start - 604800000
                      ELSE unixepoch(start / 1000, 'unixepoch', '-1 month') * 1000 END AS prev,
                    CASE ? WHEN 'hour' THEN start + 3600000 WHEN 'day' THEN start + 86400000
                      WHEN 'week' THEN start + 604800000
                      ELSE unixepoch(start / 1000, 'unixepoch', '+1 month') * 1000 END AS next
             FROM b WINDOW p AS (PARTITION BY person ORDER BY start)),
           s AS (
             SELECT start, CASE WHEN start = first_start THEN 'new'
                                WHEN before = prev THEN 'returning' ELSE 'resurrected' END AS state
             FROM w
             UNION ALL
             SELECT next, 'dormant' FROM w WHERE after IS NULL OR after <> next)
           SELECT start AS "start?: i64", state AS "state?: String", COUNT(*) AS "people!: i64"
           FROM s WHERE start >= ? GROUP BY 1, 2
           UNION ALL
           SELECT NULL, NULL, COUNT(DISTINCT person) FROM b WHERE start >= ?"#,
        interval,
        ask.scope.workspace_id,
        ask.scope.project_id,
        oldest,
        span.last_day,
        event,
        event,
        ask.filters,
        interval,
        interval,
        span.first,
        span.first,
    )
    .fetch_all(&mut *db)
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    fn day(text: &str) -> Day {
        text.parse().unwrap()
    }

    fn at(text: &str) -> UnixMillis {
        day(text).start()
    }

    fn row(start: &str, state: &str, people: i64) -> LifecycleRow {
        LifecycleRow { start: Some(at(start).0), state: Some(state.to_owned()), people }
    }

    #[test]
    fn months_step_by_the_calendar() {
        assert_eq!(shift(Interval::Month, at("2026-01-01"), -1), at("2025-12-01"));
        assert_eq!(shift(Interval::Month, at("2025-12-01"), 1), at("2026-01-01"));
        assert_eq!(shift(Interval::Month, at("2024-03-01"), -1), at("2024-02-01"));
        assert_eq!(shift(Interval::Week, at("2026-01-05"), -1), at("2025-12-29"));
    }

    #[test]
    fn buckets_need_their_previous_bucket_in_raw_history() {
        // 90 days of history before 2026-01-22: the oldest raw day is 2025-10-24.
        let range = Range::new(day("2025-10-25"), day("2026-01-22"), day("2025-10-24"), None);
        assert_eq!(range.interval, Interval::Week);
        let (kept, dropped) = classifiable(range);
        assert!(dropped);
        assert_eq!(
            Day::of(kept[0]),
            day("2025-11-03"),
            "the weeks of Oct 20 and 27 need Oct 13 and 20"
        );
        let inside = Range::new(day("2026-01-01"), day("2026-01-22"), day("2025-10-24"), None);
        assert!(!classifiable(inside).1);
    }

    #[test]
    fn points_zero_fill_and_leave_unended_buckets_without_dormant() {
        let starts = [at("2025-12-29"), at("2026-01-05"), at("2026-01-12"), at("2026-01-19")];
        let rows = [
            row("2025-12-29", "new", 2),
            row("2026-01-05", "returning", 1),
            row("2026-01-05", "dormant", 1),
            row("2026-01-12", "dormant", 4),
            row("2026-01-26", "dormant", 9),
            LifecycleRow { start: None, state: None, people: 3 },
        ];
        let points = lifecycle_points(Interval::Week, &starts, &rows, at("2026-01-14"));
        assert_eq!(
            points,
            [
                LifecyclePoint {
                    start: starts[0],
                    new: 2,
                    returning: 0,
                    resurrected: 0,
                    dormant: Some(0)
                },
                LifecyclePoint {
                    start: starts[1],
                    new: 0,
                    returning: 1,
                    resurrected: 0,
                    dormant: Some(1)
                },
                LifecyclePoint {
                    start: starts[2],
                    new: 0,
                    returning: 0,
                    resurrected: 0,
                    dormant: None
                },
                LifecyclePoint {
                    start: starts[3],
                    new: 0,
                    returning: 0,
                    resurrected: 0,
                    dormant: None
                },
            ]
        );
    }
}
