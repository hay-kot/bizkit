//! The SQL behind the job queue.

use std::time::Duration;

use anyhow::Context as _;
use sqlx::{SqliteConnection, SqlitePool};

use super::Lane;
use crate::db::WriteTx;
use crate::time::UnixMillis;

/// How long a claimed row stays locked.
pub(super) const LOCK: Duration = Duration::from_mins(5);

pub(super) struct NewJob<'a> {
    pub(super) kind: &'a str,
    pub(super) payload: &'a str,
    pub(super) max_attempts: u32,
    pub(super) run_at: UnixMillis,
}

/// What one lane's loops claim.
#[derive(Debug)]
pub(super) struct LaneClaim {
    pub(super) lane: Lane,
    /// JSON array of job kinds. The default lane claims every kind *not*
    /// listed here, so rows with unknown kinds still reach it and go dead.
    pub(super) kinds: String,
    pub(super) default: bool,
}

pub(super) struct Claimed {
    pub(super) id: i64,
    pub(super) kind: String,
    pub(super) payload: String,
    pub(super) attempts: i64,
    pub(super) max_attempts: i64,
    pub(super) request_id: Option<String>,
}

/// Queues a row and asks the commit to wake the worker loops.
pub(super) async fn insert(
    tx: &mut WriteTx,
    job: NewJob<'_>,
    now: UnixMillis,
) -> anyhow::Result<i64> {
    let NewJob { kind, payload, max_attempts, run_at } = job;
    let request_id = tx.request_id().map(ToOwned::to_owned);
    let max_attempts = i64::from(max_attempts);
    let id = sqlx::query_scalar!(
        "INSERT INTO jobs (kind, payload, status, attempts, max_attempts, run_at, request_id, created_at, updated_at)
         VALUES (?, ?, 'queued', 0, ?, ?, ?, ?, ?) RETURNING id",
        kind,
        payload,
        max_attempts,
        run_at,
        request_id,
        now,
        now,
    )
    .fetch_one(&mut **tx)
    .await
    .with_context(|| format!("inserting a {kind} job"))?;
    tx.request_wake();
    Ok(id)
}

/// Puts rows a stopped worker left running back in the queue.
pub(super) async fn requeue_stale(
    conn: &mut SqliteConnection,
    now: UnixMillis,
) -> anyhow::Result<u64> {
    let result = sqlx::query!(
        "UPDATE jobs SET status = 'queued', locked_until = NULL, updated_at = ?
         WHERE status = 'running' AND locked_until < ?",
        now,
        now,
    )
    .execute(conn)
    .await
    .context("requeuing stale jobs")?;
    Ok(result.rows_affected())
}

pub(super) async fn delete_done_before(
    conn: &mut SqliteConnection,
    cutoff: UnixMillis,
) -> anyhow::Result<u64> {
    let result = sqlx::query!("DELETE FROM jobs WHERE status = 'done' AND updated_at < ?", cutoff)
        .execute(conn)
        .await
        .context("deleting done jobs")?;
    Ok(result.rows_affected())
}

/// Whether `lane` has a due job, checked on the read pool so idle loops
/// don't take the write lock.
pub(super) async fn has_due(
    read: &SqlitePool,
    lane: &LaneClaim,
    now: UnixMillis,
) -> anyhow::Result<bool> {
    let found = if lane.default {
        sqlx::query_scalar!(
            "SELECT 1 AS \"found!: i64\" FROM jobs WHERE status = 'queued' AND run_at <= ?
             AND kind NOT IN (SELECT value FROM json_each(?)) LIMIT 1",
            now,
            lane.kinds,
        )
        .fetch_optional(read)
        .await
    } else {
        sqlx::query_scalar!(
            "SELECT 1 AS \"found!: i64\" FROM jobs WHERE status = 'queued' AND run_at <= ?
             AND kind IN (SELECT value FROM json_each(?)) LIMIT 1",
            now,
            lane.kinds,
        )
        .fetch_optional(read)
        .await
    };
    Ok(found.context("checking for due jobs")?.is_some())
}

/// Takes the oldest due job of `lane`, locking it until `now + LOCK`.
pub(super) async fn claim(
    conn: &mut SqliteConnection,
    lane: &LaneClaim,
    now: UnixMillis,
) -> anyhow::Result<Option<Claimed>> {
    let locked_until = now.plus(LOCK);
    let claimed = if lane.default {
        sqlx::query_as!(
            Claimed,
            "UPDATE jobs SET status = 'running', locked_until = ?, attempts = attempts + 1, updated_at = ?
             WHERE id = (SELECT id FROM jobs WHERE status = 'queued' AND run_at <= ?
                         AND kind NOT IN (SELECT value FROM json_each(?)) ORDER BY run_at, id LIMIT 1)
             RETURNING id, kind, payload, attempts, max_attempts, request_id",
            locked_until,
            now,
            now,
            lane.kinds,
        )
        .fetch_optional(conn)
        .await
    } else {
        sqlx::query_as!(
            Claimed,
            "UPDATE jobs SET status = 'running', locked_until = ?, attempts = attempts + 1, updated_at = ?
             WHERE id = (SELECT id FROM jobs WHERE status = 'queued' AND run_at <= ?
                         AND kind IN (SELECT value FROM json_each(?)) ORDER BY run_at, id LIMIT 1)
             RETURNING id, kind, payload, attempts, max_attempts, request_id",
            locked_until,
            now,
            now,
            lane.kinds,
        )
        .fetch_optional(conn)
        .await
    };
    claimed.context("claiming a job")
}

pub(super) async fn mark_done(
    conn: &mut SqliteConnection,
    id: i64,
    now: UnixMillis,
) -> anyhow::Result<()> {
    sqlx::query!(
        "UPDATE jobs SET status = 'done', locked_until = NULL, last_error = NULL, updated_at = ? WHERE id = ?",
        now,
        id,
    )
    .execute(conn)
    .await
    .context("marking a job done")?;
    Ok(())
}

pub(super) async fn mark_dead(
    conn: &mut SqliteConnection,
    id: i64,
    error: &str,
    now: UnixMillis,
) -> anyhow::Result<()> {
    sqlx::query!(
        "UPDATE jobs SET status = 'dead', locked_until = NULL, last_error = ?, updated_at = ? WHERE id = ?",
        error,
        now,
        id,
    )
    .execute(conn)
    .await
    .context("marking a job dead")?;
    Ok(())
}

pub(super) async fn requeue_failed(
    conn: &mut SqliteConnection,
    id: i64,
    error: &str,
    run_at: UnixMillis,
    now: UnixMillis,
) -> anyhow::Result<()> {
    sqlx::query!(
        "UPDATE jobs SET status = 'queued', locked_until = NULL, last_error = ?, run_at = ?, updated_at = ?
         WHERE id = ?",
        error,
        run_at,
        now,
        id,
    )
    .execute(conn)
    .await
    .context("requeuing a job")?;
    Ok(())
}

/// Gives a claimed job back without counting the attempt, for a job that a
/// shutdown interrupted.
pub(super) async fn release(
    conn: &mut SqliteConnection,
    id: i64,
    now: UnixMillis,
) -> anyhow::Result<()> {
    sqlx::query!(
        "UPDATE jobs SET status = 'queued', locked_until = NULL, attempts = attempts - 1, updated_at = ?
         WHERE id = ?",
        now,
        id,
    )
    .execute(conn)
    .await
    .context("releasing a job")?;
    Ok(())
}
