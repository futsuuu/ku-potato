use futures_util::StreamExt as _;

/// Failures shared by HTTP requests and response validation.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("Google authentication is required")]
    AuthenticationRequired,
    #[error("Google Drive denied access to the file")]
    AccessDenied,
    #[error("Google Drive request failed: {0}")]
    Request(#[from] reqwest::Error),
    #[error("Unexpected Google Drive response status: {status}")]
    UnexpectedStatus { status: reqwest::StatusCode },
    /// An unsafe, malformed or incomplete response that must not be used.
    /// The reason is diagnostic text, not a category callers should match on.
    #[error("Invalid Google Drive response: {reason}")]
    InvalidResponse {
        reason: &'static str,
        #[source]
        source: Option<Box<dyn std::error::Error + Send + Sync>>,
    },
}

impl Error {
    pub(crate) fn invalid_response(reason: &'static str) -> Self {
        Self::InvalidResponse {
            reason,
            source: None,
        }
    }

    pub(crate) fn invalid_response_source(
        reason: &'static str,
        source: impl std::error::Error + Send + Sync + 'static,
    ) -> Self {
        Self::InvalidResponse {
            reason,
            source: Some(Box::new(source)),
        }
    }
}

pub(crate) async fn send_request(
    http: &reqwest::Client,
    mut request_url: url::Url,
    requests: &mut usize,
) -> Result<reqwest::Response, Error> {
    while *requests < 10 {
        *requests += 1;
        if request_url.host_str() == Some("accounts.google.com") {
            return Err(Error::AuthenticationRequired);
        }
        if !is_allowed_request_url(&request_url) {
            return Err(Error::invalid_response("redirect URL is not allowed"));
        }
        let response = http
            .get(request_url.clone())
            .header("Accept-Encoding", "identity")
            .send()
            .await?;
        if response.status().is_redirection() {
            let location = response
                .headers()
                .get("Location")
                .ok_or_else(|| Error::invalid_response("missing redirect location"))?
                .to_str()
                .map_err(|source| {
                    Error::invalid_response_source("invalid redirect location header", source)
                })?;
            request_url = request_url
                .join(location)
                .map_err(|source| Error::invalid_response_source("invalid redirect URL", source))?;
            continue;
        }
        return match response.status().as_u16() {
            200 => Ok(response),
            401 => Err(Error::AuthenticationRequired),
            403 => Err(Error::AccessDenied),
            _ => Err(Error::UnexpectedStatus {
                status: response.status(),
            }),
        };
    }
    Err(Error::invalid_response("request limit exceeded"))
}

#[cfg(test)]
#[tokio::test]
async fn empty_store_defers_authentication_until_required() {
    let cookies = std::sync::Arc::new(reqwest::cookie::Jar::default());
    let client = crate::Client::new(cookies).unwrap();
    let login = url::Url::parse("https://accounts.google.com/ServiceLogin").unwrap();
    let mut requests = 0;
    assert!(matches!(
        send_request(&client.http, login, &mut requests).await,
        Err(Error::AuthenticationRequired)
    ));
}

pub(crate) async fn read_body(response: reqwest::Response, limit: usize) -> Result<Vec<u8>, Error> {
    let mut body = Vec::new();
    let mut stream = response.bytes_stream();
    while let Some(chunk) = stream.next().await {
        let chunk = chunk?;
        if chunk.len() > limit.saturating_sub(body.len()) {
            return Err(Error::invalid_response("HTML body exceeds size limit"));
        }
        body.extend_from_slice(&chunk);
    }
    Ok(body)
}

#[cfg(test)]
#[tokio::test]
async fn html_responses_are_bounded() {
    let response = || reqwest::Response::from(http::Response::new("12345"));
    assert_eq!(read_body(response(), 5).await.unwrap(), b"12345");
    assert!(matches!(
        read_body(response(), 4).await,
        Err(Error::InvalidResponse {
            reason: "HTML body exceeds size limit",
            ..
        })
    ));
}

pub(crate) fn is_allowed_request_url(url: &url::Url) -> bool {
    url.scheme() == "https"
        && url.port().is_none()
        && url.username().is_empty()
        && url.password().is_none()
        && url.host_str().is_some_and(|host| {
            host == "drive.google.com"
                || host == "drive.usercontent.google.com"
                || host == "googleusercontent.com"
                || host.ends_with(".googleusercontent.com")
        })
}

#[test]
fn redirect_destinations_are_restricted() {
    for url in [
        "http://drive.google.com/uc",
        "https://drive.google.com.evil.example/uc",
        "https://user@drive.google.com/uc",
        "https://drive.google.com:444/uc",
        "https://example.com/",
    ] {
        assert!(!is_allowed_request_url(&url::Url::parse(url).unwrap()));
    }
    for url in [
        "https://drive.google.com/uc",
        "https://drive.usercontent.google.com/download",
        "https://abc.googleusercontent.com/download",
    ] {
        assert!(is_allowed_request_url(&url::Url::parse(url).unwrap()));
    }
}
