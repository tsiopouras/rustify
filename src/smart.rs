//! Smart playlists (playlists that fill themselves from rules) and song radio, both built from
//! your own library and listening history.

use crate::history::Play;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Pool {
    /// Liked Songs (Spotify) or your Free-mode library.
    #[default]
    Liked,
    /// Everything you've played in Rustify.
    Played,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Order {
    #[default]
    MostPlayed,
    RecentlyAdded,
    RecentlyPlayed,
    Shuffle,
    Title,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct SmartPlaylist {
    pub id: String,
    pub name: String,
    pub pool: Pool,
    /// Only songs whose artist contains this (case-insensitive); empty = any.
    pub artist: String,
    /// Played at least this many times (0 = any).
    pub min_plays: u32,
    /// …counting only plays in the last N days (0 = all time).
    pub plays_within_days: u32,
    /// Not played in the last N days (0 = off).
    pub not_played_days: u32,
    /// Added to the library in the last N days (0 = off; Liked only).
    pub added_days: u32,
    pub order: Order,
    pub limit: u32,
}

impl Default for SmartPlaylist {
    fn default() -> Self {
        Self { id: String::new(), name: "New smart playlist".into(), pool: Pool::Liked, artist: String::new(), min_plays: 0, plays_within_days: 0, not_played_days: 0, added_days: 0, order: Order::MostPlayed, limit: 100 }
    }
}

impl SmartPlaylist {
    /// Ready-made rules: (label, playlist).
    pub fn presets() -> Vec<(&'static str, SmartPlaylist)> {
        let base = SmartPlaylist::default();
        vec![
            ("On repeat", SmartPlaylist { name: "On repeat".into(), pool: Pool::Played, min_plays: 3, plays_within_days: 30, order: Order::MostPlayed, limit: 50, ..base.clone() }),
            ("Forgotten favourites", SmartPlaylist { name: "Forgotten favourites".into(), pool: Pool::Liked, not_played_days: 60, order: Order::Shuffle, limit: 50, ..base.clone() }),
            ("Recently added", SmartPlaylist { name: "Recently added".into(), pool: Pool::Liked, added_days: 30, order: Order::RecentlyAdded, limit: 100, ..base.clone() }),
            ("All-time most played", SmartPlaylist { name: "All-time most played".into(), pool: Pool::Played, min_plays: 1, order: Order::MostPlayed, limit: 100, ..base }),
        ]
    }

    /// A short description of the rules, for the playlist's header.
    pub fn describe(&self) -> String {
        let mut parts = vec![match self.pool {
            Pool::Liked => "From your liked songs".to_string(),
            Pool::Played => "From everything you've played".to_string(),
        }];
        if !self.artist.trim().is_empty() {
            parts.push(format!("by artists matching “{}”", self.artist.trim()));
        }
        if self.min_plays > 0 {
            let when = if self.plays_within_days > 0 { format!(" in the last {} days", self.plays_within_days) } else { String::new() };
            parts.push(format!("played {}+ times{when}", self.min_plays));
        }
        if self.not_played_days > 0 {
            parts.push(format!("not played in {} days", self.not_played_days));
        }
        if self.added_days > 0 {
            parts.push(format!("added in the last {} days", self.added_days));
        }
        parts.join(", ")
    }
}

/// A song that can go into a smart playlist.
#[derive(Clone, Debug, PartialEq)]
pub struct Candidate {
    pub uri: String,
    pub title: String,
    pub artist: String,
    pub image: Option<String>,
    /// When it was added to the library (Unix seconds), if known.
    pub added: Option<i64>,
}

/// Songs you've played, one per URI, newest metadata first.
pub fn played_candidates(history: &[Play]) -> Vec<Candidate> {
    let mut seen = std::collections::HashSet::new();
    history
        .iter()
        .rev()
        .filter(|p| !p.podcast && seen.insert(p.uri.clone()))
        .map(|p| Candidate { uri: p.uri.clone(), title: p.title.clone(), artist: p.artist.clone(), image: p.image.clone(), added: None })
        .collect()
}

/// Apply a smart playlist's rules. `now` in Unix seconds; `seed` shuffles reproducibly.
pub fn evaluate(sp: &SmartPlaylist, pool: Vec<Candidate>, history: &[Play], now: i64, seed: u64) -> Vec<(Candidate, u32)> {
    let count_from = if sp.plays_within_days > 0 { now - sp.plays_within_days as i64 * 86_400 } else { i64::MIN };
    let mut plays: HashMap<&str, u32> = HashMap::new();
    let mut last: HashMap<&str, i64> = HashMap::new();
    for p in history {
        if p.ts >= count_from {
            *plays.entry(&p.uri).or_default() += 1;
        }
        let e = last.entry(&p.uri).or_insert(p.ts);
        *e = (*e).max(p.ts);
    }
    let artist = sp.artist.trim().to_lowercase();
    let mut out: Vec<(Candidate, u32)> = pool
        .into_iter()
        .filter(|c| artist.is_empty() || c.artist.to_lowercase().contains(&artist))
        .filter(|c| sp.not_played_days == 0 || last.get(c.uri.as_str()).is_none_or(|t| *t < now - sp.not_played_days as i64 * 86_400))
        .filter(|c| sp.added_days == 0 || c.added.is_some_and(|a| a >= now - sp.added_days as i64 * 86_400))
        .map(|c| {
            let n = plays.get(c.uri.as_str()).copied().unwrap_or(0);
            (c, n)
        })
        .filter(|(_, n)| *n >= sp.min_plays)
        .collect();
    match sp.order {
        Order::MostPlayed => out.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.title.cmp(&b.0.title))),
        Order::RecentlyAdded => out.sort_by_key(|(c, _)| std::cmp::Reverse(c.added.unwrap_or(0))),
        Order::RecentlyPlayed => out.sort_by_key(|(c, _)| std::cmp::Reverse(last.get(c.uri.as_str()).copied().unwrap_or(0))),
        Order::Title => out.sort_by(|a, b| a.0.title.to_lowercase().cmp(&b.0.title.to_lowercase())),
        Order::Shuffle => {
            // Small LCG shuffle: stable for a given seed, no extra dependency.
            let mut state = seed | 1;
            for i in (1..out.len()).rev() {
                state = state.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
                out.swap(i, (state >> 33) as usize % (i + 1));
            }
        }
    }
    out.truncate(sp.limit.max(1) as usize);
    out
}

/// Artists you tend to play in the same listening sessions as `artist` (within 45 minutes),
/// most related first. Used to widen song radio beyond one artist.
pub fn co_listened(history: &[Play], artist: &str, n: usize) -> Vec<String> {
    let key = artist.to_lowercase();
    let mut score: HashMap<String, (String, u32)> = HashMap::new();
    for (i, p) in history.iter().enumerate() {
        if p.artist.to_lowercase() != key {
            continue;
        }
        let window = 45 * 60;
        let lo = history[..i].partition_point(|q| q.ts < p.ts - window);
        let hi = i + history[i..].partition_point(|q| q.ts <= p.ts + window);
        for q in &history[lo..hi] {
            let k = q.artist.to_lowercase();
            if k != key && !k.is_empty() {
                score.entry(k).or_insert_with(|| (q.artist.clone(), 0)).1 += 1;
            }
        }
    }
    let mut v: Vec<(String, u32)> = score.into_values().collect();
    v.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    v.into_iter().take(n).map(|(a, _)| a).collect()
}

/// Interleave lists (one from each in turn) so a radio alternates artists, dropping repeats
/// and the seed itself.
pub fn interleave<T: Clone>(lists: Vec<Vec<T>>, key: impl Fn(&T) -> String, skip: &str, max: usize) -> Vec<T> {
    let mut out = Vec::new();
    let mut seen = std::collections::HashSet::from([skip.to_string()]);
    let longest = lists.iter().map(Vec::len).max().unwrap_or(0);
    for i in 0..longest {
        for l in &lists {
            if let Some(t) = l.get(i)
                && seen.insert(key(t))
            {
                out.push(t.clone());
            }
        }
    }
    out.truncate(max);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn play(ts: i64, uri: &str, artist: &str) -> Play {
        Play { ts, ms: 120_000, uri: uri.into(), title: uri.into(), artist: artist.into(), album: String::new(), image: None, source: "spotify".into(), podcast: false }
    }

    fn cand(uri: &str, artist: &str, added: Option<i64>) -> Candidate {
        Candidate { uri: uri.into(), title: uri.into(), artist: artist.into(), image: None, added }
    }

    #[test]
    fn rules_filter_and_sort() {
        let day = 86_400;
        let now = 1000 * day;
        let h = vec![play(now - 90 * day, "a", "X"), play(now - 2 * day, "b", "Y"), play(now - day, "b", "Y"), play(now - day, "c", "X")];
        let pool = vec![cand("a", "X", Some(now - 200 * day)), cand("b", "Y", Some(now - 5 * day)), cand("c", "X", None), cand("d", "Z", Some(now - day))];
        // Forgotten: not played in 60 days → a (played 90 days ago) and d (never).
        let sp = SmartPlaylist { not_played_days: 60, order: Order::Title, ..Default::default() };
        let r: Vec<String> = evaluate(&sp, pool.clone(), &h, now, 1).into_iter().map(|(c, _)| c.uri).collect();
        assert_eq!(r, vec!["a", "d"]);
        // On repeat: 2+ plays in the last 30 days.
        let sp = SmartPlaylist { min_plays: 2, plays_within_days: 30, ..Default::default() };
        assert_eq!(evaluate(&sp, pool.clone(), &h, now, 1).into_iter().map(|(c, n)| (c.uri, n)).collect::<Vec<_>>(), vec![("b".to_string(), 2)]);
        // Recently added, artist filter.
        let sp = SmartPlaylist { added_days: 30, order: Order::RecentlyAdded, ..Default::default() };
        assert_eq!(evaluate(&sp, pool.clone(), &h, now, 1).into_iter().map(|(c, _)| c.uri).collect::<Vec<_>>(), vec!["d", "b"]);
        let sp = SmartPlaylist { artist: "x".into(), order: Order::Title, ..Default::default() };
        assert_eq!(evaluate(&sp, pool, &h, now, 1).len(), 2);
    }

    #[test]
    fn radio_helpers() {
        let h = vec![play(0, "1", "A"), play(600, "2", "B"), play(1200, "3", "A"), play(1300, "4", "C"), play(100_000, "5", "D")];
        assert_eq!(co_listened(&h, "a", 5), vec!["B".to_string(), "C".to_string()]);
        let mixed = interleave(vec![vec![1, 2, 3], vec![10, 2, 30]], |n| n.to_string(), "3", 10);
        assert_eq!(mixed, vec![1, 10, 2, 30]);
    }
}
