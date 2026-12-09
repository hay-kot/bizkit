//! Typed events: one delivery job per subscriber, written with the publisher.

#[cfg(test)]
mod events {
    use std::sync::{Arc, Mutex};

    use bizkit_core::db::WriteTx;
    use bizkit_core::jobs::{Event, EventFanOut, JobCtx, Lane, Subscriber};
    use bizkit_core::{Module, ModuleContext};
    use bizkit_testkit::TestApp;
    use futures::future::BoxFuture;
    use serde::{Deserialize, Serialize};

    #[derive(Debug, Serialize, Deserialize)]
    struct Pinged {
        n: u32,
    }

    impl Event for Pinged {
        const NAME: &'static str = "evtest.pinged";
    }

    #[derive(Debug, Serialize, Deserialize)]
    struct Unheard {
        n: u32,
    }

    impl Event for Unheard {
        const NAME: &'static str = "evtest.unheard";
    }

    type Seen = Arc<Mutex<Vec<(&'static str, u32)>>>;

    #[derive(Debug, Clone)]
    struct First(Seen);

    impl Subscriber<Pinged> for First {
        const NAME: &'static str = "first";

        fn handle(
            &self,
            _cx: JobCtx,
            event: Pinged,
        ) -> impl Future<Output = anyhow::Result<()>> + Send {
            if let Ok(mut seen) = self.0.lock() {
                seen.push(("first", event.n));
            }
            std::future::ready(Ok(()))
        }
    }

    #[derive(Debug, Clone)]
    struct Second(Seen);

    impl Subscriber<Pinged> for Second {
        const NAME: &'static str = "second";
        const LANE: Lane = Lane { name: "evtest", concurrency: 2 };

        fn handle(
            &self,
            _cx: JobCtx,
            event: Pinged,
        ) -> impl Future<Output = anyhow::Result<()>> + Send {
            if let Ok(mut seen) = self.0.lock() {
                seen.push(("second", event.n));
            }
            std::future::ready(Ok(()))
        }
    }

    #[derive(Debug, Clone)]
    struct Failing;

    impl Subscriber<Pinged> for Failing {
        const NAME: &'static str = "failing";
        const MAX_ATTEMPTS: u32 = 1;

        fn handle(
            &self,
            _cx: JobCtx,
            _event: Pinged,
        ) -> impl Future<Output = anyhow::Result<()>> + Send {
            std::future::ready(Err(anyhow::anyhow!("nope")))
        }
    }

    #[derive(Debug)]
    struct EvTest {
        seen: Seen,
        with_failing: bool,
    }

    impl Module for EvTest {
        fn name(&self) -> &'static str {
            "evtest"
        }

        fn describe(&self) -> &'static str {
            "Event tests"
        }

        fn register(&self, cx: &mut ModuleContext<'_>) -> anyhow::Result<()> {
            cx.subscribe::<Pinged, _>(First(Arc::clone(&self.seen)))?;
            cx.subscribe::<Pinged, _>(Second(Arc::clone(&self.seen)))?;
            if self.with_failing {
                cx.subscribe::<Pinged, _>(Failing)?;
            }
            Ok(())
        }
    }

    async fn app(with_failing: bool) -> (TestApp, Seen) {
        let seen = Seen::default();
        let module = EvTest { seen: Arc::clone(&seen), with_failing };
        (TestApp::builder().module(module).build().await, seen)
    }

    async fn job_count(app: &TestApp) -> i64 {
        sqlx::query_scalar("SELECT count(*) FROM jobs")
            .fetch_one(app.platform().db().read())
            .await
            .unwrap()
    }

    async fn publish<E: Event>(app: &TestApp, event: &E, commit: bool) {
        let platform = app.platform();
        let mut tx = platform.db().write().await.unwrap();
        platform.bus().publish(&mut tx, event).await.unwrap();
        if commit {
            tx.commit().await.unwrap();
        }
    }

    #[tokio::test]
    async fn publishing_queues_one_delivery_per_subscriber() {
        let (app, seen) = app(true).await;
        publish(&app, &Pinged { n: 7 }, true).await;
        assert_eq!(job_count(&app).await, 3, "one row per subscriber");

        let run = app.run_jobs().await;
        assert_eq!((run.done, run.dead), (2, 1), "two deliveries succeed; the failing one dies");
        let mut seen = seen.lock().unwrap().clone();
        seen.sort_unstable();
        assert_eq!(seen, [("first", 7), ("second", 7)], "each subscriber got the event");
    }

    #[tokio::test]
    async fn an_event_with_no_subscribers_writes_nothing() {
        let (app, _) = app(false).await;
        publish(&app, &Unheard { n: 1 }, true).await;
        assert_eq!(job_count(&app).await, 0, "no rows");
    }

    #[tokio::test]
    async fn a_rolled_back_publish_writes_nothing() {
        let (app, _) = app(false).await;
        publish(&app, &Pinged { n: 1 }, false).await;
        assert_eq!(job_count(&app).await, 0, "the transaction never committed");
    }

    #[derive(Debug)]
    struct Subscribes;

    impl Module for Subscribes {
        fn name(&self) -> &'static str {
            "subscribes"
        }

        fn describe(&self) -> &'static str {
            "Registers a subscriber twice"
        }

        fn register(&self, cx: &mut ModuleContext<'_>) -> anyhow::Result<()> {
            cx.subscribe::<Pinged, _>(Failing)?;
            let again = cx.subscribe::<Pinged, _>(Failing).unwrap_err().to_string();
            assert!(again.contains("already registered"), "{again}");
            let lane = cx.subscribe::<Pinged, _>(Second(Seen::default())).unwrap_err().to_string();
            assert!(lane.contains("lane names must start with the module name"), "{lane}");
            let fan_out = cx.event_fan_out(Recorder).unwrap_err().to_string();
            assert!(fan_out.contains("only core may"), "{fan_out}");
            Ok(())
        }
    }

    #[tokio::test]
    async fn subscriber_names_are_unique_and_lanes_belong_to_the_module() {
        TestApp::builder().module(Subscribes).build().await;
    }

    /// Stands in for the hook runner: sees every event `publish` handles.
    #[derive(Debug, Clone)]
    struct Recorder;

    impl EventFanOut for Recorder {
        fn fan_out<'a>(
            &'a self,
            _tx: &'a mut WriteTx,
            _event: &'a str,
            _payload: &'a str,
        ) -> BoxFuture<'a, anyhow::Result<()>> {
            Box::pin(std::future::ready(Ok(())))
        }
    }
}
