//! Operations: each one declares its route, access and types once, and the
//! registry turns it into a JSON route, an OpenAPI entry and, for workspace
//! and project access, an MCP tool.

mod access;
mod authorize;
mod context;
pub(crate) mod http;
mod lookup;
pub(crate) mod mcp;
mod openapi;
mod operation;
mod registry;

pub use self::access::{Access, Level, Principal, Role, TokenLevel, TokenPrincipal, UserPrincipal};
pub(crate) use self::authorize::{Owner, feature_enabled};
pub use self::context::OpCtx;
#[cfg(any(test, feature = "test-hooks"))]
pub use self::lookup::FakeAccess;
pub use self::lookup::{AccessLookup, NoTenancy};
pub(crate) use self::openapi::document as openapi_document;
pub use self::operation::{Method, NoContent, NoInput, Operation, Success};
pub use self::registry::{OpMeta, Registry};
