//! Sample data for development and end-to-end tests, behind `test-hooks`.
//! Rows are written straight to the database, so a test needs no sign-in to
//! have a workspace to work in.

use std::time::Duration;

use anyhow::{Context as _, bail};
use serde::Serialize;
use sqlx::SqliteConnection;

use crate::auth::NewToken;
use crate::auth::fake_issuer::subject_for;
use crate::config::Config;
use crate::db::Db;
use crate::ids::{InviteId, ProjectId, TokenId, UserId, WorkspaceId};
use crate::ops::TokenLevel;
use crate::tenancy::new_invite_token;
use crate::time::UnixMillis;

mod plan;

pub use self::plan::{DemoManifest, ScriptRequest, Seed};
use crate::module::Module;

/// The domain seeded users get when the config names no allowed domain.
const DEFAULT_DOMAIN: &str = "bizkit.test";

/// What `team` created, for the caller to print.
#[derive(Debug, Clone, Serialize)]
pub struct TeamManifest {
    /// The namespace.
    pub ns: String,
    /// The workspace.
    pub workspace: Named<WorkspaceId>,
    /// An admin of the workspace.
    pub admin: Person,
    /// A plain member.
    pub member: Person,
    /// The workspace's project.
    pub project: Named<ProjectId>,
    /// A read token.
    pub read_token: Token,
    /// A write token.
    pub write_token: Token,
    /// An invite that has not been used.
    pub invite: Invite,
}

/// An entity with an ID, a slug and a name.
#[derive(Debug, Clone, Serialize)]
pub struct Named<Id> {
    /// The ID.
    pub id: Id,
    /// The slug.
    pub slug: String,
    /// The display name.
    pub name: String,
}

/// A seeded user. Sign in as them through the fake issuer.
#[derive(Debug, Clone, Serialize)]
pub struct Person {
    /// The user.
    pub id: UserId,
    /// Their email address.
    pub email: String,
}

/// A seeded API token.
#[derive(Debug, Clone, Serialize)]
pub struct Token {
    /// The token.
    pub id: TokenId,
    /// The secret to send as a bearer token.
    pub secret: String,
}

/// A seeded invite.
#[derive(Debug, Clone, Serialize)]
pub struct Invite {
    /// The invite.
    pub id: InviteId,
    /// The link, as `invites.create` would show it.
    pub url: String,
}

fn valid_namespace(ns: &str) -> bool {
    (1..=31).contains(&ns.len())
        && ns.bytes().next().is_some_and(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
        && ns.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

/// Seeds the `team` persona under namespace `ns`.
///
/// It creates a workspace, an admin and a member, a project, a read and a
/// write token, and an open invite. Emails are `<role>-<ns>@<domain>` with
/// the first allowed Google domain, else `bizkit.test`. Users carry the `sub`
/// the fake issuer gives their email, so signing in as them reaches these
/// rows.
///
/// # Errors
///
/// When `ns` isn't lowercase letters, digits and dashes (at most 31), or the
/// namespace was seeded before.
pub async fn team(
    db: &Db,
    config: &Config,
    now: UnixMillis,
    ns: &str,
) -> anyhow::Result<TeamManifest> {
    if !valid_namespace(ns) {
        bail!("the namespace must be 1 to 31 characters of a-z, 0-9 and -");
    }
    let domain = config
        .auth
        .google
        .as_ref()
        .and_then(|google| google.domains().into_iter().next())
        .unwrap_or_else(|| DEFAULT_DOMAIN.to_owned());
    let base = base_url(config);
    let invite_token = new_invite_token();
    let read = (TokenId::new(), NewToken::generate());
    let write = (TokenId::new(), NewToken::generate());
    let manifest = TeamManifest {
        ns: ns.to_owned(),
        workspace: Named {
            id: WorkspaceId::new(),
            slug: format!("team-{ns}"),
            name: format!("Team {ns}"),
        },
        admin: person("admin", ns, &domain),
        member: person("member", ns, &domain),
        project: Named { id: ProjectId::new(), slug: "site".to_owned(), name: "Site".to_owned() },
        read_token: Token { id: read.0, secret: read.1.secret.clone() },
        write_token: Token { id: write.0, secret: write.1.secret.clone() },
        invite: Invite {
            id: InviteId::new(),
            url: format!("{base}/invite/{}", invite_token.secret),
        },
    };

    let mut tx = db.write().await?;
    insert_people(&mut tx, &manifest, &domain, now).await?;
    insert_tenancy(&mut tx, &manifest, now).await?;
    let tokens = [(&read, TokenLevel::Read), (&write, TokenLevel::Write)];
    for ((id, secret), level) in tokens {
        insert_token(&mut tx, &manifest, (*id, secret), level, now).await?;
    }
    insert_invite(&mut tx, &manifest, &invite_token.hash, now).await?;
    tx.commit().await?;
    Ok(manifest)
}

fn base_url(config: &Config) -> String {
    config.public_url.as_ref().map_or_else(
        || format!("http://{}", config.listen),
        |url| url.as_str().trim_end_matches('/').to_owned(),
    )
}

/// Seeds the `demo` persona: the `team` rows, then whatever each module's
/// `seed` adds, in the order of `modules`.
///
/// Modules that request scripts must come before the scripts module.
///
/// # Errors
///
/// When the `team` seed fails, or any module's seed does.
pub async fn demo(
    db: &Db,
    config: &Config,
    now: UnixMillis,
    ns: &str,
    modules: &[Box<dyn Module>],
) -> anyhow::Result<DemoManifest> {
    let team = team(db, config, now, ns).await?;
    let mut seed = Seed::new(team, base_url(config), now);
    for module in modules {
        module
            .seed(db, &mut seed)
            .await
            .with_context(|| format!("seeding the {} module", module.name()))?;
    }
    Ok(seed.finish())
}

fn person(role: &str, ns: &str, domain: &str) -> Person {
    Person { id: UserId::new(), email: format!("{role}-{ns}@{domain}") }
}

async fn insert_people(
    conn: &mut SqliteConnection,
    manifest: &TeamManifest,
    domain: &str,
    now: UnixMillis,
) -> anyhow::Result<()> {
    for who in [&manifest.admin, &manifest.member] {
        sqlx::query(
            "INSERT INTO users (id, google_sub, email, name, hd, created_at, last_sign_in_at)
             VALUES (?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(who.id)
        .bind(subject_for(&who.email))
        .bind(&who.email)
        .bind(who.email.split('@').next().unwrap_or_default())
        .bind(domain)
        .bind(now)
        .bind(now)
        .execute(&mut *conn)
        .await
        .with_context(|| format!("seeding {}; was the namespace seeded before?", who.email))?;
    }
    Ok(())
}

async fn insert_tenancy(
    conn: &mut SqliteConnection,
    manifest: &TeamManifest,
    now: UnixMillis,
) -> anyhow::Result<()> {
    let workspace = &manifest.workspace;
    sqlx::query("INSERT INTO workspaces (id, slug, name, created_at) VALUES (?, ?, ?, ?)")
        .bind(workspace.id)
        .bind(&workspace.slug)
        .bind(&workspace.name)
        .bind(now)
        .execute(&mut *conn)
        .await
        .context("seeding the workspace")?;
    for (who, role) in [(&manifest.admin, "admin"), (&manifest.member, "member")] {
        sqlx::query(
            "INSERT INTO memberships (workspace_id, user_id, role, created_at) VALUES (?, ?, ?, ?)",
        )
        .bind(workspace.id)
        .bind(who.id)
        .bind(role)
        .bind(now)
        .execute(&mut *conn)
        .await
        .context("seeding a membership")?;
    }
    let project = &manifest.project;
    sqlx::query(
        "INSERT INTO projects (id, workspace_id, slug, name, created_at) VALUES (?, ?, ?, ?, ?)",
    )
    .bind(project.id)
    .bind(workspace.id)
    .bind(&project.slug)
    .bind(&project.name)
    .bind(now)
    .execute(&mut *conn)
    .await
    .context("seeding the project")?;
    Ok(())
}

async fn insert_token(
    conn: &mut SqliteConnection,
    manifest: &TeamManifest,
    (id, token): (TokenId, &NewToken),
    level: TokenLevel,
    now: UnixMillis,
) -> anyhow::Result<()> {
    sqlx::query(
        "INSERT INTO api_tokens
           (id, workspace_id, name, display_prefix, secret_hash, level, created_by, created_at)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(id)
    .bind(manifest.workspace.id)
    .bind(format!("seeded {}", level.as_str()))
    .bind(&token.display_prefix)
    .bind(&token.secret_hash)
    .bind(level.as_str())
    .bind(manifest.admin.id)
    .bind(now)
    .execute(conn)
    .await
    .context("seeding a token")?;
    Ok(())
}

async fn insert_invite(
    conn: &mut SqliteConnection,
    manifest: &TeamManifest,
    token_hash: &str,
    now: UnixMillis,
) -> anyhow::Result<()> {
    sqlx::query(
        "INSERT INTO invites
           (id, workspace_id, token_hash, role, created_by, created_at, expires_at, max_uses)
         VALUES (?, ?, ?, 'member', ?, ?, ?, 5)",
    )
    .bind(manifest.invite.id)
    .bind(manifest.workspace.id)
    .bind(token_hash)
    .bind(manifest.admin.id)
    .bind(now)
    .bind(now.plus(Duration::from_hours(7 * 24)))
    .execute(conn)
    .await
    .context("seeding the invite")?;
    Ok(())
}
