//! Hook points, sources, target kinds and the runner, collected during
//! registration and then held by the platform.

use std::collections::BTreeMap;
use std::marker::PhantomData;
use std::sync::Arc;

use super::source::{ErasedSource, SourceAdapter};
use super::{
    HookKind, HookPoint, HookRunner, HookSource, NoHooks, RegisteredCapability, TargetCleanup,
    TargetKind, TargetResolver,
};
use crate::jobs::Event;

type Kinds = BTreeMap<&'static str, (&'static TargetKind, Arc<dyn TargetResolver>)>;

/// What registration has collected so far.
#[derive(Debug, Default)]
pub(crate) struct HookRegistry {
    points: Vec<HookPoint>,
    sources: BTreeMap<&'static str, Arc<dyn ErasedSource>>,
    kinds: Kinds,
    runner: Option<Arc<dyn HookRunner>>,
    cleanups: Vec<Arc<dyn TargetCleanup>>,
    capabilities: Vec<RegisteredCapability>,
}

impl HookRegistry {
    pub(crate) fn has_capability(&self, name: &str) -> bool {
        self.capabilities.iter().any(|registered| registered.name == name)
    }

    pub(crate) fn add_capability(&mut self, capability: RegisteredCapability) {
        self.capabilities.push(capability);
    }

    pub(crate) fn add_cleanup(&mut self, cleanup: Arc<dyn TargetCleanup>) {
        self.cleanups.push(cleanup);
    }

    pub(crate) fn has_kind(&self, id: &str) -> bool {
        self.kinds.contains_key(id)
    }

    pub(crate) fn add_kind(
        &mut self,
        kind: &'static TargetKind,
        resolver: Arc<dyn TargetResolver>,
    ) {
        self.kinds.insert(kind.id, (kind, resolver));
    }

    pub(crate) fn has_point(&self, id: &str) -> bool {
        self.points.iter().any(|point| point.id == id)
    }

    pub(crate) fn async_point_for(&self, event: &str) -> Option<&HookPoint> {
        self.points
            .iter()
            .find(|point| matches!(point.kind, HookKind::Async { event: e } if e == event))
    }

    pub(crate) const fn has_runner(&self) -> bool {
        self.runner.is_some()
    }

    pub(crate) fn add_point(&mut self, point: HookPoint) {
        self.points.push(point);
    }

    pub(crate) fn add_source<E: Event, S: HookSource<E>>(&mut self, point: &HookPoint, source: S) {
        let adapter = SourceAdapter::<E, S>(Arc::new(source), PhantomData);
        self.sources.insert(point.id, Arc::new(adapter));
    }

    pub(crate) fn set_runner(&mut self, runner: Arc<dyn HookRunner>) {
        self.runner = Some(runner);
    }

    pub(crate) fn finish(self) -> Hooks {
        let by_event = self
            .points
            .iter()
            .filter_map(|point| match point.kind {
                HookKind::Async { event } => Some((event, *point)),
                HookKind::Sync { .. } => None,
            })
            .collect();
        Hooks {
            points: self.points,
            by_event,
            sources: self.sources,
            kinds: self.kinds,
            runner: self.runner.unwrap_or_else(|| Arc::new(NoHooks)),
            cleanups: self.cleanups,
            capabilities: self.capabilities,
        }
    }
}

/// The hook state the platform holds.
#[derive(Debug)]
pub(crate) struct Hooks {
    pub(crate) points: Vec<HookPoint>,
    by_event: BTreeMap<&'static str, HookPoint>,
    sources: BTreeMap<&'static str, Arc<dyn ErasedSource>>,
    pub(crate) kinds: Kinds,
    pub(crate) runner: Arc<dyn HookRunner>,
    pub(crate) cleanups: Vec<Arc<dyn TargetCleanup>>,
    pub(crate) capabilities: Vec<RegisteredCapability>,
}

impl Hooks {
    pub(crate) fn has_async_points(&self) -> bool {
        !self.by_event.is_empty()
    }

    /// The async point for an event name with its source.
    pub(crate) fn async_point(&self, event: &str) -> Option<(&HookPoint, &Arc<dyn ErasedSource>)> {
        let point = self.by_event.get(event)?;
        self.sources.get(point.id).map(|source| (point, source))
    }

    pub(crate) fn source(&self, point_id: &str) -> Option<&Arc<dyn ErasedSource>> {
        self.sources.get(point_id)
    }
}
