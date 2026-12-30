//! Spotify sign-in: Authorization Code with PKCE over a loopback redirect.
//! No client secret is ever needed or stored. The refresh token is kept in
//! a file encrypted for this Windows user (or a user-only file on other platforms).

use crate::net::{agent, Shield};
use base64::Engine;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

pub const REDIRECT_PORT: u16 = 8898;
pub const REDIRECT_URI: &str = "http://127.0.0.1:8898/callback";

pub const SCOPES: &[&str] = &[
    "user-read-private",
    "user-library-read",
    "user-library-modify",
    "playlist-read-private",
    "playlist-read-collaborative",
    "playlist-modify-private",
    "playlist-modify-public",
    "user-follow-read",
    "user-follow-modify",
    "user-read-playback-state",
    "user-modify-playback-state",
    "user-read-currently-playing",
    "user-read-recently-played",
    "user-read-playback-position",
    "user-top-read",
    // In-app playback (Spotify's Web Playback SDK).
    "streaming",
    "user-read-email",
];

pub fn accounts_base() -> String {
    crate::api::dev_override("RUSTIFY_ACCOUNTS_BASE").unwrap_or_else(|| "https://accounts.spotify.com".into())
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Token {
    pub access_token: String,
    pub refresh_token: String,
    /// Unix seconds.
    pub expires_at: u64,
    /// Permissions Spotify granted, space separated (empty for sessions saved by older versions).
    #[serde(default)]
    pub scope: String,
    /// The Spotify app it belongs to (empty for sessions saved by older versions).
    #[serde(default)]
    pub client_id: String,
}

impl Token {
    pub fn expires_soon(&self) -> bool {
        now_secs() + 60 >= self.expires_at
    }
}

pub fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

#[derive(Deserialize)]
struct TokenResponse {
    access_token: String,
    #[serde(default)]
    refresh_token: Option<String>,
    expires_in: u64,
    #[serde(default)]
    scope: Option<String>,
}

#[derive(Deserialize)]
struct OAuthError {
    error: String,
    #[serde(default)]
    error_description: Option<String>,
}

pub fn valid_client_id(id: &str) -> bool {
    id.len() == 32 && id.chars().all(|c| c.is_ascii_hexdigit())
}

fn random_string(len: usize) -> String {
    const CHARSET: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-._~";
    let mut bytes = vec![0u8; len];
    getrandom::fill(&mut bytes).expect("OS random number generator unavailable");
    bytes
        .iter()
        .map(|b| CHARSET[*b as usize % CHARSET.len()] as char)
        .collect()
}

pub fn pkce_challenge(verifier: &str) -> String {
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()))
}

fn query_param(query: &str, key: &str) -> Option<String> {
    query.split('&').find_map(|kv| {
        let (k, v) = kv.split_once('=')?;
        (k == key).then(|| urlencoding::decode(v).map(|s| s.into_owned()).unwrap_or_default())
    })
}

const PAGE_OK: &str = r#"<!doctype html><html><head><meta charset="utf-8"><title>Rustify</title>
<style>body{margin:0;height:100vh;display:grid;place-items:center;background:#0f0c0b;color:#f5f1ef;font-family:Segoe UI,Inter,system-ui,sans-serif}
.c{text-align:center}.l{width:84px;height:84px;border-radius:50%;margin:0 auto 24px;background:linear-gradient(135deg,#ff9a1f,#e5243b)}
h1{font-size:28px;margin:0 0 8px}p{color:#b3aaa6;margin:0}</style></head>
<body><div class="c"><div class="l"></div><h1>You're connected</h1><p>Return to Rustify &mdash; you can close this tab.</p></div></body></html>"#;

const PAGE_ERR: &str = r#"<!doctype html><html><head><meta charset="utf-8"><title>Rustify</title>
<style>body{margin:0;height:100vh;display:grid;place-items:center;background:#0f0c0b;color:#f5f1ef;font-family:Segoe UI,Inter,system-ui,sans-serif}
p{color:#b3aaa6}</style></head><body><div><h1>Sign-in didn't complete</h1><p>Return to Rustify for details.</p></div></body></html>"#;

/// One sign-in attempt: the authorize URL plus the secrets needed to finish it.
pub struct AuthRequest {
    pub url: String,
    verifier: String,
    state: String,
}

pub fn prepare(client_id: &str) -> AuthRequest {
    let verifier = random_string(96);
    let state = random_string(24);
    let url = format!(
        "{}/authorize?response_type=code&client_id={}&scope={}&redirect_uri={}&code_challenge_method=S256&code_challenge={}&state={}",
        accounts_base(),
        urlencoding::encode(client_id),
        urlencoding::encode(&SCOPES.join(" ")),
        urlencoding::encode(REDIRECT_URI),
        pkce_challenge(&verifier),
        state
    );
    AuthRequest { url, verifier, state }
}

/// Runs the browser sign-in. Blocks until done, cancelled or timed out (5 min).
/// If no browser opens, it keeps waiting: the UI offers the link to copy instead.
pub fn sign_in(req: AuthRequest, client_id: &str, shield: &Shield, cancel: Arc<AtomicBool>, browser_failed: Arc<AtomicBool>) -> Result<Token, String> {
    let AuthRequest { url, verifier, state } = req;
    let listener = TcpListener::bind(("127.0.0.1", REDIRECT_PORT)).map_err(|e| {
        format!("Couldn't listen on port {REDIRECT_PORT} for the Spotify redirect ({e}). Is another Rustify window signing in?")
    })?;
    listener.set_nonblocking(true).map_err(|e| e.to_string())?;
    if crate::platform::open_url(&url).is_err() {
        browser_failed.store(true, Ordering::Relaxed);
    }

    let deadline = Instant::now() + Duration::from_secs(300);
    let code = loop {
        if cancel.load(Ordering::Relaxed) {
            return Err("Sign-in cancelled.".into());
        }
        if Instant::now() > deadline {
            return Err("Timed out waiting for Spotify. Try again.".into());
        }
        let (mut stream, _) = match listener.accept() {
            Ok(s) => s,
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                std::thread::sleep(Duration::from_millis(100));
                continue;
            }
            Err(e) => return Err(e.to_string()),
        };
        let _ = stream.set_nonblocking(false);
        let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
        let mut line = String::new();
        if BufReader::new(&stream).read_line(&mut line).is_err() {
            continue;
        }
        let path = line.split_whitespace().nth(1).unwrap_or("");
        let Some(query) = path.strip_prefix("/callback?") else {
            let _ = stream.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
            continue;
        };
        let respond = |stream: &mut std::net::TcpStream, ok: bool| {
            let body = if ok { PAGE_OK } else { PAGE_ERR };
            let _ = write!(
                stream,
                "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                body.len(),
                body
            );
        };
        if query_param(query, "state").as_deref() != Some(state.as_str()) {
            respond(&mut stream, false);
            return Err("Security check failed (state mismatch). Please try again.".into());
        }
        if let Some(err) = query_param(query, "error") {
            respond(&mut stream, false);
            return Err(if err == "access_denied" {
                "You declined access in the browser.".into()
            } else {
                format!("Spotify returned an error: {err}")
            });
        }
        match query_param(query, "code") {
            Some(code) => {
                respond(&mut stream, true);
                break code;
            }
            None => {
                respond(&mut stream, false);
                return Err("Spotify didn't return an authorization code.".into());
            }
        }
    };

    token_request(
        shield,
        &[
            ("grant_type", "authorization_code"),
            ("code", &code),
            ("redirect_uri", REDIRECT_URI),
            ("client_id", client_id),
            ("code_verifier", &verifier),
        ],
        None,
    )
}

pub fn refresh(client_id: &str, shield: &Shield, refresh_token: &str) -> Result<Token, String> {
    token_request(
        shield,
        &[
            ("grant_type", "refresh_token"),
            ("refresh_token", refresh_token),
            ("client_id", client_id),
        ],
        Some(refresh_token),
    )
}

/// Error prefix the app uses to tell "must sign in again" apart from transient failures.
pub const REVOKED: &str = "Your Spotify session has expired or was revoked.";

fn token_request(shield: &Shield, form: &[(&str, &str)], old_refresh: Option<&str>) -> Result<Token, String> {
    let url = format!("{}/api/token", accounts_base());
    shield.check(&url)?;
    let mut resp = agent()
        .post(&url)
        .send_form(form.iter().copied())
        .map_err(|e| format!("Couldn't reach Spotify: {e}"))?;
    let status = resp.status();
    let text = resp.body_mut().read_to_string().unwrap_or_default();
    if !status.is_success() {
        if let Ok(err) = serde_json::from_str::<OAuthError>(&text) {
            if err.error == "invalid_grant" {
                return Err(REVOKED.into());
            }
            if err.error == "invalid_client" {
                return Err("Spotify rejected the Client ID. Check it in Settings → Account.".into());
            }
            return Err(format!(
                "Spotify sign-in failed: {}",
                err.error_description.unwrap_or(err.error)
            ));
        }
        return Err(format!("Spotify sign-in failed (HTTP {status})."));
    }
    let t: TokenResponse = serde_json::from_str(&text).map_err(|e| format!("Unexpected token response: {e}"))?;
    let token = Token {
        access_token: t.access_token,
        refresh_token: t
            .refresh_token
            .or_else(|| old_refresh.map(str::to_owned))
            .ok_or("Spotify didn't return a refresh token.")?,
        expires_at: now_secs() + t.expires_in,
        scope: t.scope.unwrap_or_default(),
        client_id: form.iter().find(|(k, _)| *k == "client_id").map(|(_, v)| v.to_string()).unwrap_or_default(),
    };
    store_token(&token);
    Ok(token)
}

// ---------------------------------------------------------------------------------------------
// Secure token storage

//
// Two copies, each replaced in a single step so a crash can't leave half of one. On Windows it's encrypted
// for this Windows user (DPAPI); elsewhere only this user can read it. Older versions used the
// Windows Credential Manager, which refuses anything over 2,560 bytes: a sign-in that outgrew it
// was silently not saved, and the next start had only an outdated one.

fn token_path() -> std::path::PathBuf {
    crate::config::config_dir().join(if cfg!(windows) { "session.bin" } else { "session.json" })
}

pub fn store_token(token: &Token) {
    if let Err(e) = write_token(token) {
        crate::report::log(format!("Couldn't save the Spotify sign-in: {e}"));
        return;
    }
    #[cfg(windows)]
    forget_old_entry();
}

/// Twice, one after the other: a computer crash (or bad memory) can spoil at most one of them.
fn write_token(token: &Token) -> std::io::Result<()> {
    let bytes = protect(serde_json::to_vec(token)?)?;
    let first = crate::config::write_safely(&token_path(), &bytes);
    let second = crate::config::write_safely(&token_path().with_extension("bak"), &bytes);
    first.or(second)
}

/// Both saved copies (`None` where one is missing or damaged).
fn copies() -> [Option<Token>; 2] {
    [token_path(), token_path().with_extension("bak")].map(|p| serde_json::from_slice(&unprotect(std::fs::read(p).ok()?).ok()?).ok())
}

/// The saved sign-in at start-up. A damaged or missing copy is made again right away, so the next
/// computer crash finds two good ones again.
pub fn restore_token() -> Option<Token> {
    let token = load_token()?;
    if copies().iter().any(|c| c.as_ref().is_none_or(|c| c.refresh_token != token.refresh_token)) {
        store_token(&token);
    }
    Some(token)
}

fn load_token() -> Option<Token> {
    let saved = copies().into_iter().flatten().max_by_key(|t| t.expires_at);
    #[cfg(windows)]
    let saved = saved.or_else(|| serde_json::from_str(&old_entry()?.get_password().ok()?).ok());
    saved
}

pub fn clear_token() {
    let _ = std::fs::remove_file(token_path());
    let _ = std::fs::remove_file(token_path().with_extension("bak"));
    #[cfg(windows)]
    forget_old_entry();
}

/// The saved sign-in, if another copy of Rustify renewed it since `mine` was read.
pub fn newer_token(mine: &Token) -> Option<Token> {
    load_token().filter(|t| t.refresh_token != mine.refresh_token && (t.client_id == mine.client_id || mine.client_id.is_empty()))
}

#[cfg(windows)]
fn old_entry() -> Option<keyring::Entry> {
    keyring::Entry::new("Rustify", "spotify-session").ok()
}

#[cfg(windows)]
fn forget_old_entry() {
    if let Some(e) = old_entry() {
        let _ = e.delete_credential();
    }
}

#[cfg(not(windows))]
fn protect(bytes: Vec<u8>) -> std::io::Result<Vec<u8>> {
    Ok(bytes)
}

#[cfg(not(windows))]
fn unprotect(bytes: Vec<u8>) -> std::io::Result<Vec<u8>> {
    Ok(bytes)
}

#[cfg(windows)]
fn protect(bytes: Vec<u8>) -> std::io::Result<Vec<u8>> {
    dpapi(bytes, true)
}

#[cfg(windows)]
fn unprotect(bytes: Vec<u8>) -> std::io::Result<Vec<u8>> {
    dpapi(bytes, false)
}

#[cfg(windows)]
fn dpapi(mut bytes: Vec<u8>, lock: bool) -> std::io::Result<Vec<u8>> {
    use windows::Win32::Foundation::{LocalFree, HLOCAL};
    use windows::Win32::Security::Cryptography::{CryptProtectData, CryptUnprotectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB};
    let input = CRYPT_INTEGER_BLOB { cbData: bytes.len() as u32, pbData: bytes.as_mut_ptr() };
    let mut out = CRYPT_INTEGER_BLOB::default();
    // SAFETY: `input` points into `bytes`, which outlives the call; Windows allocates `out`, which
    // is copied and then freed the way its documentation asks.
    unsafe {
        if lock {
            CryptProtectData(&input, windows::core::PCWSTR::null(), None, None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut out)
        } else {
            CryptUnprotectData(&input, None, None, None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut out)
        }
        .map_err(std::io::Error::other)?;
        let data = std::slice::from_raw_parts(out.pbData, out.cbData as usize).to_vec();
        LocalFree(Some(HLOCAL(out.pbData.cast())));
        Ok(data)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pkce_matches_rfc7636_example() {
        assert_eq!(
            pkce_challenge("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk"),
            "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"
        );
    }

    #[test]
    fn client_id_validation() {
        assert!(valid_client_id("0123456789abcdef0123456789ABCDEF"));
        assert!(!valid_client_id("too-short"));
        assert!(!valid_client_id("0123456789abcdef0123456789abcdeg"));
    }

    #[test]
    fn query_parsing() {
        assert_eq!(query_param("code=a%2Bb&state=xyz", "code").as_deref(), Some("a+b"));
        assert_eq!(query_param("code=a&state=xyz", "state").as_deref(), Some("xyz"));
        assert_eq!(query_param("code=a", "error"), None);
    }

    #[test]
    fn verifier_is_valid_pkce_charset() {
        let v = random_string(96);
        assert_eq!(v.len(), 96);
        assert!(v.chars().all(|c| c.is_ascii_alphanumeric() || "-._~".contains(c)));
    }

    #[test]
    fn sessions_from_older_versions_still_load() {
        let t: Token = serde_json::from_str(r#"{"access_token":"a","refresh_token":"r","expires_at":5}"#).unwrap();
        assert!(t.client_id.is_empty() && t.scope.is_empty());
    }
}
