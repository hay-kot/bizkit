//! Sequence conversion: runs credited when the contact's analytics person
//! reaches the sequence's goal, through analytics ingest end to end.

#[cfg(test)]
mod conversion {
    use std::time::Duration;

    use bizkit_analytics::Analytics;
    use bizkit_core::time::Day;
    use bizkit_mailing::Mailing;
    use bizkit_testkit::{Manifest, Persona, SpecClient, TestApp};
    use http::{Method, StatusCode};
    use serde_json::{Value, json};

    /// No converted runs.
    const NONE: [(String, bool); 0] = [];

    struct Setup {
        app: TestApp,
        team: Manifest,
        admin: SpecClient,
        member: SpecClient,
    }

    fn id(value: &Value) -> &str {
        value["id"].as_str().unwrap()
    }

    async fn setup() -> Setup {
        let app =
            TestApp::builder().module(Analytics::manual_flush()).module(Mailing).build().await;
        let team = app.seed(Persona::Team, "conversion").await;
        let admin = app.with_session(&team.accounts["admin"].session_token);
        let member = app.with_session(&team.accounts["member"].session_token);
        let s = Setup { app, team, admin, member };
        for project in ["site", "app"] {
            s.admin
                .post(&s.analytics("site"), &json!({"project_id": s.project(project)}))
                .await
                .expect(StatusCode::CREATED);
        }
        s
    }

    impl Setup {
        fn workspace(&self) -> String {
            format!("/api/v1/workspaces/{}", self.team.workspaces["main"].id)
        }

        fn ws(&self) -> String {
            format!("{}/mailing", self.workspace())
        }

        fn analytics(&self, rest: &str) -> String {
            format!("{}/analytics/{rest}", self.workspace())
        }

        fn project(&self, slug: &str) -> String {
            self.team.projects[slug].id.to_string()
        }

        fn today(&self) -> Day {
            Day::of(self.app.app().platform().now())
        }

        async fn goal(&self, project: &str, event: &str) -> String {
            let body = json!({"project_id": self.project(project), "name": event, "kind": "event", "match": event});
            let goal: Value = self
                .admin
                .post(&self.analytics("goals"), &body)
                .await
                .expect(StatusCode::CREATED)
                .json();
            id(&goal).to_owned()
        }

        /// A two-step sequence on a new list of the site project, counting `goal`.
        async fn sequence(&self, goal: &str) -> Value {
            let list: Value = self
                .admin
                .post(
                    &format!("{}/lists", self.ws()),
                    &json!({"name": "Newsletter", "project_id": self.project("site"), "double_opt_in": false}),
                )
                .await
                .expect(StatusCode::CREATED)
                .json();
            let steps = json!([
                {"delay_hours": 0, "subject": "Welcome", "body_md": "Hi"},
                {"delay_hours": 24, "subject": "Day one", "body_md": "Tips"},
            ]);
            let body = json!({"list_id": id(&list), "name": "Welcome", "trigger": "on_join", "steps": steps, "goal_id": goal});
            let mut sequence: Value = self
                .member
                .post(&format!("{}/sequences", self.ws()), &body)
                .await
                .expect(StatusCode::CREATED)
                .json();
            sequence["list"] = list;
            sequence
        }

        async fn subscribe(&self, sequence: &Value, email: &str) {
            let path = format!("{}/lists/{}/contacts", self.ws(), id(&sequence["list"]));
            self.member.post(&path, &json!({"email": email})).await.expect(StatusCode::CREATED);
            self.app.drain_jobs().await;
        }

        /// Server events for the site project, then every job they cause.
        async fn ingest(&self, project: &str, events: Value) {
            self.admin
                .post(
                    &self.analytics("events"),
                    &json!({"project_id": self.project(project), "events": events}),
                )
                .await
                .expect(StatusCode::OK);
            self.app.flush().await;
            self.app.drain_jobs().await;
        }

        /// `user` identifies with `email` and fires `event`.
        async fn reach(&self, user: &str, email: &str, event: &str) {
            self.ingest(
                "site",
                json!([
                    {"name": "$identify", "user_id": user, "traits": {"email": email}},
                    {"name": event, "user_id": user},
                ]),
            )
            .await;
        }

        async fn report(&self, sequence: &Value, from: Day, to: Day) -> Value {
            self.member
                .get(&format!(
                    "{}/sequences/{}/report?from={from}&to={to}",
                    self.ws(),
                    id(sequence)
                ))
                .await
                .expect(StatusCode::OK)
                .json()
        }

        async fn converted(&self, sequence: &Value) -> Vec<(String, bool)> {
            let page: Value = self
                .member
                .get(&format!(
                    "{}/sequences/{}/enrollments?converted=true",
                    self.ws(),
                    id(sequence)
                ))
                .await
                .expect(StatusCode::OK)
                .json();
            page["items"]
                .as_array()
                .unwrap()
                .iter()
                .map(|e| (e["email"].as_str().unwrap().to_owned(), e["converted_at"].is_string()))
                .collect()
        }
    }

    #[tokio::test]
    async fn a_run_converts_once_when_its_contact_reaches_the_goal() {
        let s = setup().await;
        let goal = s.goal("site", "signup").await;
        let sequence = s.sequence(&goal).await;
        assert_eq!(
            (sequence["goal_id"].as_str(), sequence["goal_window_days"].as_u64()),
            (Some(goal.as_str()), Some(30))
        );
        let day1 = s.today();
        s.subscribe(&sequence, "ada@example.com").await;
        s.subscribe(&sequence, "bob@example.com").await;

        s.reach("ada", " Ada@Example.com ", "signup").await;
        s.reach("cy", "cy@example.com", "signup").await;
        s.ingest("site", json!([{"name": "signup", "anon_id": "anon-1"}])).await;
        s.reach("bob", "bob@example.com", "pricing_viewed").await;

        let report = s.report(&sequence, day1, day1).await;
        assert_eq!(report["totals"]["started"], 2);
        assert_eq!(
            report["totals"]["converted"], 1,
            "ada only: cy isn't enrolled, bob missed the goal"
        );
        assert_eq!(report["series"][0]["converted"], 1);
        assert_eq!(report["steps"][0]["converted"], 1, "the welcome mail was the last touch");
        assert_eq!(report["steps"][1]["converted"], 0);
        assert_eq!(s.converted(&sequence).await, [("ada@example.com".to_owned(), true)]);

        s.app.clock.advance(Duration::from_hours(25));
        s.app.drain_jobs().await;
        s.reach("ada", "ada@example.com", "signup").await;
        let later = s.report(&sequence, day1, s.today()).await;
        assert_eq!(later["totals"]["converted"], 1, "a run converts once");
        assert_eq!(later["steps"][0]["converted"], 1, "the first conversion keeps its step");
    }

    #[tokio::test]
    async fn only_goals_after_entry_and_within_the_window_count() {
        let s = setup().await;
        let goal = s.goal("site", "signup").await;
        let sequence = s.sequence(&goal).await;
        s.reach("ada", "ada@example.com", "signup").await;
        s.subscribe(&sequence, "ada@example.com").await;
        s.subscribe(&sequence, "bob@example.com").await;
        let day1 = s.today();
        assert_eq!(s.report(&sequence, day1, day1).await["totals"]["converted"], 0, "before entry");

        let path = format!("{}/sequences/{}", s.ws(), id(&sequence));
        s.member.patch(&path, &json!({"goal_window_days": 2})).await.expect(StatusCode::OK);
        s.app.clock.advance(Duration::from_hours(25));
        s.app.drain_jobs().await;
        s.reach("ada", "ada@example.com", "signup").await;
        s.app.clock.advance(Duration::from_hours(48));
        s.app.drain_jobs().await;
        s.reach("bob", "bob@example.com", "signup").await;

        let report = s.report(&sequence, day1, s.today()).await;
        assert_eq!(report["totals"]["converted"], 1, "ada in the window, bob after it");
        assert_eq!(report["steps"][1]["converted"], 1, "ada's last mail was day one's");
        assert_eq!(s.converted(&sequence).await, [("ada@example.com".to_owned(), true)]);

        s.member.patch(&path, &json!({"goal_window_days": 1})).await.expect(StatusCode::OK);
        let shorter = s.report(&sequence, day1, s.today()).await;
        assert_eq!(shorter["totals"]["converted"], 0, "ada converted after a day");
        assert_eq!(s.converted(&sequence).await, NONE);
        s.member.patch(&path, &json!({"goal_window_days": 2})).await.expect(StatusCode::OK);
        assert_eq!(s.converted(&sequence).await.len(), 1, "the wider window shows it again");

        let other = s.goal("site", "upgrade").await;
        s.member.patch(&path, &json!({"goal_id": other})).await.expect(StatusCode::OK);
        s.member.patch(&path, &json!({"goal_id": goal})).await.expect(StatusCode::OK);
        assert_eq!(s.converted(&sequence).await, NONE, "a goal change starts over");
    }

    #[tokio::test]
    async fn other_projects_goals_mailing_off_and_erase_leave_no_conversion() {
        let s = setup().await;
        let goal = s.goal("site", "signup").await;
        let sequence = s.sequence(&goal).await;
        let day1 = s.today();
        s.subscribe(&sequence, "ada@example.com").await;
        s.subscribe(&sequence, "bob@example.com").await;

        s.ingest(
            "app",
            json!([
                {"name": "$identify", "user_id": "ada", "traits": {"email": "ada@example.com"}},
                {"name": "signup", "user_id": "ada"},
            ]),
        )
        .await;
        assert_eq!(
            s.report(&sequence, day1, day1).await["totals"]["converted"],
            0,
            "no goal there"
        );

        let ws = s.team.workspaces["main"].id;
        s.app.turn_off(ws, "mailing").await;
        s.reach("ada", "ada@example.com", "signup").await;
        s.admin
            .send(
                Method::PUT,
                &format!("{}/features", s.workspace()),
                Some(&json!({"disabled": []})),
            )
            .await
            .expect(StatusCode::OK);
        assert_eq!(
            s.report(&sequence, day1, day1).await["totals"]["converted"],
            0,
            "mailing was off"
        );

        s.reach("bob", "bob@example.com", "signup").await;
        assert_eq!(s.report(&sequence, day1, day1).await["totals"]["converted"], 1);
        s.admin
            .post(&format!("{}/addresses/erase", s.ws()), &json!({"email": "bob@example.com"}))
            .await
            .expect(StatusCode::OK);
        assert_eq!(s.report(&sequence, day1, day1).await["totals"]["converted"], 0, "erased");
    }

    #[tokio::test]
    async fn the_goal_must_be_an_analytics_goal_of_the_lists_project() {
        let s = setup().await;
        let site = s.goal("site", "signup").await;
        let other = s.goal("app", "signup").await;
        let sequence = s.sequence(&site).await;
        let path = format!("{}/sequences/{}", s.ws(), id(&sequence));
        for bad in [json!({"goal_id": other}), json!({"goal_id": "not-a-goal"})] {
            s.member.patch(&path, &bad).await.expect(StatusCode::UNPROCESSABLE_ENTITY);
        }
        for days in [0, 91] {
            s.member
                .patch(&path, &json!({"goal_window_days": days}))
                .await
                .expect(StatusCode::UNPROCESSABLE_ENTITY);
        }
        let kept: Value =
            s.member.patch(&path, &json!({"name": "Renamed"})).await.expect(StatusCode::OK).json();
        assert_eq!(kept["goal_id"], site.as_str(), "absent keeps the goal");
        s.admin
            .send(Method::DELETE, &s.analytics(&format!("goals/{site}")), None)
            .await
            .expect(StatusCode::NO_CONTENT);
        let stale = json!({"goal_id": site, "name": "Renamed again"});
        s.member.patch(&path, &stale).await.expect(StatusCode::OK);
        let cleared: Value =
            s.member.patch(&path, &json!({"goal_id": null})).await.expect(StatusCode::OK).json();
        assert_eq!(cleared["goal_id"], Value::Null);
    }
}
