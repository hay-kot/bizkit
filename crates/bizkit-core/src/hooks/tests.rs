//! Registration rules. Behavior that needs an app is in the testkit tests.

use std::future::Future;
use std::time::Duration;

use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::*;
use crate::app::Platform;
use crate::db::{ProjectScope, WorkspaceScope};
use crate::jobs::Event;
use crate::module::{Module, ModuleContext, register_all};

#[derive(Debug, Serialize, Deserialize)]
struct Happened {
    scope: ProjectScope,
}

impl Event for Happened {
    const NAME: &'static str = "demo.happened";
}

#[derive(Debug, Serialize, Deserialize)]
struct Other;

impl Event for Other {
    const NAME: &'static str = "demo.other";
}

struct Source;

impl<E: Event> HookSource<E> for Source {
    fn target(&self, _event: &E) -> Option<HookTarget> {
        None
    }

    fn input(
        &self,
        _platform: &Platform,
        _event: &E,
    ) -> impl Future<Output = anyhow::Result<Option<Value>>> + Send {
        std::future::ready(Ok(None))
    }
}

fn sample() -> Value {
    json!({})
}

#[expect(clippy::unnecessary_wraps, reason = "matches the output check signature")]
fn any_output(_value: &Value) -> Result<(), String> {
    Ok(())
}

const fn sync_point(id: &'static str, budget: Duration) -> HookPoint {
    HookPoint {
        id,
        summary: "",
        sample,
        kind: HookKind::Sync { budget, output: any_output },
        target: None,
        caps: Caps { secrets: false, fetch: false },
        on_failure: OnFailure::Open,
        redact_input: &[],
    }
}

const fn async_point(id: &'static str, event: &'static str) -> HookPoint {
    HookPoint {
        id,
        summary: "",
        sample,
        kind: HookKind::Async { event },
        target: None,
        caps: Caps { secrets: true, fetch: true },
        on_failure: OnFailure::Open,
        redact_input: &[],
    }
}

const SYNC: HookPoint = sync_point("demo.check", Duration::from_millis(50));
const ASYNC: HookPoint = async_point("demo.after", Happened::NAME);

type Register = fn(&mut ModuleContext<'_>) -> anyhow::Result<()>;

#[derive(Debug)]
struct Demo(&'static str, Register);

impl Module for Demo {
    fn name(&self) -> &'static str {
        self.0
    }

    fn describe(&self) -> &'static str {
        "Registration tests"
    }

    fn register(&self, cx: &mut ModuleContext<'_>) -> anyhow::Result<()> {
        (self.1)(cx)
    }
}

fn register(modules: Vec<Demo>) -> anyhow::Result<Hooks> {
    let boxed: Vec<Box<dyn Module>> =
        modules.into_iter().map(|module| -> Box<dyn Module> { Box::new(module) }).collect();
    Ok(register_all(&boxed, None)?.hooks.finish())
}

fn error(modules: Vec<Demo>) -> String {
    format!("{:#}", register(modules).expect_err("registration should fail"))
}

#[derive(Debug)]
struct NoTargets;

#[async_trait]
impl TargetResolver for NoTargets {
    async fn find(
        &self,
        _platform: &Platform,
        _scope: &WorkspaceScope,
        _ids: &[String],
    ) -> anyhow::Result<Vec<TargetEntity>> {
        Ok(Vec::new())
    }

    async fn list(
        &self,
        _platform: &Platform,
        _scope: &ProjectScope,
    ) -> anyhow::Result<Vec<TargetEntity>> {
        Ok(Vec::new())
    }
}

static THING: TargetKind = TargetKind { id: "demo.thing", noun: "thing", plural: "things" };
const TARGETED: HookPoint = HookPoint { target: Some(&THING), ..SYNC };

#[test]
fn modules_declare_points_and_one_runner() {
    let hooks = register(vec![
        Demo("demo", |cx| {
            cx.sync_hook(SYNC)?;
            cx.async_hook::<Happened, _>(ASYNC, Source)
        }),
        Demo("runner", |cx| cx.hook_runner(NoHooks)),
    ])
    .unwrap();
    let ids: Vec<&str> =
        hooks.points.iter().map(|point| point.id).filter(|id| !id.starts_with("test.")).collect();
    assert_eq!(ids, ["demo.check", "demo.after"], "points in order");
    assert!(hooks.async_point(Happened::NAME).is_some(), "the async point has a source");
    assert!(hooks.async_point("demo.other").is_none(), "no point for other events");
}

#[test]
fn points_must_belong_to_the_module() {
    let err = error(vec![Demo("other", |cx| cx.sync_hook(SYNC))]);
    assert!(err.contains("must start with the module name"), "{err}");
}

#[test]
fn point_ids_are_unique() {
    let err = error(vec![Demo("demo", |cx| {
        cx.sync_hook(SYNC)?;
        cx.sync_hook(SYNC)
    })]);
    assert!(err.contains("already declared"), "{err}");
}

#[test]
fn sync_budgets_are_capped() {
    let err = error(vec![Demo("demo", |cx| {
        cx.sync_hook(sync_point("demo.slow", Duration::from_millis(101)))
    })]);
    assert!(err.contains("at most"), "{err}");
    let zero =
        error(vec![Demo("demo", |cx| cx.sync_hook(sync_point("demo.zero", Duration::ZERO)))]);
    assert!(zero.contains("above zero"), "{zero}");
}

#[test]
fn sync_points_cant_declare_fetch() {
    let err = error(vec![Demo("demo", |cx| {
        cx.sync_hook(HookPoint { caps: Caps { secrets: true, fetch: true }, ..SYNC })
    })]);
    assert!(err.contains("can't declare fetch"), "{err}");
    register(vec![Demo("demo", |cx| {
        cx.sync_hook(HookPoint { caps: Caps { secrets: true, fetch: false }, ..SYNC })
    })])
    .unwrap();
}

#[test]
fn kinds_must_match_the_call() {
    let err = error(vec![Demo("demo", |cx| cx.sync_hook(ASYNC))]);
    assert!(err.contains("is async"), "{err}");
    let swapped = error(vec![Demo("demo", |cx| cx.async_hook::<Happened, _>(SYNC, Source))]);
    assert!(swapped.contains("is sync"), "{swapped}");
}

#[test]
fn async_points_name_their_event() {
    let err = error(vec![Demo("demo", |cx| cx.async_hook::<Other, _>(ASYNC, Source))]);
    assert!(err.contains("names event demo.happened but is declared for demo.other"), "{err}");
}

#[test]
fn an_event_has_at_most_one_async_point() {
    let err = error(vec![Demo("demo", |cx| {
        cx.async_hook::<Happened, _>(ASYNC, Source)?;
        cx.async_hook::<Happened, _>(async_point("demo.again", Happened::NAME), Source)
    })]);
    assert!(err.contains("already has async hook point demo.after"), "{err}");
}

#[test]
fn target_kinds_come_before_their_points() {
    let hooks = register(vec![Demo("demo", |cx| {
        cx.hook_target_kind(&THING, NoTargets)?;
        cx.sync_hook(TARGETED)
    })])
    .unwrap();
    assert!(hooks.kinds.contains_key("demo.thing"), "kind registered");
    let undeclared = error(vec![Demo("demo", |cx| cx.sync_hook(TARGETED))]);
    assert!(undeclared.contains("targets demo.thing, which isn't declared yet"), "{undeclared}");
}

#[test]
fn target_kinds_are_owned_and_unique() {
    let foreign = error(vec![Demo("other", |cx| cx.hook_target_kind(&THING, NoTargets))]);
    assert!(foreign.contains("must start with the module name"), "{foreign}");
    let twice = error(vec![Demo("demo", |cx| {
        cx.hook_target_kind(&THING, NoTargets)?;
        cx.hook_target_kind(&THING, NoTargets)
    })]);
    assert!(twice.contains("target kind demo.thing is already declared"), "{twice}");
}

#[test]
fn only_one_runner() {
    let err = error(vec![
        Demo("one", |cx| cx.hook_runner(NoHooks)),
        Demo("two", |cx| cx.hook_runner(NoHooks)),
    ]);
    assert!(err.contains("one is already registered"), "{err}");
}
