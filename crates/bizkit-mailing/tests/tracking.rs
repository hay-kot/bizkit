//! Open and click tracking of sequence step mail: opt-in per sequence, the
//! pixel and link redirects, the manage-page opt-out, the report counts,
//! and erase.

#[cfg(test)]
mod tracking {
    use bizkit_core::time::Day;
    use bizkit_mailing::Mailing;
    use bizkit_testkit::{ApiResponse, Manifest, Persona, RawBody, SpecClient, TestApp};
    use http::{Method, StatusCode, header};
    use serde_json::{Value, json};

    const BODY: &str = "Read [the guide](https://example.com/guide?a=1&b=2) or \
                        [mail us](mailto:hi@example.com). [Docs](https://docs.example.com/)";

    struct Setup {
        app: TestApp,
        team: Manifest,
        admin: SpecClient,
        member: SpecClient,
    }

    async fn setup() -> Setup {
        let app = TestApp::builder().module(Mailing).build().await;
        let team = app.seed(Persona::Team, "track").await;
        let admin = app.with_session(&team.accounts["admin"].session_token);
        let member = app.with_session(&team.accounts["member"].session_token);
        Setup { app, team, admin, member }
    }

    fn id(value: &Value) -> &str {
        value["id"].as_str().unwrap()
    }

    /// The path of the first URL in `html` that contains `marker`.
    fn path_with(html: &str, marker: &str) -> Option<String> {
        let (_, after) = html.split_once(marker)?;
        let (rest, _) = after.split_once('"')?;
        Some(format!("{marker}{rest}").replace("&amp;", "&"))
    }

    fn urlencode(text: &str) -> String {
        url::form_urlencoded::byte_serialize(text.as_bytes()).collect()
    }

    impl Setup {
        fn ws(&self) -> String {
            format!("/api/v1/workspaces/{}/mailing", self.team.workspaces["main"].id)
        }

        async fn sequence(&self, tracking: bool) -> Value {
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
            let body = json!({
                "list_id": id(&list),
                "name": "Welcome",
                "trigger": "on_join",
                "tracking": tracking,
                "steps": [{"delay_hours": 0, "subject": "Welcome", "body_md": BODY}],
            });
            let mut sequence: Value = self
                .member
                .post(&format!("{}/sequences", self.ws()), &body)
                .await
                .expect(StatusCode::CREATED)
                .json();
            assert_eq!(sequence["tracking"], tracking);
            sequence["list"] = list;
            sequence
        }

        async fn subscribe(&self, sequence: &Value, email: &str) {
            let path = format!("{}/lists/{}/contacts", self.ws(), id(&sequence["list"]));
            self.member.post(&path, &json!({"email": email})).await.expect(StatusCode::CREATED);
            self.app.drain_jobs().await;
        }

        fn html_to(&self, email: &str) -> String {
            self.app.mail.last_to(email).unwrap().html.unwrap()
        }

        async fn get(&self, path: &str) -> ApiResponse {
            self.app.client().send(Method::GET, path, None).await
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

        async fn totals(&self, sequence: &Value) -> Value {
            let today = Day::of(self.app.app().platform().now());
            let report: Value = self
                .member
                .get(&format!(
                    "{}/sequences/{}/report?from={today}&to={today}",
                    self.ws(),
                    id(sequence)
                ))
                .await
                .expect(StatusCode::OK)
                .json();
            report
        }
    }

    #[tokio::test]
    async fn tracked_mail_records_the_first_open_and_click() {
        let s = setup().await;
        let sequence = s.sequence(true).await;
        s.subscribe(&sequence, "ada@example.com").await;
        let html = s.html_to("ada@example.com");
        let first_link = path_with(&html, "/m/mailing/public/t/").unwrap();
        let base = first_link.strip_suffix("l/0").unwrap().to_owned();
        let open = format!("{base}open");
        assert!(
            html.contains("src=\"http") && html.contains(&format!("{open}\"")),
            "pixel: {html}"
        );
        assert!(html.contains("href=\"mailto:hi@example.com\""), "mailto stays: {html}");
        assert!(!html.contains("https://example.com/guide"), "the link is rewritten: {html}");
        assert!(html.contains("/m/mailing/public/unsubscribe?"), "unsubscribe stays");
        let mail = s.app.mail.last_to("ada@example.com").unwrap();
        assert!(mail.text.contains("https://example.com/guide"), "the text part stays");

        let delivery = s.delivery_to(&sequence, "ada@example.com").await;
        assert_eq!(delivery["tracked"], true);
        assert_eq!((&delivery["opened_at"], &delivery["clicked_at"]), (&Value::Null, &Value::Null));

        let res = s.get(&open).await;
        res.expect(StatusCode::OK);
        assert_eq!(res.headers[header::CONTENT_TYPE], "image/gif");
        assert_eq!(res.headers[header::CACHE_CONTROL], "no-store");
        let opened = s.delivery_to(&sequence, "ada@example.com").await["opened_at"].clone();
        assert!(opened.is_string(), "the open is recorded");

        s.app.clock.advance(std::time::Duration::from_secs(60));
        s.get(&open).await.expect(StatusCode::OK);
        let again = s.delivery_to(&sequence, "ada@example.com").await;
        assert_eq!(again["opened_at"], opened, "only the first open counts");

        let guide = s.get(&format!("{base}l/0")).await;
        guide.expect(StatusCode::SEE_OTHER);
        assert_eq!(guide.headers[header::LOCATION], "https://example.com/guide?a=1&b=2");
        let docs = s.get(&format!("{base}l/1")).await;
        docs.expect(StatusCode::SEE_OTHER);
        assert_eq!(docs.headers[header::LOCATION], "https://docs.example.com/");
        s.get(&format!("{base}l/2")).await.expect(StatusCode::NOT_FOUND);
        let clicked = s.delivery_to(&sequence, "ada@example.com").await;
        assert!(clicked["clicked_at"].is_string(), "the click is recorded");
        assert_eq!(clicked["opened_at"], opened, "a click keeps the first open");

        let report = s.totals(&sequence).await;
        let totals = &report["totals"];
        assert_eq!(
            (&totals["tracked"], &totals["opened"], &totals["clicked"]),
            (&json!(1), &json!(1), &json!(1))
        );
        assert_eq!(
            (&report["series"][0]["opened"], &report["series"][0]["clicked"]),
            (&json!(1), &json!(1))
        );
        assert_eq!(
            (&report["steps"][0]["opened"], &report["steps"][0]["clicked"]),
            (&json!(1), &json!(1))
        );
    }

    #[tokio::test]
    async fn unknown_tokens_get_the_pixel_and_no_redirect() {
        let s = setup().await;
        s.get("/m/mailing/public/t/nope/open").await.expect(StatusCode::OK);
        s.get("/m/mailing/public/t/nope/l/0").await.expect(StatusCode::NOT_FOUND);
        s.get("/m/mailing/public/t/nope/l/abc").await.expect(StatusCode::NOT_FOUND);
    }

    #[tokio::test]
    async fn untracked_sequences_send_plain_mail() {
        let s = setup().await;
        let sequence = s.sequence(false).await;
        s.subscribe(&sequence, "bob@example.com").await;
        let html = s.html_to("bob@example.com");
        assert!(!html.contains("/m/mailing/public/t/"), "{html}");
        assert!(html.contains("href=\"https://example.com/guide?a=1&amp;b=2\""), "{html}");
        assert_eq!(s.delivery_to(&sequence, "bob@example.com").await["tracked"], false);
        let totals = &s.totals(&sequence).await["totals"];
        assert_eq!((&totals["sent"], &totals["tracked"]), (&json!(1), &json!(0)));
    }

    #[tokio::test]
    async fn tracking_follows_the_sequence_setting() {
        let s = setup().await;
        let sequence = s.sequence(false).await;
        let path = format!("{}/sequences/{}", s.ws(), id(&sequence));
        let updated: Value =
            s.member.patch(&path, &json!({"tracking": true})).await.expect(StatusCode::OK).json();
        assert_eq!(updated["tracking"], true);
        s.subscribe(&sequence, "cy@example.com").await;
        assert!(s.html_to("cy@example.com").contains("/m/mailing/public/t/"));
    }

    #[tokio::test]
    async fn the_manage_page_turns_tracking_off_and_on() {
        let s = setup().await;
        let sequence = s.sequence(true).await;
        s.subscribe(&sequence, "dee@example.com").await;
        let text = s.app.mail.last_to("dee@example.com").unwrap().text;
        let word =
            text.split_whitespace().find(|w| w.contains("/m/mailing/public/manage?")).unwrap();
        let url = url::Url::parse(word).unwrap();
        let token = url.query_pairs().find(|(k, _)| k == "t").unwrap().1.into_owned();
        let manage = format!("/m/mailing/public/manage?t={}", urlencode(&token));

        let page = s.get(&manage).await;
        page.expect(StatusCode::OK);
        assert!(page.text.contains("name=\"track\" value=\"off\""), "{}", page.text);

        let raw = RawBody::new("application/x-www-form-urlencoded", "track=off");
        let res = s.app.client().send_body(Method::POST, &manage, raw).await;
        res.expect(StatusCode::OK);
        assert!(res.text.contains("name=\"track\" value=\"on\""), "{}", res.text);

        let export: Value = s
            .admin
            .post(&format!("{}/addresses/export", s.ws()), &json!({"email": "dee@example.com"}))
            .await
            .expect(StatusCode::OK)
            .json();
        assert!(export["tracking_off_at"].is_string(), "export shows the choice");
        assert!(export["deliveries"][0]["opened_at"].is_null(), "export has the open column");

        // A second sequence's mail goes out untracked for this address.
        let list = &sequence["list"];
        let other = json!({
            "list_id": id(list),
            "name": "Second",
            "trigger": "manual",
            "tracking": true,
            "steps": [{"delay_hours": 0, "subject": "Hello", "body_md": BODY}],
        });
        let second: Value = s
            .member
            .post(&format!("{}/sequences", s.ws()), &other)
            .await
            .expect(StatusCode::CREATED)
            .json();
        let contacts: Value = s
            .member
            .get(&format!("{}/lists/{}/contacts", s.ws(), id(list)))
            .await
            .expect(StatusCode::OK)
            .json();
        let contact = id(&contacts["items"][0]).to_owned();
        s.member
            .post(
                &format!("{}/sequences/{}/enrollments", s.ws(), id(&second)),
                &json!({"contact_id": contact}),
            )
            .await
            .expect(StatusCode::CREATED);
        s.app.drain_jobs().await;
        assert!(!s.html_to("dee@example.com").contains("/m/mailing/public/t/"), "opted out");

        let allow = RawBody::new("application/x-www-form-urlencoded", "track=on");
        let allowed = s.app.client().send_body(Method::POST, &manage, allow).await;
        allowed.expect(StatusCode::OK);
        assert!(allowed.text.contains("name=\"track\" value=\"off\""), "{}", allowed.text);
    }

    #[tokio::test]
    async fn erase_takes_the_tracking_data() {
        let s = setup().await;
        let sequence = s.sequence(true).await;
        s.subscribe(&sequence, "eve@example.com").await;
        let html = s.html_to("eve@example.com");
        let link = path_with(&html, "/m/mailing/public/t/").unwrap();
        s.get(&link).await.expect(StatusCode::SEE_OTHER);

        let erased: Value = s
            .admin
            .post(&format!("{}/addresses/erase", s.ws()), &json!({"email": "eve@example.com"}))
            .await
            .expect(StatusCode::OK)
            .json();
        assert_eq!(erased["deliveries"], 1);
        s.get(&link).await.expect(StatusCode::NOT_FOUND);
        let totals = &s.totals(&sequence).await["totals"];
        assert_eq!((&totals["opened"], &totals["clicked"]), (&json!(0), &json!(0)));
    }

    #[tokio::test]
    async fn links_still_redirect_but_record_nothing_while_mailing_is_off() {
        let s = setup().await;
        let sequence = s.sequence(true).await;
        s.subscribe(&sequence, "fay@example.com").await;
        let html = s.html_to("fay@example.com");
        let link = path_with(&html, "/m/mailing/public/t/").unwrap();
        let ws = s.team.workspaces["main"].id;
        s.app.turn_off(ws, "mailing").await;
        s.get(&link).await.expect(StatusCode::SEE_OTHER);
        let open = format!("{}open", link.strip_suffix("l/0").unwrap());
        s.get(&open).await.expect(StatusCode::OK);

        let features = format!("/api/v1/workspaces/{ws}/features");
        s.admin
            .send(Method::PUT, &features, Some(&json!({"disabled": []})))
            .await
            .expect(StatusCode::OK);
        let delivery = s.delivery_to(&sequence, "fay@example.com").await;
        assert_eq!((&delivery["opened_at"], &delivery["clicked_at"]), (&Value::Null, &Value::Null));
    }
}
