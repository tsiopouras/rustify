//! Networking: one shared HTTP agent, the Rustify Shield (privacy firewall) that every
//! outbound request passes through, and the artwork loader with an on-disk cache.

use crate::config::{cache_dir, ShieldSettings};
use eframe::egui::{
    self,
    load::{Bytes, BytesLoadResult, BytesLoader, BytesPoll, LoadError},
};
use parking_lot::{Condvar, Mutex, RwLock};
use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, OnceLock};
use std::task::Poll;
use std::time::{Duration, SystemTime};

pub const APP_UA: &str = concat!("Rustify/", env!("CARGO_PKG_VERSION"));

pub fn agent() -> &'static ureq::Agent {
    static AGENT: OnceLock<ureq::Agent> = OnceLock::new();
    AGENT.get_or_init(|| {
        // ring keeps the Windows cross-build free of C/asm toolchains (aws-lc needs cmake+nasm).
        #[allow(deprecated)]
        let _ = rustls::crypto::ring::default_provider().install_default();
        ureq::Agent::config_builder()
            .http_status_as_error(false)
            .timeout_global(Some(Duration::from_secs(20)))
            .user_agent(APP_UA)
            .tls_config(tls())
            .build()
            .into()
    })
}

/// Mozilla's root certificates; debug builds can use a test proxy's own instead.
pub fn tls() -> ureq::tls::TlsConfig {
    let mut b = ureq::tls::TlsConfig::builder();
    if let Some(pem) = crate::api::dev_override("RUSTIFY_CA").and_then(|p| std::fs::read(p).ok()) {
        let certs: Vec<_> = ureq::tls::parse_pem(&pem).filter_map(|i| if let Ok(ureq::tls::PemItem::Certificate(c)) = i { Some(c) } else { None }).collect();
        b = b.root_certs(ureq::tls::RootCerts::new_with_certs(&certs));
    }
    b.build()
}

// ---------------------------------------------------------------------------------------------
// Shield

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum HostKind {
    Spotify,
    Artwork,
    Lyrics,
    FreeMusic,
    /// ListenBrainz / Last.fm, only once you connect them.
    Scrobbling,
    /// Lyrics translation, only once you pick a language.
    Translation,
    /// Rustify's own website: is there a new version?
    Updates,
    /// Marketplace: theme colours from GitHub, cut lists, artist texts. Only when used.
    Marketplace,
    AdOrTracker,
    Unknown,
}

impl HostKind {
    pub fn label(self) -> &'static str {
        match self {
            HostKind::Spotify => "Spotify API",
            HostKind::Artwork => "Artwork",
            HostKind::Lyrics => "Lyrics",
            HostKind::Scrobbling => "Scrobbling",
            HostKind::Translation => "Translation",
            HostKind::Updates => "Rustify updates",
            HostKind::Marketplace => "Marketplace",
            HostKind::FreeMusic => "Music services",
            HostKind::AdOrTracker => "Ads & tracking",
            HostKind::Unknown => "Other",
        }
    }
}

/// Advertising, analytics and telemetry domains (matched as suffixes).
/// Rustify never needs any of these; the list guarantees they can't be contacted even if
/// a URL to one of them appears in content.
pub const AD_TRACKER_DOMAINS: &[&str] = &[
    "doubleclick.net",
    "googlesyndication.com",
    "googleadservices.com",
    "google-analytics.com",
    "googletagmanager.com",
    "googletagservices.com",
    "adservice.google.com",
    "app-measurement.com",
    "firebaselogging.googleapis.com",
    "crashlytics.com",
    "scorecardresearch.com",
    "imrworldwide.com",
    "moatads.com",
    "adsrvr.org",
    "adnxs.com",
    "rubiconproject.com",
    "pubmatic.com",
    "criteo.com",
    "taboola.com",
    "outbrain.com",
    "branch.io",
    "app.link",
    "adjust.com",
    "appsflyer.com",
    "amplitude.com",
    "mixpanel.com",
    "segment.io",
    "segment.com",
    "hotjar.com",
    "sentry.io",
    "bugsnag.com",
    "connect.facebook.net",
    "graph.facebook.com",
    "ads-twitter.com",
    "analytics.tiktok.com",
    "adeventtracker.spotify.com",
    "ads-fa.spotify.com",
    "adstudio.spotify.com",
    "audio-ads.spotify.com",
    "analytics.spotify.com",
    "log.spotify.com",
    "pixel.spotify.com",
    "pixels.spotify.com",
    "megaphone.fm",
    "podtrac.com",
    "chartable.com",
    "pdst.fm",
    "claritas.com",
];

pub fn host_of(url: &str) -> String {
    let rest = url.split("://").nth(1).unwrap_or(url);
    let host = rest.split(['/', '?', '#']).next().unwrap_or("");
    let host = host.rsplit('@').next().unwrap_or(host);
    host.split(':').next().unwrap_or("").to_ascii_lowercase()
}

fn matches_suffix(host: &str, domain: &str) -> bool {
    let domain = domain.trim().trim_start_matches("*.").to_ascii_lowercase();
    !domain.is_empty() && (host == domain || host.ends_with(&format!(".{domain}")))
}

pub fn classify(host: &str) -> HostKind {
    if AD_TRACKER_DOMAINS.iter().any(|d| matches_suffix(host, d)) {
        return HostKind::AdOrTracker;
    }
    match host {
        "api.spotify.com" | "accounts.spotify.com" | "open.spotify.com" | "127.0.0.1" | "localhost" => HostKind::Spotify,
        "lrclib.net" => HostKind::Lyrics,
        "api.listenbrainz.org" | "ws.audioscrobbler.com" => HostKind::Scrobbling,
        "api.mymemory.translated.net" | "api-free.deepl.com" | "api.deepl.com" => HostKind::Translation,
        "getrustify.pages.dev" => HostKind::Updates,
        "raw.githubusercontent.com" | "api.github.com" | "sponsor.ajay.app" | "en.wikipedia.org" => HostKind::Marketplace,
        h if h == "audius.co"
            || h.ends_with(".audius.co")
            || h == "api.deezer.com"
            || h.ends_with(".deezer.com")
            || h.ends_with(".dzcdn.net")
            // Public lookup / embed-info endpoints used by playlist import.
            || h == "itunes.apple.com"
            || h == "www.youtube.com"
            // YouTube bridge artwork.
            || h == "i.ytimg.com"
            || h == "soundcloud.com" =>
        {
            HostKind::FreeMusic
        }
        h if h.ends_with(".scdn.co") || h.ends_with(".spotifycdn.com") => HostKind::Artwork,
        _ => HostKind::Unknown,
    }
}

#[derive(Clone, Debug)]
pub struct LogEntry {
    pub at: SystemTime,
    pub host: String,
    pub kind: HostKind,
    pub blocked: bool,
    pub reason: &'static str,
}

#[derive(Default)]
pub struct ShieldStats {
    pub allowed: HashMap<String, (HostKind, u64)>,
    pub blocked: HashMap<String, (HostKind, u64)>,
    pub log: VecDeque<LogEntry>,
    pub total_allowed: u64,
    pub total_blocked: u64,
}

pub struct Shield {
    pub settings: RwLock<ShieldSettings>,
    /// Storage/CDN hosts that a free-music API pointed us to (Audius spreads files across
    /// independently run nodes). Only reachable because a trusted service named them.
    pub trusted: RwLock<std::collections::HashSet<String>>,
    pub lyrics_enabled: RwLock<bool>,
    pub stats: Mutex<ShieldStats>,
}

impl Shield {
    pub fn new(settings: ShieldSettings, lyrics_enabled: bool) -> Arc<Self> {
        Arc::new(Self {
            settings: RwLock::new(settings),
            trusted: RwLock::new(Default::default()),
            lyrics_enabled: RwLock::new(lyrics_enabled),
            stats: Mutex::new(ShieldStats::default()),
        })
    }

    /// Decide whether a request may leave the app. Every request is recorded.
    /// Trust the host of a URL returned by a free-music API (e.g. an Audius artwork node).
    pub fn trust_url(&self, url: &str) {
        let host = host_of(url);
        if !host.is_empty() && classify(&host) == HostKind::Unknown {
            self.trusted.write().insert(host);
        }
    }

    fn kind_of(&self, host: &str) -> HostKind {
        match classify(host) {
            HostKind::Unknown if self.trusted.read().contains(host) => HostKind::FreeMusic,
            k => k,
        }
    }

    pub fn check(&self, url: &str) -> Result<(), String> {
        let host = host_of(url);
        let kind = self.kind_of(&host);
        let verdict = self.verdict(&host, kind);
        let mut stats = self.stats.lock();
        let (blocked, reason) = match verdict {
            Ok(()) => (false, "allowed"),
            Err(r) => (true, r),
        };
        let map = if blocked { &mut stats.blocked } else { &mut stats.allowed };
        map.entry(host.clone()).or_insert((kind, 0)).1 += 1;
        if blocked {
            stats.total_blocked += 1;
        } else {
            stats.total_allowed += 1;
        }
        stats.log.push_front(LogEntry {
            at: SystemTime::now(),
            host: host.clone(),
            kind,
            blocked,
            reason,
        });
        stats.log.truncate(250);
        match verdict {
            Ok(()) => Ok(()),
            Err(r) => Err(format!("Rustify Shield blocked {host} ({r})")),
        }
    }

    fn verdict(&self, host: &str, kind: HostKind) -> Result<(), &'static str> {
        let s = self.settings.read();
        if s.custom_blocklist.iter().any(|d| matches_suffix(host, d)) {
            return Err("on your block list");
        }
        match kind {
            HostKind::Spotify => Ok(()),
            HostKind::AdOrTracker if s.block_ads_trackers => Err("ad / tracker"),
            HostKind::AdOrTracker => Ok(()),
            HostKind::Artwork if !s.load_artwork => Err("artwork loading is off"),
            HostKind::Artwork => Ok(()),
            HostKind::Lyrics if !*self.lyrics_enabled.read() => Err("lyrics are off"),
            HostKind::Lyrics => Ok(()),
            HostKind::FreeMusic | HostKind::Scrobbling | HostKind::Translation | HostKind::Updates | HostKind::Marketplace => Ok(()),
            HostKind::Unknown if s.strict => Err("not needed by Rustify (strict mode)"),
            HostKind::Unknown => Ok(()),
        }
    }

    pub fn reset_stats(&self) {
        *self.stats.lock() = ShieldStats::default();
    }
}

// ---------------------------------------------------------------------------------------------
// Artwork: disk cache + egui BytesLoader backed by a small LIFO worker pool.

pub fn art_path(url: &str) -> std::path::PathBuf {
    use sha2::{Digest, Sha256};
    let hash = Sha256::digest(url.as_bytes());
    let name: String = hash.iter().take(16).map(|b| format!("{b:02x}")).collect();
    cache_dir().join("art").join(name)
}

/// Fetch artwork bytes, from disk if cached. Passes the Shield.
pub fn fetch_art(shield: &Shield, url: &str) -> Result<Vec<u8>, String> {
    // Covers of your own music files (saved from their tags).
    if let Some(p) = url.strip_prefix("file:///") {
        let p = if cfg!(windows) { p.to_string() } else { format!("/{p}") };
        return std::fs::read(p).map_err(|e| e.to_string());
    }
    let path = art_path(url);
    if let Ok(bytes) = std::fs::read(&path)
        && !bytes.is_empty() {
            return Ok(bytes);
        }
    let keep = |bytes: &[u8]| {
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let tmp = path.with_extension("part");
        if std::fs::write(&tmp, bytes).is_ok() {
            let _ = std::fs::rename(&tmp, &path);
        }
    };
    // YouTube: the song's real cover when it can be found, else the thumbnail cut square.
    if url.starts_with("https://i.ytimg.com/") && !url.ends_with(THUMB) {
        let (thumb, song) = url.split_once('#').unwrap_or((url, ""));
        let small = thumb.contains("mqdefault");
        let real = crate::free::real_cover(shield, song, small);
        if let Ok(Some(cover)) = &real
            && let Ok(bytes) = fetch_art(shield, cover)
        {
            keep(&bytes);
            return Ok(bytes);
        }
        let bytes = square_thumb(&fetch_art(shield, &format!("{thumb}{THUMB}"))?);
        // (No answer isn't "no cover": look again next time.)
        if real.is_ok() {
            keep(&bytes);
        }
        return Ok(bytes);
    }
    let url = url.trim_end_matches(THUMB);
    shield.check(url)?;
    let mut resp = agent()
        .get(url)
        .call()
        .map_err(|e| format!("network error: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("HTTP {}", resp.status()));
    }
    let bytes = resp
        .body_mut()
        .with_config()
        .limit(12 * 1024 * 1024)
        .read_to_vec()
        .map_err(|e| e.to_string())?;
    keep(&bytes);
    Ok(bytes)
}

/// Marks a YouTube thumbnail wanted exactly as YouTube serves it.
const THUMB: &str = "#thumb";

/// The square middle of a video thumbnail, without the black bars YouTube adds to 4:3 ones.
/// (On YouTube Music uploads that square is the album cover.)
fn square_thumb(bytes: &[u8]) -> Vec<u8> {
    let Ok(img) = image::load_from_memory(bytes) else { return bytes.to_vec() };
    let (w, h) = (img.width(), img.height());
    let side = if w * 3 == h * 4 { w * 9 / 16 } else { h }.min(w).min(h);
    let cut = img.crop_imm((w - side) / 2, (h - side) / 2, side, side).to_rgb8();
    let mut out = Vec::new();
    match image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 90).encode_image(&cut) {
        Ok(()) => out,
        Err(_) => bytes.to_vec(),
    }
}

/// Agent that never follows redirects by itself, so every hop can pass the Shield.
fn media_agent() -> &'static ureq::Agent {
    static AGENT: OnceLock<ureq::Agent> = OnceLock::new();
    AGENT.get_or_init(|| {
        let _ = agent(); // installs the TLS provider
        ureq::Agent::config_builder()
            .http_status_as_error(false)
            .max_redirects(0)
            .timeout_global(Some(Duration::from_secs(90)))
            .user_agent(APP_UA)
            .build()
            .into()
    })
}

/// Download an audio file, following up to 5 redirects. Each hop is checked by the Shield;
/// hops that a trusted music service redirects to are trusted for that download.
pub fn fetch_media(shield: &Shield, url: &str) -> Result<Vec<u8>, String> {
    let mut url = url.to_string();
    for _ in 0..6 {
        shield.check(&url)?;
        let mut resp = media_agent().get(&url).call().map_err(|e| format!("Couldn't download the song: {e}"))?;
        let status = resp.status().as_u16();
        if (300..400).contains(&status) {
            let next = resp
                .headers()
                .get("location")
                .and_then(|v| v.to_str().ok())
                .ok_or("The music service sent a broken redirect.")?
                .to_string();
            let next = if next.starts_with('/') {
                let base = url.split('/').take(3).collect::<Vec<_>>().join("/");
                format!("{base}{next}")
            } else {
                next
            };
            shield.trust_url(&next);
            url = next;
            continue;
        }
        if !(200..300).contains(&status) {
            return Err(format!("The music service returned HTTP {status} for this song."));
        }
        return resp
            .body_mut()
            .with_config()
            // shortcut: whole file is downloaded before playing (long DJ mixes can be 100+ MB), stream progressively if start-up delay matters.
            .limit(300 * 1024 * 1024)
            .read_to_vec()
            .map_err(|e| format!("Download interrupted: {e}"));
    }
    Err("Too many redirects.".into())
}

pub fn art_cache_size() -> u64 {
    std::fs::read_dir(cache_dir().join("art"))
        .map(|rd| rd.flatten().filter_map(|e| e.metadata().ok()).map(|m| m.len()).sum())
        .unwrap_or(0)
}

pub fn clear_art_cache() {
    let _ = std::fs::remove_dir_all(cache_dir().join("art"));
}

type Entry = Poll<Result<Arc<[u8]>, String>>;

struct Queue {
    jobs: Mutex<VecDeque<(String, egui::Context)>>,
    cv: Condvar,
}

pub struct ArtLoader {
    cache: Arc<Mutex<HashMap<String, Entry>>>,
    queue: Arc<Queue>,
}

impl ArtLoader {
    pub const ID: &'static str = "rustify::ArtLoader";

    pub fn new(shield: Arc<Shield>) -> Self {
        let cache: Arc<Mutex<HashMap<String, Entry>>> = Default::default();
        let queue = Arc::new(Queue {
            jobs: Mutex::new(VecDeque::new()),
            cv: Condvar::new(),
        });
        for i in 0..6 {
            let (cache, queue, shield) = (cache.clone(), queue.clone(), shield.clone());
            std::thread::Builder::new()
                .name(format!("art-{i}"))
                .spawn(move || loop {
                    let (uri, ctx) = {
                        let mut jobs = queue.jobs.lock();
                        while jobs.is_empty() {
                            queue.cv.wait(&mut jobs);
                        }
                        // Newest first: what's on screen right now loads before what scrolled away.
                        jobs.pop_back().unwrap()
                    };
                    let result = crate::data::guarded(|| fetch_art(&shield, &uri)).unwrap_or_else(|| Err("unreadable picture".into())).map(Arc::from);
                    if let Some(e) = cache.lock().get_mut(&uri) {
                        *e = Poll::Ready(result);
                    }
                    ctx.request_repaint();
                })
                .ok();
        }
        Self { cache, queue }
    }
}

impl BytesLoader for ArtLoader {
    fn id(&self) -> &str {
        Self::ID
    }

    fn load(&self, ctx: &egui::Context, uri: &str) -> BytesLoadResult {
        if !(uri.starts_with("https://") || uri.starts_with("http://") || uri.starts_with("file:///")) {
            return Err(LoadError::NotSupported);
        }
        let mut cache = self.cache.lock();
        match cache.get(uri) {
            Some(Poll::Ready(Ok(bytes))) => Ok(BytesPoll::Ready {
                size: None,
                bytes: Bytes::Shared(bytes.clone()),
                mime: None,
            }),
            Some(Poll::Ready(Err(e))) => Err(LoadError::Loading(e.clone())),
            Some(Poll::Pending) => Ok(BytesPoll::Pending { size: None }),
            None => {
                cache.insert(uri.to_owned(), Poll::Pending);
                drop(cache);
                self.queue.jobs.lock().push_back((uri.to_owned(), ctx.clone()));
                self.queue.cv.notify_one();
                Ok(BytesPoll::Pending { size: None })
            }
        }
    }

    fn forget(&self, uri: &str) {
        self.cache.lock().remove(uri);
    }

    fn forget_all(&self) {
        self.cache.lock().clear();
    }

    fn byte_size(&self) -> usize {
        self.cache
            .lock()
            .values()
            .map(|e| match e {
                Poll::Ready(Ok(b)) => b.len(),
                _ => 0,
            })
            .sum()
    }

    fn has_pending(&self) -> bool {
        self.cache.lock().values().any(|e| e.is_pending())
    }
}

/// Average "vibrant" colour of an image, for album-tinted backgrounds.
/// The lyrics background: the cover shrunk to 48×48, colour-boosted and heavily blurred.
/// Drawn stretched over the whole view (with smooth filtering), it is a soft wash of the
/// cover's own colours, like Spicy Lyrics' background, for a few kilobytes of memory.
pub fn blurred_cover(bytes: &[u8]) -> Option<(usize, Vec<u8>)> {
    const N: usize = 48;
    let img = image::load_from_memory(bytes).ok()?.resize_exact(N as u32, N as u32, image::imageops::FilterType::Triangle).to_rgb8();
    let mut px: Vec<[f32; 3]> = img
        .pixels()
        .map(|p| {
            let [r, g, b] = p.0.map(|c| c as f32);
            let l = 0.299 * r + 0.587 * g + 0.114 * b;
            // Saturate ×1.7 around the pixel's own brightness.
            [r, g, b].map(|c| (l + (c - l) * 1.7).clamp(0.0, 255.0))
        })
        .collect();
    blur_box(&mut px, N, 4, 3);
    Some((N, px.iter().flat_map(|p| p.map(|c| c.round() as u8)).collect()))
}

/// Box blur, `passes` times (three passes ≈ a gaussian), clamped at the edges.
fn blur_box(px: &mut [[f32; 3]], n: usize, radius: usize, passes: usize) {
    let mut tmp = px.to_vec();
    let w = (2 * radius + 1) as f32;
    for _ in 0..passes {
        for horizontal in [true, false] {
            for a in 0..n {
                for b in 0..n {
                    let mut acc = [0.0f32; 3];
                    for k in 0..=2 * radius {
                        let c = (b + k).saturating_sub(radius).min(n - 1);
                        let i = if horizontal { a * n + c } else { c * n + a };
                        for (s, v) in acc.iter_mut().zip(px[i]) {
                            *s += v;
                        }
                    }
                    let o = if horizontal { a * n + b } else { b * n + a };
                    tmp[o] = acc.map(|s| s / w);
                }
            }
            px.copy_from_slice(&tmp);
        }
    }
}

pub fn dominant_color(bytes: &[u8]) -> Option<[u8; 3]> {
    let img = image::load_from_memory(bytes).ok()?.thumbnail(32, 32).to_rgb8();
    let (mut r, mut g, mut b, mut w) = (0.0f32, 0.0f32, 0.0f32, 0.0f32);
    for px in img.pixels() {
        let [pr, pg, pb] = px.0.map(|c| c as f32 / 255.0);
        let mx = pr.max(pg).max(pb);
        let mn = pr.min(pg).min(pb);
        let sat = if mx > 0.0 { (mx - mn) / mx } else { 0.0 };
        // Favour saturated, mid-bright pixels.
        let weight = 0.05 + sat * sat * (1.0 - (mx - 0.6).abs());
        r += pr * weight;
        g += pg * weight;
        b += pb * weight;
        w += weight;
    }
    if w <= 0.0 {
        return None;
    }
    let (mut r, mut g, mut b) = (r / w, g / w, b / w);
    // Normalise brightness so the tint reads on a dark UI.
    let mx = r.max(g).max(b).max(0.001);
    let target = 0.62;
    r = (r / mx * target).min(1.0);
    g = (g / mx * target).min(1.0);
    b = (b / mx * target).min(1.0);
    Some([(r * 255.0) as u8, (g * 255.0) as u8, (b * 255.0) as u8])
}

/// The main colours of an artwork (k-means on a thumbnail), largest cluster first, each
/// adjusted to read well behind white text. Used for the full-screen backdrop.
pub fn palette(bytes: &[u8], k: usize) -> Vec<[u8; 3]> {
    let Ok(img) = image::load_from_memory(bytes) else { return Vec::new() };
    let px: Vec<[f32; 3]> = img.thumbnail(28, 28).to_rgb8().pixels().map(|p| p.0.map(|c| c as f32 / 255.0)).collect();
    if px.is_empty() {
        return Vec::new();
    }
    // Seed centres spread across brightness so dark and light regions both get a cluster.
    let mut sorted = px.clone();
    sorted.sort_by(|a, b| (a[0] + a[1] + a[2]).total_cmp(&(b[0] + b[1] + b[2])));
    let mut centers: Vec<[f32; 3]> = (0..k).map(|i| sorted[(i * 2 + 1) * sorted.len() / (2 * k)]).collect();
    let mut counts = vec![0usize; k];
    for _ in 0..10 {
        let mut sums = vec![[0.0f32; 3]; k];
        counts = vec![0; k];
        for p in &px {
            let j = (0..k)
                .min_by(|&a, &b| dist2(p, &centers[a]).total_cmp(&dist2(p, &centers[b])))
                .unwrap_or(0);
            counts[j] += 1;
            for c in 0..3 {
                sums[j][c] += p[c];
            }
        }
        for j in 0..k {
            if counts[j] > 0 {
                centers[j] = sums[j].map(|s| s / counts[j] as f32);
            }
        }
    }
    let mut order: Vec<usize> = (0..k).filter(|&j| counts[j] > 0).collect();
    order.sort_by_key(|&j| std::cmp::Reverse(counts[j]));
    order
        .into_iter()
        .map(|j| {
            let [r, g, b] = centers[j];
            let hsv = eframe::egui::ecolor::Hsva::from_rgb([r, g, b]);
            // Keep hue, lift saturation a little, and pin brightness to a mid-dark band.
            let s = (hsv.s * 1.15).min(0.85);
            let v = hsv.v.clamp(0.30, 0.62);
            let [r, g, b] = eframe::egui::ecolor::Hsva::new(hsv.h, s, v, 1.0).to_rgb();
            [(r * 255.0) as u8, (g * 255.0) as u8, (b * 255.0) as u8]
        })
        .collect()
}

fn dist2(a: &[f32; 3], b: &[f32; 3]) -> f32 {
    (a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)
}

#[cfg(test)]
mod tests {
    #[test]
    fn thumbnails_become_square() {
        // 480x360 with black bars above and below, as YouTube makes them.
        let img = image::RgbImage::from_fn(480, 360, |_, y| if (45..315).contains(&y) { image::Rgb([200, 60, 60]) } else { image::Rgb([0, 0, 0]) });
        let mut jpg = Vec::new();
        image::codecs::jpeg::JpegEncoder::new(&mut jpg).encode_image(&img).unwrap();
        let out = image::load_from_memory(&super::square_thumb(&jpg)).unwrap().to_rgb8();
        assert_eq!(out.dimensions(), (270, 270));
        assert!(out.get_pixel(3, 3).0[0] > 150 && out.get_pixel(266, 266).0[0] > 150, "bars left in");
        assert_eq!(super::square_thumb(b"not a picture"), b"not a picture");
    }

    use super::*;

    #[test]
    fn blurred_cover_is_small_and_smooth() {
        // A sharp black/white split becomes a soft ramp.
        let mut img = image::RgbImage::new(96, 96);
        for (x, _, p) in img.enumerate_pixels_mut() {
            *p = image::Rgb(if x < 48 { [0, 0, 0] } else { [255, 255, 255] });
        }
        let mut png = Vec::new();
        image::DynamicImage::ImageRgb8(img).write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
        let (n, rgb) = blurred_cover(&png).unwrap();
        assert_eq!((n, rgb.len()), (48, 48 * 48 * 3));
        let row: Vec<u8> = (0..48).map(|x| rgb[(24 * 48 + x) * 3]).collect();
        assert!(row[0] < 30 && row[47] > 225, "ends keep their colour: {row:?}");
        assert!(row[24] > 60 && row[24] < 195, "the edge is soft: {row:?}");
    }

    #[test]
    fn host_parsing() {
        assert_eq!(host_of("https://i.scdn.co/image/abc"), "i.scdn.co");
        assert_eq!(host_of("http://127.0.0.1:8898/callback?x=1"), "127.0.0.1");
        assert_eq!(host_of("https://user@API.Spotify.com/v1/me"), "api.spotify.com");
    }

    #[test]
    fn shield_rules() {
        let shield = Shield::new(ShieldSettings::default(), true);
        assert!(shield.check("https://api.spotify.com/v1/me").is_ok());
        assert!(shield.check("https://i.scdn.co/image/x").is_ok());
        assert!(shield.check("https://mosaic.scdn.co/640/x").is_ok());
        assert!(shield.check("https://lrclib.net/api/get").is_ok());
        assert!(shield.check("https://pubads.g.doubleclick.net/x").is_err());
        assert!(shield.check("https://adeventtracker.spotify.com/x").is_err());
        assert!(shield.check("https://example.com/").is_err(), "strict mode blocks unknown hosts");
        // `notdoubleclick.net` must not match the `doubleclick.net` suffix rule.
        assert_eq!(classify("notdoubleclick.net"), HostKind::Unknown);

        *shield.lyrics_enabled.write() = false;
        assert!(shield.check("https://lrclib.net/api/get").is_err());
        shield.settings.write().custom_blocklist.push("i.scdn.co".into());
        assert!(shield.check("https://i.scdn.co/image/x").is_err());
        assert!(shield.check("https://mosaic.scdn.co/640/x").is_ok());

        let stats = shield.stats.lock();
        assert_eq!(stats.total_blocked, 5);
        assert_eq!(stats.total_allowed, 5);
    }

    #[test]
    fn palette_finds_both_halves() {
        let mut img = image::RgbImage::new(16, 16);
        for (x, _, p) in img.enumerate_pixels_mut() {
            *p = if x < 8 { image::Rgb([220, 30, 30]) } else { image::Rgb([30, 60, 220]) };
        }
        let mut buf = std::io::Cursor::new(Vec::new());
        img.write_to(&mut buf, image::ImageFormat::Png).unwrap();
        let pal = palette(buf.get_ref(), 4);
        assert!(pal.iter().any(|[r, _, b]| r > b), "has a red: {pal:?}");
        assert!(pal.iter().any(|[r, _, b]| b > r), "has a blue: {pal:?}");
        assert!(palette(b"not an image", 4).is_empty());
    }

    #[test]
    fn dominant_color_of_solid_image() {
        let mut buf = std::io::Cursor::new(Vec::new());
        image::RgbImage::from_pixel(8, 8, image::Rgb([200, 40, 20]))
            .write_to(&mut buf, image::ImageFormat::Png)
            .unwrap();
        let [r, g, b] = dominant_color(buf.get_ref()).unwrap();
        assert!(r > g && r > b, "red stays dominant: {r} {g} {b}");
    }
}
