//! Track identity (SDS §6.2): normalisation, `track_key` and matching.

use std::sync::LazyLock;

use regex::{Captures, Regex};
use sha1::{Digest, Sha1};
use unicode_normalization::UnicodeNormalization;

/// Two tracks with the same key match only if their durations are this close.
pub const DURATION_TOLERANCE_MS: u64 = 3_000;

pub fn sha1_hex(bytes: &[u8]) -> String {
    Sha1::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// Lowercase, without Latin diacritics, with whitespace collapsed. Marks outside
/// the combining diacritics block (such as Japanese voicing marks) are kept.
pub fn fold(text: &str) -> String {
    let stripped: String = text
        .nfkd()
        .filter(|c| !matches!(c, '\u{300}'..='\u{36f}'))
        .collect::<String>()
        .to_lowercase();
    stripped.split_whitespace().collect::<Vec<_>>().join(" ")
}

static FEATURED_IN_BRACKETS: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"[(\[]\s*(?:feat\b|ft\b|featuring\b)[^)\]]*[)\]]").unwrap());
static FEATURED_TRAILING: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\s(?:feat\.|ft\.|featuring)\s[^(\[]*").unwrap());
static BRACKETED: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[(\[]([^)\]]*)[)\]]").unwrap());
static DASH_SUFFIX: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\s[-–—]\s([^-–—]*)$").unwrap());
static REMASTER_WORDS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\b(?:digitally|digital|remastered|remaster|version|edition|\d{4})\b").unwrap()
});

/// Removes the remaster label from a qualifier, keeping words that name a
/// different version ("live", "remix").
fn without_remaster(qualifier: &str) -> String {
    if !qualifier.contains("remaster") {
        return format!(" {qualifier} ");
    }
    format!(" {} ", REMASTER_WORDS.replace_all(qualifier, " "))
}

/// The comparison form of an artist or title.
pub fn norm(text: &str) -> String {
    let folded = fold(text);
    let mut value = FEATURED_IN_BRACKETS.replace_all(&folded, " ").into_owned();
    value = FEATURED_TRAILING.replace_all(&value, " ").into_owned();
    value = BRACKETED
        .replace_all(&value, |found: &Captures| without_remaster(&found[1]))
        .into_owned();
    value = DASH_SUFFIX
        .replace(&value, |found: &Captures| without_remaster(&found[1]))
        .into_owned();
    let spaced: String = value
        .chars()
        .filter(|c| !matches!(c, '\'' | '’'))
        .map(|c| if c.is_alphanumeric() { c } else { ' ' })
        .collect();
    let result = spaced.split_whitespace().collect::<Vec<_>>().join(" ");
    // Names made only of punctuation ("!!!") must not all collide.
    if result.is_empty() { folded } else { result }
}

/// The first of several artists joined by `;`.
pub fn primary_artist(artist: &str) -> &str {
    artist.split([';', '\0']).next().unwrap_or(artist).trim()
}

pub fn track_key(artist: &str, title: &str) -> String {
    let joined = format!("{}|{}", norm(primary_artist(artist)), norm(title));
    sha1_hex(joined.as_bytes())
}

/// True within the tolerance, or when either duration is unknown.
pub fn durations_match(a: Option<u64>, b: Option<u64>) -> bool {
    match (a, b) {
        (Some(a), Some(b)) => a.abs_diff(b) <= DURATION_TOLERANCE_MS,
        _ => true,
    }
}

/// Identity of an artist as listed in the library (the album artist).
pub fn artist_id(album_artist: &str) -> String {
    sha1_hex(fold(album_artist).as_bytes())
}

/// The stable id of a track in a source, which also names its cached copy.
pub fn source_track_id(source_id: &str, item_id: &str) -> String {
    sha1_hex(format!("{source_id}\u{1f}{item_id}").as_bytes())
}

/// Identity of an album: album artist and title. All discs belong to it.
pub fn album_id(album_artist: &str, album: &str) -> String {
    sha1_hex(format!("{}\u{1f}{}", fold(album_artist), fold(album)).as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn norm_ignores_case_accents_and_punctuation() {
        assert_eq!(norm("  Beyoncé — Halo! "), "beyonce halo");
        assert_eq!(norm("Don’t Stop"), norm("dont stop"));
        // Voicing marks are not diacritics to strip.
        assert_ne!(fold("が"), fold("か"));
    }

    #[test]
    fn norm_drops_featured_artists_and_remaster_labels() {
        for title in [
            "Heroes (feat. Someone)",
            "Heroes [ft. Someone]",
            "Heroes feat. Someone",
            "Heroes featuring Someone Else",
            "Heroes (2017 Remaster)",
            "Heroes (Remastered)",
            "Heroes - 2011 Remastered Version",
        ] {
            assert_eq!(norm(title), "heroes", "{title}");
        }
        assert_eq!(norm("Little Feat"), "little feat");
        assert_eq!(norm("Six ft under"), "six ft under");
    }

    #[test]
    fn norm_keeps_qualifiers_that_name_a_version() {
        for (title, expected) in [
            ("Song (Live)", "song live"),
            ("Song - Remix", "song remix"),
            ("Song (Acoustic)", "song acoustic"),
            ("Song (Radio Edit)", "song radio edit"),
            ("Song (Live) [2009 Remaster]", "song live"),
            ("Song (Remastered Live)", "song live"),
            ("Song feat. X (Remix)", "song remix"),
        ] {
            assert_eq!(norm(title), expected, "{title}");
        }
        assert_eq!(norm("!!!"), "!!!");
    }

    #[test]
    fn track_key_uses_the_primary_artist() {
        assert_eq!(
            track_key("Queen; David Bowie", "Under Pressure"),
            track_key("QUEEN", "Under Pressure (Remastered 2011)")
        );
        assert_ne!(
            track_key("Queen", "Song"),
            track_key("Queen", "Song (Live)")
        );
        assert_ne!(track_key("ab", "c"), track_key("a", "bc"));
    }

    #[test]
    fn durations_match_within_three_seconds_or_when_unknown() {
        assert!(durations_match(Some(100_000), Some(103_000)));
        assert!(!durations_match(Some(100_000), Some(103_001)));
        assert!(durations_match(None, Some(5)));
        assert!(durations_match(Some(5), None));
    }
}
