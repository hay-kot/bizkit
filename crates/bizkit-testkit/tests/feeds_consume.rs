//! Feeds consume: long-poll, stored cursors, retention and 410.

#[cfg(test)]
mod feeds_consume {
    use std::time::{Duration, Instant};

    use bizkit_core::ids::{ProjectId, WorkspaceId};
    use bizkit_core::ops::{Role, TokenLevel};
    use bizkit_feeds::FeedsModule;
    use bizkit_testkit::{ApiResponse, SignedIn, TestApp};
    use http::{Method, StatusCode};
    use serde_json::{Value, json};

    const DAY: Duration = Duration::from_hours(24);

    struct Fixture {
        app: TestApp,
        workspace: WorkspaceId,
        project: ProjectId,
        admin: SignedIn,
        read_token: String,
        other_read_token: String,
    }

    async fn fixture() -> Fixture {
        let app = TestApp::builder().module(FeedsModule::new()).build().await;
        let admin_user = app.seed_user("admin@example.com").await;
        let workspace = app.seed_workspace("acme", &[(admin_user.id, Role::Admin)]).await;
        let project = app.seed_project(workspace, "site").await;
        let admin = app.seed_session(admin_user.id).await;
        let read_token = app.seed_token(workspace, TokenLevel::Read, admin_user.id).await.secret;
        let other_read_token =
            app.seed_token(workspace, TokenLevel::Read, admin_user.id).await.secret;
        Fixture { app, workspace, project, admin, read_token, other_read_token }
    }

    impl Fixture {
        fn base(&self) -> String {
            format!("/api/v1/workspaces/{}/projects/{}/feeds", self.workspace, self.project)
        }

        async fn create(&self, extra: Value) -> Value {
            let mut body = json!({ "name": "Open", "verifier": { "kind": "none" } });
            body.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
            let created = self.admin.client.post(&self.base(), &body).await;
            created.expect(StatusCode::CREATED);
            created.body
        }

        async fn deliver(&self, feed: &Value, body: &str) {
            deliver(&self.app, feed, body).await;
        }

        fn events_path(&self, feed: &Value, query: &str) -> String {
            format!("{}/{}/events{query}", self.base(), feed["id"].as_str().unwrap())
        }

        async fn events(&self, feed: &Value, query: &str) -> ApiResponse {
            self.admin.client.get(&self.events_path(feed, query)).await
        }
    }

    async fn deliver(app: &TestApp, feed: &Value, body: &str) {
        let key = feed["ingest_url"].as_str().unwrap().rsplit('/').next().unwrap().to_owned();
        let path = format!("/in/{key}");
        let sent = app.client().send_raw(Method::POST, &path, &[], body.as_bytes()).await;
        sent.expect(StatusCode::OK);
    }

    fn seqs(page: &ApiResponse) -> Vec<i64> {
        page["items"].as_array().unwrap().iter().map(|e| e["seq"].as_i64().unwrap()).collect()
    }

    #[tokio::test]
    async fn a_long_poll_returns_as_soon_as_an_event_arrives() {
        let f = fixture().await;
        let feed = f.create(json!({})).await;
        let client = f.admin.client.clone();
        let path = f.events_path(&feed, "?after=0&wait=25");
        let started = Instant::now();
        let poll = tokio::spawn(async move { client.get(&path).await });
        tokio::time::sleep(Duration::from_millis(300)).await;
        assert!(!poll.is_finished(), "the poll is waiting");
        f.deliver(&feed, "hello").await;

        let page = poll.await.unwrap();
        page.expect(StatusCode::OK);
        assert_eq!(seqs(&page), [1], "the new event");
        assert_eq!(page["items"][0]["body"], "hello");
        assert_eq!(page["next_cursor"], 1);
        assert!(started.elapsed() < Duration::from_secs(5), "well before the 25 s wait");
    }

    #[tokio::test]
    async fn a_long_poll_with_nothing_new_answers_empty_after_the_wait() {
        let f = fixture().await;
        let feed = f.create(json!({})).await;
        f.deliver(&feed, "one").await;
        let started = Instant::now();
        let page = f.events(&feed, "?after=1&wait=1").await;
        page.expect(StatusCode::OK);
        assert!(started.elapsed() >= Duration::from_millis(900), "waited");
        assert_eq!(seqs(&page), Vec::<i64>::new());
        assert_eq!(page["next_cursor"], 1, "stays at after");
        assert_eq!(page["more"], false);
    }

    #[tokio::test]
    async fn a_long_poll_does_not_wait_when_events_are_ready() {
        let f = fixture().await;
        let feed = f.create(json!({})).await;
        f.deliver(&feed, "one").await;
        let started = Instant::now();
        let page = f.events(&feed, "?after=0&wait=25").await;
        assert_eq!(seqs(&page), [1]);
        assert!(started.elapsed() < Duration::from_secs(3), "no wait");
    }

    #[tokio::test]
    async fn the_alias_waits_too() {
        let f = fixture().await;
        let feed = f.create(json!({})).await;
        let client = f.app.with_token(&f.read_token);
        let path = format!("/api/v1/feeds/{}/events?after=0&wait=25", feed["id"].as_str().unwrap());
        let poll = tokio::spawn(async move { client.get(&path).await });
        tokio::time::sleep(Duration::from_millis(300)).await;
        f.deliver(&feed, "hello").await;
        let page = poll.await.unwrap();
        page.expect(StatusCode::OK);
        assert_eq!(seqs(&page), [1]);
    }

    #[tokio::test]
    async fn a_waiting_request_ends_when_the_server_shuts_down() {
        let f = fixture().await;
        let feed = f.create(json!({})).await;
        let client = f.admin.client.clone();
        let path = f.events_path(&feed, "?after=0&wait=25");
        let started = Instant::now();
        let poll = tokio::spawn(async move { client.get(&path).await });
        tokio::time::sleep(Duration::from_millis(300)).await;
        f.app.platform().begin_shutdown();
        let page = poll.await.unwrap();
        page.expect(StatusCode::OK);
        assert_eq!(seqs(&page), Vec::<i64>::new());
        assert!(started.elapsed() < Duration::from_secs(3), "ended at once");
    }

    #[tokio::test]
    async fn a_poll_that_waits_does_not_block_ingest_or_other_reads() {
        let f = fixture().await;
        let feed = f.create(json!({})).await;
        let pollers: Vec<_> = (0..12)
            .map(|_| {
                let client = f.admin.client.clone();
                let path = f.events_path(&feed, "?after=0&wait=25");
                tokio::spawn(async move { client.get(&path).await })
            })
            .collect();
        tokio::time::sleep(Duration::from_millis(300)).await;
        let started = Instant::now();
        f.admin.client.get(&f.base()).await.expect(StatusCode::OK);
        f.deliver(&feed, "x").await;
        for poll in pollers {
            assert_eq!(seqs(&poll.await.unwrap()), [1], "every waiter wakes");
        }
        assert!(started.elapsed() < Duration::from_secs(5), "more waiters than connections");
    }

    #[tokio::test]
    async fn wait_is_capped_at_25_and_at_10_for_mcp() {
        let f = fixture().await;
        let feed = f.create(json!({})).await;
        f.admin
            .client
            .get(&f.events_path(&feed, "?wait=26"))
            .await
            .expect(StatusCode::UNPROCESSABLE_ENTITY);

        let started = Instant::now();
        let called = f
            .app
            .mcp(Some(&f.read_token))
            .call_tool(
                "feeds_events_list",
                json!({ "project_id": f.project, "feed_id": feed["id"], "wait": 25 }),
            )
            .await;
        let elapsed = started.elapsed();
        assert_eq!(called["structuredContent"]["items"], json!([]), "{called}");
        assert!(elapsed >= Duration::from_secs(9), "waited the cap: {elapsed:?}");
        assert!(elapsed < Duration::from_secs(15), "not the 25 s asked: {elapsed:?}");
    }

    async fn put_cursor(f: &Fixture, client: &bizkit_testkit::SpecClient, feed: &Value, seq: i64) {
        let path = format!("{}/{}/cursor", f.base(), feed["id"].as_str().unwrap());
        let put = client.put(&path, &json!({ "seq": seq })).await;
        put.expect(StatusCode::OK);
        assert_eq!(put["seq"], seq);
    }

    #[tokio::test]
    async fn stored_cursors_belong_to_the_token_or_user_that_put_them() {
        let f = fixture().await;
        let feed = f.create(json!({})).await;
        for n in 1..=4 {
            f.deliver(&feed, &format!("e{n}")).await;
        }
        let one = f.app.with_token(&f.read_token);
        let two = f.app.with_token(&f.other_read_token);
        let stored = "?cursor=stored";
        let path = f.events_path(&feed, stored);

        let none = one.get(&path).await;
        none.expect(StatusCode::OK);
        assert_eq!(seqs(&none), [1, 2, 3, 4], "no cursor reads from the start");
        assert_eq!(none["cursor"], 0, "and says so");

        put_cursor(&f, &one, &feed, 2).await;
        put_cursor(&f, &f.admin.client, &feed, 3).await;
        let mine = one.get(&path).await;
        assert_eq!(seqs(&mine), [3, 4]);
        assert_eq!(mine["cursor"], 2);
        assert_eq!(seqs(&two.get(&path).await), [1, 2, 3, 4], "another token has its own");
        let session = f.admin.client.get(&path).await;
        assert_eq!(seqs(&session), [4], "a session has its own");
        assert_eq!(session["cursor"], 3);

        assert_eq!(seqs(&one.get(&path).await), [3, 4], "reading did not move it");
        let plain = f.events(&feed, "").await;
        assert!(plain.body.get("cursor").is_none(), "no cursor field without cursor=stored");
        put_cursor(&f, &one, &feed, 4).await;
        assert_eq!(seqs(&one.get(&path).await), Vec::<i64>::new(), "replaced");
    }

    #[tokio::test]
    async fn cursor_input_is_checked() {
        let f = fixture().await;
        let feed = f.create(json!({})).await;
        let both = f.events(&feed, "?after=1&cursor=stored").await;
        both.expect(StatusCode::UNPROCESSABLE_ENTITY);
        f.events(&feed, "?cursor=other").await.expect(StatusCode::UNPROCESSABLE_ENTITY);
        let path = format!("{}/{}/cursor", f.base(), feed["id"].as_str().unwrap());
        let reader = f.app.with_token(&f.read_token);
        reader.put(&path, &json!({ "seq": -1 })).await.expect(StatusCode::UNPROCESSABLE_ENTITY);
        let gone = format!("{}/{}/cursor", f.base(), "0190d3a0-0000-7000-8000-000000000000");
        reader.put(&gone, &json!({ "seq": 1 })).await.expect(StatusCode::NOT_FOUND);
        f.app.client().put(&path, &json!({ "seq": 1 })).await.expect(StatusCode::UNAUTHORIZED);
    }

    #[tokio::test]
    async fn retention_count_keeps_the_newest_events() {
        let f = fixture().await;
        let feed = f.create(json!({ "retention_count": 3 })).await;
        assert_eq!(feed["retention_count"], 3);
        assert_eq!(feed["retention_days"], Value::Null);
        for n in 1..=5 {
            f.deliver(&feed, &format!("e{n}")).await;
        }
        let page = f.events(&feed, "").await;
        assert_eq!(seqs(&page), [3, 4, 5]);
        assert_eq!(page["oldest_seq"], 3, "oldest reflects the prune");
    }

    #[tokio::test]
    async fn retention_days_prunes_old_events_when_the_periodic_job_runs() {
        let f = fixture().await;
        let feed = f.create(json!({ "retention_days": 2 })).await;
        f.deliver(&feed, "old").await;
        f.app.clock.advance(DAY);
        f.deliver(&feed, "day one").await;
        f.app.clock.advance(DAY + Duration::from_secs(120));
        f.app.run_jobs().await;
        assert_eq!(seqs(&f.events(&feed, "").await), [2], "the job prunes the first");

        f.app.clock.advance(Duration::from_secs(120));
        f.deliver(&feed, "fresh").await;
        f.app.run_jobs().await;
        let page = f.events(&feed, "").await;
        assert_eq!(seqs(&page), [2, 3], "nothing young is pruned");
        f.app.clock.advance(2 * DAY + Duration::from_secs(60));
        f.app.run_jobs().await;
        assert_eq!(seqs(&f.events(&feed, "").await), Vec::<i64>::new(), "the job prunes the rest");
        assert_eq!(f.events(&feed, "").await["oldest_seq"], Value::Null);
    }

    #[tokio::test]
    async fn age_pruning_leaves_events_alone_until_the_job_runs() {
        let f = fixture().await;
        let feed = f.create(json!({ "retention_days": 1 })).await;
        let other = f.create(json!({})).await;
        f.deliver(&feed, "old").await;
        f.deliver(&other, "kept").await;
        f.app.run_jobs().await;
        f.app.clock.advance(DAY + Duration::from_secs(30));
        assert_eq!(seqs(&f.events(&feed, "").await), [1], "ingest and reads do not prune");
        f.deliver(&feed, "new").await;
        assert_eq!(seqs(&f.events(&feed, "").await), [1, 2], "ingest does not prune");

        f.app.clock.advance(Duration::from_mins(10));
        f.app.run_jobs().await;
        assert_eq!(seqs(&f.events(&feed, "").await), [2], "the job prunes the old event");
        assert_eq!(
            seqs(&f.events(&other, "").await),
            [1],
            "a feed without age retention keeps all"
        );
    }

    #[tokio::test]
    async fn retention_is_changed_cleared_and_checked() {
        let f = fixture().await;
        let feed = f.create(json!({ "retention_days": 5 })).await;
        let path = format!("{}/{}", f.base(), feed["id"].as_str().unwrap());
        let set = f.admin.client.patch(&path, &json!({ "retention_count": 10 })).await;
        set.expect(StatusCode::OK);
        assert_eq!(
            (set["retention_days"].as_i64(), set["retention_count"].as_i64()),
            (Some(5), Some(10))
        );
        let cleared = f.admin.client.patch(&path, &json!({ "retention_days": null })).await;
        assert_eq!(cleared["retention_days"], Value::Null);
        assert_eq!(cleared["retention_count"], 10, "untouched");
        for bad in [
            json!({ "retention_days": 0 }),
            json!({ "retention_days": 366 }),
            json!({ "retention_count": 0 }),
            json!({ "retention_count": 1_000_001 }),
        ] {
            f.admin.client.patch(&path, &bad).await.expect(StatusCode::UNPROCESSABLE_ENTITY);
        }
        let body = json!({ "name": "x", "verifier": { "kind": "none" }, "retention_days": 366 });
        f.admin.client.post(&f.base(), &body).await.expect(StatusCode::UNPROCESSABLE_ENTITY);
    }

    fn resume_point(gone: &ApiResponse) -> i64 {
        assert_eq!(gone.error_code(), Some("gone"));
        gone["oldest_seq"].as_i64().unwrap()
    }

    #[tokio::test]
    async fn reading_before_pruned_events_is_410_with_the_oldest_seq() {
        let f = fixture().await;
        let feed = f.create(json!({ "retention_count": 2 })).await;
        for n in 1..=5 {
            f.deliver(&feed, &format!("e{n}")).await;
        }
        let gone = f.events(&feed, "?after=2").await;
        gone.expect(StatusCode::GONE);
        assert_eq!(resume_point(&gone), 4);
        f.events(&feed, "?after=0").await.expect(StatusCode::GONE);
        f.events(&feed, "?after=2&wait=1").await.expect(StatusCode::GONE);
        assert_eq!(seqs(&f.events(&feed, "?after=3").await), [4, 5], "saw everything pruned");
        assert_eq!(seqs(&f.events(&feed, "?after=4").await), [5]);
        assert_eq!(seqs(&f.events(&feed, "?after=9").await), Vec::<i64>::new(), "ahead is fine");
        assert_eq!(seqs(&f.events(&feed, "").await), [4, 5], "no position starts at the oldest");

        let reader = f.app.with_token(&f.read_token);
        let path = f.events_path(&feed, "?cursor=stored");
        assert_eq!(seqs(&reader.get(&path).await), [4, 5], "no stored cursor: no 410");
        put_cursor(&f, &reader, &feed, 1).await;
        reader.get(&path).await.expect(StatusCode::GONE);
        put_cursor(&f, &reader, &feed, 3).await;
        assert_eq!(seqs(&reader.get(&path).await), [4, 5]);
    }

    #[tokio::test]
    async fn fresh_and_fully_pruned_feeds_follow_the_same_rule() {
        let f = fixture().await;
        let fresh = f.create(json!({})).await;
        for query in ["", "?after=0", "?after=5", "?after=0&wait=1"] {
            let page = f.events(&fresh, query).await;
            page.expect(StatusCode::OK);
            assert_eq!(page["oldest_seq"], Value::Null, "empty");
        }

        let aging = f.create(json!({ "retention_days": 1 })).await;
        for n in 1..=3 {
            f.deliver(&aging, &format!("e{n}")).await;
        }
        f.app.clock.advance(2 * DAY);
        f.app.run_jobs().await;
        let emptied = f.events(&aging, "").await;
        emptied.expect(StatusCode::OK);
        assert_eq!(emptied["oldest_seq"], Value::Null, "all events pruned");
        f.events(&aging, "?after=3").await.expect(StatusCode::OK);
        let gone = f.events(&aging, "?after=1").await;
        gone.expect(StatusCode::GONE);
        assert_eq!(resume_point(&gone), 4, "the next event's seq");
    }
}
