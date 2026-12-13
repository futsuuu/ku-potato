impl super::Coordinator {
    pub(super) async fn with_lms_session<T, F, Fut>(&self, mut run: F) -> Result<T, super::Error>
    where
        F: FnMut() -> Fut,
        Fut: std::future::Future<Output = Result<T, crate::browser_worker::Error>>,
    {
        let result = run().await;
        if !matches!(
            result,
            Err(crate::browser_worker::Error::AuthenticationRequired)
        ) {
            return result.map_err(super::Error::from);
        }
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
        match run().await {
            Err(crate::browser_worker::Error::AuthenticationRequired) => {
                Err(super::Error::LmsSessionUnavailable)
            }
            result => result.map_err(super::Error::from),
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
async fn authentication_rejection_after_refresh_is_a_source_failure() {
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
    let error = result.unwrap_err();
    assert!(matches!(error, super::Error::LmsSessionUnavailable));
    assert_eq!(
        crate::error::Public::from(&error).reason,
        crate::error::Reason::Source
    );
    assert!(matches!(
        operations
            .cached_authentication(crate::user_browser::Provider::KogakuinSso)
            .await,
        crate::model::Authentication::Authenticated,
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
