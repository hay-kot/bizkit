//! Insights through the API: every view of `insights.query` over a small
//! known data set, the filter operators, and saved insights and dashboards.

#[cfg(test)]
mod insights {
    use bizkit_analytics::Analytics;
    use bizkit_analytics::testing::project_pool;
    use bizkit_testkit::{Manifest, Persona, SpecClient, TestApp};
    use std::time::Duration;

    use http::StatusCode;
    use serde_json::{Value, json};

    const DAY1: &str = "2026-01-01";
    const DAY1_MS: i64 = 1_767_225_600_000;
    const DAY2: &str = "2026-01-02";

    struct Setup {
        app: TestApp,
        team: Manifest,
        admin: SpecClient,
        member: SpecClient,
    }

    async fn setup() -> Setup {
        let app = TestApp::builder().module(Analytics::manual_flush()).build().await;
        let team = app.seed(Persona::Team, "insights").await;
        let admin = app.with_session(&team.accounts["admin"].session_token);
        let member = app.with_session(&team.accounts["member"].session_token);
        let s = Setup { app, team, admin, member };
        s.admin
            .post(&s.path("site"), &json!({"project_id": s.project()}))
            .await
            .expect(StatusCode::CREATED);
        s
    }

    impl Setup {
        fn project(&self) -> String {
            self.team.projects["site"].id.to_string()
        }

        fn path(&self, rest: &str) -> String {
            format!("/api/v1/workspaces/{}/analytics/{rest}", self.team.workspaces["main"].id)
        }

        async fn ingest(&self, events: Value) {
            self.admin
                .post(
                    &self.path("events"),
                    &json!({"project_id": self.project(), "events": events}),
                )
                .await
                .expect(StatusCode::OK);
            self.app.flush().await;
        }

        /// Ada (pro, 2 tokens) creates 6 workspaces, Bob (free, 0 tokens)
        /// 2, an anonymous browser 1 and a cookieless visitor 1. Cy (free,
        /// tokens sent as text) only views a page; Dee (1 token) has no
        /// events.
        async fn people(&self) {
            let mut events = vec![
                json!({"name": "$identify", "user_id": "ada", "traits": {"plan": "pro", "api_tokens": 2}}),
                json!({"name": "$identify", "user_id": "bob", "traits": {"plan": "free", "api_tokens": 0}}),
                json!({"name": "$identify", "user_id": "cy", "traits": {"plan": "free", "api_tokens": "3"}}),
                json!({"name": "$identify", "user_id": "dee", "traits": {"api_tokens": 1}}),
                json!({"name": "pageview", "user_id": "cy", "url": "https://x.test/"}),
                json!({"name": "workspace_created", "anon_id": "anon-1"}),
            ];
            for n in 1..=6 {
                events.push(json!({"name": "workspace_created", "user_id": "ada",
                                   "props": {"plan": "pro", "n": n}}));
            }
            for _ in 0..2 {
                events.push(json!({"name": "workspace_created", "user_id": "bob",
                                   "props": {"plan": "free", "n": "9"}}));
            }
            self.ingest(Value::Array(events)).await;
            let pool =
                project_pool(self.app.data_dir(), self.team.projects["site"].id).await.unwrap();
            let workspace_id = self.team.workspaces["main"].id.to_string();
            let project_id = self.project();
            sqlx::query(
                "INSERT INTO analytics_events (workspace_id, project_id, ts, day, name, visitor, person, props, source)
                 VALUES (?, ?, ?, ?, 'workspace_created', 7, ?, '{\"plan\":null}', 'web')",
            )
            .bind(&workspace_id)
            .bind(&project_id)
            .bind(DAY1_MS)
            .bind(DAY1)
            .bind(format!("v:{DAY1}:7"))
            .execute(&pool)
            .await
            .unwrap();
        }

        async fn query(&self, query: Value) -> Value {
            self.query_range(DAY1, DAY1, query).await
        }

        async fn query_range(&self, from: &str, to: &str, query: Value) -> Value {
            let body =
                json!({"project_id": self.project(), "from": from, "to": to, "query": query});
            self.member
                .post(&self.path("insights/query"), &body)
                .await
                .expect(StatusCode::OK)
                .json()
        }

        async fn compared(&self, from: &str, to: &str, query: Value) -> Value {
            let body = json!({"project_id": self.project(), "from": from, "to": to,
                              "query": query, "compare": true});
            self.member
                .post(&self.path("insights/query"), &body)
                .await
                .expect(StatusCode::OK)
                .json()
        }

        async fn value(&self, query: Value) -> f64 {
            self.query(query).await["value"].as_f64().unwrap()
        }
    }

    fn created(extra: &Value) -> Value {
        let mut query = json!({"kind": "events", "event": "workspace_created"});
        query.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
        query
    }

    fn rows(result: &Value) -> Vec<(Value, f64)> {
        result["rows"]
            .as_array()
            .unwrap()
            .iter()
            .map(|row| (row["value"].clone(), row["result"].as_f64().unwrap()))
            .collect()
    }

    /// A breakdown row's point values: `value` names a top value (null for
    /// "not set"), or `"other"` for the rest.
    fn points_of(result: &Value, value: &Value) -> Vec<f64> {
        let row = if value == "other" {
            &result["other"]
        } else {
            result["rows"].as_array().unwrap().iter().find(|row| &row["value"] == value).unwrap()
        };
        row["points"].as_array().unwrap().iter().map(|p| p["value"].as_f64().unwrap()).collect()
    }

    #[tokio::test]
    async fn series_count_events_and_people() {
        let s = setup().await;
        s.people().await;
        let total = s.query(created(&json!({}))).await;
        assert_eq!(total["view"], "series");
        assert_eq!(total["interval"], "hour");
        assert_eq!(total["value"], 10.0);
        let points = total["points"].as_array().unwrap();
        assert_eq!(points.len(), 24);
        let summed: f64 = points.iter().map(|p| p["value"].as_f64().unwrap()).sum();
        assert_eq!(summed, 10.0);
        assert_eq!(total["raw_since"], Value::Null);

        assert_eq!(s.value(created(&json!({"measure": "users"}))).await, 4.0, "cookieless counts");

        let share = s.query(created(&json!({"measure": "share"}))).await;
        assert_eq!(share["active"], 4, "ada, bob, the anonymous browser and cy; not cookieless");
        assert_eq!(share["value"], 0.75);
    }

    #[tokio::test]
    async fn per_user_buckets_identified_people() {
        let s = setup().await;
        s.people().await;
        let result = s.query(created(&json!({"measure": "per_user"}))).await;
        assert_eq!(result["view"], "distribution");
        assert_eq!(result["users"], 3);
        assert_eq!(
            result["buckets"],
            json!([
                {"times": 1, "or_more": false, "users": 1},
                {"times": 2, "or_more": false, "users": 1},
                {"times": 3, "or_more": false, "users": 0},
                {"times": 4, "or_more": false, "users": 0},
                {"times": 5, "or_more": true, "users": 1},
            ])
        );
    }

    #[tokio::test]
    async fn filter_operators() {
        let s = setup().await;
        s.people().await;
        let with = |filter: Value| created(&json!({"filters": [filter]}));
        assert_eq!(s.value(with(json!({"key": "plan", "op": "is", "value": "pro"}))).await, 6.0);
        assert_eq!(
            s.value(with(json!({"key": "plan", "op": "is_not", "value": "pro"}))).await,
            4.0,
            "bob's 2, and the 2 without a plan"
        );
        assert_eq!(
            s.value(with(json!({"key": "n", "op": "gt", "value": 4}))).await,
            2.0,
            "bob's text \"9\" never compares"
        );
        assert_eq!(s.value(with(json!({"key": "n", "op": "lt", "value": "2.5"}))).await, 2.0);
        assert_eq!(
            s.value(with(json!({"key": "plan", "op": "is_set"}))).await,
            8.0,
            "a null plan is not set"
        );
        let both = created(&json!({"filters": [
            {"key": "plan", "op": "is", "value": "pro"},
            {"key": "n", "op": "is", "value": 3},
        ]}));
        assert_eq!(s.value(both).await, 1.0, "filters all match");
        let as_text = created(&json!({"filters": [{"key": "n", "op": "is", "value": "3.0"}]}));
        assert_eq!(s.value(as_text).await, 1.0, "numbers compare as numbers");
        let nine = created(&json!({"filters": [{"key": "n", "op": "is", "value": 9}]}));
        assert_eq!(s.value(nine).await, 2.0, "bob's text \"9\" matches as text");
    }

    #[tokio::test]
    async fn breakdowns_by_property_and_trait() {
        let s = setup().await;
        s.people().await;
        let by_prop =
            s.query(created(&json!({"breakdown": {"source": "property", "key": "plan"}}))).await;
        assert_eq!(by_prop["view"], "breakdown");
        assert_eq!(by_prop["value"], 10.0);
        assert_eq!(rows(&by_prop), [(json!("pro"), 6.0), (json!("free"), 2.0), (Value::Null, 2.0)]);
        assert_eq!(by_prop["other"], Value::Null);

        let by_trait = s
            .query(created(
                &json!({"measure": "users", "breakdown": {"source": "trait", "key": "plan"}}),
            ))
            .await;
        assert_eq!(
            rows(&by_trait),
            [(Value::Null, 2.0), (json!("free"), 1.0), (json!("pro"), 1.0)],
            "the anonymous and cookieless people have no traits"
        );

        let share = s
            .query(created(
                &json!({"measure": "share", "breakdown": {"source": "trait", "key": "plan"}}),
            ))
            .await;
        assert_eq!(share["active"], 4);
        assert_eq!(
            rows(&share),
            [(json!("free"), 0.25), (json!("pro"), 0.25), (Value::Null, 0.25)],
            "cookieless left out"
        );
    }

    #[tokio::test]
    async fn the_rest_of_a_breakdown_is_one_row() {
        let s = setup().await;
        let mut events: Vec<Value> = (0..12)
            .map(|n| json!({"name": "pick", "user_id": "ada", "props": {"k": format!("v{n:02}")}}))
            .collect();
        events.push(json!({"name": "pick", "user_id": "bob", "props": {"k": "v11"}}));
        s.ingest(Value::Array(events)).await;
        let by = json!({"source": "property", "key": "k"});
        let total = s.query(json!({"kind": "events", "event": "pick", "breakdown": by})).await;
        let top = rows(&total);
        assert_eq!(top.len(), 10);
        assert_eq!(top[0], (json!("v11"), 2.0));
        assert_eq!(total["other"]["value"], Value::Null);
        assert_eq!(total["other"]["result"], 2.0, "v09 and v10");
        let other = points_of(&total, &json!("other"));
        assert_eq!(other.len(), 24, "hourly over one day");
        assert_eq!(other.iter().sum::<f64>(), 2.0);
        let all: f64 = top.iter().map(|(value, _)| points_of(&total, value)[0]).sum();
        assert_eq!(all + other[0], 13.0, "the points add up to the hour's events");

        let users = s
            .query(json!({"kind": "events", "event": "pick", "measure": "users", "breakdown": by}))
            .await;
        assert_eq!(users["value"], 2.0);
        assert_eq!(users["other"]["result"], 1.0, "ada once, not once per value");
    }

    /// Day 1: Ada picks pro twice, Bob free once. Day 2: Ada picks pro
    /// again, Cy picks with no plan, Dee only views a page, and Ada's plan
    /// trait becomes team.
    async fn two_days(s: &Setup) {
        s.ingest(json!([
            {"name": "$identify", "user_id": "ada", "traits": {"plan": "pro"}},
            {"name": "$identify", "user_id": "bob", "traits": {"plan": "free"}},
            {"name": "pick", "user_id": "ada", "props": {"plan": "pro"}},
            {"name": "pick", "user_id": "ada", "props": {"plan": "pro"}},
            {"name": "pick", "user_id": "bob", "props": {"plan": "free"}},
        ]))
        .await;
        s.app.clock.advance(Duration::from_hours(24));
        s.ingest(json!([
            {"name": "pick", "user_id": "ada", "props": {"plan": "pro"}},
            {"name": "pick", "user_id": "cy"},
            {"name": "pageview", "user_id": "dee", "url": "https://x.test/"},
            {"name": "$identify", "user_id": "ada", "traits": {"plan": "team"}},
        ]))
        .await;
    }

    #[tokio::test]
    async fn breakdown_points_per_day_and_measure() {
        let s = setup().await;
        two_days(&s).await;
        let pick = |measure: &str, source: &str| {
            json!({"kind": "events", "event": "pick", "measure": measure,
                   "breakdown": {"source": source, "key": "plan"}})
        };
        let total = s.query_range(DAY1, DAY2, pick("total", "property")).await;
        assert_eq!(total["interval"], "day");
        assert_eq!(points_of(&total, &json!("pro")), [2.0, 1.0]);
        assert_eq!(points_of(&total, &json!("free")), [1.0, 0.0], "zero-filled");
        assert_eq!(points_of(&total, &Value::Null), [0.0, 1.0], "not set has points");
        assert_eq!(total["points"], Value::Null);

        let users = s.query_range(DAY1, DAY2, pick("users", "property")).await;
        assert_eq!(points_of(&users, &json!("pro")), [1.0, 1.0], "ada once a day");

        let share = s.query_range(DAY1, DAY2, pick("share", "property")).await;
        assert_eq!(share["active"], 4);
        assert!(
            rows(&share).contains(&(json!("pro"), 0.25)),
            "the range divides by its own active"
        );
        let third = 1.0 / 3.0;
        assert_eq!(
            points_of(&share, &json!("pro")),
            [0.5, third],
            "each day divides by its own active people: ada and bob, then ada, cy and dee"
        );

        let by_trait = s.query_range(DAY1, DAY2, pick("total", "trait")).await;
        assert_eq!(
            points_of(&by_trait, &json!("team")),
            [2.0, 1.0],
            "past events take the current trait"
        );
        assert_eq!(points_of(&by_trait, &json!("free")), [1.0, 0.0]);

        let hourly = s.query_range(DAY2, DAY2, pick("total", "property")).await;
        assert_eq!(hourly["interval"], "hour");
        let pro = points_of(&hourly, &json!("pro"));
        assert_eq!((pro.len(), pro[0]), (24, 1.0));
    }

    #[tokio::test]
    async fn compare_measures_the_days_just_before() {
        let s = setup().await;
        two_days(&s).await;
        let pick = |extra: Value| {
            let mut query = json!({"kind": "events", "event": "pick"});
            query.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
            query
        };
        let previous = |value: f64| json!({"from": DAY1, "to": DAY1, "value": value});

        let total = s.compared(DAY2, DAY2, pick(json!({}))).await;
        assert_eq!(total["value"], 2.0);
        assert_eq!(total["previous"], previous(3.0));

        let by_plan = pick(json!({"breakdown": {"source": "property", "key": "plan"}}));
        let breakdown = s.compared(DAY2, DAY2, by_plan).await;
        assert_eq!(breakdown["previous"], previous(3.0));

        let per_user = s.compared(DAY2, DAY2, pick(json!({"measure": "per_user"}))).await;
        assert_eq!(per_user["users"], 2, "ada and cy");
        assert_eq!(per_user["previous"], previous(2.0), "ada and bob");

        let lifecycle = s.compared(DAY2, DAY2, pick(json!({"measure": "lifecycle"}))).await;
        assert_eq!(lifecycle["previous"], previous(2.0));

        let plain = s.query_range(DAY2, DAY2, pick(json!({}))).await;
        assert!(plain.get("previous").is_none(), "only when asked: {plain}");
    }

    #[tokio::test]
    async fn compare_skips_views_without_a_change() {
        let s = setup().await;
        two_days(&s).await;
        let queries = [
            json!({"kind": "people"}),
            json!({"kind": "people", "breakdown": {"source": "trait", "key": "plan"}}),
            json!({"kind": "funnel", "steps": [{"kind": "event", "match": "pick"}, {"kind": "page", "match": "/"}]}),
            json!({"kind": "retention"}),
        ];
        for query in queries {
            let result = s.compared(DAY2, DAY2, query).await;
            assert!(result.get("previous").is_none(), "{result}");
        }
    }

    #[tokio::test]
    async fn compare_before_raw_retention_has_no_value() {
        let s = setup().await;
        two_days(&s).await;
        let query = json!({"kind": "events", "event": "pick"});
        let result = s.compared("2025-11-01", DAY2, query).await;
        assert_eq!(result["value"], 5.0);
        assert_eq!(
            result["previous"],
            json!({"from": "2025-08-30", "to": "2025-10-31", "value": null}),
            "the 63 days before start before 2025-10-04"
        );
    }

    #[tokio::test]
    async fn lifecycle_compare_needs_whole_raw_buckets() {
        let s = setup().await;
        two_days(&s).await;
        let lifecycle = json!({"kind": "events", "event": "pick", "measure": "lifecycle",
                               "interval": "day"});
        let series = json!({"kind": "events", "event": "pick", "interval": "day"});
        // The 45 days before start on the oldest raw day, 2025-10-04, so the
        // earlier lifecycle can't classify its first day.
        let cut = s.compared("2025-11-18", DAY1, lifecycle).await;
        assert_eq!(
            cut["previous"],
            json!({"from": "2025-10-04", "to": "2025-11-17", "value": null})
        );
        let counted = s.compared("2025-11-18", DAY1, series).await;
        assert_eq!(counted["previous"]["value"], 0.0, "a series needs only its own days");
    }

    #[tokio::test]
    async fn lifecycle_compare_ends_before_the_first_week() {
        let s = setup().await;
        two_days(&s).await;
        let weekly = json!({"kind": "events", "event": "pick", "measure": "lifecycle",
                            "interval": "week"});
        // Thursday 2026-01-01 starts in the week of Monday 2025-12-29.
        let result = s.compared(DAY1, DAY2, weekly).await;
        assert_eq!(result["previous"]["from"], "2025-12-27");
        assert_eq!(result["previous"]["to"], "2025-12-28", "the Sunday before");
        assert_eq!(result["previous"]["value"], 0.0, "nobody is counted twice");
    }

    /// Ada and Bob pick on Thursday 2026-01-01, Ada on Monday 2026-01-05
    /// and Bob on Sunday 2026-02-01.
    async fn weeks_apart(s: &Setup) {
        let pick = |user: &str, plan: &str| json!({"name": "pick", "user_id": user, "props": {"plan": plan}});
        s.ingest(json!([pick("ada", "pro"), pick("bob", "free")])).await;
        s.app.clock.advance(Duration::from_hours(24 * 4));
        s.ingest(json!([pick("ada", "pro")])).await;
        // Keeps the member's session, which lasts 30 days from its last use.
        s.query(json!({"kind": "people"})).await;
        s.app.clock.advance(Duration::from_hours(24 * 27));
        s.ingest(json!([pick("bob", "free")])).await;
    }

    fn starts_of(points: &Value) -> Vec<String> {
        points
            .as_array()
            .unwrap()
            .iter()
            .map(|p| p["start"].as_str().unwrap().split_once('T').unwrap().0.to_owned())
            .collect()
    }

    fn values_of(points: &Value) -> Vec<f64> {
        points.as_array().unwrap().iter().map(|p| p["value"].as_f64().unwrap()).collect()
    }

    #[tokio::test]
    async fn weeks_and_months_follow_the_calendar() {
        let s = setup().await;
        weeks_apart(&s).await;
        let pick = json!({"kind": "events", "event": "pick"});
        let weekly = s.query_range(DAY1, "2026-02-01", pick.clone()).await;
        assert_eq!(weekly["interval"], "week", "32 days pick weeks");
        assert_eq!(
            starts_of(&weekly["points"]),
            ["2025-12-29", "2026-01-05", "2026-01-12", "2026-01-19", "2026-01-26"],
            "Mondays, the first before the range"
        );
        assert_eq!(values_of(&weekly["points"]), [2.0, 1.0, 0.0, 0.0, 1.0]);

        let mut monthly = pick.clone();
        monthly["interval"] = json!("month");
        let monthly = s.query_range(DAY1, "2026-02-01", monthly).await;
        assert_eq!(starts_of(&monthly["points"]), ["2026-01-01", "2026-02-01"]);
        assert_eq!(values_of(&monthly["points"]), [3.0, 1.0]);

        let mut users = pick.clone();
        users["measure"] = json!("users");
        users["interval"] = json!("month");
        let users = s.query_range(DAY1, "2026-02-01", users).await;
        assert_eq!(values_of(&users["points"]), [2.0, 1.0], "a person counts once a month");

        let mut edge = pick.clone();
        edge["interval"] = json!("week");
        let edge = s.query_range("2026-01-02", "2026-01-31", edge).await;
        assert_eq!(
            values_of(&edge["points"])[..2],
            [0.0, 1.0],
            "the first week counts only days in the range"
        );
        assert_eq!(edge["value"], 1.0);

        let mut by_plan = pick.clone();
        by_plan["breakdown"] = json!({"source": "property", "key": "plan"});
        let by_plan = s.query_range(DAY1, "2026-02-01", by_plan).await;
        assert_eq!(by_plan["interval"], "week");
        assert_eq!(points_of(&by_plan, &json!("pro")), [1.0, 1.0, 0.0, 0.0, 0.0]);
        assert_eq!(points_of(&by_plan, &json!("free")), [1.0, 0.0, 0.0, 0.0, 1.0]);

        let mut share = pick;
        share["measure"] = json!("share");
        share["interval"] = json!("month");
        let share = s.query_range(DAY1, "2026-02-01", share).await;
        assert_eq!(values_of(&share["points"]), [1.0, 1.0]);
    }

    #[tokio::test]
    async fn hours_take_up_to_seven_days_then_fall_back() {
        let s = setup().await;
        let body = |to: &str, query: Value| json!({"project_id": s.project(), "from": DAY1, "to": to, "query": query});
        let hourly = json!({"kind": "events", "event": "pick", "interval": "hour"});
        let week: Value = s
            .member
            .post(&s.path("insights/query"), &body("2026-01-07", hourly.clone()))
            .await
            .expect(StatusCode::OK)
            .json();
        assert_eq!(week["points"].as_array().unwrap().len(), 7 * 24);
        let fallback: Value = s
            .member
            .post(&s.path("insights/query"), &body("2026-01-08", hourly))
            .await
            .expect(StatusCode::OK)
            .json();
        assert_eq!(fallback["interval"], "day", "8 days fall back to the range's pick");
        for query in [
            json!({"kind": "people", "interval": "day"}),
            json!({"kind": "events", "event": "pick", "measure": "per_user", "interval": "day"}),
        ] {
            s.member
                .post(&s.path("insights/query"), &body(DAY1, query))
                .await
                .expect(StatusCode::UNPROCESSABLE_ENTITY);
        }
    }

    /// Four Thursdays a week apart, from 2026-01-01 (week of Dec 29):
    /// ada every week; bob in weeks 1 and 3; cy only in week 2, plus an
    /// `open` in week 3; a cookieless visitor every week. The clock ends in
    /// week 4 (Jan 22), which is open.
    async fn lifecycle_weeks(s: &Setup) {
        let pick = |user: &str| json!({"name": "pick", "user_id": user, "props": {"plan": "pro"}});
        let weeks = [
            json!([pick("ada"), pick("bob")]),
            json!([pick("ada"), pick("cy")]),
            json!([pick("ada"), pick("bob"), {"name": "open", "user_id": "cy"}]),
            json!([pick("ada")]),
        ];
        let pool = project_pool(s.app.data_dir(), s.team.projects["site"].id).await.unwrap();
        for (n, events) in weeks.into_iter().enumerate() {
            if n > 0 {
                // Keeps the member's session, which lasts 30 days from its last use.
                s.query(json!({"kind": "people"})).await;
                s.app.clock.advance(Duration::from_hours(24 * 7));
            }
            s.ingest(events).await;
            let now = s.app.app().platform().now().0;
            let day = time_of(now);
            sqlx::query(
                "INSERT INTO analytics_events (workspace_id, project_id, ts, day, name, visitor, person, props, source)
                 VALUES (?, ?, ?, ?, 'pick', 7, ?, NULL, 'web')",
            )
            .bind(s.team.workspaces["main"].id.to_string())
            .bind(s.project())
            .bind(now)
            .bind(&day)
            .bind(format!("v:{day}:7"))
            .execute(&pool)
            .await
            .unwrap();
        }
    }

    fn time_of(millis: i64) -> String {
        let at = time::OffsetDateTime::from_unix_timestamp(millis / 1000).unwrap();
        format!("{:04}-{:02}-{:02}", at.year(), u8::from(at.month()), at.day())
    }

    /// Each point as `[new, returning, resurrected, dormant]`, dormant -1
    /// when there is none.
    fn states_of(points: &Value) -> Vec<[i64; 4]> {
        points
            .as_array()
            .unwrap()
            .iter()
            .map(|p| {
                let n = |key: &str| p[key].as_i64().unwrap_or(-1);
                [n("new"), n("returning"), n("resurrected"), n("dormant")]
            })
            .collect()
    }

    #[tokio::test]
    async fn lifecycle_counts_people_by_state() {
        let s = setup().await;
        lifecycle_weeks(&s).await;
        let to = "2026-01-22";
        let weekly =
            json!({"kind": "events", "event": "pick", "measure": "lifecycle", "interval": "week"});
        let result = s.query_range(DAY1, to, weekly.clone()).await;
        assert_eq!(result["view"], "lifecycle");
        assert_eq!(result["interval"], "week");
        assert_eq!(
            starts_of(&result["points"]),
            ["2025-12-29", "2026-01-05", "2026-01-12", "2026-01-19"]
        );
        assert_eq!(
            states_of(&result["points"]),
            [[2, 0, 0, 0], [1, 1, 0, 1], [0, 1, 1, 1], [0, 1, 0, -1]],
            "bob goes dormant then comes back; cy goes dormant; the open week has no dormant"
        );
        assert_eq!(result["value"], 3.0, "the cookieless visitor never counts");
        assert_eq!(result["raw_since"], Value::Null);
        assert_eq!(result["history_since"], "2025-10-24", "90 days before 2026-01-22");

        let clipped = s.query_range("2026-01-05", "2026-01-14", weekly.clone()).await;
        assert_eq!(
            states_of(&clipped["points"]),
            [[1, 1, 0, 1], [0, 1, 1, 1]],
            "the week of Jan 12 reads to its Sunday, so ada and bob's Jan 15 counts"
        );
        assert_eq!(clipped["value"], 3.0, "value covers the same whole weeks");

        let ahead = s.query_range("2026-01-12", "2026-01-31", weekly.clone()).await;
        assert_eq!(
            states_of(&ahead["points"])[1..],
            [[0, 1, 0, -1], [0, 0, 0, -1]],
            "weeks that haven't ended have no dormant"
        );

        let mut filtered = weekly.clone();
        filtered["filters"] = json!([{"key": "plan", "op": "is", "value": "free"}]);
        let none = s.query_range(DAY1, to, filtered).await;
        assert_eq!(states_of(&none["points"])[0], [0, 0, 0, 0]);

        let any = s
            .query_range(
                DAY1,
                to,
                json!({"kind": "events", "measure": "lifecycle", "interval": "week"}),
            )
            .await;
        assert_eq!(
            states_of(&any["points"])[2],
            [0, 2, 1, 0],
            "with any event, cy's open in week 3 keeps cy returning"
        );

        let mut monthly = weekly.clone();
        monthly["interval"] = json!("month");
        let monthly = s.query_range(DAY1, to, monthly).await;
        assert_eq!(starts_of(&monthly["points"]), ["2026-01-01"]);
        assert_eq!(states_of(&monthly["points"]), [[3, 0, 0, -1]]);

        let mut daily = weekly;
        daily["interval"] = json!("day");
        let daily = s.query_range("2026-01-08", "2026-01-09", daily).await;
        assert_eq!(
            states_of(&daily["points"]),
            [[1, 0, 1, 0], [0, 0, 0, 2]],
            "ada and cy on Jan 8, gone on Jan 9"
        );
    }

    #[tokio::test]
    async fn lifecycle_leaves_out_buckets_before_raw_history() {
        let s = setup().await;
        lifecycle_weeks(&s).await;
        let result = s
            .query_range(
                "2025-10-25",
                "2026-01-22",
                json!({"kind": "events", "measure": "lifecycle"}),
            )
            .await;
        assert_eq!(result["interval"], "week", "90 days");
        assert_eq!(starts_of(&result["points"])[0], "2025-11-03");
        assert_eq!(result["raw_since"], "2025-10-24");

        for query in [
            json!({"kind": "events", "measure": "lifecycle", "breakdown": {"source": "property", "key": "plan"}}),
            json!({"kind": "events", "measure": "total"}),
        ] {
            let body = json!({"project_id": s.project(), "from": DAY1, "to": DAY1, "query": query});
            s.member
                .post(&s.path("insights/query"), &body)
                .await
                .expect(StatusCode::UNPROCESSABLE_ENTITY);
        }
    }

    #[tokio::test]
    async fn funnel_and_retention_queries_refuse_fields_they_do_not_take() {
        let s = setup().await;
        let steps = json!([{"kind": "page", "match": "/"}, {"kind": "event", "match": "signup"}]);
        let refused = [
            (json!({"kind": "funnel"}), "query.steps"),
            (json!({"kind": "funnel", "steps": [{"kind": "page", "match": "/"}]}), "query.steps"),
            (
                json!({"kind": "funnel", "steps": [{"kind": "page", "match": "pricing"}, {"kind": "event", "match": "signup"}]}),
                "query.steps[0].match",
            ),
            (json!({"kind": "funnel", "steps": steps, "window_days": 91}), "query.window_days"),
            (json!({"kind": "funnel", "steps": steps, "event": "signup"}), "query.event"),
            (
                json!({"kind": "funnel", "steps": steps, "filters": [{"key": "plan", "op": "is_set"}]}),
                "query.filters",
            ),
            (json!({"kind": "funnel", "steps": steps, "interval": "week"}), "query.interval"),
            (json!({"kind": "retention", "event": "no spaces"}), "query.event"),
            (json!({"kind": "retention", "measure": "users"}), "query.measure"),
            (
                json!({"kind": "retention", "breakdown": {"source": "property", "key": "plan"}}),
                "query.breakdown",
            ),
            (json!({"kind": "retention", "window_days": 7}), "query.window_days"),
            (json!({"kind": "events", "event": "signup", "steps": steps}), "query.steps"),
        ];
        for (query, field) in refused {
            let body = json!({"project_id": s.project(), "from": DAY1, "to": DAY1, "query": query});
            let response = s.member.post(&s.path("insights/query"), &body).await;
            response.expect(StatusCode::UNPROCESSABLE_ENTITY);
            let fields = response.body["error"]["fields"].as_object().unwrap();
            assert!(fields.contains_key(field), "{query}: {fields:?}");
        }
    }

    #[tokio::test]
    async fn funnel_steps_match_paths_and_events_as_written() {
        let s = setup().await;
        let view = |user: &str, path: &str| json!({"name": "pageview", "user_id": user, "url": format!("https://x.test{path}")});
        let signup = |user: &str| json!({"name": "signup", "user_id": user});
        s.ingest(json!([
            view("prefix", "/docs/a"),
            signup("prefix"),
            view("middle", "/x/docs/a"),
            signup("middle"),
            view("bare", "/docs"),
            signup("bare"),
            view("exact", "/"),
            signup("exact"),
            view("other", "/about"),
            signup("other"),
            view("twice", "/pricing"),
            signup("twice"),
            signup("twice"),
        ]))
        .await;
        let steps = |first: &str, more: usize| {
            let mut steps = vec![json!({"kind": "page", "match": first})];
            steps.extend((0..more).map(|_| json!({"kind": "event", "match": "signup"})));
            json!({"kind": "funnel", "steps": steps})
        };
        let people = |result: Value| -> Vec<i64> {
            result["steps"]
                .as_array()
                .unwrap()
                .iter()
                .map(|step| step["people"].as_i64().unwrap())
                .collect()
        };
        assert_eq!(
            people(s.query(steps("/docs/*", 1)).await),
            [1, 1],
            "a prefix matches from the start of the path only, and needs its slash"
        );
        assert_eq!(people(s.query(steps("/", 1)).await), [1, 1], "an exact path");
        assert_eq!(
            people(s.query(steps("/*", 2)).await),
            [6, 6, 1],
            "one signup can't count for two steps"
        );
    }

    #[tokio::test]
    async fn funnel_and_retention_say_when_raw_history_is_short() {
        let s = setup().await;
        lifecycle_weeks(&s).await;
        let funnel = json!({"kind": "funnel", "steps": [
            {"kind": "event", "match": "pick"}, {"kind": "event", "match": "pick"},
        ]});
        let early = s.query_range("2025-10-01", "2026-01-22", funnel.clone()).await;
        assert_eq!(early["raw_since"], "2025-10-24", "90 days before 2026-01-22");
        let inside = s.query_range("2026-01-01", "2026-01-22", funnel).await;
        assert_eq!(inside["raw_since"], Value::Null);

        let retention = json!({"kind": "retention"});
        let monday_before = s.query_range("2025-10-25", "2026-01-22", retention.clone()).await;
        assert_eq!(
            monday_before["raw_since"], "2025-10-24",
            "the first cohort week starts Monday Oct 20"
        );
        let on_monday = s.query_range("2025-10-27", "2026-01-22", retention).await;
        assert_eq!(on_monday["raw_since"], Value::Null);
        assert_eq!(on_monday["history_since"], "2025-10-24");
        assert_eq!(on_monday["cohorts"][0]["people"], 2, "ada and bob in the first week");
    }

    #[tokio::test]
    async fn people_count_by_trait() {
        let s = setup().await;
        s.people().await;
        let tokens = json!([{"key": "api_tokens", "op": "gt", "value": 0}]);
        let count = s.query(json!({"kind": "people", "filters": tokens})).await;
        assert_eq!(count, json!({"view": "count", "people": 2, "known": 4}), "cy's \"3\" is text");

        let by_plan = s
            .query(json!({"kind": "people", "filters": tokens,
                          "breakdown": {"source": "trait", "key": "plan"}}))
            .await;
        assert_eq!(by_plan["value"], 2.0);
        assert_eq!(by_plan["active"], 4);
        assert_eq!(
            rows(&by_plan),
            [(json!("pro"), 1.0), (Value::Null, 1.0)],
            "not set goes last on a tie"
        );
        assert_eq!(by_plan["interval"], Value::Null, "people have no time");
        assert_eq!(by_plan["rows"][0].get("points"), None);
    }

    #[tokio::test]
    async fn ranges_before_raw_retention_say_so() {
        let s = setup().await;
        s.people().await;
        let result = s.query_range("2025-09-01", DAY1, created(&json!({}))).await;
        assert_eq!(result["interval"], "week", "123 days");
        assert_eq!(result["raw_since"], "2025-10-03", "90 days before 2026-01-01");
        assert_eq!(result["value"], 10.0);
    }

    #[tokio::test]
    async fn bad_queries_are_refused() {
        let s = setup().await;
        let invalid = json!({"project_id": s.project(), "from": DAY1, "to": DAY1,
                          "query": {"kind": "people", "event": "x"}});
        s.member
            .post(&s.path("insights/query"), &invalid)
            .await
            .expect(StatusCode::UNPROCESSABLE_ENTITY);
        let no_site = json!({"project_id": s.team.projects["app"].id, "from": DAY1, "to": DAY1,
                          "query": {"kind": "people"}});
        s.member.post(&s.path("insights/query"), &no_site).await.expect(StatusCode::NOT_FOUND);
    }

    #[tokio::test]
    async fn an_insight_keeps_its_display() {
        let s = setup().await;
        let query = json!({"kind": "events", "event": "signup"});
        let plain: Value = s
            .member
            .post(
                &s.path("insights"),
                &json!({"project_id": s.project(), "name": "Plain", "query": query}),
            )
            .await
            .expect(StatusCode::CREATED)
            .json();
        assert_eq!(plain["display"], "auto");

        let body =
            json!({"project_id": s.project(), "name": "Big", "query": query, "display": "number"});
        let big: Value =
            s.member.post(&s.path("insights"), &body).await.expect(StatusCode::CREATED).json();
        assert_eq!(big["display"], "number");
        let path = s.path(&format!("insights/{}", big["id"].as_str().unwrap()));

        let bars: Value =
            s.member.patch(&path, &json!({"display": "bar"})).await.expect(StatusCode::OK).json();
        assert_eq!(bars["display"], "bar");
        let renamed: Value =
            s.member.patch(&path, &json!({"name": "Bars"})).await.expect(StatusCode::OK).json();
        assert_eq!(renamed["display"], "bar", "a change without display keeps it");
        let got: Value = s.member.get(&path).await.expect(StatusCode::OK).json();
        assert_eq!(got["display"], "bar");

        s.member
            .patch(&path, &json!({"display": "pie"}))
            .await
            .expect(StatusCode::UNPROCESSABLE_ENTITY);
    }

    #[tokio::test]
    async fn insights_and_dashboards_are_saved() {
        let s = setup().await;
        let save = |name: &str| {
            json!({"project_id": s.project(), "name": name,
                   "query": {"kind": "events", "event": "signup", "measure": "users"}})
        };
        let a: Value = s
            .member
            .post(&s.path("insights"), &save("Signups"))
            .await
            .expect(StatusCode::CREATED)
            .json();
        assert_eq!(a["range"], "30d");
        assert_eq!(a["dashboards"], json!([]));
        assert_eq!(a["query"], json!({"kind": "events", "event": "signup", "measure": "users"}));
        let a_id = a["id"].as_str().unwrap().to_owned();
        let b: Value = s
            .member
            .post(&s.path("insights"), &save("Activations"))
            .await
            .expect(StatusCode::CREATED)
            .json();
        let b_id = b["id"].as_str().unwrap().to_owned();

        let changed: Value = s
            .member
            .patch(
                &s.path(&format!("insights/{a_id}")),
                &json!({"name": "All signups", "range": "7d"}),
            )
            .await
            .expect(StatusCode::OK)
            .json();
        assert_eq!(
            (changed["name"].as_str(), changed["range"].as_str()),
            (Some("All signups"), Some("7d"))
        );

        let body = json!({"project_id": s.project(), "name": "Growth",
                          "tiles": [{"insight_id": a_id, "width": 6}]});
        let board: Value =
            s.member.post(&s.path("dashboards"), &body).await.expect(StatusCode::CREATED).json();
        let board_id = board["id"].as_str().unwrap().to_owned();
        assert_eq!(board["tiles"], json!([{"insight_id": a_id, "width": 6}]));

        let got: Value =
            s.member.get(&s.path(&format!("insights/{a_id}"))).await.expect(StatusCode::OK).json();
        assert_eq!(got["dashboards"], json!([{"id": board_id, "name": "Growth"}]));

        let board_path = s.path(&format!("dashboards/{board_id}"));
        let laid_out = json!([{"insight_id": b_id, "width": 12}, {"insight_id": a_id, "width": 4}]);
        let reordered: Value = s
            .member
            .patch(&board_path, &json!({"tiles": laid_out}))
            .await
            .expect(StatusCode::OK)
            .json();
        assert_eq!(reordered["tiles"], laid_out);
        s.member.delete(&s.path(&format!("insights/{a_id}"))).await.expect(StatusCode::NO_CONTENT);
        let after: Value = s.member.get(&board_path).await.expect(StatusCode::OK).json();
        assert_eq!(
            after["tiles"],
            json!([{"insight_id": b_id, "width": 12}]),
            "a deleted insight leaves its dashboards"
        );
        let list: Value = s
            .member
            .get(&s.path(&format!("dashboards?project_id={}", s.project())))
            .await
            .expect(StatusCode::OK)
            .json();
        assert_eq!(list["items"][0]["name"], "Growth");
        let insights: Value = s
            .member
            .get(&s.path(&format!("insights?project_id={}", s.project())))
            .await
            .expect(StatusCode::OK)
            .json();
        assert_eq!(insights["items"].as_array().unwrap().len(), 1);
        assert_eq!(insights["items"][0]["dashboards"][0]["name"], "Growth");

        s.member.delete(&board_path).await.expect(StatusCode::NO_CONTENT);
        s.member.get(&board_path).await.expect(StatusCode::NOT_FOUND);
    }

    #[tokio::test]
    async fn dashboard_tiles_are_unique_known_widths_up_to_the_cap() {
        let s = setup().await;
        let insight: Value = s
            .member
            .post(
                &s.path("insights"),
                &json!({"project_id": s.project(), "name": "People", "query": {"kind": "people"}}),
            )
            .await
            .expect(StatusCode::CREATED)
            .json();
        let id = insight["id"].as_str().unwrap().to_owned();
        for width in [0, 3, 5, 7, 13] {
            let body = json!({"project_id": s.project(), "name": "Odd",
                              "tiles": [{"insight_id": id, "width": width}]});
            let refused: Value = s
                .member
                .post(&s.path("dashboards"), &body)
                .await
                .expect(StatusCode::UNPROCESSABLE_ENTITY)
                .json();
            assert!(refused.to_string().contains("tiles[0].width"), "width {width}: {refused}");
        }
        let repeated = json!({"project_id": s.project(), "name": "Twice",
                              "tiles": [{"insight_id": id, "width": 6}, {"insight_id": id, "width": 6}]});
        s.member
            .post(&s.path("dashboards"), &repeated)
            .await
            .expect(StatusCode::UNPROCESSABLE_ENTITY);
        for width in [4, 6, 8, 12] {
            let tiles = json!([{"insight_id": id, "width": width}]);
            let body =
                json!({"project_id": s.project(), "name": format!("W{width}"), "tiles": tiles});
            let board: Value = s
                .member
                .post(&s.path("dashboards"), &body)
                .await
                .expect(StatusCode::CREATED)
                .json();
            let board_path = s.path(&format!("dashboards/{}", board["id"].as_str().unwrap()));
            let renamed: Value = s
                .member
                .patch(&board_path, &json!({"name": "Renamed"}))
                .await
                .expect(StatusCode::OK)
                .json();
            assert_eq!(renamed["tiles"], tiles, "a rename keeps the tiles and their widths");
        }
        let mut ids = Vec::new();
        for n in 0..=20 {
            let made: Value = s
                .member
                .post(
                    &s.path("insights"),
                    &json!({"project_id": s.project(), "name": format!("I{n}"),
                            "query": {"kind": "people"}}),
                )
                .await
                .expect(StatusCode::CREATED)
                .json();
            ids.push(made["id"].as_str().unwrap().to_owned());
        }
        let tiles = |count: usize| -> Vec<Value> {
            ids[..count].iter().map(|each| json!({"insight_id": each, "width": 4})).collect()
        };
        let full = json!({"project_id": s.project(), "name": "Full", "tiles": tiles(20)});
        s.member.post(&s.path("dashboards"), &full).await.expect(StatusCode::CREATED);
        let over = json!({"project_id": s.project(), "name": "Over", "tiles": tiles(21)});
        s.member.post(&s.path("dashboards"), &over).await.expect(StatusCode::UNPROCESSABLE_ENTITY);
    }

    #[tokio::test]
    async fn patching_tiles_refuses_a_repeated_insight() {
        let s = setup().await;
        let insight: Value = s
            .member
            .post(
                &s.path("insights"),
                &json!({"project_id": s.project(), "name": "People", "query": {"kind": "people"}}),
            )
            .await
            .expect(StatusCode::CREATED)
            .json();
        let tiles = json!([{"insight_id": insight["id"], "width": 8}]);
        let body = json!({"project_id": s.project(), "name": "Once", "tiles": tiles});
        let board: Value =
            s.member.post(&s.path("dashboards"), &body).await.expect(StatusCode::CREATED).json();
        let board_path = s.path(&format!("dashboards/{}", board["id"].as_str().unwrap()));
        let repeated = json!({"tiles": [{"insight_id": insight["id"], "width": 6},
                                        {"insight_id": insight["id"], "width": 12}]});
        let refused: Value = s
            .member
            .patch(&board_path, &repeated)
            .await
            .expect(StatusCode::UNPROCESSABLE_ENTITY)
            .json();
        assert!(refused.to_string().contains("must not repeat an insight"), "{refused}");
        let kept: Value = s.member.get(&board_path).await.expect(StatusCode::OK).json();
        assert_eq!(kept["tiles"], tiles, "a refused update changes nothing");
    }

    #[tokio::test]
    async fn dashboards_only_hold_their_projects_insights() {
        let s = setup().await;
        let app_project = s.team.projects["app"].id.to_string();
        s.admin
            .post(&s.path("site"), &json!({"project_id": app_project}))
            .await
            .expect(StatusCode::CREATED);
        let other: Value = s
            .member
            .post(
                &s.path("insights"),
                &json!({"project_id": app_project, "name": "Elsewhere", "query": {"kind": "people"}}),
            )
            .await
            .expect(StatusCode::CREATED)
            .json();
        let body = json!({"project_id": s.project(), "name": "Mixed",
                          "tiles": [{"insight_id": other["id"], "width": 6}]});
        s.member.post(&s.path("dashboards"), &body).await.expect(StatusCode::UNPROCESSABLE_ENTITY);
        let none: Value = s
            .member
            .get(&s.path(&format!("dashboards?project_id={}", s.project())))
            .await
            .expect(StatusCode::OK)
            .json();
        assert_eq!(none["items"], json!([]), "the refused dashboard was not kept");
    }

    #[tokio::test]
    async fn saving_needs_write_access() {
        let s = setup().await;
        let key = s.app.insert_api_key(s.team.workspaces["main"].id, &["analytics:read"]).await;
        let reader = s.app.with_key(&key);
        let body = json!({"project_id": s.project(), "name": "Mine", "query": {"kind": "people"}});
        reader.post(&s.path("insights"), &body).await.expect(StatusCode::FORBIDDEN);
        reader
            .get(&s.path(&format!("insights?project_id={}", s.project())))
            .await
            .expect(StatusCode::OK);
        let run = json!({"project_id": s.project(), "from": DAY1, "to": DAY1, "query": {"kind": "people"}});
        reader.post(&s.path("insights/query"), &run).await.expect(StatusCode::OK);
    }
}
