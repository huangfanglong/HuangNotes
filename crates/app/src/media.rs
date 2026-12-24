//! Serves files to the interface, for the desktop's own protocol and for HTTP.

use http::{Response, StatusCode, header};
use huangnotes_core::{Error, Library};

/// Longest piece sent for one range request. Players ask for the next one.
const PIECE: u64 = 4 << 20;

/// `range` is the value of the Range header, `width` the widest picture wanted.
pub fn respond(lib: &Library, hash: &str, width: Option<u32>, range: Option<&str>) -> Response<Vec<u8>> {
    match read(lib, hash, width, range) {
        Ok(response) => response,
        Err(e) => {
            let status = match e {
                Error::Locked => StatusCode::FORBIDDEN,
                Error::Invalid(_) => StatusCode::NOT_FOUND,
                _ => StatusCode::INTERNAL_SERVER_ERROR,
            };
            build(
                status,
                "text/plain; charset=utf-8",
                |b| b.header(header::CACHE_CONTROL, "no-store"),
                e.to_string().into_bytes(),
            )
        }
    }
}

fn build(
    status: StatusCode,
    mime: &str,
    more: impl FnOnce(http::response::Builder) -> http::response::Builder,
    body: Vec<u8>,
) -> Response<Vec<u8>> {
    let base = Response::builder()
        .status(status)
        .header(header::CONTENT_TYPE, mime)
        .header(header::X_CONTENT_TYPE_OPTIONS, "nosniff")
        // An SVG opened by itself must not run scripts as part of the app.
        .header(header::CONTENT_SECURITY_POLICY, "sandbox; default-src 'none'; style-src 'unsafe-inline'")
        .header(header::ACCESS_CONTROL_ALLOW_ORIGIN, "*");
    more(base).body(body).unwrap_or_default()
}

fn read(
    lib: &Library,
    hash: &str,
    width: Option<u32>,
    range: Option<&str>,
) -> huangnotes_core::Result<Response<Vec<u8>>> {
    let known = lib.file(hash)?;
    // A protected file must not outlive its unlocking in a cache.
    let sealed = known.as_ref().is_some_and(|f| f.is_sealed());
    let cache = if sealed { "no-store" } else { "private, max-age=31536000, immutable" };
    if let Some(width) = width
        && let Some((bytes, mime)) = lib.thumbnail(hash, width)?
    {
        return Ok(build(StatusCode::OK, mime, |b| b.header(header::CACHE_CONTROL, cache), bytes));
    }
    let mut file = lib.open_file(hash)?;
    let (size, mime) = (file.info.size, file.info.mime.clone());
    let Some(range) = range else {
        let body = file.read_all()?;
        return Ok(build(
            StatusCode::OK,
            &mime,
            |b| b.header(header::CACHE_CONTROL, cache).header(header::ACCEPT_RANGES, "bytes"),
            body,
        ));
    };
    let Some((start, end)) = parse_range(range, size) else {
        return Ok(build(
            StatusCode::RANGE_NOT_SATISFIABLE,
            &mime,
            |b| b.header(header::CONTENT_RANGE, format!("bytes */{size}")),
            Vec::new(),
        ));
    };
    let end = end.min(start + PIECE - 1);
    let body = file.read(start, (end - start + 1) as usize)?;
    Ok(build(
        StatusCode::PARTIAL_CONTENT,
        &mime,
        |b| {
            b.header(header::CACHE_CONTROL, cache)
                .header(header::ACCEPT_RANGES, "bytes")
                .header(header::CONTENT_RANGE, format!("bytes {start}-{end}/{size}"))
        },
        body,
    ))
}

/// First and last byte of a single range.
fn parse_range(range: &str, size: u64) -> Option<(u64, u64)> {
    let (first, last) = range.strip_prefix("bytes=")?.split(',').next()?.trim().split_once('-')?;
    let last_byte = size.checked_sub(1)?;
    let (start, end) = match (first.is_empty(), last.is_empty()) {
        (false, false) => (first.parse().ok()?, last.parse::<u64>().ok()?.min(last_byte)),
        (false, true) => (first.parse().ok()?, last_byte),
        (true, false) => (size.saturating_sub(last.parse().ok()?), last_byte),
        (true, true) => return None,
    };
    (start <= end).then_some((start, end))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_ranges() {
        assert_eq!(parse_range("bytes=0-", 100), Some((0, 99)));
        assert_eq!(parse_range("bytes=10-19", 100), Some((10, 19)));
        assert_eq!(parse_range("bytes=90-500", 100), Some((90, 99)));
        assert_eq!(parse_range("bytes=-5", 100), Some((95, 99)));
        for bad in ["bytes=100-", "bytes=5-2", "bytes=-", "items=0-1", "bytes=a-b"] {
            assert_eq!(parse_range(bad, 100), None, "{bad}");
        }
        assert_eq!(parse_range("bytes=0-", 0), None);
    }
}
