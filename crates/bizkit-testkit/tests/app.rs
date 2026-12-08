//! The test app boots and its client holds responses to the OpenAPI document.

#[cfg(test)]
mod app {
    use bizkit_testkit::TestApp;
    use http::StatusCode;
    use serde_json::json;

    #[tokio::test]
    async fn meta_is_served_and_matches_the_spec() {
        let app = TestApp::new().await;
        let response = app.client().get("/api/v1/meta").await;
        response.expect(StatusCode::OK);
        assert_eq!(response["modules"], json!([]), "no modules");
        assert_eq!(response["version"], env!("CARGO_PKG_VERSION"), "version");
    }

    #[tokio::test]
    #[should_panic(expected = "path is not in the OpenAPI document")]
    async fn a_response_the_spec_does_not_describe_fails_the_test() {
        let app = TestApp::new().await;
        app.client().get("/api/v1/nope").await;
    }

    #[tokio::test]
    async fn the_clock_is_fake_and_starts_in_2026() {
        let app = TestApp::new().await;
        let start = app.platform().now();
        app.clock.advance(std::time::Duration::from_secs(60));
        assert_eq!(app.platform().now().0 - start.0, 60_000, "advances by the amount asked");
        assert!(start.0 > 1_796_000_000_000, "December 2026");
    }
}
