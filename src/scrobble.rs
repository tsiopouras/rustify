//! Scrobbling to ListenBrainz and Last.fm: "now playing" when a song starts, and a scrobble
//! once it has played long enough (half the song or 4 minutes, and at least 30 seconds — the
//! rule both services use). Sends run on a worker thread; failures are retried later.

use crate::net::{agent, Shield};
use md5::{Digest, Md5};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use std::time::Duration;

fn listenbrainz_base() -> String {
    crate::api::dev_override("RUSTIFY_LISTENBRAINZ_BASE").unwrap_or_else(|| "https://api.listenbrainz.org/1".into())
}
const LASTFM: &str = "https://ws.audioscrobbler.com/2.0/";

#[derive(Clone, Debug, PartialEq)]
pub struct Song {
    pub artist: String,
    pub title: String,
    pub album: String,
    pub duration_ms: u64,
}

/// Whether a listen of `listened_ms` counts as a scrobble.
pub fn counts(listened_ms: u64, duration_ms: u64) -> bool {
    listened_ms >= 30_000 && (listened_ms >= 240_000 || (duration_ms > 0 && listened_ms * 2 >= duration_ms))
}

#[derive(Clone, Default)]
pub struct Accounts {
    pub listenbrainz_token: String,
    pub lastfm_key: String,
    pub lastfm_secret: String,
    pub lastfm_session: String,
}

impl Accounts {
    pub fn any(&self) -> bool {
        !self.listenbrainz_token.is_empty() || !self.lastfm_session.is_empty()
    }
}

enum Job {
    NowPlaying(Song),
    Scrobble(Song, i64),
}

/// The sender side used by the app; a worker thread does the network work.
pub struct Scrobbler {
    tx: Sender<(Job, Accounts)>,
    pub errors: Receiver<String>,
}

impl Scrobbler {
    pub fn start(shield: Arc<Shield>) -> Self {
        let (tx, rx) = channel::<(Job, Accounts)>();
        let (etx, errors) = channel();
        std::thread::Builder::new()
            .name("scrobbler".into())
            .spawn(move || {
                // Scrobbles that failed (offline, service down) wait here for the next try.
                let mut retry: Vec<(Song, i64, Accounts)> = Vec::new();
                loop {
                    let job = rx.recv_timeout(Duration::from_secs(120));
                    if let Ok((job, acc)) = &job {
                        match job {
                            Job::NowPlaying(s) => {
                                let _ = send(&shield, acc, s, None);
                            }
                            Job::Scrobble(s, ts) => {
                                if let Err(e) = send(&shield, acc, s, Some(*ts)) {
                                    if retry.is_empty() {
                                        let _ = etx.send(format!("Couldn't scrobble yet ({e}); Rustify will retry."));
                                    }
                                    retry.push((s.clone(), *ts, acc.clone()));
                                }
                            }
                        }
                    }
                    if matches!(job, Err(std::sync::mpsc::RecvTimeoutError::Disconnected)) {
                        break;
                    }
                    if !retry.is_empty() && job.is_err() {
                        retry.retain(|(s, ts, acc)| send(&shield, acc, s, Some(*ts)).is_err());
                        retry.truncate(500);
                    }
                }
            })
            .ok();
        Self { tx, errors }
    }

    pub fn now_playing(&self, acc: &Accounts, song: Song) {
        if acc.any() {
            let _ = self.tx.send((Job::NowPlaying(song), acc.clone()));
        }
    }

    pub fn scrobble(&self, acc: &Accounts, song: Song, started: i64) {
        if acc.any() {
            let _ = self.tx.send((Job::Scrobble(song, started), acc.clone()));
        }
    }
}

/// Send to every connected service. `ts` = Some for a scrobble, None for "now playing".
fn send(shield: &Shield, acc: &Accounts, s: &Song, ts: Option<i64>) -> Result<(), String> {
    let mut first_err = None;
    if !acc.listenbrainz_token.is_empty() {
        if let Err(e) = listenbrainz(shield, &acc.listenbrainz_token, s, ts) {
            first_err.get_or_insert(e);
        }
    }
    if !acc.lastfm_session.is_empty() {
        let mut p = BTreeMap::new();
        p.insert("artist", s.artist.clone());
        p.insert("track", s.title.clone());
        if !s.album.is_empty() {
            p.insert("album", s.album.clone());
        }
        if s.duration_ms > 0 {
            p.insert("duration", (s.duration_ms / 1000).to_string());
        }
        p.insert("sk", acc.lastfm_session.clone());
        match ts {
            Some(t) => {
                p.insert("method", "track.scrobble".into());
                p.insert("timestamp", t.to_string());
            }
            None => {
                p.insert("method", "track.updateNowPlaying".into());
            }
        }
        if let Err(e) = lastfm(shield, &acc.lastfm_key, &acc.lastfm_secret, p) {
            first_err.get_or_insert(e);
        }
    }
    first_err.map_or(Ok(()), Err)
}

fn listenbrainz(shield: &Shield, token: &str, s: &Song, ts: Option<i64>) -> Result<(), String> {
    let mut meta = json!({
        "artist_name": s.artist,
        "track_name": s.title,
        "additional_info": { "media_player": "Rustify", "submission_client": "Rustify", "submission_client_version": env!("CARGO_PKG_VERSION"), "duration_ms": s.duration_ms },
    });
    if !s.album.is_empty() {
        meta["release_name"] = json!(s.album);
    }
    let mut listen = json!({ "track_metadata": meta });
    if let Some(t) = ts {
        listen["listened_at"] = json!(t);
    }
    let body = json!({ "listen_type": if ts.is_some() { "single" } else { "playing_now" }, "payload": [listen] });
    let url = format!("{}/submit-listens", listenbrainz_base());
    shield.check(&url)?;
    let resp = agent().post(&url).header("Authorization", &format!("Token {token}")).send_json(&body).map_err(|e| e.to_string())?;
    if resp.status().is_success() { Ok(()) } else { Err(format!("ListenBrainz said HTTP {}", resp.status())) }
}

/// Checks a ListenBrainz token; returns the user name.
pub fn listenbrainz_user(shield: &Shield, token: &str) -> Result<String, String> {
    let url = format!("{}/validate-token", listenbrainz_base());
    shield.check(&url)?;
    let mut resp = agent().get(&url).header("Authorization", &format!("Token {}", token.trim())).call().map_err(|e| format!("Couldn't reach ListenBrainz: {e}"))?;
    let v: Value = resp.body_mut().read_json().map_err(|e| e.to_string())?;
    match (v["valid"].as_bool(), v["user_name"].as_str()) {
        (Some(true), Some(u)) => Ok(u.to_string()),
        _ => Err("ListenBrainz didn't accept that token.".into()),
    }
}

/// Last.fm's request signature: md5 of the sorted parameters plus the shared secret.
pub fn lastfm_signature(params: &BTreeMap<&str, String>, secret: &str) -> String {
    let mut h = Md5::new();
    for (k, v) in params {
        if *k != "format" {
            h.update(k.as_bytes());
            h.update(v.as_bytes());
        }
    }
    h.update(secret.as_bytes());
    h.finalize().iter().map(|b| format!("{b:02x}")).collect()
}

fn lastfm(shield: &Shield, key: &str, secret: &str, mut p: BTreeMap<&str, String>) -> Result<Value, String> {
    p.insert("api_key", key.to_string());
    let sig = lastfm_signature(&p, secret);
    p.insert("api_sig", sig);
    p.insert("format", "json".into());
    shield.check(LASTFM)?;
    let form: Vec<(&str, &str)> = p.iter().map(|(k, v)| (*k, v.as_str())).collect();
    let mut resp = agent().post(LASTFM).send_form(form).map_err(|e| format!("Couldn't reach Last.fm: {e}"))?;
    let v: Value = resp.body_mut().read_json().map_err(|e| e.to_string())?;
    if let Some(msg) = v["message"].as_str().filter(|_| v["error"].is_number()) {
        return Err(format!("Last.fm: {msg}"));
    }
    Ok(v)
}

/// Step 1 of connecting Last.fm: a request token, and the page where the user approves it.
pub fn lastfm_begin(shield: &Shield, key: &str, secret: &str) -> Result<(String, String), String> {
    let mut p = BTreeMap::new();
    p.insert("method", "auth.getToken".to_string());
    let v = lastfm(shield, key, secret, p)?;
    let token = v["token"].as_str().ok_or("Last.fm didn't return a token.")?.to_string();
    let url = format!("https://www.last.fm/api/auth/?api_key={}&token={}", urlencoding::encode(key), urlencoding::encode(&token));
    Ok((token, url))
}

/// Step 2, after approving in the browser: the session key and the user name.
pub fn lastfm_finish(shield: &Shield, key: &str, secret: &str, token: &str) -> Result<(String, String), String> {
    let mut p = BTreeMap::new();
    p.insert("method", "auth.getSession".to_string());
    p.insert("token", token.to_string());
    let v = lastfm(shield, key, secret, p)?;
    let sk = v["session"]["key"].as_str().ok_or("Approve Rustify on the Last.fm page first, then try again.")?;
    Ok((sk.to_string(), v["session"]["name"].as_str().unwrap_or("").to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scrobble_rule() {
        assert!(!counts(20_000, 30_000)); // under 30 s never counts
        assert!(counts(100_000, 200_000)); // half the song
        assert!(!counts(90_000, 200_000));
        assert!(counts(240_000, 900_000)); // 4 minutes of a long song
    }

    #[test]
    fn lastfm_signature_matches_spec() {
        // Last.fm: concatenate sorted name+value pairs, append the secret, md5.
        let mut p = BTreeMap::new();
        p.insert("api_key", "k".to_string());
        p.insert("method", "auth.getToken".to_string());
        p.insert("format", "json".to_string());
        let expect: String = Md5::digest(b"api_keykmethodauth.getTokens3cret").iter().map(|b| format!("{b:02x}")).collect();
        assert_eq!(lastfm_signature(&p, "s3cret"), expect);
    }
}
