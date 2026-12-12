//! Rotating file logger under `<app_data>/logs`, with a redaction guard.

use std::borrow::Cow;
use std::io::{self, Write};
use std::path::Path;
use std::sync::LazyLock;

use regex::Regex;
use tracing_appender::rolling::{RollingFileAppender, Rotation};
use tracing_subscriber::EnvFilter;
use tracing_subscriber::fmt::MakeWriter;

use crate::error::{AppError, Result};

/// Each pattern with its replacement; the captured group is what is kept.
static PATTERNS: LazyLock<Vec<(Regex, &str)>> = LazyLock::new(|| {
    [
        // Authorization values: "Bearer x", "Basic x".
        (
            r"(?i)\b(bearer|basic)\s+[A-Za-z0-9._~+/=-]+",
            "${1} [redacted]",
        ),
        // JSON Web Tokens anywhere.
        (
            r"\beyJ[A-Za-z0-9_-]+\.[A-Za-z0-9_-]+\.[A-Za-z0-9_-]*",
            "[redacted]",
        ),
        // Credentials in a URL: scheme://user:password@host
        (
            r"(?i)\b([a-z][a-z0-9+.-]*://)[^/\s:@]+:[^/\s@]+@",
            "${1}[redacted]@",
        ),
        // The one-time code of a sign-in link.
        (r#"([?&#](?:auth_)?code=)[^&\s"']+"#, "${1}[redacted]"),
        // name=value and "name": "value" pairs.
        (
            r#"(?i)([a-z_-]*(?:password|passwd|token|secret|api_?key|credential)[a-z_-]*\\?["']?\s*[:=]\s*\\?["']?)[^\s"'&,;}\\]+"#,
            "${1}[redacted]",
        ),
        // Subsonic query credentials (token, salt, password).
        (r#"([?&][tsp]=)[^&\s"']+"#, "${1}[redacted]"),
    ]
    .into_iter()
    .map(|(pattern, replacement)| {
        let regex = Regex::new(pattern).expect("valid redaction pattern");
        (regex, replacement)
    })
    .collect()
});

/// Removes tokens and credentials from a log line.
pub fn redact(line: &str) -> Cow<'_, str> {
    let mut result = Cow::Borrowed(line);
    for (pattern, replacement) in PATTERNS.iter() {
        if pattern.is_match(&result) {
            result = Cow::Owned(pattern.replace_all(&result, *replacement).into_owned());
        }
    }
    result
}

/// Redacts each write. The `fmt` layer writes one whole event per call.
struct Redacting<W>(W);

impl<W: Write> Write for Redacting<W> {
    fn write(&mut self, buffer: &[u8]) -> io::Result<usize> {
        let text = String::from_utf8_lossy(buffer);
        self.0.write_all(redact(&text).as_bytes())?;
        Ok(buffer.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        self.0.flush()
    }
}

struct RedactingMaker(RollingFileAppender);

impl<'a> MakeWriter<'a> for RedactingMaker {
    type Writer = Redacting<<RollingFileAppender as MakeWriter<'a>>::Writer>;

    fn make_writer(&'a self) -> Self::Writer {
        Redacting(self.0.make_writer())
    }
}

/// Installs the global logger. Files rotate daily and the last 7 are kept.
pub fn init(directory: &Path) -> Result<()> {
    let failed = |error: String| {
        AppError::new("LOG_INIT_FAILED", "Logging could not be started.").with_details(error)
    };
    let appender = RollingFileAppender::builder()
        .rotation(Rotation::DAILY)
        .filename_prefix("melody")
        .filename_suffix("log")
        .max_log_files(7)
        .build(directory)
        .map_err(|error| failed(error.to_string()))?;
    tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::new("info"))
        .with_ansi(false)
        .with_writer(RedactingMaker(appender))
        .try_init()
        .map_err(|error| failed(error.to_string()))
}

#[cfg(test)]
mod tests {
    use super::redact;

    #[test]
    fn removes_tokens_and_credentials() {
        for line in [
            "Authorization: Bearer s3cr3t",
            "header Basic s3cr3t==",
            "jwt eyJhbGciOi.eyJzdWIiOi.s3cr3t",
            "GET https://bob:s3cr3t@nas.local/m.json",
            "password=s3cr3t",
            r#"{"access_token":"s3cr3t","x":1}"#,
            r#"body="{\"refresh_token\":\"s3cr3t\"}""#,
            "api_key: s3cr3t",
            "/rest/stream?u=bob&t=s3cr3t&s=s3cr3t&id=1",
            "/rest/ping?apiKey=s3cr3t",
            "melody://auth/callback?code=s3cr3t",
        ] {
            let clean = redact(line);
            assert!(!clean.contains("s3cr3t"), "leaked: {line} -> {clean}");
            assert!(clean.contains("[redacted]"), "unchanged: {line}");
        }
    }

    #[test]
    fn keeps_ordinary_lines() {
        let line = "scanned 12 files in D:/Music?id=4 from https://host:8443/a";
        assert_eq!(redact(line), line);
    }
}
