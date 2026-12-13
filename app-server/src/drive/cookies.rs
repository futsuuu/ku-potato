pub(super) fn create_cookie_store(
    cookies: Vec<crate::browser::v1::Cookie>,
) -> Result<reqwest_cookie_store::CookieStoreMutex, super::Error> {
    let mut store = reqwest_cookie_store::CookieStore::new();
    for cookie in cookies {
        if cookie.partition_key.is_some() {
            continue;
        }
        let domain = cookie.domain.trim_start_matches('.');
        let host = url::Host::parse(domain).map_err(super::Error::CookieDomain)?;
        let origin =
            url::Url::parse(&format!("https://{host}/")).map_err(super::Error::CookieDomain)?;
        let mut raw = reqwest_cookie_store::RawCookie::build((cookie.name, cookie.value))
            .path(cookie.path)
            .secure(cookie.secure)
            .http_only(cookie.http_only);
        if cookie.domain.starts_with('.') {
            raw = raw.domain(cookie.domain);
        }
        if let Some(expires) = cookie.expires {
            let expires: time::OffsetDateTime = std::time::SystemTime::from(
                crate::rpc::decode_timestamp(expires).ok_or(super::Error::CookieExpiration)?,
            )
            .into();
            raw = raw.expires(expires);
        }
        store.store_response_cookies(std::iter::once(raw.build()), &origin);
    }
    Ok(reqwest_cookie_store::CookieStoreMutex::new(store))
}

#[cfg(test)]
fn create_cookie(domain: &str) -> crate::browser::v1::Cookie {
    crate::browser::v1::Cookie {
        name: "SID".into(),
        value: "test".into(),
        domain: domain.into(),
        path: "/".into(),
        secure: true,
        http_only: true,
        ..Default::default()
    }
}

#[test]
fn browser_cookie_conversion_preserves_scope_and_excludes_unusable_cookies() {
    use reqwest::cookie::CookieStore as _;

    let mut scoped = create_cookie("drive.google.com");
    scoped.name = "SCOPED".into();
    scoped.path = "/uc".into();
    let mut expired = create_cookie(".google.com");
    expired.name = "EXPIRED".into();
    expired.expires = Some(prost_types::Timestamp {
        seconds: 1,
        nanos: 0,
    });
    let mut partitioned = create_cookie(".google.com");
    partitioned.name = "PARTITIONED".into();
    partitioned.partition_key = Some(Default::default());
    let mut future = create_cookie(".google.com");
    future.name = "FUTURE".into();
    future.expires = Some(prost_types::Timestamp {
        seconds: chrono::Utc::now().timestamp() + 3600,
        nanos: 0,
    });
    let store = create_cookie_store(vec![
        create_cookie(".google.com"),
        scoped,
        expired,
        partitioned,
        future,
    ])
    .unwrap();
    let values = |url| {
        store
            .cookies(&url::Url::parse(url).unwrap())
            .map(|value| value.to_str().unwrap().to_owned())
            .unwrap_or_default()
    };
    let download = values("https://drive.google.com/uc");
    assert!(download.contains("SID=test"));
    assert!(download.contains("SCOPED=test"));
    assert!(download.contains("FUTURE=test"));
    assert!(!download.contains("EXPIRED"));
    assert!(!download.contains("PARTITIONED"));
    assert!(!values("https://accounts.google.com/").contains("SCOPED"));
    assert!(!values("https://drive.google.com/elsewhere").contains("SCOPED"));
    assert_eq!(values("https://google.com.evil.example/"), "");
    assert_eq!(values("http://drive.google.com/uc"), "");
    let empty = create_cookie_store(Vec::new()).unwrap();
    assert!(
        empty
            .cookies(&url::Url::parse("https://drive.google.com/uc").unwrap())
            .is_none()
    );
}

#[test]
fn cookie_conversion_checks_only_attributes_used_by_the_http_client() {
    let mut cookie = create_cookie("example.com");
    cookie.same_site = 999;
    cookie.priority = 999;
    cookie.source_scheme = 999;
    assert!(create_cookie_store(vec![cookie.clone()]).is_ok());

    cookie.expires = Some(prost_types::Timestamp {
        seconds: 0,
        nanos: -1,
    });
    assert!(matches!(
        create_cookie_store(vec![cookie]),
        Err(super::Error::CookieExpiration)
    ));
    assert!(matches!(
        create_cookie_store(vec![create_cookie("example.com/path")]),
        Err(super::Error::CookieDomain(_))
    ));
}
