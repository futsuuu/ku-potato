use axum::http::{self, header};
use axum::response::IntoResponse as _;
use sha2::Digest as _;
use tokio::io::AsyncReadExt as _;

pub(super) async fn serve(
    files: &crate::files::Store,
    file: crate::files::OpenedFile,
    request: axum::extract::Request,
) -> Result<axum::response::Response, super::Error> {
    let digest = sha2::Sha256::new()
        .chain_update(file.metadata.content_hash.as_ref())
        .chain_update(file.metadata.original_filename.as_bytes())
        .finalize();
    let tag = format!("\"{}\"", hex::encode(digest));
    let mut headers = http::HeaderMap::new();
    headers.insert(header::ETAG, tag.parse()?);
    let request_headers = request.headers();
    if let Some(status) = evaluate_preconditions(request_headers, &tag) {
        file.verify().await?;
        return Ok((status, headers).into_response());
    }

    let size = file.metadata.original_size;
    let range = if request.method() != http::Method::GET
        || request_headers.contains_key(header::IF_RANGE)
            && !read_single_header(request_headers, header::IF_RANGE)
                .is_some_and(|value| value == tag.as_str())
    {
        ByteRange::Ignore
    } else {
        read_single_header(request_headers, header::RANGE)
            .and_then(|value| value.to_str().ok())
            .map_or(ByteRange::Ignore, |value| parse_byte_range(value, size))
    };
    headers.insert(
        header::ACCEPT_RANGES,
        http::HeaderValue::from_static("bytes"),
    );
    let status;
    let selected = match range {
        ByteRange::Ignore => {
            status = http::StatusCode::OK;
            0..size
        }
        ByteRange::Partial(range) => {
            status = http::StatusCode::PARTIAL_CONTENT;
            headers.insert(
                header::CONTENT_RANGE,
                format!("bytes {}-{}/{size}", range.start, range.end - 1).parse()?,
            );
            range
        }
        ByteRange::Unsatisfiable => {
            file.verify().await?;
            headers.insert(header::CONTENT_RANGE, format!("bytes */{size}").parse()?);
            return Ok((http::StatusCode::RANGE_NOT_SATISFIABLE, headers).into_response());
        }
    };
    let length = selected.end - selected.start;
    headers.insert(header::CONTENT_LENGTH, length.into());
    headers.insert(
        header::CONTENT_TYPE,
        http::HeaderValue::from_static("application/octet-stream"),
    );
    let filename = crate::files::safe_filename(&file.metadata.original_filename);
    let encoded =
        percent_encoding::utf8_percent_encode(&filename, percent_encoding::NON_ALPHANUMERIC);
    headers.insert(
        header::CONTENT_DISPOSITION,
        format!("attachment; filename=\"resource\"; filename*=UTF-8''{encoded}").parse()?,
    );
    let body = if request.method() == http::Method::HEAD || length == 0 {
        file.verify().await?;
        axum::body::Body::empty()
    } else {
        let reader = files.open_verified(file, selected.start).await?;
        axum::body::Body::from_stream(tokio_util::io::ReaderStream::new(reader.take(length)))
    };
    Ok((status, headers, body).into_response())
}

fn evaluate_preconditions(headers: &http::HeaderMap, tag: &str) -> Option<http::StatusCode> {
    if match_tag_condition(headers, header::IF_MATCH, tag, true) == Some(false) {
        Some(http::StatusCode::PRECONDITION_FAILED)
    } else if match_tag_condition(headers, header::IF_NONE_MATCH, tag, false) == Some(true) {
        Some(http::StatusCode::NOT_MODIFIED)
    } else {
        None
    }
}

fn read_single_header(
    headers: &http::HeaderMap,
    name: http::HeaderName,
) -> Option<&http::HeaderValue> {
    let mut values = headers.get_all(name).iter();
    let value = values.next()?;
    values.next().is_none().then_some(value)
}

fn match_tag_condition(
    headers: &http::HeaderMap,
    name: http::HeaderName,
    tag: &str,
    strong: bool,
) -> Option<bool> {
    let mut values = headers.get_all(name).iter().peekable();
    let first = values.next()?.as_bytes();
    if first.trim_ascii() == b"*" && values.peek().is_none() {
        return Some(true);
    }
    let mut matched = false;
    for mut list in std::iter::once(first).chain(values.map(http::HeaderValue::as_bytes)) {
        while !list.is_empty() {
            list = list.trim_ascii_start();
            if let Some(rest) = list.strip_prefix(b",") {
                list = rest;
                continue;
            }
            if list.is_empty() {
                break;
            }
            let weak = list.strip_prefix(b"W/");
            let quoted = weak.unwrap_or(list);
            let opaque = quoted.strip_prefix(b"\"")?;
            let end = opaque.iter().position(|&byte| byte == b'"')?;
            if !opaque[..end]
                .iter()
                .all(|&byte| matches!(byte, 0x21 | 0x23..=0x7e | 0x80..=0xff))
            {
                return None;
            }
            matched |= (!strong || weak.is_none()) && quoted[..end + 2] == *tag.as_bytes();
            let remaining = opaque[end + 1..].trim_ascii_start();
            if remaining.is_empty() {
                break;
            }
            list = remaining.strip_prefix(b",")?;
        }
    }
    Some(matched)
}

#[derive(Debug, PartialEq, Eq)]
enum ByteRange {
    Ignore,
    Partial(std::ops::Range<u64>),
    Unsatisfiable,
}

fn parse_byte_range(value: &str, size: u64) -> ByteRange {
    let Some((unit, ranges)) = value.split_once('=') else {
        return ByteRange::Unsatisfiable;
    };
    if !unit.eq_ignore_ascii_case("bytes") {
        return ByteRange::Ignore;
    }
    let mut ranges = ranges
        .split(',')
        .map(str::trim_ascii)
        .filter(|range| !range.is_empty());
    let Some(first) = ranges.next() else {
        return ByteRange::Unsatisfiable;
    };
    let Ok(range) = parse_range_member(first, size) else {
        return ByteRange::Unsatisfiable;
    };
    let mut satisfiable = range.is_some();
    let mut multiple = false;
    for member in ranges {
        let Ok(member) = parse_range_member(member, size) else {
            return ByteRange::Unsatisfiable;
        };
        satisfiable |= member.is_some();
        multiple = true;
    }
    if !satisfiable {
        ByteRange::Unsatisfiable
    } else if multiple || size == 0 {
        ByteRange::Ignore
    } else {
        range.map_or(ByteRange::Unsatisfiable, ByteRange::Partial)
    }
}

fn parse_range_member(value: &str, size: u64) -> Result<Option<std::ops::Range<u64>>, ()> {
    let (start, end) = value.split_once('-').ok_or(())?;
    if start.is_empty() {
        let suffix = read_decimal(end)?;
        return Ok((suffix > 0).then_some(size.saturating_sub(suffix)..size));
    }
    let end = if end.is_empty() {
        u64::MAX
    } else {
        let first = start.trim_start_matches('0');
        let last = end.trim_start_matches('0');
        if first
            .len()
            .cmp(&last.len())
            .then_with(|| first.cmp(last))
            .is_gt()
        {
            return Err(());
        }
        read_decimal(end)?
    };
    let start = read_decimal(start)?;
    Ok((start < size).then_some(start..end.saturating_add(1).min(size)))
}

fn read_decimal(value: &str) -> Result<u64, ()> {
    if value.is_empty() {
        return Err(());
    }
    value.bytes().try_fold(0_u64, |number, digit| {
        if digit.is_ascii_digit() {
            Ok(number
                .saturating_mul(10)
                .saturating_add(u64::from(digit - b'0')))
        } else {
            Err(())
        }
    })
}

#[cfg(test)]
mod tests {
    #[test]
    fn empty_file_has_no_bytes_but_a_nonzero_suffix_is_satisfiable() {
        use super::ByteRange::{Ignore, Unsatisfiable};

        for (value, expected) in [
            ("bytes=0-0", Unsatisfiable),
            ("bytes=0-", Unsatisfiable),
            ("bytes=-0", Unsatisfiable),
            ("bytes=-1", Ignore),
            ("bytes=0-0, -10", Ignore),
        ] {
            assert_eq!(super::parse_byte_range(value, 0), expected, "{value}");
        }
    }
}
