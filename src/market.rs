//! The marketplace: Spicetify's most popular extensions and looks rebuilt natively, and its
//! themes' colour schemes. (The originals are scripts that only run inside Spotify's own app.)

use crate::api::Track;
use crate::config::CustomTheme;
use crate::net::Shield;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::OnceLock;

/// Thick bars and the cat progress bar are drawn deep inside the widgets, which don't see the settings.
pub static THICK_BARS: AtomicBool = AtomicBool::new(false);
pub static CAT_BAR: AtomicBool = AtomicBool::new(false);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Ext {
    Cuts, Trash, NoExplicit, NoVersions, Loop, Bookmarks, Wiki, Notes, NumberKeys, QueueTime, Clock, Phrase, SkipAfter,
    Spin, CatBar, DancingCat, ChasingCat, ThickBars, Floating, DarkLyrics, QuietHome, HideName, Declutter,
}

pub struct Item {
    pub ext: Ext,
    pub id: &'static str,
    pub name: &'static str,
    pub what: &'static str,
    /// The Spicetify extension or snippet it recreates.
    pub from: &'static str,
}

const fn item(ext: Ext, id: &'static str, name: &'static str, what: &'static str, from: &'static str) -> Item {
    Item { ext, id, name, what, from }
}

pub const EXTENSIONS: [Item; 13] = [
    item(Ext::Cuts, "cuts", "Cut skipper", "Jumps over sponsor messages and talking in YouTube uploads, using the public SponsorBlock list.", "adblockify"),
    item(Ext::Trash, "trash", "Trash bin", "Right-click a song to never hear it, or its artist, again.", "Trash Bin"),
    item(Ext::NoExplicit, "no_explicit", "Skip explicit", "Songs marked explicit are skipped.", "Auto Skip Explicit"),
    item(Ext::NoVersions, "no_versions", "Skip versions", "Skips remixes, live recordings, covers and other versions you pick.", "Auto Skip"),
    item(Ext::Loop, "loop", "Loop a part", "Repeat just a part of a song. Set the start and end from Song tools.", "Loopy Loop"),
    item(Ext::Bookmarks, "bookmarks", "Bookmarks", "Save a moment in a song and jump back to it any time.", "Bookmark"),
    item(Ext::Wiki, "wiki", "About the artist", "Who you're listening to, from Wikipedia, in Now Playing.", "WikiFy"),
    item(Ext::Notes, "notes", "Song notes", "Write a note on any song. Notes stay on this device.", "Writeify"),
    item(Ext::NumberKeys, "number_keys", "Number keys", "Press 1 to 9 to jump to 10% to 90% of the song, 0 for the start.", "Seek Song"),
    item(Ext::QueueTime, "queue_time", "Queue time", "How long the songs in the queue will take.", "Queue Time"),
    item(Ext::Clock, "clock", "Clock", "The time, in the bar at the top of the window.", "Playbar Clock"),
    item(Ext::Phrase, "phrase", "Phrase to playlist", "Type a sentence and get a playlist whose song titles spell it out.", "Phrase to Playlist"),
    item(Ext::SkipAfter, "skip_after", "Taster", "Plays the first part of each song, then moves on. Good for sorting through new music.", "Skip After Timestamp"),
];

pub const LOOKS: [Item; 10] = [
    item(Ext::DancingCat, "dancing_cat", "Dancing cat", "A cat on the player bar that dances to the beat.", "Cat Jam Synced"),
    item(Ext::ChasingCat, "chasing_cat", "Chasing cat", "A little cat runs after your mouse, and naps when you stop.", "Oneko"),
    item(Ext::CatBar, "cat_bar", "Rainbow cat", "A flying cat with a rainbow trail as the progress bar.", "Nyan Cat Progress Bar"),
    item(Ext::Spin, "spin", "Spinning record", "Covers become round and turn while the music plays.", "Rotating Cover Art"),
    item(Ext::Floating, "floating", "Floating player", "The player bar becomes a rounded pill.", "Pill Player"),
    item(Ext::ThickBars, "thick_bars", "Thick bars", "Bigger, easier to grab progress and volume bars.", "Thicker Bars"),
    item(Ext::DarkLyrics, "dark_lyrics", "Dark lyrics", "Lyrics on plain black in place of the cover's colours.", "Dark Lyrics"),
    item(Ext::QuietHome, "quiet_home", "Quiet Home", "Home without recently played songs and recommendations.", "Remove Recently Played"),
    item(Ext::HideName, "hide_name", "Hide my name", "Your name and picture stay out of sight, for screenshots and streams.", "Hide Profile Username"),
    item(Ext::Declutter, "declutter", "Tidy player", "Only the essentials on the player bar.", "Declutter Now Playing Bar"),
];

/// Popular Spicetify extensions Rustify never needed, because it already does what they add.
pub const BUILT_IN: [(&str, &str); 10] = [
    ("Beautiful Lyrics, Spicy Lyrics", "Full-screen lyrics on a moving cover, in time with the singing"),
    ("Ad blocking", "Rustify has no ads or trackers, and Shield checks every connection"),
    ("Full App Display", "The full-screen player (F)"),
    ("Shuffle+", "Shuffle without favourites, and smart shuffle"),
    ("Sleep Timer", "Quick jump, then Sleep timer"),
    ("Volume Percentage", "Type an exact volume beside the slider"),
    ("Power Bar", "Quick jump (Ctrl K)"),
    ("Song Stats, Listening Stats", "Your Stats page and Rewind"),
    ("Dynamic colours, Cover Ambience", "Settings, Appearance: colours from the cover"),
    ("Visualizer", "Settings, Audio: bars that move with the music"),
];

pub const VERSIONS: [(&str, &[&str]); 8] = [
    ("Remixes", &["remix", "rmx", "bootleg", "mashup", "vip mix", "club mix", "extended mix"]),
    ("Live", &["live", "unplugged", "in concert"]),
    ("Acoustic", &["acoustic", "stripped"]),
    ("Sped up or slowed", &["sped up", "speed up", "slowed", "nightcore", "reverb"]),
    ("Covers", &["cover", "tribute"]),
    ("Instrumentals", &["instrumental", "karaoke"]),
    ("Remasters", &["remaster", "remastered"]),
    ("Demos", &["demo", "rough mix"]),
];

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Banned {
    pub uri: String,
    pub title: String,
    pub artist: String,
    /// Everything by this artist, not only the song.
    #[serde(default)]
    pub whole_artist: bool,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Bookmark {
    pub uri: String,
    pub title: String,
    pub artist: String,
    pub ms: u64,
    /// Free mode: the song itself, so it still plays when it's in no playlist.
    #[serde(default)]
    pub song: Option<crate::free::FreeTrack>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(default)]
pub struct Market {
    on: BTreeSet<String>,
    pub trash: Vec<Banned>,
    pub bookmarks: Vec<Bookmark>,
    pub notes: BTreeMap<String, String>,
    /// Names from `VERSIONS`.
    pub versions: BTreeSet<String>,
    pub skip_after_s: u32,
}

impl Default for Market {
    fn default() -> Self {
        Self {
            on: Default::default(),
            trash: Vec::new(),
            bookmarks: Vec::new(),
            notes: Default::default(),
            versions: ["Remixes", "Live", "Sped up or slowed", "Covers"].map(String::from).into(),
            skip_after_s: 30,
        }
    }
}

fn id_of(e: Ext) -> &'static str {
    EXTENSIONS.iter().chain(&LOOKS).find(|i| i.ext == e).map_or("", |i| i.id)
}

impl Market {
    pub fn has(&self, e: Ext) -> bool {
        !self.on.is_empty() && self.on.contains(id_of(e))
    }

    pub fn set(&mut self, e: Ext, on: bool) {
        if on {
            self.on.insert(id_of(e).into());
        } else {
            self.on.remove(id_of(e));
        }
        self.apply();
    }

    pub fn count(&self) -> usize {
        self.on.len()
    }

    pub fn apply(&self) {
        THICK_BARS.store(self.has(Ext::ThickBars), Ordering::Relaxed);
        CAT_BAR.store(self.has(Ext::CatBar), Ordering::Relaxed);
    }

    /// Anything here that belongs in the Song tools dialog?
    pub fn song_tools(&self) -> bool {
        [Ext::Loop, Ext::Bookmarks, Ext::Notes, Ext::Trash, Ext::Wiki].iter().any(|e| self.has(*e))
    }

    /// Why this song shouldn't play, if it shouldn't.
    pub fn skip_reason(&self, uri: &str, title: &str, artist: &str, explicit: bool) -> Option<&'static str> {
        if self.on.is_empty() {
            return None;
        }
        if self.has(Ext::Trash) && self.trash.iter().any(|b| b.uri == uri || b.whole_artist && !b.artist.is_empty() && b.artist.eq_ignore_ascii_case(artist)) {
            return Some("it's in your trash bin");
        }
        if self.has(Ext::NoExplicit) && explicit {
            return Some("it's explicit");
        }
        if self.has(Ext::NoVersions) {
            let extra = version_part(title);
            let hit = VERSIONS.iter().filter(|(n, _)| self.versions.contains(*n)).flat_map(|(_, w)| w.iter()).any(|w| extra.contains(&format!(" {w} ")));
            if hit {
                return Some("it's a version you skip");
            }
        }
        None
    }

    pub fn skips(&self, t: &Track) -> Option<&'static str> {
        self.skip_reason(&t.uri, &t.name, t.artists.first().map_or("", |a| &a.name), t.explicit)
    }
}

/// What a title says about its version: the bracketed parts and what follows a " - ", as plain
/// words with a space around each. ("Live Forever" is a song; "Forever (Live)" is a version.)
fn version_part(title: &str) -> String {
    let low = title.to_lowercase();
    let mut part = String::from(" ");
    let mut depth = 0;
    let tail = low.find(" - ").map_or(low.len(), |i| i + 3);
    for (i, c) in low.char_indices() {
        match c {
            '(' | '[' => {
                depth += 1;
                part.push(' ');
            }
            ')' | ']' => {
                depth -= 1;
                part.push(' ');
            }
            _ if depth > 0 || i >= tail => part.push(if c.is_alphanumeric() { c } else { ' ' }),
            _ => {}
        }
    }
    let words: Vec<&str> = part.split_whitespace().collect();
    format!(" {} ", words.join(" "))
}

// ---------------------------------------------------------------------------------------------
// Themes

#[derive(Clone, Debug)]
pub struct ThemeSet {
    pub name: String,
    pub repo: String,
    pub stars: u32,
    pub looks: Vec<CustomTheme>,
}

/// The themes that come with Rustify, most starred first.
pub fn themes() -> &'static [ThemeSet] {
    static SETS: OnceLock<Vec<ThemeSet>> = OnceLock::new();
    SETS.get_or_init(|| {
        include_str!("market_themes.ini")
            .split("\n@ ")
            .skip(1)
            .filter_map(|part| {
                let (head, ini) = part.split_once('\n')?;
                let mut h = head.split(" | ");
                let (name, repo, _, stars) = (h.next()?, h.next()?, h.next()?, h.next()?);
                Some(ThemeSet { name: name.into(), repo: repo.into(), stars: stars.parse().unwrap_or(0), looks: parse_ini(ini, name) })
            })
            .collect()
    })
}

fn saturation([r, g, b]: [u8; 3]) -> f32 {
    let (hi, lo) = (r.max(g).max(b) as f32, r.min(g).min(b) as f32);
    if hi == 0.0 { 0.0 } else { (hi - lo) / hi }
}

fn hex(v: &str) -> Option<[u8; 3]> {
    let v = v.trim().trim_matches('"').trim_start_matches('#');
    let v: String = if v.len() == 3 { v.chars().flat_map(|c| [c, c]).collect() } else { v.into() };
    if v.len() < 6 || !v.is_ascii() {
        return None;
    }
    let b = |i: usize| u8::from_str_radix(&v[i..i + 2], 16).ok();
    Some([b(0)?, b(2)?, b(4)?])
}

/// A Spicetify `color.ini` as Rustify themes, one for each scheme in it.
pub fn parse_ini(ini: &str, theme: &str) -> Vec<CustomTheme> {
    let mut schemes: Vec<(String, BTreeMap<String, [u8; 3]>)> = Vec::new();
    for line in ini.lines() {
        let line = line.trim_start_matches('\u{feff}').split(';').next().unwrap_or("").trim();
        if let Some(n) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            schemes.push((n.trim().chars().take(40).collect(), BTreeMap::new()));
        } else if let (Some((k, v)), Some((_, colors))) = (line.split_once('='), schemes.last_mut())
            && let Some(c) = hex(v)
        {
            colors.insert(k.trim().to_lowercase(), c);
        }
        if schemes.len() > 80 {
            break;
        }
    }
    schemes
        .into_iter()
        .filter_map(|(name, c)| {
            let get = |keys: &[&str]| keys.iter().find_map(|k| c.get(*k).copied());
            let background = get(&["main", "sidebar"])?;
            let main_text = get(&["text", "subtext"])?;
            // Many themes colour their titles; Rustify keeps the colour for buttons and writes in the calmer one.
            let text = get(&["subtext"]).filter(|s| saturation(main_text) > 0.4 && saturation(*s) < saturation(main_text)).unwrap_or(main_text);
            let mut cards = get(&["card", "main-elevated", "player", "sidebar"]).unwrap_or(background);
            // Cards that look just like the page would vanish.
            if cards.iter().zip(background).map(|(a, b)| a.abs_diff(b) as u32).sum::<u32>() < 12 {
                cards = background.map(|v| v.saturating_add(12));
            }
            let accent = get(&["button", "button-active", "play-button"]).unwrap_or(main_text);
            let accent2 = get(&["button-active", "button-secondary"]).filter(|a| *a != background).unwrap_or(accent);
            Some(CustomTheme { name: if schemes_name_is_enough(&name, theme) { name } else { format!("{theme} · {name}") }, background, cards, text, accent, accent2 })
        })
        .collect()
}

fn schemes_name_is_enough(scheme: &str, theme: &str) -> bool {
    scheme.to_lowercase().contains(&theme.to_lowercase())
}

/// `owner/name` out of a GitHub link (or just that).
pub fn repo_of(link: &str) -> Option<String> {
    let l = link.trim().trim_start_matches("https://").trim_start_matches("http://").trim_start_matches("www.").trim_start_matches("github.com/");
    let mut p = l.split(['/', '?', '#']);
    let (owner, name) = (p.next()?, p.next()?.trim_end_matches(".git"));
    let ok = |s: &str| !s.is_empty() && !s.starts_with('.') && s.chars().all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c));
    (ok(owner) && ok(name)).then(|| format!("{owner}/{name}"))
}

fn get(shield: &Shield, url: &str) -> Result<Option<String>, String> {
    shield.check(url)?;
    // Wikipedia turns away programs that don't say what they are.
    let ua = concat!("Rustify/", env!("CARGO_PKG_VERSION"), " (desktop music player) ureq/3");
    let call = || crate::net::agent().get(url).header("User-Agent", ua).call().map_err(|e| format!("Couldn't connect: {e}"));
    let mut r = call()?;
    for _ in 0..3 {
        // Busy: wait as long as it asks (when that's short), then try again.
        if r.status() != 429 {
            break;
        }
        let wait = r.headers().get("retry-after").and_then(|v| v.to_str().ok()?.parse::<u64>().ok()).unwrap_or(2);
        if wait > 60 {
            break;
        }
        std::thread::sleep(std::time::Duration::from_secs(wait.max(1)));
        r = call()?;
    }
    match r.status().as_u16() {
        200 => r.body_mut().with_config().limit(2_000_000).read_to_string().map(Some).map_err(|e| e.to_string()),
        404 => Ok(None),
        403 | 429 => Err(format!("{} is busy. Try again in a few minutes.", if url.contains("github") { "GitHub" } else { "The service" })),
        s => Err(format!("The site answered with an error ({s}).")),
    }
}

/// Every colour scheme in a Spicetify theme on GitHub.
pub fn fetch_theme(shield: &Shield, repo: &str) -> Result<ThemeSet, String> {
    let raw = |path: &str| format!("https://raw.githubusercontent.com/{repo}/HEAD/{}", path.trim_start_matches('/'));
    // The manifest made for Spicetify's marketplace says where the colours are.
    let mut files: Vec<(String, String)> = Vec::new();
    let short = repo.rsplit('/').next().unwrap_or(repo);
    if let Some(m) = get(shield, &raw("manifest.json"))?.and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok()) {
        let list = m.as_array().cloned().unwrap_or_else(|| vec![m]);
        for m in list.iter().take(25) {
            if let Some(p) = m["schemes"].as_str().filter(|p| !p.contains("..") && !p.contains("://")) {
                files.push((m["name"].as_str().unwrap_or(short).chars().take(30).collect(), p.replace(' ', "%20")));
            }
        }
    }
    if files.is_empty() {
        files = ["color.ini", "theme/color.ini", "src/color.ini"].map(|p| (short.to_string(), p.to_string())).into();
    }
    let mut looks = Vec::new();
    for (name, path) in files {
        if let Some(ini) = get(shield, &raw(&path))? {
            looks.extend(parse_ini(&ini, &name));
        }
    }
    if looks.is_empty() {
        return Err("No Spicetify colours found there. It needs a color.ini file.".into());
    }
    Ok(ThemeSet { name: short.into(), repo: repo.into(), stars: 0, looks })
}

/// The most starred Spicetify themes on GitHub that have colours Rustify can use.
pub fn browse(shield: &Shield) -> Result<Vec<ThemeSet>, String> {
    let t = get(shield, "https://api.github.com/search/repositories?q=topic:spicetify-themes&sort=stars&per_page=60")?.unwrap_or_default();
    let v: serde_json::Value = serde_json::from_str(&t).map_err(|_| "GitHub sent something unexpected.")?;
    let repos: Vec<(String, u32)> = v["items"].as_array().into_iter().flatten().filter_map(|i| Some((i["full_name"].as_str()?.into(), i["stargazers_count"].as_u64().unwrap_or(0) as u32))).collect();
    let known: Vec<&str> = themes().iter().map(|s| s.repo.as_str()).collect();
    let next = std::sync::atomic::AtomicUsize::new(0);
    let found = std::sync::Mutex::new(Vec::new());
    // Only what loads is shown: a few at a time, so nobody's connection is flooded.
    std::thread::scope(|s| {
        for _ in 0..6 {
            s.spawn(|| {
                while let Some((repo, stars)) = repos.get(next.fetch_add(1, Ordering::Relaxed)) {
                    if !known.contains(&repo.as_str())
                        && let Ok(set) = fetch_theme(shield, repo)
                        && let Ok(mut f) = found.lock()
                    {
                        f.push(ThemeSet { stars: *stars, ..set });
                    }
                }
            });
        }
    });
    let mut found = found.into_inner().unwrap_or_default();
    if found.is_empty() {
        return Err("GitHub's themes couldn't be loaded. Try again in a few minutes.".into());
    }
    found.sort_by_key(|s| std::cmp::Reverse(s.stars));
    Ok(found)
}

// ---------------------------------------------------------------------------------------------
// Cut skipper

/// The parts of a YouTube upload that aren't music, as (start, end) in ms.
pub fn cuts(shield: &Shield, video: &str) -> Result<Vec<(u64, u64)>, String> {
    use sha2::{Digest, Sha256};
    // Only the start of the ID's hash is sent, so the service can't tell which video it is.
    let hash = Sha256::digest(video.as_bytes());
    let url = format!(
        "{}/api/skipSegments/{:02x}{:02x}?categories=%5B%22sponsor%22%2C%22selfpromo%22%2C%22interaction%22%2C%22music_offtopic%22%5D",
        crate::api::dev_override("RUSTIFY_CUTS_BASE").unwrap_or_else(|| "https://sponsor.ajay.app".into()), hash[0], hash[1]
    );
    Ok(get(shield, &url)?.map(|t| parse_cuts(&t, video)).unwrap_or_default())
}

fn parse_cuts(json: &str, video: &str) -> Vec<(u64, u64)> {
    let v: serde_json::Value = serde_json::from_str(json).unwrap_or_default();
    let mut out: Vec<(u64, u64)> = v
        .as_array()
        .into_iter()
        .flatten()
        .filter(|e| e["videoID"] == video)
        .flat_map(|e| e["segments"].as_array().cloned().unwrap_or_default())
        .filter(|s| s["actionType"].as_str().is_none_or(|a| a == "skip"))
        .filter_map(|s| Some(((s["segment"][0].as_f64()? * 1000.0) as u64, (s["segment"][1].as_f64()? * 1000.0) as u64)))
        .filter(|(a, b)| b.saturating_sub(*a) >= 1000)
        .collect();
    out.sort_unstable();
    // Overlapping parts are one.
    out.dedup_by(|next, prev| {
        let joined = next.0 <= prev.1 + 200;
        if joined {
            prev.1 = prev.1.max(next.1);
        }
        joined
    });
    out
}

// ---------------------------------------------------------------------------------------------
// About the artist

#[derive(Clone, Debug)]
pub struct Wiki {
    pub title: String,
    pub text: String,
    pub url: String,
}

/// How Wikipedia tells an artist from other things with the same name; the plain name comes last.
const KINDS: [&str; 9] = [" (band)", " (musician)", " (singer)", " (rapper)", " (group)", " (DJ)", " (music producer)", " (duo)", ""];

pub fn wiki(shield: &Shield, artist: &str) -> Result<Option<Wiki>, String> {
    // The artist's own page, by name. (Searching finds lists of musicians for a name like Queen.)
    let titles: Vec<String> = KINDS.iter().map(|k| format!("{}{k}", artist.replace('|', " "))).collect();
    let url = format!(
        "{}/w/api.php?action=query&format=json&formatversion=2&redirects=1&titles={}&prop=extracts%7Cinfo&exintro=1&explaintext=1&exlimit=max&inprop=url",
        crate::api::dev_override("RUSTIFY_WIKI_BASE").unwrap_or_else(|| "https://en.wikipedia.org".into()),
        urlencoding::encode(&titles.join("|"))
    );
    Ok(get(shield, &url)?.and_then(|t| parse_wiki(&t, artist)))
}

const MUSIC: [&str; 22] = [
    "band", "musician", "musicians", "singer", "singers", "rapper", "rappers", "dj", "duo", "songwriter", "composer", "producer", "group", "vocalist", "guitarist",
    "pianist", "orchestra", "trio", "music", "drummer", "violinist", "choir",
];

fn parse_wiki(json: &str, artist: &str) -> Option<Wiki> {
    let plain = |s: &str| s.split(" (").next().unwrap_or(s).chars().filter(|c| c.is_alphanumeric()).collect::<String>().to_lowercase();
    let want = plain(artist);
    let v: serde_json::Value = serde_json::from_str(json).ok()?;
    let mut pages = v["query"]["pages"].as_array()?.clone();
    let kind = |p: &serde_json::Value| KINDS.iter().position(|k| !k.is_empty() && p["title"].as_str().unwrap_or("").ends_with(k)).unwrap_or(KINDS.len());
    pages.sort_by_key(kind);
    // Only a page that's really named after them (never an album, or someone else).
    pages.iter().filter(|p| plain(p["title"].as_str().unwrap_or("")) == want && !want.is_empty()).find_map(|p| {
        let text = p["extract"].as_str().map(str::trim).filter(|t| t.len() > 60 && !t.contains("may refer to"))?;
        // The plain name may be a king, a city or a bird.
        let start: String = text.chars().take(400).collect::<String>().to_lowercase();
        let words: Vec<&str> = start.split(|c: char| !c.is_alphanumeric()).collect();
        if !words.iter().any(|w| MUSIC.contains(w)) {
            return None;
        }
        let short = text.split('\n').find(|l| l.len() > 60).unwrap_or(text);
        Some(Wiki { title: p["title"].as_str()?.into(), text: short.into(), url: p["fullurl"].as_str().filter(|u| u.starts_with("https://en.wikipedia.org/")).unwrap_or("").into() })
    })
}

// ---------------------------------------------------------------------------------------------
// Phrase to playlist

/// Songs whose titles, read in order, say the phrase. `find` returns songs for a search, as
/// (title, song); up to three words are tried as one title. Words with no song come back too.
pub fn phrase<T>(text: &str, mut find: impl FnMut(&str) -> Result<Vec<(String, T)>, String>, mut said: impl FnMut(usize, usize)) -> Result<(Vec<T>, Vec<String>), String> {
    let plain = |s: &str| s.to_lowercase().chars().filter(|c| c.is_alphanumeric() || *c == ' ').collect::<String>().split_whitespace().collect::<Vec<_>>().join(" ");
    let clean = plain(text);
    let words: Vec<&str> = clean.split(' ').filter(|w| !w.is_empty()).take(15).collect();
    let (mut songs, mut missing, mut i) = (Vec::new(), Vec::new(), 0);
    while i < words.len() {
        said(i, words.len());
        let mut took = 0;
        for n in (1..=3.min(words.len() - i)).rev() {
            let want = words[i..i + n].join(" ");
            // "Hello (Live)" and "Hello - Remastered" are still "Hello".
            let hit = find(&want)?.into_iter().find(|(t, _)| plain(t.split(['(', '[']).next().unwrap_or(t).split(" - ").next().unwrap_or(t)) == want);
            if let Some((_, s)) = hit {
                songs.push(s);
                took = n;
                break;
            }
        }
        if took == 0 {
            missing.push(words[i].to_string());
            took = 1;
        }
        i += took;
    }
    Ok((songs, missing))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn skips_versions_not_songs_named_like_them() {
        let mut m = Market::default();
        let why = |m: &Market, t: &str| m.skip_reason("u", t, "Oasis", false);
        assert_eq!(why(&m, "Hello (Remix)"), None);
        m.set(Ext::NoVersions, true);
        assert!(why(&m, "Hello (Tiesto Remix)").is_some());
        assert!(why(&m, "Wonderwall - Live at Wembley").is_some());
        assert!(why(&m, "Hello [Sped-Up]").is_some());
        assert_eq!(why(&m, "Live Forever"), None);
        assert_eq!(why(&m, "Cover Me Up"), None);
        assert_eq!(why(&m, "Alive (Deliver Me)"), None);
        assert_eq!(why(&m, "Hello (Remastered)"), None, "remasters aren't picked at first");
    }

    #[test]
    fn trash_and_explicit() {
        let mut m = Market::default();
        m.trash = vec![Banned { uri: "a".into(), title: "A".into(), artist: "X".into(), whole_artist: false }, Banned { uri: "b".into(), title: "B".into(), artist: "Bad Band".into(), whole_artist: true }];
        assert_eq!(m.skip_reason("a", "A", "X", true), None, "off means off");
        m.set(Ext::Trash, true);
        assert!(m.skip_reason("a", "A", "X", false).is_some());
        assert!(m.skip_reason("z", "Z", "bad band", false).is_some());
        assert_eq!(m.skip_reason("z", "Z", "X", true), None);
        m.set(Ext::NoExplicit, true);
        assert!(m.skip_reason("z", "Z", "X", true).is_some());
    }

    #[test]
    fn every_id_is_its_own_and_survives_saving() {
        let ids: BTreeSet<_> = EXTENSIONS.iter().chain(&LOOKS).map(|i| i.id).collect();
        assert_eq!(ids.len(), EXTENSIONS.len() + LOOKS.len());
        let mut m = Market::default();
        for i in EXTENSIONS.iter().chain(&LOOKS) {
            m.set(i.ext, true);
        }
        let back: Market = serde_json::from_str(&serde_json::to_string(&m).unwrap()).unwrap();
        assert!(EXTENSIONS.iter().chain(&LOOKS).all(|i| back.has(i.ext)));
        Market::default().apply();
    }

    #[test]
    fn bundled_themes_are_complete_and_readable() {
        assert!(themes().len() >= 10);
        for s in themes() {
            assert!(!s.looks.is_empty() && !s.repo.is_empty(), "{}", s.name);
            for l in &s.looks {
                let p = crate::theme::Palette::custom(l);
                assert_ne!(p.bg, p.surface, "{}", l.name);
                assert_ne!(p.text, p.surface, "{}", l.name);
            }
        }
    }

    #[test]
    fn reads_color_ini() {
        let t = parse_ini("\u{feff}[Base]\n; note\ntext = ff0000 ; red\nsubtext=#ccc\nmain = 101010\ncard = 101010\nbutton = \"00ff00\"\nbad = xyz\n[Empty]\n", "Demo");
        assert_eq!(t.len(), 1);
        assert_eq!((t[0].name.as_str(), t[0].text, t[0].accent, t[0].cards), ("Demo · Base", [0xcc; 3], [0, 255, 0], [28; 3]));
        assert_eq!(hex("ααα"), None);
    }

    #[test]
    fn github_links() {
        for l in ["https://github.com/a/b-c", "github.com/a/b-c/tree/main/x", "a/b-c", "https://github.com/a/b-c.git"] {
            assert_eq!(repo_of(l).as_deref(), Some("a/b-c"), "{l}");
        }
        assert_eq!(repo_of("hello"), None);
        assert_eq!(repo_of("https://evil.example/../x"), None);
    }

    /// Live: `cargo test live_themes -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn live_themes() {
        let shield = Shield::new(Default::default(), true);
        let list = browse(&shield).unwrap();
        for t in &list {
            println!("{} {} stars, {} looks", t.repo, t.stars, t.looks.len());
        }
        assert!(list.len() > 5 && list.iter().all(|t| !t.looks.is_empty()));
    }

    /// Live: `cargo test live_services -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn live_services() {
        let shield = Shield::new(Default::default(), true);
        let found: Vec<_> = ["kJQP7kiw5Fk", "9bZkp7q19f0", "JGwWNGJdvx8", "fJ9rUzIMcZQ"].map(|v| (v, cuts(&shield, v).unwrap())).into();
        println!("{found:?}");
        assert!(found.iter().any(|(_, c)| !c.is_empty()));
        for who in ["Daft Punk", "Queen", "Eminem", "Drake"] {
            let w = wiki(&shield, who);
            println!("{who}: {}", w.as_ref().map(|w| w.as_ref().map_or("none".into(), |w| format!("{} | {}", w.url, w.text.chars().take(90).collect::<String>()))).unwrap_or_else(|e| e.clone()));
            assert!(w.unwrap().is_some(), "{who}");
            std::thread::sleep(std::time::Duration::from_secs(4));
        }
    }

    #[test]
    fn cut_list() {
        let j = r#"[{"videoID":"other","segments":[{"segment":[0,99],"actionType":"skip"}]},
            {"videoID":"me","segments":[{"segment":[50,60.5],"actionType":"skip"},{"segment":[0,10],"actionType":"skip"},{"segment":[9,12],"actionType":"skip"},{"segment":[20,20.2],"actionType":"skip"},{"segment":[70,80],"actionType":"mute"}]}]"#;
        assert_eq!(parse_cuts(j, "me"), vec![(0, 12_000), (50_000, 60_500)]);
        assert!(parse_cuts("Not Found", "me").is_empty());
    }

    #[test]
    fn wiki_only_takes_the_artist() {
        let long = "An English singer and songwriter known for many records over a long and happy career.";
        let j = format!(r#"{{"query":{{"pages":[{{"index":1,"title":"Adele discography","extract":"{long}"}},{{"index":2,"title":"Adele (singer)","extract":"{long}\nMore.","fullurl":"https://en.wikipedia.org/wiki/Adele"}}]}}}}"#);
        assert_eq!(parse_wiki(&j, "Adele").map(|w| w.text).as_deref(), Some(long));
        assert!(parse_wiki(&j, "Adelen").is_none());
        assert!(parse_wiki("{}", "Adele").is_none());
        let j = r#"{"query":{"pages":[{"title":"Queen","extract":"A queen is a woman who rules a country, or the wife of a king who rules one."},{"title":"Queen (band)","extract":"Queen are a British rock band formed in London in 1970 by Freddie Mercury and others."}]}}"#;
        assert!(parse_wiki(j, "Queen").unwrap().text.starts_with("Queen are"));
        assert!(parse_wiki(&j.replace("(band)", "(chess)"), "Queen").is_none_or(|w| !w.text.starts_with("A queen")));
    }

    #[test]
    fn phrases() {
        let known = ["Hello", "I Love You (Live)", "World - Remastered"];
        let find = |q: &str| Ok(known.iter().filter(|k| k.to_lowercase().contains(q)).map(|k| (k.to_string(), *k)).collect());
        let (songs, missing) = phrase("Hello, I love you big world!", find, |_, _| {}).unwrap();
        assert_eq!(songs, vec![known[0], known[1], known[2]]);
        assert_eq!(missing, vec!["big"]);
    }
}
