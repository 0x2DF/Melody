//! Finding videos on YouTube, by reading its public results page as a browser
//! would. The page is untrusted, and its shape can change without notice.

use std::sync::LazyLock;
use std::time::Duration;

use regex::Regex;
use reqwest::{Client, redirect};
use serde_json::Value;
use url::Url;

use crate::error::{AppError, Result};
use crate::model::DiscoveryVideo;
use crate::net::read_limited;

const RESULTS: &str = "https://www.youtube.com/results";
const TIMEOUT: Duration = Duration::from_secs(15);
const MAX_PAGE: usize = 10 * 1024 * 1024;
const MAX_RESULTS: usize = 6;
const MAX_TEXT: usize = 200;
/// A results page for a browser that YouTube has not met before.
const USER_AGENT: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 \
                          (KHTML, like Gecko) Chrome/140.0 Safari/537.36";

static DATA: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"ytInitialData\s*=\s*").unwrap());

pub struct YouTube {
    client: Client,
    results: Url,
}

fn is_id(text: &str) -> bool {
    text.len() == 11
        && text
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-'))
}

/// The video a YouTube link leads to, or a bare id.
pub fn video_id(text: &str) -> Option<String> {
    let text = text.trim();
    if is_id(text) {
        return Some(text.to_owned());
    }
    let url = Url::parse(text)
        .or_else(|_| Url::parse(&format!("https://{text}")))
        .ok()?;
    let host = url.domain()?;
    let mut path = url.path_segments()?;
    let id = match host {
        "youtu.be" => path.next()?.to_owned(),
        "youtube.com"
        | "www.youtube.com"
        | "m.youtube.com"
        | "music.youtube.com"
        | "www.youtube-nocookie.com" => match path.next()? {
            "watch" => url
                .query_pairs()
                .find(|(key, _)| key == "v")
                .map(|(_, id)| id.into_owned())?,
            "shorts" | "embed" | "live" => path.next()?.to_owned(),
            _ => return None,
        },
        _ => return None,
    };
    is_id(&id).then_some(id)
}

fn with_query(page: &str, query: &str) -> String {
    let mut encoded = url::form_urlencoded::Serializer::new(String::new());
    encoded.append_pair("search_query", query);
    format!("{page}?{}", encoded.finish())
}

/// The results page, to open in the browser.
pub fn search_page(query: &str) -> String {
    with_query(RESULTS, query)
}

fn failed() -> AppError {
    AppError::new(
        "VIDEO_SEARCH_FAILED",
        "YouTube could not be searched. Paste a link, or search in the browser.",
    )
    .retryable()
}

fn text(node: Option<&Value>) -> String {
    let Some(node) = node else {
        return String::new();
    };
    let text = match node.get("simpleText").and_then(Value::as_str) {
        Some(text) => text.to_owned(),
        None => node
            .get("runs")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|run| run.get("text")?.as_str())
            .collect(),
    };
    text.chars()
        .filter(|c| !c.is_control())
        .take(MAX_TEXT)
        .collect()
}

fn walk(node: &Value, found: &mut Vec<DiscoveryVideo>) {
    if found.len() >= MAX_RESULTS {
        return;
    }
    match node {
        Value::Object(fields) => {
            if let Some(video) = fields.get("videoRenderer") {
                let id = video.get("videoId").and_then(Value::as_str).unwrap_or("");
                // A live stream has no length.
                let length = text(video.get("lengthText"));
                if is_id(id) && !length.is_empty() && !found.iter().any(|v| v.video_id == id) {
                    found.push(DiscoveryVideo {
                        video_id: id.to_owned(),
                        title: text(video.get("title")),
                        channel: text(video.get("ownerText")),
                        length,
                    });
                }
            }
            fields.values().for_each(|child| walk(child, found));
        }
        Value::Array(items) => items.iter().for_each(|child| walk(child, found)),
        _ => {}
    }
}

/// The first videos on a results page, or `None` if it is not one.
pub fn parse(page: &str) -> Option<Vec<DiscoveryVideo>> {
    let start = DATA.find(page)?.end();
    let data = serde_json::Deserializer::from_str(&page[start..])
        .into_iter::<Value>()
        .next()?
        .ok()?;
    let mut found = Vec::new();
    walk(&data, &mut found);
    Some(found)
}

impl YouTube {
    pub fn new() -> Result<Self> {
        Self::at(RESULTS)
    }

    /// Tests answer for YouTube themselves.
    pub(super) fn at(results: &str) -> Result<Self> {
        let setup = |reason: String| {
            tracing::error!(reason, "could not set up video search");
            AppError::new("INTERNAL", "Something went wrong.")
        };
        Ok(Self {
            client: Client::builder()
                .timeout(TIMEOUT)
                .redirect(redirect::Policy::limited(3))
                .https_only(!cfg!(test))
                .user_agent(USER_AGENT)
                .build()
                .map_err(|error| setup(error.to_string()))?,
            results: Url::parse(results).map_err(|error| setup(error.to_string()))?,
        })
    }

    #[cfg(test)]
    pub(super) fn live() -> Self {
        Self::new().unwrap()
    }

    pub async fn search(&self, query: &str) -> Result<Vec<DiscoveryVideo>> {
        let answer = self
            .client
            .get(with_query(self.results.as_str(), query))
            .header("accept-language", "en-US,en;q=0.8")
            // Skips the page that asks about cookies, declining them.
            .header("cookie", "SOCS=CAI")
            .send()
            .await
            .and_then(|response| response.error_for_status())
            .map_err(|error| {
                tracing::warn!(error = %error.without_url(), "could not search YouTube");
                failed()
            })?;
        let page = read_limited(answer, MAX_PAGE).await.map_err(|error| {
            tracing::warn!(?error, "could not read YouTube's results");
            failed()
        })?;
        parse(&String::from_utf8_lossy(&page)).ok_or_else(|| {
            tracing::warn!("YouTube's results page has an unknown shape");
            failed()
        })
    }
}
