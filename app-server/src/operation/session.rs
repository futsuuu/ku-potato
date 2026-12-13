impl super::Coordinator {
    pub(super) async fn with_lms_session<T, F, Fut>(&self, mut run: F) -> Result<T, super::Error>
    where
        F: FnMut() -> Fut,
        Fut: std::future::Future<Output = Result<T, crate::browser_worker::Error>>,
    {
        match run().await {
            Err(crate::browser_worker::Error::AuthenticationRequired) => {
                {
                    let _guard = self.session_refresh.lock().await;
                    let cookies = self.user_browser.sso_cookies().await?;
                    self.set_authentication(
                        crate::user_browser::Provider::KogakuinSso,
                        crate::model::Authentication::Authenticated,
                    )
                    .await;
                    self.browser_worker.set_sso_cookies(cookies).await?;
                }
                Ok(run().await?)
            }
            result => Ok(result?),
        }
    }
}

#[tokio::test]
async fn authentication_retries_forward_cookies_once() {
    let fixture = crate::rpc::tests::Fixture::new().await;
    fixture
        .service
        .require_sso_cookies
        .store(true, std::sync::atomic::Ordering::SeqCst);
    let operations = fixture.operations().await;
    operations
        .with_lms_session(|| operations.browser_worker.fetch_courses())
        .await
        .unwrap();
    assert_eq!(
        fixture
            .service
            .courses_calls
            .load(std::sync::atomic::Ordering::SeqCst),
        2
    );
    assert_eq!(
        fixture
            .service
            .cookie_calls
            .load(std::sync::atomic::Ordering::SeqCst),
        1
    );
}

#[tokio::test]
async fn authentication_retries_stop_after_one_refresh() {
    let fixture = crate::rpc::tests::Fixture::new().await;
    let operations = fixture.operations().await;
    let mut attempts = 0;
    let result = operations
        .with_lms_session(|| {
            attempts += 1;
            std::future::ready(Err::<(), _>(
                crate::browser_worker::Error::AuthenticationRequired,
            ))
        })
        .await;
    assert!(matches!(
        result,
        Err(crate::operation::Error::BrowserWorker(
            crate::browser_worker::Error::AuthenticationRequired
        ))
    ));
    assert_eq!(attempts, 2);
    assert_eq!(
        fixture
            .service
            .cookie_calls
            .load(std::sync::atomic::Ordering::SeqCst),
        1
    );
}

#[tokio::test]
async fn success_and_non_authentication_failures_do_not_request_cookies() {
    let fixture = crate::rpc::tests::Fixture::new().await;
    let operations = fixture.operations().await;
    assert_eq!(
        operations
            .with_lms_session(|| std::future::ready(Ok::<_, crate::browser_worker::Error>(
                "completed"
            )))
            .await
            .unwrap(),
        "completed"
    );
    let mut attempts = 0;
    let result = operations
        .with_lms_session(|| {
            attempts += 1;
            std::future::ready(Err::<(), _>(crate::browser_worker::Error::Source {
                message: "Source unavailable".into(),
            }))
        })
        .await;
    assert!(matches!(
        result,
        Err(crate::operation::Error::BrowserWorker(
            crate::browser_worker::Error::Source { .. }
        ))
    ));
    assert_eq!(attempts, 1);
    assert_eq!(
        fixture
            .service
            .cookie_calls
            .load(std::sync::atomic::Ordering::SeqCst),
        0
    );
}
