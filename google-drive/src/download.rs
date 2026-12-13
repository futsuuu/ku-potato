use futures_util::StreamExt as _;

mod confirmation;

/// Failures before a downloadable response has been obtained.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("Google Drive did not return a downloadable file")]
    NotDownloadable,
    #[error(transparent)]
    Request(#[from] crate::request::Error),
}

/// Failures while consuming an already accepted download body.
#[derive(Debug, thiserror::Error)]
pub enum StreamError {
    #[error("Google Drive response body failed: {0}")]
    Request(#[from] reqwest::Error),
    #[error(
        "Google Drive download size does not match: expected {expected} bytes, received {received}"
    )]
    SizeMismatch { expected: u64, received: u64 },
    #[error(
        "Google Drive download size overflowed after {received} bytes and a chunk of {chunk_size} bytes"
    )]
    SizeOverflow { received: u64, chunk_size: usize },
}

/// A download ready to stream. The filename is remote metadata, not a safe local path.
pub struct Response {
    pub filename: String,
    pub content_length: Option<u64>,
    pub content_type: Option<String>,
    response: reqwest::Response,
}

impl Response {
    /// Checks the received length while streaming, including at end-of-stream.
    ///
    /// Once a response is returned, only transport or byte-count errors can occur;
    /// login requirements and access checks belong to `Error`.
    pub fn bytes_stream(
        self,
    ) -> impl futures_util::Stream<Item = Result<bytes::Bytes, StreamError>> + Send {
        let expected = self.content_length;
        async_stream::try_stream! {
            let mut stream = self.response.bytes_stream();
            let mut size = 0_u64;
            while let Some(chunk) = stream.next().await {
                let chunk = chunk.map_err(StreamError::Request)?;
                size = size.checked_add(chunk.len() as u64)
                    .ok_or(StreamError::SizeOverflow { received: size, chunk_size: chunk.len() })?;
                if let Some(expected) = expected
                    && size > expected
                {
                    Err(StreamError::SizeMismatch { expected, received: size })?;
                }
                yield chunk;
            }
            if let Some(expected) = expected
                && size != expected
            {
                Err(StreamError::SizeMismatch { expected, received: size })?;
            }
        }
    }
}

pub(crate) async fn download_file(
    http: &reqwest::Client,
    link: &crate::link::File,
) -> Result<Response, Error> {
    let mut request_url = link.download_url();
    let mut requests = 0;
    for confirmations in 0..=3 {
        let response =
            crate::request::send_request(http, request_url.clone(), &mut requests).await?;
        if let Some(filename) = parse_attachment_filename(response.headers()) {
            return Ok(Response {
                filename,
                content_length: response.content_length(),
                content_type: response
                    .headers()
                    .get("Content-Type")
                    .and_then(|value| value.to_str().ok())
                    .map(str::to_owned),
                response,
            });
        }
        if confirmations == 3 {
            return Err(
                crate::request::Error::invalid_response("confirmation limit exceeded").into(),
            );
        }
        let base = response.url().clone();
        let body = crate::request::read_body(response, 1 << 20).await?;
        request_url =
            confirmation::parse_confirmation_url(&body, &base, link.id(), link.resource_key())?;
    }
    Err(crate::request::Error::invalid_response("confirmation limit exceeded").into())
}

fn parse_attachment_filename(headers: &reqwest::header::HeaderMap) -> Option<String> {
    // Drive also sends raw UTF-8, not just ASCII or RFC 2231 filename parameters.
    let value = std::str::from_utf8(
        headers
            .get(reqwest::header::CONTENT_DISPOSITION)?
            .as_bytes(),
    )
    .ok()?;
    let disposition = mailparse::parse_content_disposition(value);
    if disposition.disposition != mailparse::DispositionType::Attachment {
        return None;
    }
    disposition.params.get("filename").cloned()
}

#[cfg(test)]
fn create_download(content: &'static [u8], expected: Option<u64>) -> Response {
    Response {
        filename: "../remote.pdf".into(),
        content_length: expected,
        content_type: Some("application/pdf".into()),
        response: reqwest::Response::from(http::Response::new(content)),
    }
}

#[cfg(test)]
#[tokio::test]
async fn streaming_checks_sizes_without_touching_the_filesystem() {
    for expected in [Some(5), None] {
        let download = create_download(b"hello", expected);
        assert_eq!(download.filename, "../remote.pdf");
        let chunks = download.bytes_stream().collect::<Vec<_>>().await;
        assert_eq!(chunks.len(), 1);
        assert_eq!(chunks[0].as_ref().unwrap().as_ref(), b"hello");
    }
    for expected in [4, 6] {
        let chunks = create_download(b"hello", Some(expected))
            .bytes_stream()
            .collect::<Vec<_>>()
            .await;
        assert!(matches!(
            chunks.last().unwrap(),
            Err(StreamError::SizeMismatch { expected: actual, received: 5 }) if *actual == expected
        ));
    }
    assert!(
        create_download(b"", Some(0))
            .bytes_stream()
            .collect::<Vec<_>>()
            .await
            .is_empty()
    );
}

#[cfg(test)]
#[tokio::test]
async fn streaming_transport_errors_remain_body_errors() {
    let body = reqwest::Body::wrap_stream(futures_util::stream::iter([Err::<bytes::Bytes, _>(
        std::io::Error::other("broken response body"),
    )]));
    let download = Response {
        filename: "file.pdf".into(),
        content_length: None,
        content_type: None,
        response: http::Response::new(body).into(),
    };
    let chunks = download.bytes_stream().collect::<Vec<_>>().await;
    assert_eq!(chunks.len(), 1);
    let error = chunks.into_iter().next().unwrap().unwrap_err();
    assert!(matches!(&error, StreamError::Request(_)));
    assert!(
        std::error::Error::source(&error)
            .unwrap()
            .is::<reqwest::Error>()
    );
}

#[test]
fn attachment_filename_decodes_utf8_without_relaxing_response_detection() {
    let mut headers = reqwest::header::HeaderMap::new();
    assert_eq!(parse_attachment_filename(&headers), None);
    for (value, expected) in [
        (
            b"attachment; filename=\"handout.pdf\"".as_slice(),
            Some("handout.pdf"),
        ),
        (
            "attachment; filename=\"講義資料.pdf\"".as_bytes(),
            Some("講義資料.pdf"),
        ),
        (
            b"attachment; filename*=UTF-8''%E8%AC%9B%E7%BE%A9.pdf",
            Some("講義.pdf"),
        ),
        (b"inline; filename=\"handout.pdf\"", None),
        (b"attachment", None),
        (b"attachment; filename=\"\xff.pdf\"", None),
    ] {
        headers.insert(
            reqwest::header::CONTENT_DISPOSITION,
            reqwest::header::HeaderValue::from_bytes(value).unwrap(),
        );
        assert_eq!(parse_attachment_filename(&headers).as_deref(), expected);
    }
}
