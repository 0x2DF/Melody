//! The `melodyimg` URI scheme: how images reach the WebView (SDS §5).

use std::path::PathBuf;

use melody_core::accounts::Accounts;
use melody_core::library::Library;
use tauri::http::{Request, Response, StatusCode, header};
use tauri::{Manager, Runtime, UriSchemeContext};

pub const SCHEME: &str = "melodyimg";

/// The cached file behind a name: `avatar_<id>`, or artwork as `<id>-<size>`.
fn file<R: Runtime>(context: &UriSchemeContext<'_, R>, path: &str) -> Option<PathBuf> {
    let name = path.trim_start_matches('/');
    if let Some(id) = name.strip_prefix("avatar_") {
        return context
            .app_handle()
            .try_state::<Accounts>()?
            .avatar_file(id);
    }
    let (id, size) = parse(name)?;
    context
        .app_handle()
        .try_state::<Library>()?
        .artwork_file(id, size)
}

/// `<artwork id>-<size>`.
fn parse(path: &str) -> Option<(&str, u32)> {
    let (id, size) = path.trim_start_matches('/').rsplit_once('-')?;
    Some((id, size.parse().ok()?))
}

pub fn serve<R: Runtime>(
    context: UriSchemeContext<'_, R>,
    request: Request<Vec<u8>>,
) -> Response<Vec<u8>> {
    let bytes = file(&context, request.uri().path()).and_then(|path| std::fs::read(path).ok());
    let response = Response::builder();
    match bytes {
        // Both kinds of id change with the image, so one never changes meaning.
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
