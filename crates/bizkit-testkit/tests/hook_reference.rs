//! `scripts.hooks.list` for the real forms and feeds points: each point's
//! contract and the script API it gives.

#[cfg(test)]
mod hook_reference {
    use bizkit_core::ops::Role;
    use bizkit_feeds::FeedsModule;
    use bizkit_forms::FormsModule;
    use bizkit_scripts::ScriptsModule;
    use bizkit_testkit::TestApp;
    use http::StatusCode;
    use serde_json::Value;

    async fn hooks() -> Value {
        let app = TestApp::builder()
            .module(FormsModule::new())
            .module(FeedsModule::new())
            .module(ScriptsModule::new())
            .build()
            .await;
        let user = app.seed_user("member@example.com").await;
        let workspace = app.seed_workspace("acme", &[(user.id, Role::Member)]).await;
        let project = app.seed_project(workspace, "site").await;
        let session = app.seed_session(user.id).await;
        let path = format!("/api/v1/workspaces/{workspace}/projects/{project}/scripts/hooks");
        let got = session.client.get(&path).await;
        got.expect(StatusCode::OK);
        let mut hooks: Value = got.json();
        if let Some(items) = hooks["items"].as_array_mut() {
            items.retain(|point| !point["id"].as_str().is_some_and(|id| id.starts_with("test.")));
        }
        hooks
    }

    #[tokio::test]
    async fn each_point_lists_its_contract_and_the_api_it_gives() {
        insta::assert_json_snapshot!(hooks().await);
    }

    #[tokio::test]
    async fn fetch_is_listed_only_where_the_caps_allow_it() {
        let hooks = hooks().await;
        let ctx_names = |id: &str| -> Vec<String> {
            let point = hooks["items"].as_array().unwrap().iter().find(|p| p["id"] == id).unwrap();
            point["reference"]["ctx"]
                .as_array()
                .unwrap()
                .iter()
                .map(|entry| entry["name"].as_str().unwrap().to_owned())
                .collect()
        };
        assert_eq!(ctx_names("forms.pre_validate"), ["ctx.log"]);
        assert_eq!(ctx_names("feeds.verify"), ["ctx.log", "ctx.secrets"]);
        assert_eq!(ctx_names("feeds.event_received"), ["ctx.log", "ctx.secrets", "ctx.fetch"]);
    }
}
