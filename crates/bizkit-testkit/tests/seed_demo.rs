//! The `demo` persona: the form, the feed and their scripts exist, and the
//! scripts run.

#[cfg(test)]
mod seed_demo {
    use std::sync::Arc;

    use bizkit_core::egress::{HttpClient, RecordingHttp};
    use bizkit_core::{Module, seed::DemoManifest};
    use bizkit_feeds::FeedsModule;
    use bizkit_forms::FormsModule;
    use bizkit_scripts::ScriptsModule;
    use bizkit_testkit::TestApp;
    use http::StatusCode;
    use serde_json::{Value, json};

    const PUBLIC_URL: &str = "https://bizkit.test";

    fn modules() -> Vec<Box<dyn Module>> {
        vec![
            Box::new(FeedsModule::new()),
            Box::new(FormsModule::new()),
            Box::new(ScriptsModule::new()),
        ]
    }

    async fn seeded() -> (TestApp, Arc<RecordingHttp>, DemoManifest) {
        let http = Arc::new(RecordingHttp::new());
        let shared_http: Arc<dyn HttpClient> = Arc::<RecordingHttp>::clone(&http);
        // Script fetches may only reach public hosts, so the app serves
        // under one. The sink is not running; the recording client answers.
        let app = TestApp::builder()
            .config(|config| config.public_url = Some(PUBLIC_URL.parse().unwrap()))
            .module(FeedsModule::new())
            .module(FormsModule::new())
            .module(ScriptsModule::new())
            .http(shared_http)
            .build()
            .await;
        let manifest = app.seed_demo("x", &modules()).await;
        (app, http, manifest)
    }

    fn path_of(manifest: &DemoManifest, module: &str, key: &str) -> String {
        let url = manifest.modules[module][key].as_str().unwrap();
        url.strip_prefix(PUBLIC_URL).unwrap().to_owned()
    }

    #[tokio::test]
    async fn adds_a_form_a_feed_and_three_scripts() {
        let (app, _http, manifest) = seeded().await;
        insta::assert_json_snapshot!(manifest.modules, {
            ".**.id" => "[id]",
            ".**.target_id" => "[id]",
            ".**.public_key" => "[key]",
            ".forms.submit_url" => "[url]",
            ".feeds.ingest_url" => "[url]",
        }, @r#"
        {
          "feeds": {
            "feed": {
              "id": "[id]",
              "name": "Webhooks",
              "public_key": "[key]"
            },
            "ingest_url": "[url]",
            "sink": {
              "name": "seed-x-feed",
              "url": "https://bizkit.test/__test/sink/seed-x-feed"
            }
          },
          "forms": {
            "form": {
              "id": "[id]",
              "name": "Contact",
              "public_key": "[key]"
            },
            "sink": {
              "name": "seed-x-form",
              "url": "https://bizkit.test/__test/sink/seed-x-form"
            },
            "submit_url": "[url]"
          },
          "scripts": {
            "scripts": [
              {
                "hook": "feeds.event_received",
                "id": "[id]",
                "name": "Post to the sink",
                "target_id": "[id]",
                "target_kind": "feeds.feed"
              },
              {
                "hook": "forms.pre_validate",
                "id": "[id]",
                "name": "Block spam words",
                "target_id": "[id]",
                "target_kind": "forms.form"
              },
              {
                "hook": "forms.submission_created",
                "id": "[id]",
                "name": "Post to the sink",
                "target_id": "[id]",
                "target_kind": "forms.form"
              }
            ]
          }
        }
        "#);

        let admin = app.seed_session(manifest.team.admin.id).await;
        let base = format!(
            "/api/v1/workspaces/{}/projects/{}",
            manifest.team.workspace.id, manifest.team.project.id
        );
        let forms = admin.client.get(&format!("{base}/forms")).await;
        let feeds = admin.client.get(&format!("{base}/feeds")).await;
        assert_eq!(forms["items"].as_array().unwrap().len(), 1, "one form");
        assert_eq!(feeds["items"].as_array().unwrap().len(), 1, "one feed");
        let owners = [
            ("forms.form", forms["items"][0]["id"].as_str().unwrap(), 2),
            ("feeds.feed", feeds["items"][0]["id"].as_str().unwrap(), 1),
        ];
        for (kind, id, count) in owners {
            let scripts = admin
                .client
                .get(&format!("{base}/scripts?target_kind={kind}&target_id={id}"))
                .await;
            assert_eq!(scripts["items"].as_array().unwrap().len(), count, "scripts of {kind}");
        }
    }

    #[tokio::test]
    async fn the_seeded_form_rejects_blocked_words_and_posts_to_the_sink() {
        let (app, http, manifest) = seeded().await;
        let form = path_of(&manifest, "forms", "submit_url");
        let blocked =
            json!({ "name": "Ada", "email": "ada@example.com", "message": "free casino" });
        let response = app.server().post(&form).json(&blocked).await;
        response.assert_status(StatusCode::UNPROCESSABLE_ENTITY);

        let fine = json!({ "name": "Ada", "email": "ada@example.com", "message": "hello" });
        app.server().post(&form).json(&fine).await.assert_status(StatusCode::CREATED);
        let stats = app.run_jobs().await;
        assert_eq!((stats.retried, stats.dead), (0, 0));
        let requests = http.requests();
        assert_eq!(requests.len(), 1);
        assert_eq!(requests[0].url, format!("{PUBLIC_URL}/__test/sink/seed-x-form"));
        let sent: Value = serde_json::from_slice(&requests[0].body).unwrap();
        assert_eq!(sent["form"], "Contact");
        assert_eq!(sent["data"]["message"], "hello");
    }

    #[tokio::test]
    async fn the_seeded_feed_posts_events_to_the_sink() {
        let (app, http, manifest) = seeded().await;
        let ingest = path_of(&manifest, "feeds", "ingest_url");
        app.server().post(&ingest).text("ping").await.assert_status(StatusCode::OK);
        let stats = app.run_jobs().await;
        assert_eq!((stats.retried, stats.dead), (0, 0));
        let requests = http.requests();
        assert_eq!(requests.len(), 1);
        assert_eq!(requests[0].url, format!("{PUBLIC_URL}/__test/sink/seed-x-feed"));
        let sent: Value = serde_json::from_slice(&requests[0].body).unwrap();
        assert_eq!(sent, json!({ "feed": "Webhooks", "seq": 1, "body": "ping" }));
    }
}
