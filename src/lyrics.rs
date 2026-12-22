//! Lyrics from LRCLIB (https://lrclib.net), an open, community-maintained lyrics database.
//! Synced lyrics are only reported as synced when LRCLIB actually has timestamps.

use crate::net::{agent, Shield, APP_UA};
use serde::Deserialize;

#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub ms: u64,
    pub text: String,
    /// Word (or syllable) timings when the lyrics have them; empty = only the line is timed.
    pub words: Vec<Word>,
}

/// When one word or syllable is sung, and the character of the line it starts at.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Word {
    pub ms: u64,
    /// `None`: until the next word starts.
    pub end: Option<u64>,
    pub at: usize,
}

/// Strip enhanced-LRC word stamps (`<00:12.34>word`) from a line, keeping their timings.
fn split_word_stamps(text: &str) -> (String, Vec<Word>) {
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
        .filter_map(|(k, (ms, _))| starts.get(k).map(|c| Word { ms, end: None, at: *c }))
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
    /// One string per line, as they're drawn.
    pub fn lines(&self) -> Vec<String> {
        match self {
            Lyrics::Synced(lines) => lines.iter().map(|l| l.text.clone()).collect(),
            Lyrics::Plain(t) => t.lines().map(str::to_owned).collect(),
            _ => Vec::new(),
        }
    }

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
    /// LRCLIB's own format (YAML): the only one that carries word timings.
    lyricsfile: Option<String>,
    #[serde(rename = "hasWordSync")]
    has_word_sync: bool,
}

/// A YAML scalar as LRCLIB writes them: plain, 'single' or "double" quoted.
fn yaml_text(v: &str) -> String {
    let v = v.trim();
    if v.len() >= 2 && v.starts_with('"') && v.ends_with('"') {
        // Double-quoted YAML strings are JSON strings for everything lyrics use.
        return serde_json::from_str(v).unwrap_or_else(|_| v[1..v.len() - 1].to_string());
    }
    if v.len() >= 2 && v.starts_with('\'') && v.ends_with('\'') {
        return v[1..v.len() - 1].replace("''", "'");
    }
    v.to_string()
}

/// Read LRCLIB's `lyricsfile`: lines with their words, each with a start and an end.
fn parse_lyricsfile(yaml: &str) -> Vec<Line> {
    #[derive(Default)]
    struct Item {
        text: String,
        start: Option<u64>,
        end: Option<u64>,
        words: Vec<Item>,
    }
    let mut items: Vec<Item> = Vec::new();
    let mut in_lines = false;
    for raw in yaml.lines() {
        if !raw.starts_with([' ', '-']) {
            in_lines = raw.trim_end() == "lines:";
            continue;
        }
        if !in_lines {
            continue;
        }
        let indent = raw.len() - raw.trim_start().len();
        let row = raw.trim();
        let (new, row) = match row.strip_prefix("- ") {
            Some(r) => (true, r.trim_start()),
            None => (false, row),
        };
        // Lines are the outer list ("- " at the margin), words the list inside them.
        let word = if new { indent > 0 } else { indent > 2 };
        if new {
            let list = if word { items.last_mut().map(|l| &mut l.words) } else { Some(&mut items) };
            let Some(list) = list else { continue };
            list.push(Item::default());
        }
        let Some(line) = items.last_mut() else { continue };
        let item = if word { line.words.last_mut() } else { Some(line) };
        let (Some(item), Some((key, v))) = (item, row.split_once(':')) else { continue };
        match key {
            "text" => item.text = yaml_text(v),
            "start_ms" => item.start = v.trim().parse().ok(),
            "end_ms" => item.end = v.trim().parse().ok(),
            _ => {}
        }
    }
    let mut out: Vec<Line> = Vec::new();
    let mut last_end: Option<u64> = None;
    for it in items {
        let Some(ms) = it.start else { continue };
        // A long silence between lines is an instrumental break (shown as dots).
        if last_end.is_some_and(|e| ms > e + 5000) && out.last().is_some_and(|l: &Line| !l.text.is_empty()) {
            out.push(Line { ms: last_end.unwrap_or(ms), text: String::new(), words: vec![] });
        }
        last_end = it.end;
        let (mut text, mut words) = (String::new(), Vec::new());
        for w in &it.words {
            let part = if text.is_empty() || text.ends_with(' ') { w.text.trim_start() } else { &w.text };
            let lead = part.chars().take_while(|c| c.is_whitespace()).count();
            if let Some(ms) = w.start.filter(|_| !part.trim().is_empty()) {
                words.push(Word { ms, end: w.end, at: text.chars().count() + lead });
            }
            text.push_str(part);
        }
        match words.last_mut() {
            // Most files give words a start only; the last one lasts until its line ends.
            Some(w) => w.end = w.end.or(it.end),
            None => text = it.text,
        }
        out.push(Line { ms, text: text.trim().to_string(), words });
    }
    out.sort_by_key(|l| l.ms);
    out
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
    if rec.has_word_sync && let Some(f) = rec.lyricsfile.as_deref() {
        let lines = parse_lyricsfile(f);
        if lines.iter().any(|l| !l.words.is_empty()) {
            return Lyrics::Synced(lines);
        }
    }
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

const BUSY: &str = "The lyrics service isn't answering right now.";

/// LRCLIB is sometimes slow to wake: a request that gets no answer is tried once more.
fn lrclib_get(shield: &Shield, path: &str, query: &[(&str, &str)]) -> Result<Option<String>, String> {
    lrclib_try(shield, path, query).or_else(|e| if e == BUSY { lrclib_try(shield, path, query) } else { Err(e) })
}

fn lrclib_try(shield: &Shield, path: &str, query: &[(&str, &str)]) -> Result<Option<String>, String> {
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
    let mut resp = req.call().map_err(|_| BUSY.to_string())?;
    match resp.status().as_u16() {
        200 => Ok(Some(resp.body_mut().read_to_string().map_err(|_| BUSY.to_string())?)),
        404 => Ok(None),
        s => Err(format!("Lyrics service error (HTTP {s}).")),
    }
}

/// Look up lyrics for a track. `duration_ms` is used to pick the right version.
pub fn fetch(shield: &Shield, title: &str, artist: &str, album: &str, duration_ms: u64) -> Result<Lyrics, String> {
    let dur = (duration_ms / 1000).to_string();
    let mut exact = None;
    if duration_ms > 0
        && let Some(body) = lrclib_get(shield, "/api/get", &[("track_name", title), ("artist_name", artist), ("album_name", album), ("duration", &dur)])?
        && let Ok(rec) = serde_json::from_str::<LrcRecord>(&body)
    {
        if rec.has_word_sync || rec.instrumental {
            let l = to_lyrics(rec);
            if !matches!(l, Lyrics::NotFound) {
                return Ok(l);
            }
        } else {
            exact = Some(rec);
        }
    }
    // Other uploads of the same song: one may have word timings, or fit this version better.
    let plain_title = strip_feat(title);
    let q = format!("{artist} {plain_title}");
    let mut recs: Vec<LrcRecord> = Vec::new();
    for query in [&[("track_name", plain_title.as_str()), ("artist_name", artist)][..], &[("q", q.trim())][..]] {
        match lrclib_get(shield, "/api/search", query) {
            Ok(body) => recs = body.and_then(|b| serde_json::from_str(&b).ok()).unwrap_or_default(),
            Err(e) if exact.is_none() => return Err(e),
            Err(_) => {}
        }
        if !recs.is_empty() {
            break;
        }
    }
    Ok(pick(exact, recs, title, artist, duration_ms))
}

/// The best lyrics for this version of the song. Timings are only used from a version of the
/// same length (within 3 seconds); from any other version the words are shown without timing.
fn pick(exact: Option<LrcRecord>, found: Vec<LrcRecord>, title: &str, artist: &str, duration_ms: u64) -> Lyrics {
    use crate::free::normalize;
    let (want, by) = (normalize(title), normalize(artist));
    let target = duration_ms as f64 / 1000.0;
    let off = |r: &LrcRecord| (r.duration - target).abs();
    let mut recs: Vec<LrcRecord> = found
        .into_iter()
        .filter(|r| !want.is_empty() && normalize(&r.track_name).contains(&want))
        .filter(|r| {
            let a = normalize(&r.artist_name);
            by.is_empty() || a.contains(&by) || !a.is_empty() && by.contains(&a)
        })
        .chain(exact)
        .collect();
    recs.sort_by(|a, b| {
        let key = |r: &LrcRecord| (off(r) > 3.0, off(r) > 1.5, !r.has_word_sync, r.synced_lyrics.is_none(), r.plain_lyrics.is_none(), normalize(&r.track_name) != want);
        key(a).cmp(&key(b)).then(off(a).total_cmp(&off(b)))
    });
    for r in recs {
        let fits = off(&r) <= 3.0;
        match to_lyrics(r) {
            Lyrics::NotFound => {}
            Lyrics::Instrumental if !fits => {}
            l @ Lyrics::Synced(_) if !fits => return Lyrics::Plain(l.full_text()),
            l => return l,
        }
    }
    Lyrics::NotFound
}

/// "Song (feat. X) - Remastered 2011" → "Song"
pub fn strip_feat(title: &str) -> String {
    let lower = title.to_ascii_lowercase(); // same byte positions as `title`
    let end = [" (feat", " (ft", " (with", " [feat", " [ft", " feat. ", " ft. ", " - "].iter().filter_map(|sep| lower.find(sep)).min().unwrap_or(title.len());
    title[..end].trim().to_string()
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
        assert_eq!(l[0].words, [(10_000, 0), (10_400, 5), (11_000, 8)].map(|(ms, at)| Word { ms, end: None, at }).to_vec());
        assert!(parse_lrc("[00:01.00]plain line")[0].words.is_empty());
    }

    /// Needs the network: `cargo test live_lyrics -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn live_lyrics() {
        let shield = Shield::new(Default::default(), true);
        for (t, a, d) in [("Blinding Lights", "The Weeknd", 200_040), ("Blinding Lights", "The Weeknd", 263_000), ("Someone Like You", "Adele", 285_000), ("I Will Always Love You", "Whitney Houston", 271_000), ("bad guy", "Billie Eilish", 194_000), ("Doja", "Central Cee", 97_000), ("Levitating (feat. DaBaby)", "Dua Lipa", 203_000)] {
            match fetch(&shield, t, a, "", d) {
                Ok(Lyrics::Synced(l)) => {
                    let words: Vec<_> = l.iter().flat_map(|l| &l.words).collect();
                    let held = l.iter().flat_map(|l| l.words.iter().map(move |w| (w, &l.text))).filter(|(w, _)| w.end.unwrap_or(w.ms) - w.ms >= 1200).map(|(w, t)| t.chars().skip(w.at).take_while(|c| *c != ' ').collect::<String>()).take(8).collect::<Vec<_>>();
                    println!("{t} {d}: {} lines, {} timed words, held: {held:?}", l.len(), words.len());
                }
                r => println!("{t} {d}: {}", format!("{r:?}").chars().take(40).collect::<String>()),
            }
        }
    }

    const FILE: &str = "version: \"1.0\"\nmetadata:\n  title: X\nlines:\n- text: \"I've long enough \"\n  start_ms: 1000\n  end_ms: 3000\n  words:\n  - text: \"I've \"\n    start_ms: 1000\n    end_ms: 1200\n  - text: \"long \"\n    start_ms: 1200\n    end_ms: 1500\n  - text: e\n    start_ms: 1600\n    end_ms: 1700\n  - text: \"nough \"\n    start_ms: 1700\n    end_ms: 3000\n- text: 'it''s over'\n  start_ms: 20000\n  end_ms: 21000\nplain: |\n  - text: no\n";

    #[test]
    fn lyricsfile_words() {
        let l = parse_lyricsfile(FILE);
        assert_eq!(l.iter().map(|l| (l.ms, l.text.as_str())).collect::<Vec<_>>(), [(1000, "I've long enough"), (3000, ""), (20_000, "it's over")]);
        assert_eq!(l[0].words.iter().map(|w| (w.ms, w.at)).collect::<Vec<_>>(), [(1000, 0), (1200, 5), (1600, 10), (1700, 11)]);
        assert_eq!(l[0].words[1].end, Some(1500));
        assert!(l[2].words.is_empty());
    }

    #[test]
    fn picks_the_version_that_fits() {
        let rec = |duration: f64, words: bool, text: &str| LrcRecord {
            track_name: "Song".into(),
            artist_name: "Singer".into(),
            duration,
            synced_lyrics: Some(format!("[00:01.00]{text}")),
            has_word_sync: words,
            lyricsfile: words.then(|| FILE.to_string()),
            ..Default::default()
        };
        // Word timings beat line timings at the same length, and a different-length version loses.
        let l = pick(Some(rec(200.0, false, "lines")), vec![rec(263.0, true, "video"), rec(200.0, true, "words")], "Song (feat. X)", "Singer", 200_400);
        assert!(matches!(l, Lyrics::Synced(l) if l[0].words.len() == 4));
        // Nothing of the right length: the words, without pretending they're in time.
        assert!(matches!(pick(None, vec![rec(200.0, true, "x")], "Song", "Singer", 263_000), Lyrics::Plain(_)));
        assert!(matches!(pick(None, vec![rec(200.0, true, "x")], "Other", "Singer", 200_000), Lyrics::NotFound));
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
        assert_eq!(strip_feat("Song ft. X"), "Song");
    }
}
