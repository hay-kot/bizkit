//! Core's own registration: the operations no module owns.

use std::time::Duration;

use serde::Serialize;
use utoipa::ToSchema;

use crate::auth::{
    AuthSweep, MeGet, SessionsList, SessionsRevoke, SignOut, TokensCreate, TokensList,
    TokensRevoke, TokensSelf,
};
use crate::error::ApiError;
use crate::module::{Module, ModuleContext};
use crate::ops::{Access, Method, NoInput, OpCtx, Operation};

/// Core, registered ahead of every module.
#[derive(Debug, Clone, Copy)]
pub(crate) struct CoreModule;

impl Module for CoreModule {
    fn name(&self) -> &'static str {
        "core"
    }

    fn describe(&self) -> &'static str {
        "The platform itself"
    }

    fn register(&self, cx: &mut ModuleContext<'_>) -> anyhow::Result<()> {
        cx.op(MetaGet)?;
        cx.op(MeGet)?;
        cx.op(SessionsList)?;
        cx.op(SessionsRevoke)?;
        cx.op(SignOut)?;
        cx.op(TokensList)?;
        cx.op(TokensCreate)?;
        cx.op(TokensRevoke)?;
        cx.op(TokensSelf)?;
        cx.periodic("core.auth_sweep", Duration::from_mins(10), AuthSweep)?;
        #[cfg(feature = "test-hooks")]
        cx.hook_target_kind(
            &crate::hooks::test_point::THING,
            crate::hooks::test_point::ThingResolver,
        )?;
        #[cfg(feature = "test-hooks")]
        cx.async_hook::<crate::hooks::TestEventFired, _>(
            crate::hooks::test_point::POINT,
            crate::hooks::test_point::Source,
        )?;
        crate::tenancy::register(cx)
    }
}

/// What `meta.get` answers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
pub struct Meta {
    /// The server version.
    pub version: String,
    /// The compiled-in modules, in registration order.
    pub modules: Vec<String>,
    /// The sign-in methods this server offers.
    pub sign_in: SignInMethods,
}

/// Which sign-in methods are configured.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
pub struct SignInMethods {
    /// Sign in with Google.
    pub google: bool,
    /// Sign in with a key sent by email.
    pub email: bool,
}

/// `GET /meta`: the version and module list, so clients and the web app can
/// tell what this server is.
struct MetaGet;

impl Operation for MetaGet {
    type Input = NoInput;
    type Output = Meta;
    const ID: &'static str = "meta.get";
    const METHOD: Method = Method::Get;
    const PATH: &'static str = "/meta";
    const ACCESS: Access = Access::Public;
    const SUMMARY: &'static str = "Get the server version and compiled-in modules";
    const TAGS: &'static [&'static str] = &["meta"];

    fn call(
        &self,
        cx: OpCtx,
        _input: NoInput,
    ) -> impl Future<Output = Result<Meta, ApiError>> + Send {
        std::future::ready(Ok(Meta {
            version: crate::build_info::VERSION.to_owned(),
            modules: cx.platform().modules().iter().map(|m| m.name.to_owned()).collect(),
            sign_in: SignInMethods {
                google: cx.platform().oidc().is_some(),
                email: cx.platform().email().is_some(),
            },
        }))
    }
}
