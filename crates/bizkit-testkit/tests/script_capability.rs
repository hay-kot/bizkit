//! `ModuleContext::script_capability`: a test-only `echo` capability that a
//! script calls as `ctx.echo.ping(...)`, where the points and the
//! workspace's features allow it.

#[cfg(test)]
mod script_capability {
    use std::collections::BTreeSet;
    use std::sync::{Arc, Mutex, PoisonError};

    use async_trait::async_trait;
    use bizkit_core::hooks::{CapabilityCall, CapabilityMethod, ScriptCapability};
    use bizkit_core::ids::{ProjectId, WorkspaceId};
    use bizkit_core::ops::Role;
    use bizkit_core::{Module, ModuleContext};
    use bizkit_feeds::FeedsModule;
    use bizkit_forms::FormsModule;
    use bizkit_scripts::ScriptsModule;
    use bizkit_testkit::{SignedIn, TestApp};
    use http::StatusCode;
    use serde_json::{Value, json};

    const METHODS: &[CapabilityMethod] = &[
        CapabilityMethod {
            name: "ping",
            signature: "await ctx.echo.ping(value)",
            summary: "Answers with the value and where the script runs.",
        },
        CapabilityMethod {
            name: "fail",
            signature: "await ctx.echo.fail()",
            summary: "Always throws.",
        },
        CapabilityMethod {
            name: "big",
            signature: "await ctx.echo.big()",
            summary: "Answers with more than the result limit.",
        },
    ];

    /// Remembers who called it, so tests see what core hands a capability.
    #[derive(Debug, Clone, Default)]
    struct Echo(Arc<Mutex<Vec<(String, String, String)>>>);

    #[async_trait]
    impl ScriptCapability for Echo {
        fn methods(&self) -> &'static [CapabilityMethod] {
            METHODS
        }

        async fn call(
            &self,
            cx: &CapabilityCall,
            method: &str,
            arg: Value,
        ) -> Result<Value, String> {
            let who = (
                cx.target.scope.workspace_id().to_string(),
                cx.target.scope.project_id().to_string(),
                cx.point.id.to_owned(),
            );
            self.0.lock().unwrap_or_else(PoisonError::into_inner).push(who);
            match method {
                "ping" => Ok(json!({ "echo": arg, "point": cx.point.id })),
                "fail" => Err("nope, with the secret hunter2 in it".to_owned()),
                "big" => Ok(json!("x".repeat(70 << 10))),
                other => Err(format!("unknown method {other}")),
            }
        }
    }

    #[derive(Debug)]
    struct EchoModule(Echo);

    impl Module for EchoModule {
        fn name(&self) -> &'static str {
            "echomod"
        }

        fn describe(&self) -> &'static str {
            "Provides the test echo capability"
        }

        fn register(&self, cx: &mut ModuleContext<'_>) -> anyhow::Result<()> {
            cx.script_capability("echo", self.0.clone())
        }
    }

    struct Fixture {
        app: TestApp,
        echo: Echo,
        workspace: WorkspaceId,
        project: ProjectId,
        admin: SignedIn,
    }

    async fn fixture() -> Fixture {
        let echo = Echo::default();
        let app = TestApp::builder()
            .module(FormsModule::new())
            .module(FeedsModule::new())
            .module(EchoModule(echo.clone()))
            .module(ScriptsModule::new())
            .build()
            .await;
        let admin_user = app.seed_user("admin@example.com").await;
        let workspace = app.seed_workspace("acme", &[(admin_user.id, Role::Admin)]).await;
        let project = app.seed_project(workspace, "site").await;
        let admin = app.seed_session(admin_user.id).await;
        Fixture { app, echo, workspace, project, admin }
    }

    impl Fixture {
        fn base(&self) -> String {
            format!("/api/v1/workspaces/{}/projects/{}", self.workspace, self.project)
        }

        /// Creates a script on `test.event` and fires one event.
        async fn run_event_script(&self, source: &str) -> Value {
            let body = json!({
                "target_kind": "test.thing", "target_id": self.project.to_string(),
                "hook": "test.event", "name": "echo", "source": source,
            });
            let created = self.admin.client.post(&format!("{}/scripts", self.base()), &body).await;
            created.expect(StatusCode::CREATED);
            let script = created.body;
            let fire = format!(
                "/__test/hooks/workspaces/{}/projects/{}/fire",
                self.workspace, self.project
            );
            self.app
                .client()
                .send_unchecked(http::Method::POST, &fire, Some(&json!({ "n": 7 })))
                .await
                .expect(StatusCode::NO_CONTENT);
            self.app.run_jobs().await;
            let path = format!("{}/scripts/{}/runs", self.base(), script["id"].as_str().unwrap());
            let runs = self.admin.client.get(&path).await;
            runs.expect(StatusCode::OK);
            let first = runs["items"][0]["id"].as_str().unwrap().to_owned();
            let one = self.admin.client.get(&format!("{path}/{first}")).await;
            one.expect(StatusCode::OK);
            one.body
        }

        async fn hooks(&self) -> Value {
            let got = self.admin.client.get(&format!("{}/scripts/hooks", self.base())).await;
            got.expect(StatusCode::OK);
            got.body
        }
    }

    fn ctx_names(hooks: &Value, id: &str) -> Vec<String> {
        let point = hooks["items"].as_array().unwrap().iter().find(|p| p["id"] == id).unwrap();
        point["reference"]["ctx"]
            .as_array()
            .unwrap()
            .iter()
            .map(|entry| entry["name"].as_str().unwrap().to_owned())
            .collect()
    }

    #[tokio::test]
    async fn an_async_script_calls_a_capability_and_gets_the_json_back() {
        let f = fixture().await;
        let run = f
            .run_event_script(
                "export default async function (input, ctx) {
                    const reply = await ctx.echo.ping({ n: input.n, list: [1, 2] });
                    return { reply, keys: Object.keys(ctx.echo) };
                }",
            )
            .await;
        assert_eq!(run["status"], "ok", "{run}");
        assert_eq!(
            run["output"],
            json!({
                "reply": { "echo": { "n": 7, "list": [1, 2] }, "point": "test.event" },
                "keys": ["ping", "fail", "big"],
            })
        );
        let seen = f.echo.0.lock().unwrap_or_else(PoisonError::into_inner).clone();
        assert_eq!(
            seen,
            [(f.workspace.to_string(), f.project.to_string(), "test.event".to_owned())],
            "the capability got the script's workspace, project and point"
        );
    }

    #[tokio::test]
    async fn a_capability_error_is_an_exception_with_secrets_removed() {
        let f = fixture().await;
        let put = format!("{}/secrets/TOKEN", f.base());
        f.admin.client.put(&put, &json!({ "value": "hunter2" })).await.expect(StatusCode::OK);
        let run = f
            .run_event_script(
                "export default async function (input, ctx) {
                    ctx.secrets.TOKEN;
                    let caught = null;
                    try { await ctx.echo.fail() } catch (err) { caught = err.message }
                    let big = null;
                    try { await ctx.echo.big() } catch (err) { big = err.message }
                    return { caught, big };
                }",
            )
            .await;
        assert_eq!(run["status"], "ok", "{run}");
        assert_eq!(
            run["output"],
            json!({
                "caught": "ctx.echo.fail: nope, with the secret [secret:TOKEN] in it",
                "big": "ctx.echo.big: the result is over 64 KiB",
            })
        );
    }

    #[tokio::test]
    async fn a_run_can_make_ten_calls() {
        let f = fixture().await;
        let run = f
            .run_event_script(
                "export default async function (input, ctx) {
                    for (let i = 0; i < 10; i++) await ctx.echo.ping(i);
                    await ctx.echo.ping(10);
                }",
            )
            .await;
        assert_eq!(run["status"], "error", "{run}");
        assert!(
            run["error"].as_str().unwrap().contains("at most 10 capability calls"),
            "{}",
            run["error"]
        );
    }

    #[tokio::test]
    async fn the_reference_lists_a_capability_only_where_it_is_available() {
        let f = fixture().await;
        let hooks = f.hooks().await;
        let with_echo: BTreeSet<_> = hooks["items"]
            .as_array()
            .unwrap()
            .iter()
            .map(|point| point["id"].as_str().unwrap())
            .filter(|id| ctx_names(&hooks, id).iter().any(|name| name == "ctx.echo.ping"))
            .collect();
        assert_eq!(
            with_echo,
            BTreeSet::from(["feeds.event_received", "forms.submission_created", "test.event"]),
            "async points only: sync points have budgets of milliseconds"
        );
        let point = |id: &str| -> Value {
            let items = hooks["items"].as_array().unwrap();
            items.iter().find(|p| p["id"] == id).unwrap()["reference"].clone()
        };
        insta::assert_json_snapshot!(point("test.event"));
        assert_eq!(ctx_names(&hooks, "forms.pre_validate"), ["ctx.log"]);
    }

    #[tokio::test]
    async fn every_listed_capability_entry_exists_in_a_run() {
        let f = fixture().await;
        let hooks = f.hooks().await;
        let listed: Vec<String> = ctx_names(&hooks, "test.event");
        let run = f
            .run_event_script(&format!(
                "export default function (input, ctx) {{
                    return {}.filter((path) => {{
                        let value = ctx;
                        for (const key of path.split('.').slice(1)) value = value?.[key];
                        return typeof value !== 'undefined';
                    }});
                }}",
                json!(listed)
            ))
            .await;
        assert_eq!(run["output"], json!(listed), "{run}");
    }

    #[tokio::test]
    async fn turning_the_provider_off_hides_the_capability() {
        let f = fixture().await;
        f.app.seed_disabled_feature(f.workspace, "echomod").await;
        let hooks = f.hooks().await;
        assert_eq!(ctx_names(&hooks, "test.event"), ["ctx.log", "ctx.secrets", "ctx.fetch"]);
        let run = f
            .run_event_script("export default function (input, ctx) { return typeof ctx.echo }")
            .await;
        assert_eq!(run["output"], "undefined", "{run}");
        assert!(f.echo.0.lock().unwrap_or_else(PoisonError::into_inner).is_empty());
    }
}
