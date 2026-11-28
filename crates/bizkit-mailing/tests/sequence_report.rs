//! The sequence report: runs, step mails, provider events and step reach
//! per UTC day.

#[cfg(test)]
mod sequence_report {
    use std::time::Duration;

    use bizkit_core::time::Day;
    use bizkit_mailing::Mailing;
    use bizkit_testkit::{Manifest, Persona, RawBody, SpecClient, TestApp};
    use hmac::{KeyInit as _, Mac as _};
    use http::{Method, StatusCode};
    use serde_json::{Value, json};

    const KEY: &str = "webhook-key";

    struct Setup {
        app: TestApp,
        team: Manifest,
        admin: SpecClient,
        member: SpecClient,
    }

    async fn setup_with(key: Option<&str>) -> Setup {
        let key = key.map(str::to_owned);
        let app = TestApp::builder()
            .config(|c| c.mail.webhook_signing_key = key)
            .module(Mailing)
            .build()
            .await;
        let team = app.seed(Persona::Team, "report").await;
        let admin = app.with_session(&team.accounts["admin"].session_token);
        let member = app.with_session(&team.accounts["member"].session_token);
        Setup { app, team, admin, member }
    }

    fn id(value: &Value) -> &str {
        value["id"].as_str().unwrap()
    }

    impl Setup {
        fn ws(&self) -> String {
            format!("/api/v1/workspaces/{}/mailing", self.team.workspaces["main"].id)
        }

        fn today(&self) -> Day {
            Day::of(self.app.app().platform().now())
        }

        async fn sequence(&self) -> Value {
            let list: Value = self
                .admin
                .post(
                    &format!("{}/lists", self.ws()),
                    &json!({
                        "name": "Newsletter",
                        "project_id": self.team.projects["site"].id,
                        "double_opt_in": false,
                    }),
                )
                .await
                .expect(StatusCode::CREATED)
                .json();
            let steps = json!([
                {"delay_hours": 0, "subject": "Welcome", "body_md": "Hi"},
                {"delay_hours": 24, "subject": "Day one", "body_md": "Tips"},
                {"delay_hours": 48, "subject": "Day three", "body_md": "More"},
            ]);
            let body = json!({"list_id": id(&list), "name": "Welcome", "trigger": "on_join", "steps": steps});
            let sequence: Value = self
                .member
                .post(&format!("{}/sequences", self.ws()), &body)
                .await
                .expect(StatusCode::CREATED)
                .json();
            let mut sequence = sequence;
            sequence["list"] = list;
            sequence
        }

        async fn subscribe(&self, sequence: &Value, email: &str) {
            let path = format!("{}/lists/{}/contacts", self.ws(), id(&sequence["list"]));
            self.member.post(&path, &json!({"email": email})).await.expect(StatusCode::CREATED);
            self.app.drain_jobs().await;
        }

        async fn report(&self, sequence: &Value, from: Day, to: Day, compare: bool) -> Value {
            self.member
                .get(&format!(
                    "{}/sequences/{}/report?from={from}&to={to}&compare={compare}",
                    self.ws(),
                    id(sequence)
                ))
                .await
                .expect(StatusCode::OK)
                .json()
        }

        async fn delivery_to(&self, sequence: &Value, email: &str) -> Value {
            let page: Value = self
                .member
                .get(&format!("{}/deliveries?sequence_id={}", self.ws(), id(sequence)))
                .await
                .expect(StatusCode::OK)
                .json();
            page["items"]
                .as_array()
                .unwrap()
                .iter()
                .find(|d| d["to_email"] == email)
                .unwrap()
                .clone()
        }

        async fn bounce(&self, delivery: &Value) {
            let timestamp = (self.app.app().platform().now().0 / 1000).to_string();
            let token = format!("t-{}", id(delivery));
            let mut mac = hmac::Hmac::<sha2::Sha256>::new_from_slice(KEY.as_bytes()).unwrap();
            mac.update(timestamp.as_bytes());
            mac.update(token.as_bytes());
            let body = json!({
                "signature": {
                    "timestamp": timestamp,
                    "token": token,
                    "signature": hex::encode(mac.finalize().into_bytes()),
                },
                "event-data": {
                    "event": "failed",
                    "severity": "permanent",
                    "recipient": delivery["to_email"],
                    "user-variables": {"bizkit_id": delivery["id"]},
                },
            });
            self.app
                .client()
                .send_body(
                    Method::POST,
                    "/m/mailing/public/events/mailgun",
                    RawBody::new("application/json", body.to_string()),
                )
                .await
                .expect(StatusCode::OK);
        }
    }

    fn steps(report: &Value) -> Vec<(u64, u64, u64)> {
        report["steps"]
            .as_array()
            .unwrap()
            .iter()
            .map(|s| {
                (
                    s["reached"].as_u64().unwrap(),
                    s["sent"].as_u64().unwrap(),
                    s["waiting"].as_u64().unwrap(),
                )
            })
            .collect()
    }

    #[tokio::test]
    async fn counts_runs_mails_events_and_reach_per_day() {
        let s = setup_with(Some(KEY)).await;
        let sequence = s.sequence().await;
        let day1 = s.today();
        s.subscribe(&sequence, "ada@example.com").await;
        s.app.mail.fail_next_permanent(1);
        s.subscribe(&sequence, "bob@example.com").await;
        s.subscribe(&sequence, "cy@example.com").await;
        s.bounce(&s.delivery_to(&sequence, "ada@example.com").await).await;

        let first = s.report(&sequence, day1, day1, false).await;
        assert_eq!(
            first["totals"],
            json!({"started": 3, "sent": 2, "failed": 1, "skipped": 0, "bounced": 1, "complained": 0, "tracked": 0, "opened": 0, "clicked": 0, "converted": 0})
        );
        assert_eq!(first["previous"], Value::Null, "no compare");
        assert_eq!(
            first["series"],
            json!([{"day": day1.to_string(), "started": 3, "sent": 2, "failed": 1, "opened": 0, "clicked": 0, "converted": 0}])
        );
        assert_eq!(
            steps(&first),
            [(3, 2, 0), (0, 0, 3), (0, 0, 0)],
            "a failed step still moves on"
        );
        assert_eq!(first["steps"][1]["subject"], "Day one");
        assert_eq!(first["active"], 3);
        assert_eq!(first["events_reported"], true);

        s.app.clock.advance(Duration::from_hours(24));
        s.app.drain_jobs().await;
        let day2 = s.today();
        assert_eq!(day2, day1.next());

        let second = s.report(&sequence, day2, day2, true).await;
        assert_eq!(second["totals"]["started"], 0, "nobody joined on day two");
        assert_eq!(
            (second["totals"]["sent"].clone(), second["totals"]["skipped"].clone()),
            (json!(2), json!(1)),
            "the bounced address is suppressed, so its day-one step is skipped"
        );
        assert_eq!(second["previous"], first["totals"], "compare is the day before");
        assert_eq!(steps(&second), [(0, 0, 0), (0, 0, 0), (0, 0, 3)], "reach follows runs started");

        let both = s.report(&sequence, day1, day2, false).await;
        assert_eq!(both["series"].as_array().unwrap().len(), 2, "a point per day");
        assert_eq!(both["series"][1]["sent"], 2);
        assert_eq!(steps(&both), [(3, 2, 0), (3, 2, 0), (0, 0, 3)], "a skip reaches the step");

        s.admin
            .post(&format!("{}/addresses/erase", s.ws()), &json!({"email": "cy@example.com"}))
            .await
            .expect(StatusCode::OK);
        let erased = s.report(&sequence, day1, day2, false).await;
        assert_eq!(erased["totals"]["started"], 2, "an erased address leaves the counts");
        assert_eq!(erased["totals"]["sent"], 2, "ada's first mail and bob's second are left");
        assert_eq!(erased["active"], 2);
    }

    #[tokio::test]
    async fn without_a_signing_key_events_are_not_reported() {
        let s = setup_with(None).await;
        let sequence = s.sequence().await;
        let today = s.today();
        let report = s.report(&sequence, today, today, false).await;
        assert_eq!(report["events_reported"], false);
        assert_eq!(report["series"].as_array().unwrap().len(), 1, "an empty day is still a point");
    }

    #[tokio::test]
    async fn a_workspace_account_reports_events_only_with_its_own_key() {
        let s = setup_with(Some(KEY)).await;
        let sequence = s.sequence().await;
        let today = s.today();
        let settings = format!("/api/v1/workspaces/{}/mail/settings", s.team.workspaces["main"].id);
        let mut account = json!({
            "provider": "mailgun",
            "from_name": "Report",
            "from_address": "news@mg.report.example",
            "mailgun": {"domain": "mg.report.example", "api_key": "k"},
        });
        s.admin.send(Method::PUT, &settings, Some(&account)).await.expect(StatusCode::OK);
        let without_key = s.report(&sequence, today, today, false).await;
        assert_eq!(
            without_key["events_reported"], false,
            "the instance key doesn't cover the account"
        );

        account["webhook_signing_key"] = json!("ws-key");
        s.admin.send(Method::PUT, &settings, Some(&account)).await.expect(StatusCode::OK);
        let with_key = s.report(&sequence, today, today, false).await;
        assert_eq!(with_key["events_reported"], true);

        let mut write = s.app.app().platform().db().write().await.unwrap();
        sqlx::query("UPDATE workspace_mail SET secrets = X'00' WHERE workspace_id = ?")
            .bind(s.team.workspaces["main"].id.to_string())
            .execute(&mut *write)
            .await
            .unwrap();
        write.commit().await.unwrap();
        let unreadable = s.report(&sequence, today, today, false).await;
        assert_eq!(unreadable["events_reported"], false, "settings that don't open still report");
    }

    #[tokio::test]
    async fn ranges_and_sequences_are_checked() {
        let s = setup_with(Some(KEY)).await;
        let sequence = s.sequence().await;
        let today = s.today();
        let path = |from: Day, to: Day, sequence_id: &str| {
            format!("{}/sequences/{sequence_id}/report?from={from}&to={to}", s.ws())
        };
        s.member
            .get(&path(today, today.previous(), id(&sequence)))
            .await
            .expect(StatusCode::UNPROCESSABLE_ENTITY);
        s.member
            .get(&path(today.plus_days(-400), today, id(&sequence)))
            .await
            .expect(StatusCode::UNPROCESSABLE_ENTITY);
        let other = s.app.seed(Persona::Team, "other").await;
        let outsider = s.app.with_session(&other.accounts["member"].session_token);
        outsider.get(&path(today, today, id(&sequence))).await.expect(StatusCode::NOT_FOUND);
        s.member
            .get(&path(today, today, "01a20560-0a68-7703-8e0c-5c2bc679782b"))
            .await
            .expect(StatusCode::NOT_FOUND);
    }
}
