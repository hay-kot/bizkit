//! Test harness for bizkit: a real app on a temp-dir database with a fake
//! clock, a client that checks each response against the app's own OpenAPI
//! document, an MCP client, and helpers that seed rows directly.

mod mcp_client;
mod seed;
mod sign_in;
mod spec_client;
mod test_app;

pub use crate::mcp_client::McpClient;
pub use crate::seed::{SeededToken, SeededUser};
pub use crate::sign_in::{EmailStarted, SignedIn, location, mail_key, path_of, session_cookie};
pub use crate::spec_client::{ApiResponse, SpecChecker, SpecClient, Typed};
pub use bizkit_core::db::tenancy_lint::{Report, Verdict, assert_tenancy, check_sql};
pub use bizkit_core::seed::TeamManifest;

pub use crate::test_app::{BASE_URL, TEST_SECRETS_KEY, TestApp, TestAppBuilder};
