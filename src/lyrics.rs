//! Lyrics from LRCLIB (https://lrclib.net), an open, community-maintained lyrics database.
//! Synced lyrics are only reported as synced when LRCLIB actually has timestamps.

use crate::net::{agent, Shield, APP_UA};
use serde::Deserialize;

#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub ms: u64,
    pub text: String,
    /// Word timings when the lyrics have them (enhanced LRC `<mm:ss.xx>`): (ms, first char index).
    pub words: Vec<(u64, usize)>,
}

/// Strip enhanced-LRC word stamps (`<00:12.34>word`) from a line, keeping their timings.
fn split_word_stamps(text: &str) -> (String, Vec<(u64, usize)>) {
    let mut clean = String::new();
    let mut words = Vec::new();
    let mut rest = text;
    while let Some(i) = rest.find('<') {
        let Some(j) = rest[i..].find('>') else { break };
        clean.push_str(&rest[..i]);
        match parse_stamp(&rest[i + 1..i + j]) {
            Some(ms) => words.push((ms, clean.trim_start().chars().count())),
            None => clean.push_str(&rest[i..i + j + 1]),
        }
        rest = &rest[i + j + 1..];
    }
    clean.push_str(rest);
    // Collapse the spaces left around removed stamps.
    let text = clean.split_whitespace().collect::<Vec<_>>().join(" ");
    // Re-anchor each stamp to the start of the word that follows it in the cleaned text.
    let starts: Vec<usize> = std::iter::once(0).chain(text.char_indices().filter(|(_, c)| *c == ' ').map(|(i, _)| text[..i].chars().count() + 1)).collect();
    let words = words
        .into_iter()
        .enumerate()
        .filter_map(|(k, (ms, _))| starts.get(k).map(|c| (ms, *c)))
        .collect();
    (text, words)
}

#[derive(Clone, Debug)]
pub enum Lyrics {
    Synced(Vec<Line>),
    Plain(String),
    Instrumental,
    NotFound,
}

impl Lyrics {
    pub fn full_text(&self) -> String {
        match self {
            Lyrics::Synced(lines) => lines
                .iter()
                .map(|l| l.text.as_str())
                .collect::<Vec<_>>()
                .join("\n"),
            Lyrics::Plain(t) => t.clone(),
            _ => String::new(),
        }
    }
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct LrcRecord {
    #[serde(rename = "trackName")]
    track_name: String,
    #[serde(rename = "artistName")]
    artist_name: String,
    duration: f64,
    instrumental: bool,
    #[serde(rename = "plainLyrics")]
    plain_lyrics: Option<String>,
    #[serde(rename = "syncedLyrics")]
    synced_lyrics: Option<String>,
}

/// Parse LRC text: `[mm:ss.xx] line`, multiple timestamps per line allowed, metadata tags ignored.
pub fn parse_lrc(text: &str) -> Vec<Line> {
    let mut out = Vec::new();
    for raw in text.lines() {
        let mut rest = raw.trim();
        let mut stamps = Vec::new();
        while let Some(stripped) = rest.strip_prefix('[') {
            let Some(end) = stripped.find(']') else { break };
            let tag = &stripped[..end];
            if let Some(ms) = parse_stamp(tag) {
                stamps.push(ms);
            }
            rest = stripped[end + 1..].trim_start();
        }
        for ms in stamps {
            let (text, words) = split_word_stamps(rest.trim());
            out.push(Line { ms, text, words });
        }
    }
    out.sort_by_key(|l| l.ms);
    out
}

fn parse_stamp(tag: &str) -> Option<u64> {
    let (m, s) = tag.split_once(':')?;
    let minutes: u64 = m.trim().parse().ok()?;
    let (secs, frac) = match s.split_once(['.', ':']) {
        Some((a, b)) => (a, b),
        None => (s, "0"),
    };
    let secs: u64 = secs.trim().parse().ok()?;
    if secs >= 60 {
        return None;
    }
    let frac_ms = match frac.len() {
        0 => 0,
        1 => frac.parse::<u64>().ok()? * 100,
        2 => frac.parse::<u64>().ok()? * 10,
        // `get`: a malformed stamp from a lyrics site must not cut a character in half.
        _ => frac.get(..3)?.parse::<u64>().ok()?,
    };
    Some(minutes * 60_000 + secs * 1000 + frac_ms)
}

/// Index of the line being sung at `ms`, if any has started.
pub fn current_line(lines: &[Line], ms: u64) -> Option<usize> {
    match lines.partition_point(|l| l.ms <= ms) {
        0 => None,
        n => Some(n - 1),
    }
}

fn to_lyrics(rec: LrcRecord) -> Lyrics {
    if let Some(s) = rec.synced_lyrics.as_deref() {
        let lines = parse_lrc(s);
        if lines.iter().any(|l| !l.text.is_empty()) {
            return Lyrics::Synced(lines);
        }
    }
    if let Some(p) = rec.plain_lyrics.filter(|p| !p.trim().is_empty()) {
        return Lyrics::Plain(p);
    }
    if rec.instrumental {
        return Lyrics::Instrumental;
    }
    Lyrics::NotFound
}

fn lrclib_get(shield: &Shield, path: &str, query: &[(&str, &str)]) -> Result<Option<String>, String> {
    let base = crate::api::dev_override("RUSTIFY_LYRICS_BASE").unwrap_or_else(|| "https://lrclib.net".into());
    let url = format!("{base}{path}");
    shield.check(&url)?;
    let ua = if shield.settings.read().minimal_user_agent {
        APP_UA.to_string()
    } else {
        format!("{APP_UA} (Spotify-connected desktop music player)")
    };
    let mut req = agent().get(&url).header("User-Agent", &ua);
    for (k, v) in query {
        req = req.query(*k, *v);
    }
    let mut resp = req.call().map_err(|_| "Couldn't reach the lyrics service.".to_string())?;
    match resp.status().as_u16() {
        200 => Ok(Some(resp.body_mut().read_to_string().map_err(|e| e.to_string())?)),
        404 => Ok(None),
        s => Err(format!("Lyrics service error (HTTP {s}).")),
    }
}

/// Look up lyrics for a track. `duration_ms` is used to pick the right version.
pub fn fetch(shield: &Shield, title: &str, artist: &str, album: &str, duration_ms: u64) -> Result<Lyrics, String> {
    let dur = (duration_ms / 1000).to_string();
    if let Some(body) = lrclib_get(
        shield,
        "/api/get",
        &[("track_name", title), ("artist_name", artist), ("album_name", album), ("duration", &dur)],
    )?
        && let Ok(rec) = serde_json::from_str::<LrcRecord>(&body) {
            let l = to_lyrics(rec);
            if !matches!(l, Lyrics::NotFound) {
                return Ok(l);
            }
        }
    // Fall back to search; only accept results whose length matches within 3 seconds,
    // so we never show lyrics for a different song.
    let Some(body) = lrclib_get(shield, "/api/search", &[("track_name", title), ("artist_name", artist)])? else {
        return Ok(Lyrics::NotFound);
    };
    let recs: Vec<LrcRecord> = serde_json::from_str(&body).unwrap_or_default();
    let target = duration_ms as f64 / 1000.0;
    let mut candidates: Vec<LrcRecord> = recs
        .into_iter()
        .filter(|r| (r.duration - target).abs() <= 3.0)
        .filter(|r| r.track_name.to_lowercase().contains(&strip_feat(title).to_lowercase()))
        .filter(|r| r.artist_name.to_lowercase().contains(&artist.to_lowercase()) || artist.is_empty())
        .collect();
    candidates.sort_by_key(|r| (r.synced_lyrics.is_none(), r.plain_lyrics.is_none()));
    Ok(candidates.into_iter().next().map(to_lyrics).unwrap_or(Lyrics::NotFound))
}

/// "Song (feat. X) - Remastered 2011" → "Song"
pub fn strip_feat(title: &str) -> String {
    let mut t = title;
    for sep in [" (feat", " (with", " [feat", " - "] {
        if let Some(i) = t.find(sep) {
            t = &t[..i];
        }
    }
    t.trim().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn odd_stamps_dont_panic() {
        assert_eq!(parse_stamp("00:12.345"), Some(12_345));
        assert_eq!(parse_stamp("00:12.1é5"), None);
        assert_eq!(parse_stamp("00:12.é"), None);
    }

    #[test]
    fn parses_lrc() {
        let lrc = "[ar:Someone]\n[00:12.34]First line\n[00:15.5][01:02.003] Repeated \n[00:20.00]\nnot a lyric\n[bad]x";
        let lines = parse_lrc(lrc);
        assert_eq!(
            lines,
            vec![
                Line { ms: 12_340, text: "First line".into(), words: vec![] },
                Line { ms: 15_500, text: "Repeated".into(), words: vec![] },
                Line { ms: 20_000, text: "".into(), words: vec![] },
                Line { ms: 62_003, text: "Repeated".into(), words: vec![] },
            ]
        );
    }

    #[test]
    fn word_stamps() {
        let l = parse_lrc("[00:10.00]<00:10.00>Hold <00:10.40>on <00:11.00>tight");
        assert_eq!(l[0].text, "Hold on tight");
        assert_eq!(l[0].words, vec![(10_000, 0), (10_400, 5), (11_000, 8)]);
        assert!(parse_lrc("[00:01.00]plain line")[0].words.is_empty());
    }

    #[test]
    fn finds_current_line() {
        let lines = parse_lrc("[00:01.00]a\n[00:05.00]b\n[00:09.00]c");
        assert_eq!(current_line(&lines, 0), None);
        assert_eq!(current_line(&lines, 1000), Some(0));
        assert_eq!(current_line(&lines, 8999), Some(1));
        assert_eq!(current_line(&lines, 99_000), Some(2));
    }

    #[test]
    fn prefers_synced_and_rejects_empty() {
        let rec = LrcRecord { synced_lyrics: Some("[00:01.00]hi".into()), plain_lyrics: Some("hi".into()), ..Default::default() };
        assert!(matches!(to_lyrics(rec), Lyrics::Synced(_)));
        let rec = LrcRecord { synced_lyrics: Some("".into()), plain_lyrics: Some("words".into()), ..Default::default() };
        assert!(matches!(to_lyrics(rec), Lyrics::Plain(_)));
        let rec = LrcRecord { instrumental: true, ..Default::default() };
        assert!(matches!(to_lyrics(rec), Lyrics::Instrumental));
    }

    #[test]
    fn strips_featuring() {
        assert_eq!(strip_feat("Song (feat. X)"), "Song");
        assert_eq!(strip_feat("Song - Remastered 2011"), "Song");
    }
}
