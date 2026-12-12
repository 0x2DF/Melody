//! A tolerant LRC parser (SDS §6.11). Lines may carry several timestamps,
//! offsets are applied, and lines may be out of order. Timestamps that cannot
//! be read make the whole text static, which is shown as it is.

use std::sync::LazyLock;

use regex::Regex;

use crate::model::LyricLine;

const MAX_LINES: usize = 10_000;
const MAX_TEXT: usize = 1_000;
const MAX_STATIC: usize = 200_000;

/// What a text turned out to be.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Parsed {
    /// Lines in time order.
    Synced(Vec<LyricLine>),
    Static(String),
}

/// `<00:12.30>` marks the start of a word in enhanced LRC.
static WORD_TIMES: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"<\d{1,3}:\d{1,2}(?:[.:]\d{1,3})?>").expect("a valid pattern"));

enum Tag {
    Time(Option<u64>),
    Meta(String, String),
}

/// The tag inside `[..]`: a timestamp (`None` when it is malformed), an
/// `id:value` field, or neither, which makes it part of the text.
fn tag(inner: &str) -> Option<Tag> {
    let (head, tail) = inner.split_once(':')?;
    if head.starts_with(|c: char| c.is_ascii_digit()) {
        return Some(Tag::Time(time(inner)));
    }
    let field = !head.is_empty() && head.chars().all(|c| c.is_ascii_alphabetic());
    field.then(|| Tag::Meta(head.to_lowercase(), tail.trim().to_owned()))
}

/// `mm:ss`, `mm:ss.xx`, `mm:ss.xxx` or `mm:ss:xx`, in milliseconds.
fn time(text: &str) -> Option<u64> {
    let digits = |part: &str, most: usize| {
        let valid =
            !part.is_empty() && part.len() <= most && part.bytes().all(|b| b.is_ascii_digit());
        valid.then(|| part.parse::<u64>().ok()).flatten()
    };
    let parts: Vec<&str> = text.split(':').collect();
    let (minutes, rest, colon_fraction) = match parts.as_slice() {
        [minutes, seconds] => (digits(minutes, 3)?, *seconds, None),
        [minutes, seconds, fraction] => (digits(minutes, 3)?, *seconds, Some(*fraction)),
        _ => return None,
    };
    let (seconds, fraction) = match rest.split_once('.') {
        Some((seconds, fraction)) if colon_fraction.is_none() => (seconds, Some(fraction)),
        Some(_) => return None,
        None => (rest, colon_fraction),
    };
    let seconds = digits(seconds, 2).filter(|seconds| *seconds < 60)?;
    let fraction_ms = match fraction {
        // The digits are a decimal fraction: `.5` and `.50` are half a second.
        Some(fraction) => {
            let value = digits(fraction, 3)?;
            value * 10u64.pow(3 - fraction.len() as u32)
        }
        None => 0,
    };
    Some((minutes * 60 + seconds) * 1000 + fraction_ms)
}

/// One line taken apart.
struct Line {
    times: Vec<u64>,
    malformed: bool,
    /// The line held nothing but fields such as `[ar:Artist]`.
    only_fields: bool,
    text: String,
}

fn line(source: &str, offset: &mut Option<i64>) -> Line {
    let mut rest = source.trim();
    let (mut times, mut malformed, mut fields) = (Vec::new(), false, 0);
    while let Some(after) = rest.strip_prefix('[')
        && let Some((inner, tail)) = after.split_once(']')
        && let Some(found) = tag(inner)
    {
        match found {
            Tag::Time(Some(ms)) => times.push(ms),
            Tag::Time(None) => malformed = true,
            Tag::Meta(id, value) => {
                fields += 1;
                if id == "offset" {
                    *offset = value.trim_start_matches('+').parse().ok().or(*offset);
                }
            }
        }
        rest = tail.trim_start();
    }
    let text = WORD_TIMES.replace_all(rest, "");
    let text: String = text
        .chars()
        .filter(|c| !c.is_control())
        .take(MAX_TEXT)
        .collect();
    let only_fields = fields > 0 && times.is_empty() && !malformed && text.trim().is_empty();
    Line {
        times,
        malformed,
        only_fields,
        text: text.trim().to_owned(),
    }
}

pub fn parse(text: &str) -> Parsed {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut offset = None;
    let lines: Vec<Line> = text
        .lines()
        .map(|source| line(source, &mut offset))
        .collect();

    let malformed = lines.iter().any(|line| line.malformed);
    let mut synced: Vec<LyricLine> = Vec::new();
    for line in &lines {
        for ms in &line.times {
            // A positive offset makes lines come sooner.
            let time_ms = (*ms as i64 - offset.unwrap_or(0)).max(0) as u64;
            synced.push(LyricLine {
                time_ms,
                text: line.text.clone(),
            });
        }
    }
    if !malformed && !synced.is_empty() {
        synced.sort_by_key(|line| line.time_ms);
        synced.truncate(MAX_LINES);
        return Parsed::Synced(synced);
    }

    let mut plain: Vec<&str> = lines
        .iter()
        .filter(|line| !line.only_fields)
        .map(|line| line.text.as_str())
        .collect();
    while plain.last().is_some_and(|line| line.is_empty()) {
        plain.pop();
    }
    let start = plain.iter().position(|line| !line.is_empty()).unwrap_or(0);
    let joined: String = plain[start..].join("\n").chars().take(MAX_STATIC).collect();
    Parsed::Static(joined)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn synced(text: &str) -> Vec<(u64, String)> {
        match parse(text) {
            Parsed::Synced(lines) => lines.into_iter().map(|l| (l.time_ms, l.text)).collect(),
            other => panic!("not synced: {other:?}"),
        }
    }

    fn at(time_ms: u64, text: &str) -> (u64, String) {
        (time_ms, text.to_owned())
    }

    #[test]
    fn reads_the_timestamp_forms() {
        let found =
            synced("[00:01.5]a\n[00:02.50]b\n[00:03.500]c\n[01:04]d\n[00:05:25]e\n[1:06.07]f");
        assert_eq!(
            found,
            [
                at(1_500, "a"),
                at(2_500, "b"),
                at(3_500, "c"),
                at(5_250, "e"),
                at(64_000, "d"),
                at(66_070, "f"),
            ]
        );
    }

    #[test]
    fn several_timestamps_make_several_lines() {
        let found = synced("[00:10.00][00:30.00]Chorus\n[00:20.00]Verse");
        assert_eq!(
            found,
            [
                at(10_000, "Chorus"),
                at(20_000, "Verse"),
                at(30_000, "Chorus")
            ]
        );
    }

    #[test]
    fn unsorted_lines_are_ordered() {
        let found = synced("[00:30.00]c\n[00:10.00]a\n[00:20.00]b");
        let order: Vec<&str> = found.iter().map(|l| l.1.as_str()).collect();
        assert_eq!(order, ["a", "b", "c"]);
    }

    #[test]
    fn offsets_shift_every_line() {
        // Positive: sooner. Negative: later. Never before the start.
        assert_eq!(
            synced("[offset:+500]\n[00:01.00]a\n[00:00.20]b"),
            [at(0, "b"), at(500, "a")]
        );
        assert_eq!(synced("[offset:-250]\n[00:01.00]a"), [at(1_250, "a")]);
    }

    #[test]
    fn fields_and_word_times_are_not_text() {
        let found = synced("[ar:Artist]\n[ti:Title]\n[00:01.00]<00:01.00>Hel<00:01.40>lo");
        assert_eq!(found, [at(1_000, "Hello")]);
    }

    #[test]
    fn empty_lines_keep_their_time() {
        assert_eq!(
            synced("[00:01.00]a\n[00:05.00]"),
            [at(1_000, "a"), at(5_000, "")]
        );
    }

    #[test]
    fn bad_timestamps_make_the_text_static() {
        for text in [
            "[00:75.00]a\n[00:10.00]b",
            "[xx:10.00]a",
            "[00:10.0000]a",
            "[0:1:2:3]a",
        ] {
            let Parsed::Static(shown) = parse(text) else {
                panic!("{text} should be static");
            };
            assert!(!shown.contains('['), "{shown}");
        }
    }

    #[test]
    fn text_without_timestamps_is_static_and_keeps_its_stanzas() {
        assert_eq!(
            parse("[ar:Artist]\n\nLine one\nLine two\n\nLine three\n\n"),
            Parsed::Static("Line one\nLine two\n\nLine three".into())
        );
        assert_eq!(parse(""), Parsed::Static(String::new()));
        // A bracketed word in the text is text, not a tag.
        assert_eq!(
            parse("[Chorus]\nla la"),
            Parsed::Static("[Chorus]\nla la".into())
        );
    }

    #[test]
    fn a_byte_order_mark_and_windows_line_ends_are_fine() {
        assert_eq!(
            synced("\u{feff}[00:01.00]a\r\n[00:02.00]b\r\n"),
            [at(1_000, "a"), at(2_000, "b")]
        );
    }
}
