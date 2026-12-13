pub(super) fn parse_confirmation_url(
    body: &[u8],
    base: &url::Url,
    link: &crate::link::File,
) -> Result<url::Url, super::Error> {
    let html = std::str::from_utf8(body).map_err(|source| {
        crate::request::Error::invalid_response_source("invalid HTML encoding", source)
    })?;
    let document = scraper::Html::parse_document(html);
    let selector = scraper::Selector::parse("form#download-form").expect("valid static selector");
    let form = document
        .select(&selector)
        .next()
        .ok_or(super::Error::NotDownloadable)?;
    let action = form
        .value()
        .attr("action")
        .ok_or_else(|| crate::request::Error::invalid_response("missing confirmation action"))?;
    let mut request_url = base.join(action).map_err(|source| {
        crate::request::Error::invalid_response_source("invalid confirmation URL", source)
    })?;
    if !crate::request::is_allowed_request_url(&request_url)
        || request_url.host_str() != Some("drive.usercontent.google.com")
        || request_url.path() != "/download"
    {
        return Err(
            crate::request::Error::invalid_response("confirmation URL is not allowed").into(),
        );
    }
    let method = form.value().attr("method").unwrap_or("get");
    if !method.eq_ignore_ascii_case("get") {
        return Err(
            crate::request::Error::invalid_response("confirmation method must be GET").into(),
        );
    }
    let selector = scraper::Selector::parse("input[type=hidden]").expect("valid static selector");
    let mut parameters: std::collections::BTreeMap<String, String> = request_url
        .query_pairs()
        .map(|(key, value)| (key.into_owned(), value.into_owned()))
        .collect();
    for input in form.select(&selector) {
        if let Some(name) = input.value().attr("name") {
            parameters.insert(
                name.into(),
                input.value().attr("value").unwrap_or("").into(),
            );
        }
    }
    if parameters.get("id").map(String::as_str) != Some(link.id()) {
        return Err(
            crate::request::Error::invalid_response("confirmation file ID does not match").into(),
        );
    }
    if parameters.get("export").map(String::as_str) != Some("download") {
        return Err(crate::request::Error::invalid_response(
            "confirmation export must be download",
        )
        .into());
    }
    if parameters.get("confirm").is_none_or(String::is_empty) {
        return Err(crate::request::Error::invalid_response("missing confirmation token").into());
    }
    if let Some(key) = link.resource_key() {
        parameters.insert("resourcekey".into(), key.into());
    }
    request_url
        .query_pairs_mut()
        .clear()
        .extend_pairs(parameters);
    Ok(request_url)
}

#[test]
fn confirmation_forms_cannot_change_file_identity_or_destination() {
    let Some(crate::link::Link::File(link)) =
        crate::link::Link::parse("https://drive.google.com/file/d/abc/view?resourcekey=resource")
    else {
        panic!("expected a file link");
    };
    let base = link.download_url();
    let form = r#"<form id="download-form" action="https://drive.usercontent.google.com/download" method="get"><input type="hidden" name="id" value="abc"><input type="hidden" name="export" value="download"><input type="hidden" name="confirm" value="token"></form>"#;
    let request_url = parse_confirmation_url(form.as_bytes(), &base, &link).unwrap();
    assert!(
        request_url
            .query_pairs()
            .any(|(key, value)| key == "resourcekey" && value == "resource")
    );
    for invalid in [
        form.replace("drive.usercontent.google.com", "evil.example"),
        form.replace("https://", "http://"),
        form.replace("value=\"abc\"", "value=\"other\""),
        form.replace("method=\"get\"", "method=\"post\""),
        form.replace("value=\"download\"", "value=\"preview\""),
        form.replace("value=\"token\"", "value=\"\""),
        form.replace("name=\"confirm\"", "name=\"other\""),
        form.replace("action=", "data-action="),
    ] {
        assert!(matches!(
            parse_confirmation_url(invalid.as_bytes(), &base, &link),
            Err(super::Error::Request(
                crate::request::Error::InvalidResponse { .. }
            ))
        ));
    }
    assert!(matches!(
        parse_confirmation_url(b"<html>Not a download</html>", &base, &link),
        Err(super::Error::NotDownloadable)
    ));
    let encoding = parse_confirmation_url(&[0xff], &base, &link).unwrap_err();
    assert!(
        std::error::Error::source(&encoding)
            .unwrap()
            .is::<std::str::Utf8Error>()
    );
    let url = parse_confirmation_url(
        form.replace("https://drive.usercontent.google.com/download", "http://[")
            .as_bytes(),
        &base,
        &link,
    )
    .unwrap_err();
    assert!(
        std::error::Error::source(&url)
            .unwrap()
            .is::<url::ParseError>()
    );
}
