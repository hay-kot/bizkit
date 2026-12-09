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
use crate::module::{Module, ModuleContext, Registration, register_all};
use crate::ops::Owner;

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
        target: Some(&THING),
        caps: Caps { secrets: false, fetch: false },
        on_failure: OnFailure::Open,
        redact_input: &[],
        docs: HookDocs::NONE,
    }
}

const fn async_point(id: &'static str, event: &'static str) -> HookPoint {
    HookPoint {
        id,
        summary: "",
        sample,
        kind: HookKind::Async { event },
        target: Some(&THING),
        caps: Caps { secrets: true, fetch: true },
        on_failure: OnFailure::Open,
        redact_input: &[],
        docs: HookDocs::NONE,
    }
}

const SYNC: HookPoint = sync_point("demo.check", Duration::from_millis(50));
const ASYNC: HookPoint = async_point("demo.after", Happened::NAME);

type Register = fn(&mut ModuleContext<'_>) -> anyhow::Result<()>;

#[derive(Debug)]
struct Demo(&'static str, Register, bool);

impl Demo {
    /// Declares `demo.thing` first, which the points target.
    const fn new(name: &'static str, register: Register) -> Self {
        Self(name, register, true)
    }

    /// Declares nothing first.
    const fn bare(name: &'static str, register: Register) -> Self {
        Self(name, register, false)
    }
}

impl Module for Demo {
    fn name(&self) -> &'static str {
        self.0
    }

    fn describe(&self) -> &'static str {
        "Registration tests"
    }

    fn register(&self, cx: &mut ModuleContext<'_>) -> anyhow::Result<()> {
        if self.2 {
            cx.hook_target_kind(&THING, NoTargets)?;
        }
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
}

static THING: TargetKind = TargetKind { id: "demo.thing", noun: "thing", plural: "things" };

#[test]
fn modules_declare_points_and_one_runner() {
    let hooks = register(vec![
        Demo::new("demo", |cx| {
            cx.sync_hook(SYNC)?;
            cx.async_hook::<Happened, _>(ASYNC, Source)
        }),
        Demo::bare("runner", |cx| cx.hook_runner(NoHooks)),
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
    let err = error(vec![Demo::new("other", |cx| cx.sync_hook(SYNC))]);
    assert!(err.contains("must start with the module name"), "{err}");
}

#[test]
fn point_ids_are_unique() {
    let err = error(vec![Demo::new("demo", |cx| {
        cx.sync_hook(SYNC)?;
        cx.sync_hook(SYNC)
    })]);
    assert!(err.contains("already declared"), "{err}");
}

#[test]
fn sync_budgets_are_capped() {
    let err = error(vec![Demo::new("demo", |cx| {
        cx.sync_hook(sync_point("demo.slow", Duration::from_millis(101)))
    })]);
    assert!(err.contains("at most"), "{err}");
    let zero =
        error(vec![Demo::new("demo", |cx| cx.sync_hook(sync_point("demo.zero", Duration::ZERO)))]);
    assert!(zero.contains("above zero"), "{zero}");
}

#[test]
fn sync_points_cant_declare_fetch() {
    let err = error(vec![Demo::new("demo", |cx| {
        cx.sync_hook(HookPoint { caps: Caps { secrets: true, fetch: true }, ..SYNC })
    })]);
    assert!(err.contains("can't declare fetch"), "{err}");
    register(vec![Demo::new("demo", |cx| {
        cx.sync_hook(HookPoint { caps: Caps { secrets: true, fetch: false }, ..SYNC })
    })])
    .unwrap();
}

#[test]
fn kinds_must_match_the_call() {
    let err = error(vec![Demo::new("demo", |cx| cx.sync_hook(ASYNC))]);
    assert!(err.contains("is async"), "{err}");
    let swapped = error(vec![Demo::new("demo", |cx| cx.async_hook::<Happened, _>(SYNC, Source))]);
    assert!(swapped.contains("is sync"), "{swapped}");
}

#[test]
fn async_points_name_their_event() {
    let err = error(vec![Demo::new("demo", |cx| cx.async_hook::<Other, _>(ASYNC, Source))]);
    assert!(err.contains("names event demo.happened but is declared for demo.other"), "{err}");
}

#[test]
fn an_event_has_at_most_one_async_point() {
    let err = error(vec![Demo::new("demo", |cx| {
        cx.async_hook::<Happened, _>(ASYNC, Source)?;
        cx.async_hook::<Happened, _>(async_point("demo.again", Happened::NAME), Source)
    })]);
    assert!(err.contains("already has async hook point demo.after"), "{err}");
}

#[test]
fn target_kinds_come_before_their_points() {
    let hooks = register(vec![Demo::bare("demo", |cx| {
        cx.hook_target_kind(&THING, NoTargets)?;
        cx.sync_hook(SYNC)
    })])
    .unwrap();
    assert!(hooks.kinds.contains_key("demo.thing"), "kind registered");
    let undeclared = error(vec![Demo::bare("demo", |cx| cx.sync_hook(SYNC))]);
    assert!(undeclared.contains("targets demo.thing, which isn't declared yet"), "{undeclared}");
}

#[test]
fn points_must_have_a_target_kind() {
    let err = error(vec![Demo::new("demo", |cx| cx.sync_hook(HookPoint { target: None, ..SYNC }))]);
    assert!(err.contains("has no target kind"), "{err}");
    let async_err = error(vec![Demo::new("demo", |cx| {
        cx.async_hook::<Happened, _>(HookPoint { target: None, ..ASYNC }, Source)
    })]);
    assert!(async_err.contains("has no target kind"), "{async_err}");
}

#[test]
fn target_kinds_are_owned_and_unique() {
    let foreign = error(vec![Demo::bare("other", |cx| cx.hook_target_kind(&THING, NoTargets))]);
    assert!(foreign.contains("must start with the module name"), "{foreign}");
    let twice = error(vec![Demo::bare("demo", |cx| {
        cx.hook_target_kind(&THING, NoTargets)?;
        cx.hook_target_kind(&THING, NoTargets)
    })]);
    assert!(twice.contains("target kind demo.thing is already declared"), "{twice}");
}

#[test]
fn only_one_runner() {
    let err = error(vec![
        Demo::bare("one", |cx| cx.hook_runner(NoHooks)),
        Demo::bare("two", |cx| cx.hook_runner(NoHooks)),
    ]);
    assert!(err.contains("one is already registered"), "{err}");
}

#[derive(Debug)]
struct Methods(&'static [CapabilityMethod]);

#[async_trait]
impl ScriptCapability for Methods {
    fn methods(&self) -> &'static [CapabilityMethod] {
        self.0
    }

    async fn call(&self, _cx: &CapabilityCall, _method: &str, arg: Value) -> Result<Value, String> {
        Ok(arg)
    }
}

const fn method(name: &'static str) -> CapabilityMethod {
    CapabilityMethod { name, signature: "", summary: "" }
}

static PING: [CapabilityMethod; 1] = [method("ping")];

#[test]
fn capabilities_register_by_name_with_their_module() {
    let hooks = register(vec![
        Demo::bare("demo", |cx| cx.script_capability("echo", Methods(&PING))),
        Demo::bare("other", |cx| cx.script_capability("echo_two", Methods(&PING))),
    ])
    .unwrap();
    let names: Vec<_> = hooks.capabilities.iter().map(|c| (c.name, c.provider)).collect();
    assert_eq!(names, [("echo", Some("demo")), ("echo_two", Some("other"))]);
}

#[test]
fn capability_names_are_lowercase_words_that_are_free() {
    for name in ["Echo", "echo-x", "1echo", "", "log", "secrets", "fetch", "constructor"] {
        let mut registration = Registration::default();
        let mut cx = ModuleContext::new(Owner::Module("demo"), None, &mut registration);
        let err = format!("{:#}", cx.script_capability(name, Methods(&PING)).unwrap_err());
        assert!(err.contains("must be a lowercase word"), "{name}: {err}");
    }
    let taken = error(vec![
        Demo::bare("one", |cx| cx.script_capability("echo", Methods(&PING))),
        Demo::bare("two", |cx| cx.script_capability("echo", Methods(&PING))),
    ]);
    assert!(taken.contains("script capability echo is already registered"), "{taken}");
}

#[test]
fn capabilities_need_distinct_named_methods() {
    static NONE: [CapabilityMethod; 0] = [];
    static BAD: [CapabilityMethod; 1] = [method("Ping")];
    static TWICE: [CapabilityMethod; 2] = [method("ping"), method("ping")];
    let none = error(vec![Demo::bare("demo", |cx| cx.script_capability("echo", Methods(&NONE)))]);
    assert!(none.contains("has no methods"), "{none}");
    let bad = error(vec![Demo::bare("demo", |cx| cx.script_capability("echo", Methods(&BAD)))]);
    assert!(bad.contains("must be a lowercase word"), "{bad}");
    let twice = error(vec![Demo::bare("demo", |cx| cx.script_capability("echo", Methods(&TWICE)))]);
    assert!(twice.contains("has method ping twice"), "{twice}");
}
