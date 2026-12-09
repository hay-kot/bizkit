//! How an async point turns its event into a target and a script input.

use std::fmt;
use std::marker::PhantomData;
use std::sync::Arc;

use anyhow::Context as _;
use futures::future::BoxFuture;
use serde_json::Value;

use super::HookTarget;
use crate::app::Platform;
use crate::jobs::Event;

/// Builds an async point's target and input from its event.
pub trait HookSource<E: Event>: Send + Sync + 'static {
    /// Whose scripts the event runs. `None` skips it.
    ///
    /// It runs inside the publisher's transaction, so it does no I/O: the
    /// event must carry the scope and the entity.
    fn target(&self, event: &E) -> Option<HookTarget>;

    /// The script input, built when the script job runs, so it can read the
    /// database. `None` skips the run.
    fn input(
        &self,
        platform: &Platform,
        event: &E,
    ) -> impl Future<Output = anyhow::Result<Option<Value>>> + Send;
}

pub(crate) trait ErasedSource: Send + Sync + fmt::Debug {
    fn target(&self, event_json: &str) -> anyhow::Result<Option<HookTarget>>;

    fn input<'a>(
        &'a self,
        platform: &'a Platform,
        event_json: &'a str,
    ) -> BoxFuture<'a, anyhow::Result<Option<Value>>>;
}

pub(crate) struct SourceAdapter<E, S>(pub(crate) Arc<S>, pub(crate) PhantomData<fn() -> E>);

impl<E: Event, S> fmt::Debug for SourceAdapter<E, S> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("SourceAdapter").field(&E::NAME).finish()
    }
}

fn decode<E: Event>(event_json: &str) -> anyhow::Result<E> {
    serde_json::from_str(event_json).with_context(|| format!("decoding a {} event", E::NAME))
}

impl<E: Event, S: HookSource<E>> ErasedSource for SourceAdapter<E, S> {
    fn target(&self, event_json: &str) -> anyhow::Result<Option<HookTarget>> {
        Ok(self.0.target(&decode::<E>(event_json)?))
    }

    fn input<'a>(
        &'a self,
        platform: &'a Platform,
        event_json: &'a str,
    ) -> BoxFuture<'a, anyhow::Result<Option<Value>>> {
        Box::pin(async move {
            let event = decode::<E>(event_json)?;
            self.0.input(platform, &event).await
        })
    }
}
