//! Listening history, kept only on this PC (`history.jsonl` in the settings folder). It feeds
//! the Stats page and Rustify Rewind. A play counts once 30 seconds have been heard, like
//! Spotify's own rule.

use chrono::{Datelike, Local, NaiveDate, TimeZone, Timelike, Weekday};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::io::Write;

/// Shortest listen that counts as a play.
pub const MIN_PLAY_MS: u64 = 30_000;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
pub struct Play {
    /// When it started (Unix seconds).
    pub ts: i64,
    /// How much was actually heard.
    pub ms: u64,
    pub uri: String,
    pub title: String,
    pub artist: String,
    #[serde(default)]
    pub album: String,
    #[serde(default)]
    pub image: Option<String>,
    /// "spotify" (through Rustify), "spotify-other" (another device), "audius", "youtube", "local".
    pub source: String,
    #[serde(default)]
    pub podcast: bool,
}

#[derive(Default)]
pub struct History {
    pub plays: Vec<Play>,
}

fn path() -> std::path::PathBuf {
    crate::config::config_dir().join("history.jsonl")
}

/// Line by line, past whatever a computer crash left in between (zeros, half a line, garbage).
fn parse(file: &[u8]) -> Vec<Play> {
    file.split(|b| matches!(b, b'\n' | 0)).filter_map(|l| serde_json::from_slice(l).ok()).collect()
}

impl History {
    pub fn load() -> Self {
        let plays = parse(&std::fs::read(path()).unwrap_or_default());
        let mut h = Self { plays };
        h.plays.sort_by_key(|p| p.ts);
        h
    }

    /// Add a play (if long enough) and append it to the file.
    pub fn add(&mut self, p: Play) {
        if p.ms < MIN_PLAY_MS {
            return;
        }
        if let Ok(line) = serde_json::to_string(&p) {
            let _ = std::fs::create_dir_all(crate::config::config_dir());
            if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path()) {
                let _ = writeln!(f, "{line}").and_then(|_| f.sync_data());
            }
        }
        let at = self.plays.partition_point(|x| x.ts <= p.ts);
        self.plays.insert(at, p);
    }

    /// Whether a play from another device (Spotify's recently-played list) is already known,
    /// e.g. because it was played through Rustify.
    pub fn knows(&self, uri: &str, ended: i64) -> bool {
        self.plays.iter().rev().take(400).any(|p| p.uri == uri && (p.ts + (p.ms / 1000) as i64 - ended).abs() < 600)
    }

    pub fn in_range(&self, from: i64, to: i64) -> &[Play] {
        let a = self.plays.partition_point(|p| p.ts < from);
        let b = self.plays.partition_point(|p| p.ts < to);
        &self.plays[a..b]
    }

    pub fn clear(&mut self) {
        self.plays.clear();
        let _ = std::fs::remove_file(path());
    }
}

/// A ranked entry: name, a second line, cover, plays, minutes.
#[derive(Clone, Debug, Default)]
pub struct Ranked {
    pub name: String,
    pub sub: String,
    pub image: Option<String>,
    pub plays: u32,
    pub ms: u64,
}

#[derive(Clone, Debug, Default)]
pub struct Summary {
    pub minutes: u64,
    pub plays: usize,
    pub songs: Vec<Ranked>,
    pub artists: Vec<Ranked>,
    pub albums: Vec<Ranked>,
    pub podcasts: Vec<Ranked>,
    pub distinct_songs: usize,
    pub distinct_artists: usize,
    /// Artists first heard in this period.
    pub new_artists: usize,
    /// Minutes per hour of the day (local time).
    pub hours: [u64; 24],
    /// Minutes per weekday, Monday first.
    pub weekdays: [u64; 7],
    pub top_day: Option<(NaiveDate, u64)>,
    pub longest_streak: u32,
    pub first_song: Option<Play>,
    /// Minutes per calendar month, January first.
    pub months: [u64; 12],
    /// The song played most times within one day: (day, the song, how many times).
    pub repeat_day: Option<(NaiveDate, Ranked, u32)>,
}

fn rank(map: HashMap<String, Ranked>) -> Vec<Ranked> {
    let mut v: Vec<Ranked> = map.into_values().collect();
    v.sort_by(|a, b| b.plays.cmp(&a.plays).then(b.ms.cmp(&a.ms)).then(a.name.cmp(&b.name)));
    v
}

pub fn summarize(all: &[Play], period: &[Play]) -> Summary {
    let mut s = Summary::default();
    let (mut songs, mut artists, mut albums, mut pods) = (HashMap::new(), HashMap::new(), HashMap::new(), HashMap::new());
    let mut days: HashMap<NaiveDate, u64> = HashMap::new();
    let mut day_song: HashMap<(NaiveDate, &str), u32> = HashMap::new();
    let mut total_ms = 0u64;
    for p in period {
        total_ms += p.ms;
        let bump = |m: &mut HashMap<String, Ranked>, key: String, name: &str, sub: &str| {
            let e = m.entry(key).or_insert_with(|| Ranked { name: name.into(), sub: sub.into(), image: p.image.clone(), ..Default::default() });
            e.plays += 1;
            e.ms += p.ms;
        };
        if p.podcast {
            bump(&mut pods, p.album.clone(), &p.album, "");
        } else {
            bump(&mut songs, p.uri.clone(), &p.title, &p.artist);
            if !p.artist.is_empty() {
                bump(&mut artists, p.artist.to_lowercase(), &p.artist, "");
            }
            if !p.album.is_empty() {
                bump(&mut albums, format!("{}\u{1}{}", p.album.to_lowercase(), p.artist.to_lowercase()), &p.album, &p.artist);
            }
        }
        if let Some(t) = Local.timestamp_opt(p.ts, 0).single() {
            s.hours[t.hour() as usize] += p.ms / 60_000;
            s.weekdays[t.weekday().num_days_from_monday() as usize] += p.ms / 60_000;
            *days.entry(t.date_naive()).or_default() += p.ms / 60_000;
            s.months[t.month0() as usize] += p.ms / 60_000;
            if !p.podcast {
                let n = day_song.entry((t.date_naive(), p.uri.as_str())).or_default();
                *n += 1;
                if s.repeat_day.as_ref().is_none_or(|(_, _, best)| *n > *best) {
                    s.repeat_day = Some((t.date_naive(), Ranked { name: p.title.clone(), sub: p.artist.clone(), image: p.image.clone(), ..Default::default() }, *n));
                }
            }
        }
    }
    s.minutes = total_ms / 60_000;
    s.plays = period.len();
    s.distinct_songs = songs.len();
    s.distinct_artists = artists.len();
    if let Some(first) = period.first() {
        let before: std::collections::HashSet<String> = all.iter().take_while(|p| p.ts < first.ts).map(|p| p.artist.to_lowercase()).collect();
        s.new_artists = artists.keys().filter(|a| !before.contains(*a)).count();
        s.first_song = period.iter().find(|p| !p.podcast).cloned();
    }
    s.top_day = days.iter().max_by(|a, b| a.1.cmp(b.1).then(b.0.cmp(a.0))).map(|(d, m)| (*d, *m));
    let mut dates: Vec<NaiveDate> = days.keys().copied().collect();
    dates.sort();
    let (mut best, mut run) = (0u32, 0u32);
    for (i, d) in dates.iter().enumerate() {
        run = if i > 0 && dates[i - 1].succ_opt() == Some(*d) { run + 1 } else { 1 };
        best = best.max(run);
    }
    s.longest_streak = best;
    s.songs = rank(songs);
    s.artists = rank(artists);
    s.albums = rank(albums);
    s.podcasts = rank(pods);
    s
}

/// Spotify Wrapped has always launched on the first Wednesday on or after 29 November
/// (2021–2025); Rewind drops the same day.
pub fn rewind_day(year: i32) -> NaiveDate {
    let mut d = NaiveDate::from_ymd_opt(year, 11, 29).unwrap_or_default();
    while d.weekday() != Weekday::Wed {
        d = d.succ_opt().unwrap_or(d);
    }
    d
}

/// The Rewind that's out on `today`: this year's from its drop day, last year's through January.
pub fn rewind_available(today: NaiveDate) -> Option<i32> {
    if today >= rewind_day(today.year()) {
        Some(today.year())
    } else if today.month() == 1 {
        Some(today.year() - 1)
    } else {
        None
    }
}

/// Unix-second bounds of a local calendar year.
pub fn year_bounds(year: i32) -> (i64, i64) {
    let start = |y: i32| Local.with_ymd_and_hms(y, 1, 1, 0, 0, 0).single().map(|d| d.timestamp()).unwrap_or(0);
    (start(year), start(year + 1))
}

pub fn day_name(d: NaiveDate) -> String {
    d.format("%A, %B %-d").to_string()
}

/// A one-word listening personality from the year's habits.
pub fn personality(s: &Summary) -> (&'static str, &'static str) {
    let night: u64 = s.hours[22..].iter().chain(&s.hours[..4]).sum();
    let morning: u64 = s.hours[5..10].iter().sum();
    let total = s.minutes.max(1);
    let top_share = s.artists.first().map(|a| a.ms / 60_000).unwrap_or(0) * 100 / total;
    let variety = if s.plays > 0 { s.distinct_artists * 100 / s.plays.max(1) } else { 0 };
    if night * 100 / total > 30 {
        ("The Night Owl", "Your best listening happens after dark.")
    } else if morning * 100 / total > 35 {
        ("The Early Riser", "You start your days with music.")
    } else if top_share > 25 {
        ("The Devotee", "When you love an artist, you go all in.")
    } else if variety > 40 {
        ("The Explorer", "Always hunting for something new.")
    } else if s.longest_streak >= 30 {
        ("The Loyalist", "Music is part of every single day.")
    } else {
        ("The Curator", "A taste that's all your own.")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn play(ts: i64, uri: &str, artist: &str, mins: u64) -> Play {
        Play { ts, ms: mins * 60_000, uri: uri.into(), title: uri.into(), artist: artist.into(), album: "A".into(), image: None, source: "audius".into(), podcast: false }
    }

    #[test]
    fn rewind_dates_match_past_wrapped_days() {
        for (y, m, d) in [(2021, 12, 1), (2022, 11, 30), (2023, 11, 29), (2024, 12, 4), (2025, 12, 3), (2026, 12, 2)] {
            assert_eq!(rewind_day(y), NaiveDate::from_ymd_opt(y, m, d).unwrap());
        }
        assert_eq!(rewind_available(NaiveDate::from_ymd_opt(2026, 12, 18).unwrap()), Some(2026));
        assert_eq!(rewind_available(NaiveDate::from_ymd_opt(2027, 1, 20).unwrap()), Some(2026));
        assert_eq!(rewind_available(NaiveDate::from_ymd_opt(2027, 6, 1).unwrap()), None);
        assert_eq!(rewind_available(NaiveDate::from_ymd_opt(2026, 12, 1).unwrap()), None);
    }

    #[test]
    fn summary_ranks_and_streaks() {
        let day = 86_400;
        let t0 = Local.with_ymd_and_hms(2026, 3, 1, 12, 0, 0).unwrap().timestamp();
        let all = vec![play(t0, "s1", "X", 3), play(t0 + day, "s1", "X", 3), play(t0 + 2 * day, "s2", "Y", 4), play(t0 + 5 * day, "s1", "X", 3)];
        let s = summarize(&all, &all);
        assert_eq!(s.minutes, 13);
        assert_eq!(s.songs[0].name, "s1");
        assert_eq!(s.songs[0].plays, 3);
        assert_eq!(s.artists[0].name, "X");
        assert_eq!(s.longest_streak, 3);
        assert_eq!(s.months[2], 13);
        assert_eq!(s.repeat_day.as_ref().map(|(_, r, n)| (r.name.as_str(), *n)), Some(("s1", 1)));
        assert_eq!(s.new_artists, 2);
        assert_eq!(summarize(&all, &all[2..]).new_artists, 1);
    }

    #[test]
    fn short_listens_do_not_count() {
        let mut h = History::default();
        let mut p = play(0, "x", "X", 0);
        p.ms = 29_000;
        // `add` writes to disk only for real plays; this one is rejected before that.
        h.add(p);
        assert!(h.plays.is_empty());
    }

    #[test]
    fn history_survives_a_computer_crash() {
        let line = serde_json::to_string(&Play { ts: 1, ..Default::default() }).unwrap();
        let mut file = format!("{line}\n").into_bytes();
        file.extend([0, 0, 0, 0xFF, 0xFE, b'\n', 0, 0]);
        file.extend(format!("{line}\n").bytes());
        assert_eq!(parse(&file).len(), 2);
    }
}
