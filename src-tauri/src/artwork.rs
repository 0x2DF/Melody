//! The `melodyimg` URI scheme: how images reach the WebView (SDS §5).

use melody_core::library::Library;
use tauri::http::{Request, Response, StatusCode, header};
use tauri::{Manager, Runtime, UriSchemeContext};

pub const SCHEME: &str = "melodyimg";

/// `<artwork id>-<size>`.
fn parse(path: &str) -> Option<(&str, u32)> {
    let (id, size) = path.trim_start_matches('/').rsplit_once('-')?;
    Some((id, size.parse().ok()?))
}

pub fn serve<R: Runtime>(
    context: UriSchemeContext<'_, R>,
    request: Request<Vec<u8>>,
) -> Response<Vec<u8>> {
    let bytes = parse(request.uri().path())
        .and_then(|(id, size)| {
            context
                .app_handle()
                .try_state::<Library>()?
                .artwork_file(id, size)
        })
        .and_then(|path| std::fs::read(path).ok());
    let response = Response::builder();
    match bytes {
        // The id is a hash of the image, so it never changes meaning.
        Some(bytes) => response
            .header(header::CONTENT_TYPE, "image/jpeg")
            .header(header::CACHE_CONTROL, "max-age=31536000, immutable")
            .body(bytes),
        None => response.status(StatusCode::NOT_FOUND).body(Vec::new()),
    }
    .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_id_and_size() {
        assert_eq!(parse("/abc-300"), Some(("abc", 300)));
        assert_eq!(parse("/abc"), None);
        assert_eq!(parse("/abc-big"), None);
    }
}
