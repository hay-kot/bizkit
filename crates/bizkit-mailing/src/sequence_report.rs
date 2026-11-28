//! `mailing.sequences.report`: a sequence's runs, sends and step reach over
//! a range of UTC days, read from the enrollments and the send log.

use std::collections::HashMap;

use bizkit_core::ids::WorkspaceId;
use bizkit_core::ops::{Method, OpCtx, Operation};
use bizkit_core::time::Day;
use bizkit_core::validate::{FieldErrors, Validate};
use bizkit_core::{ApiError, ModuleContext};
use serde::Deserialize;
use utoipa::ToSchema;

use crate::api::{SequenceId, SequencePoint, SequenceReport, SequenceTotals, StepReach};
use crate::ops::{READ, TAGS, count};
use crate::store::{self, ReportTotals};

/// The longest report range, in days.
const MAX_RANGE_DAYS: i64 = 400;

pub(crate) fn register(cx: &mut ModuleContext<'_>) -> anyhow::Result<()> {
    cx.op(SequencesReport)
}

/// Which days to report.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct ReportQuery {
    /// The workspace.
    workspace_id: WorkspaceId,
    /// The sequence.
    sequence_id: SequenceId,
    /// The first day, UTC.
    from: Day,
    /// The last day, UTC, inclusive. The range spans at most 400 days.
    to: Day,
    /// Also count the same number of days before `from`.
    #[serde(default)]
    compare: bool,
}

impl Validate for ReportQuery {
    fn validate(&self) -> Result<(), FieldErrors> {
        let mut errors = FieldErrors::default();
        if self.to < self.from {
            errors.add("to", "must be on or after from");
        } else if self.from.days_until(self.to) >= MAX_RANGE_DAYS {
            errors.add("to", format!("must be within {MAX_RANGE_DAYS} days of from"));
        }
        errors.into_result()
    }
}

struct SequencesReport;
impl Operation for SequencesReport {
    type Input = ReportQuery;
    type Output = SequenceReport;
    const ID: &'static str = "mailing.sequences.report";
    const METHOD: Method = Method::Get;
    const PATH: &'static str = "/workspaces/{workspace_id}/mailing/sequences/{sequence_id}/report";
    const ACCESS: bizkit_core::ops::Access = READ;
    const SUMMARY: &'static str = "Count a sequence's runs, step mails, opens, clicks, conversions, failures, bounces and step reach per UTC day";
    const TAGS: &'static [&'static str] = TAGS;

    async fn call(&self, cx: OpCtx, input: ReportQuery) -> Result<SequenceReport, ApiError> {
        let platform = cx.platform();
        let db = platform.db().read();
        let (workspace_id, sequence_id) = (input.workspace_id, input.sequence_id);
        store::find_sequence(db, workspace_id, sequence_id).await?.ok_or(ApiError::NotFound)?;

        let (from, to) = (input.from.start(), input.to.next().start());
        let totals = store::report_totals(db, workspace_id, sequence_id, from, to).await?;
        let previous = if input.compare {
            let days = input.from.days_until(input.to) + 1;
            let prev_from = input.from.plus_days(-days).start();
            Some(store::report_totals(db, workspace_id, sequence_id, prev_from, from).await?)
        } else {
            None
        };
        let days = store::report_days(db, workspace_id, sequence_id, from, to).await?;
        let reach = store::report_reach(db, workspace_id, sequence_id, from, to).await?;
        let waiting: HashMap<_, _> = store::report_waiting(db, workspace_id, sequence_id)
            .await?
            .into_iter()
            .map(|row| (row.step_id, row.waiting))
            .collect();
        let counts = store::enrollment_counts(db, workspace_id, sequence_id).await?;
        let events_reported = platform.mail().reports_events(platform, workspace_id).await;

        Ok(SequenceReport {
            totals: totals_to_api(totals),
            previous: previous.map(totals_to_api),
            series: series(input.from, input.to, &days),
            steps: reach
                .into_iter()
                .map(|row| StepReach {
                    waiting: count(waiting.get(&row.step_id).copied().unwrap_or(0)),
                    step_id: row.step_id,
                    position: u32::try_from(row.position).unwrap_or(0),
                    subject: row.subject,
                    reached: count(row.reached),
                    sent: count(row.sent),
                    opened: count(row.opened),
                    clicked: count(row.clicked),
                    converted: count(row.converted),
                })
                .collect(),
            active: count(counts.active),
            events_reported,
        })
    }
}

fn totals_to_api(row: ReportTotals) -> SequenceTotals {
    SequenceTotals {
        started: count(row.started),
        sent: count(row.sent),
        failed: count(row.failed),
        skipped: count(row.skipped),
        bounced: count(row.bounced),
        complained: count(row.complained),
        tracked: count(row.tracked),
        opened: count(row.opened),
        clicked: count(row.clicked),
        converted: count(row.converted),
    }
}

/// One point per day from `from` to `to`, zero where `days` has no row.
fn series(from: Day, to: Day, days: &[store::ReportDay]) -> Vec<SequencePoint> {
    let by_bucket: HashMap<i64, &store::ReportDay> =
        days.iter().map(|day| (day.bucket, day)).collect();
    (0..=from.days_until(to))
        .map(|bucket| {
            let row = by_bucket.get(&bucket);
            SequencePoint {
                day: from.plus_days(bucket),
                started: row.map_or(0, |row| count(row.started)),
                sent: row.map_or(0, |row| count(row.sent)),
                failed: row.map_or(0, |row| count(row.failed)),
                opened: row.map_or(0, |row| count(row.opened)),
                clicked: row.map_or(0, |row| count(row.clicked)),
                converted: row.map_or(0, |row| count(row.converted)),
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use bizkit_core::time::UnixMillis;

    use super::*;

    fn day(text: &str) -> Day {
        text.parse().unwrap()
    }

    #[test]
    fn series_fills_every_day_of_the_range() {
        let rows = [store::ReportDay {
            bucket: 1,
            started: 2,
            sent: 3,
            failed: 1,
            opened: 2,
            clicked: 1,
            converted: 1,
        }];
        let points = series(day("2026-11-01"), day("2026-11-03"), &rows);
        let days: Vec<String> = points.iter().map(|point| point.day.to_string()).collect();
        assert_eq!(days, ["2026-11-01", "2026-11-02", "2026-11-03"]);
        assert_eq!((points[0].started, points[0].sent), (0, 0), "an empty day is zero");
        assert_eq!((points[1].started, points[1].sent, points[1].failed), (2, 3, 1));
    }

    #[test]
    fn a_range_is_checked() {
        let query = |from: &str, to: &str| ReportQuery {
            workspace_id: WorkspaceId::new(),
            sequence_id: SequenceId::new(),
            from: day(from),
            to: day(to),
            compare: false,
        };
        assert!(query("2026-11-01", "2026-11-01").validate().is_ok(), "one day");
        assert!(query("2026-11-02", "2026-11-01").validate().is_err(), "reversed");
        assert!(query("2025-01-01", "2026-11-01").validate().is_err(), "too long");
    }

    #[test]
    fn day_bounds_are_utc_midnights() {
        let from = day("2026-11-01");
        assert_eq!(from.next().start(), UnixMillis(from.start().0 + 86_400_000));
    }
}
