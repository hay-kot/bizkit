//! Periodic handlers: maintenance that runs every so often across all
//! workspaces. Each handler has a `periodic_runs` row that a process claims
//! like a job, so two processes never run one handler at once.

use std::fmt;
use std::panic::AssertUnwindSafe;
use std::sync::Arc;
use std::time::Duration;

use anyhow::{Context as _, bail};
use futures::FutureExt as _;
use futures::future::BoxFuture;
use sqlx::{SqliteConnection, SqlitePool};
use tokio_util::sync::CancellationToken;

use super::store::LOCK;
use super::worker::{Worker, panic_message};
use super::{Handlers, MAX_TIMEOUT, PeriodicCtx, PeriodicHandler};
use crate::time::UnixMillis;

/// A handler and how often it runs.
#[derive(Debug, Clone)]
pub(crate) struct PeriodicEntry {
    pub(crate) every: Duration,
    handler: Arc<dyn ErasedPeriodic>,
}

trait ErasedPeriodic: Send + Sync + fmt::Debug {
    fn run(&self, cx: PeriodicCtx) -> BoxFuture<'static, anyhow::Result<()>>;
}

struct Adapter<H>(Arc<H>);

impl<H> fmt::Debug for Adapter<H> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("PeriodicAdapter")
    }
}

impl<H: PeriodicHandler> ErasedPeriodic for Adapter<H> {
    fn run(&self, cx: PeriodicCtx) -> BoxFuture<'static, anyhow::Result<()>> {
        let handler = Arc::clone(&self.0);
        Box::pin(async move { handler.run(cx).await })
    }
}

impl Handlers {
    pub(crate) fn add_periodic(
        &mut self,
        name: &'static str,
        every: Duration,
        handler: impl PeriodicHandler,
    ) -> anyhow::Result<()> {
        let shaped = name.starts_with(|c: char| c.is_ascii_lowercase())
            && name
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || "._-".contains(c));
        if !shaped {
            bail!(
                "periodic handler name {name:?} must be lowercase letters, digits, . _ and -, starting with a letter"
            );
        }
        if every.is_zero() {
            bail!("periodic handler {name} has a zero interval");
        }
        if self.periodic.contains_key(name) {
            bail!("periodic handler {name} is already registered");
        }
        self.periodic
            .insert(name, PeriodicEntry { every, handler: Arc::new(Adapter(Arc::new(handler))) });
        Ok(())
    }
}

impl Worker {
    /// Adds a `periodic_runs` row for each registered handler that has none,
    /// and deletes the rows of handlers this binary no longer registers. A
    /// row that exists keeps its `next_at`, so a restart does not make
    /// handlers run early or late.
    ///
    /// The delete assumes one binary version runs against the database at a
    /// time, as with the single container bizkit ships in.
    pub(crate) async fn register_periodic(&self) -> anyhow::Result<()> {
        let now = self.now();
        let registered = &self.inner.handlers.periodic;
        let mut tx = self.inner.platform.db().write().await?;
        for name in registered.keys() {
            insert_if_missing(&mut tx, name, now).await?;
        }
        for name in stored_names(&mut tx).await? {
            if !registered.contains_key(name.as_str()) {
                delete_row(&mut tx, &name).await?;
                tracing::info!(periodic = name, "removed the row of a handler that is gone");
            }
        }
        tx.commit().await
    }

    /// Runs each periodic handler that is due, once, and returns how many ran.
    /// A failure is logged and the handler waits a full interval.
    pub(super) async fn run_periodic_due(
        &self,
        shutdown: Option<&CancellationToken>,
    ) -> anyhow::Result<u32> {
        if self.inner.handlers.periodic.is_empty() {
            return Ok(0);
        }
        let due = due_names(self.inner.platform.db().read(), self.now()).await?;
        let mut ran = 0;
        for name in due {
            let Some((name, entry)) = self.inner.handlers.periodic.get_key_value(name.as_str())
            else {
                continue;
            };
            if shutdown.is_some_and(CancellationToken::is_cancelled) {
                break;
            }
            let mut tx = self.inner.platform.db().write().await?;
            let claimed = claim(&mut tx, name, self.now()).await?;
            tx.commit().await?;
            if claimed {
                self.run_periodic(name, entry, shutdown).await?;
                ran += 1;
            }
        }
        Ok(ran)
    }

    async fn run_periodic(
        &self,
        name: &'static str,
        entry: &PeriodicEntry,
        shutdown: Option<&CancellationToken>,
    ) -> anyhow::Result<()> {
        let cx = PeriodicCtx { platform: self.inner.platform.clone(), name };
        let run = AssertUnwindSafe(entry.handler.run(cx)).catch_unwind();
        let run = tokio::time::timeout(MAX_TIMEOUT, run);
        let interrupted = async {
            match shutdown {
                Some(token) => {
                    token.cancelled().await;
                    tokio::time::sleep(self.inner.grace).await;
                }
                None => std::future::pending().await,
            }
        };
        let result = tokio::select! {
            ran = run => match ran {
                Ok(Ok(result)) => result,
                Ok(Err(panic)) => {
                    Err(anyhow::anyhow!("handler panicked: {}", panic_message(&*panic)))
                }
                Err(_) => Err(anyhow::anyhow!("timed out after {MAX_TIMEOUT:?}")),
            },
            () = interrupted => {
                let mut tx = self.inner.platform.db().write().await?;
                unlock(&mut tx, name).await?;
                tx.commit().await?;
                tracing::warn!(periodic = name, "shutdown interrupted a periodic handler; it will run again");
                return Ok(());
            }
        };
        if let Err(err) = result {
            tracing::warn!(periodic = name, error = format!("{err:#}"), "periodic handler failed");
        }
        let mut tx = self.inner.platform.db().write().await?;
        schedule_next(&mut tx, name, self.now().plus(entry.every)).await?;
        tx.commit().await
    }
}

async fn stored_names(conn: &mut SqliteConnection) -> anyhow::Result<Vec<String>> {
    sqlx::query_scalar!("SELECT name FROM periodic_runs ORDER BY name")
        .fetch_all(conn)
        .await
        .context("listing periodic handler rows")
}

async fn delete_row(conn: &mut SqliteConnection, name: &str) -> anyhow::Result<()> {
    sqlx::query!("DELETE FROM periodic_runs WHERE name = ?", name)
        .execute(conn)
        .await
        .with_context(|| format!("deleting the row of periodic handler {name}"))?;
    Ok(())
}

async fn insert_if_missing(
    conn: &mut SqliteConnection,
    name: &str,
    now: UnixMillis,
) -> anyhow::Result<()> {
    sqlx::query!(
        "INSERT INTO periodic_runs (name, next_at, locked_until) VALUES (?, ?, NULL)
         ON CONFLICT (name) DO NOTHING",
        name,
        now,
    )
    .execute(conn)
    .await
    .with_context(|| format!("registering periodic handler {name}"))?;
    Ok(())
}

/// Names of the handlers whose time has come and that no process runs, read
/// on the read pool so idle loops don't take the write lock.
async fn due_names(read: &SqlitePool, now: UnixMillis) -> anyhow::Result<Vec<String>> {
    sqlx::query_scalar!(
        "SELECT name FROM periodic_runs
         WHERE next_at <= ? AND (locked_until IS NULL OR locked_until < ?) ORDER BY next_at, name",
        now,
        now,
    )
    .fetch_all(read)
    .await
    .context("listing due periodic handlers")
}

/// Locks the row of `name` if it is due and nobody holds it. False when it
/// is not due or another process holds it.
pub(super) async fn claim(
    conn: &mut SqliteConnection,
    name: &str,
    now: UnixMillis,
) -> anyhow::Result<bool> {
    let locked_until = now.plus(LOCK);
    let claimed = sqlx::query_scalar!(
        r#"UPDATE periodic_runs SET locked_until = ?
           WHERE name = ? AND next_at <= ? AND (locked_until IS NULL OR locked_until < ?)
           RETURNING name AS "name!""#,
        locked_until,
        name,
        now,
        now,
    )
    .fetch_optional(conn)
    .await
    .with_context(|| format!("claiming periodic handler {name}"))?;
    Ok(claimed.is_some())
}

async fn schedule_next(
    conn: &mut SqliteConnection,
    name: &str,
    next_at: UnixMillis,
) -> anyhow::Result<()> {
    sqlx::query!(
        "UPDATE periodic_runs SET next_at = ?, locked_until = NULL WHERE name = ?",
        next_at,
        name,
    )
    .execute(conn)
    .await
    .with_context(|| format!("scheduling periodic handler {name}"))?;
    Ok(())
}

async fn unlock(conn: &mut SqliteConnection, name: &str) -> anyhow::Result<()> {
    sqlx::query!("UPDATE periodic_runs SET locked_until = NULL WHERE name = ?", name)
        .execute(conn)
        .await
        .with_context(|| format!("releasing periodic handler {name}"))?;
    Ok(())
}
