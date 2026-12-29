//! In-app Spotify playback through Spotify's official Web Playback SDK (Premium only).
//!
//! The SDK is JavaScript and needs a browser engine with Widevine, so it runs in a hidden
//! WebView2: the Edge engine built into Windows 10/11. Once connected, Rustify itself is a
//! Spotify Connect device named "Rustify" and the Spotify app doesn't need to run. Rustify
//! keeps controlling playback through the Web API, exactly as with any other device.
#![cfg_attr(not(windows), allow(dead_code))]

/// What the in-app player is doing, shown in Settings.
#[derive(Clone, Debug, PartialEq)]
pub enum WebState {
    Off,
    Starting,
    Ready,
    /// Can't be used right now; playback falls back to the Spotify app. (message, needs reconnect)
    Failed(String, bool),
}

/// Messages from the page.
#[derive(Debug)]
pub enum WebEvent {
    NeedToken,
    Ready(String),
    NotReady,
    Error { kind: String, message: String },
    /// A progress line from the page, shown in Settings.
    Log(String),
    /// What the player is doing now: (song, position ms, paused).
    State(Box<crate::api::Track>, u64, bool),
    /// The volume was changed, here or from another device (percent).
    Volume(u32),
}

/// Turn the page's JSON message into an event.
pub fn parse_event(body: &str) -> Option<WebEvent> {
    let v: serde_json::Value = serde_json::from_str(body).ok()?;
    let text = |k: &str| v[k].as_str().unwrap_or("").to_string();
    Some(match v["t"].as_str()? {
        "token" => WebEvent::NeedToken,
        "ready" => WebEvent::Ready(text("id")).filter_ready()?,
        "not_ready" => WebEvent::NotReady,
        "log" => WebEvent::Log(text("m")),
        "state" => {
            let track: crate::api::Track = serde_json::from_value(v["track"].clone()).ok()?;
            if track.uri.is_empty() {
                return None;
            }
            WebEvent::State(Box::new(track), v["pos"].as_u64().unwrap_or(0), v["paused"].as_bool().unwrap_or(true))
        }
        "volume" => WebEvent::Volume(v["v"].as_u64()?.min(100) as u32),
        "error" => WebEvent::Error { kind: text("kind"), message: text("message") },
        _ => return None,
    })
}

impl WebEvent {
    fn filter_ready(self) -> Option<Self> {
        match &self {
            WebEvent::Ready(id) if id.is_empty() => None,
            _ => Some(self),
        }
    }
}

/// What to tell the user for an SDK error, and whether reconnecting Spotify would fix it.
pub fn describe_error(kind: &str, message: &str) -> (String, bool) {
    match kind {
        "authentication_error" => ("Spotify needs one more permission for in-app playback. Reconnect Spotify once to grant it.".into(), true),
        "account_error" => ("Spotify says this account can't play inside apps. In-app playback needs Spotify Premium.".into(), false),
        "initialization_error" => (format!("This PC's Edge engine couldn't start Spotify's player ({message})."), false),
        "load" => ("Couldn't download Spotify's player. Check your connection.".into(), false),
        "engine" => (message.to_string(), false),
        _ => (format!("Spotify's player reported a problem: {message}"), false),
    }
}

/// The page the hidden engine loads. The SDK calls `getOAuthToken` whenever it needs a token;
/// Rustify answers through `window.rustifyToken`.
pub const PAGE: &str = r#"<!doctype html>
<html><head><meta charset="utf-8"><title>Rustify player</title></head><body>
<script>
const send = (m) => window.ipc.postMessage(JSON.stringify(m));
const log = (m) => send({ t: 'log', m });
window.addEventListener('error', (e) => log('page error: ' + e.message));
window.addEventListener('unhandledrejection', (e) => log('page error: ' + (e.reason && e.reason.message || e.reason)));
log('engine started (' + navigator.userAgent.replace(/.*Edg\//, 'Edge ') + ')');
log(window.isSecureContext ? 'secure page' : 'page is NOT secure');
navigator.requestMediaKeySystemAccess('com.widevine.alpha', [{ initDataTypes: ['cenc'], audioCapabilities: [{ contentType: 'audio/mp4; codecs="mp4a.40.2"' }] }])
  .then(() => log('Widevine available'), (e) => log('Widevine NOT available: ' + e.message));
let waiting = [];
window.rustifyToken = (t) => { const w = waiting; waiting = []; w.forEach((cb) => cb(t)); };
window.onSpotifyWebPlaybackSDKReady = () => {
  log('Spotify player script loaded');
  const player = new Spotify.Player({
    name: 'Rustify',
    getOAuthToken: (cb) => { log('asking for a sign-in token'); waiting.push(cb); send({ t: 'token' }); },
    volume: START_VOLUME,
  });
  window.rustifyPlayer = player;
  player.addListener('ready', ({ device_id }) => { log('connected to Spotify'); send({ t: 'ready', id: device_id }); });
  let heard = -1;
  setInterval(() => player.getVolume().then((v) => { v = Math.round(v * 100); if (v !== heard) { heard = v; send({ t: 'volume', v }); } }, () => {}), 2000);
  player.addListener('not_ready', () => { log('Spotify disconnected the player'); send({ t: 'not_ready' }); });
  let failed = false;
  for (const kind of ['initialization_error', 'authentication_error', 'account_error', 'playback_error']) {
    player.addListener(kind, ({ message }) => { if (kind !== 'playback_error') failed = true; send({ t: 'error', kind, message }); });
  }
  player.addListener('player_state_changed', (st) => {
    const tr = st && st.track_window && st.track_window.current_track;
    if (!tr) return;
    const ref = (a) => ({ name: a.name || '', uri: a.uri || '', id: (a.uri || '').split(':').pop() });
    const album = tr.album ? { ...ref(tr.album), images: (tr.album.images || []).map((i) => ({ url: i.url, width: i.width, height: i.height })) } : null;
    const track = { id: tr.id || '', uri: tr.uri, name: tr.name || '', type: tr.type || 'track', duration_ms: Math.round(st.duration || tr.duration_ms || 0), artists: (tr.artists || []).map(ref), album };
    send({ t: 'state', track, pos: Math.max(0, Math.round(st.position)), paused: !!st.paused });
  });
  player.addListener('autoplay_failed', () => send({ t: 'error', kind: 'autoplay_failed', message: 'Autoplay was blocked' }));
  log('connecting to Spotify');
  player.connect().then((ok) => { if (!ok && !failed) send({ t: 'error', kind: 'initialization_error', message: 'connect() failed' }); });
};
</script>
<script src="https://sdk.scdn.co/spotify-player.js" onerror="send({ t: 'error', kind: 'load', message: 'script failed to load' })"></script>
</body></html>
"#;

#[cfg(windows)]
pub use engine::WebPlayer;

#[cfg(windows)]
mod engine {
    use super::{parse_event, WebEvent, PAGE};
    use std::borrow::Cow;
    use std::sync::mpsc::{channel, Receiver};
    use wry::raw_window_handle::HasWindowHandle;
    use wry::{BackgroundThrottlingPolicy, WebViewBuilder, WebViewBuilderExtWindows};

    pub struct WebPlayer {
        // Field order matters: the view goes before the context it was built with.
        view: wry::WebView,
        _context: wry::WebContext,
        events: Receiver<WebEvent>,
    }

    impl WebPlayer {
        pub fn start(window: &impl HasWindowHandle, ctx: &eframe::egui::Context, volume: u32) -> Result<Self, String> {
            let page = PAGE.replace("START_VOLUME", &format!("{:.2}", volume.min(100) as f32 / 100.0));
            let (tx, events) = channel();
            let ctx = ctx.clone();
            // The engine's cache and licences live with Rustify's other caches, not next to the .exe.
            let mut context = wry::WebContext::new(Some(crate::config::cache_dir().join("player")));
            let view = WebViewBuilder::new_with_web_context(&mut context)
                .with_custom_protocol("rustify".into(), move |_, _| {
                    wry::http::Response::builder()
                        .header(wry::http::header::CONTENT_TYPE, "text/html; charset=utf-8")
                        .body(Cow::Owned(page.clone().into_bytes()))
                        .unwrap_or_default()
                })
                // A secure (https) origin: Spotify's protected audio only plays in one.
                .with_https_scheme(true)
                .with_url("https://rustify.player/")
                // Hidden engines get throttled (wry can't switch that off on Windows), so the engine
                // stays "visible" as one fully transparent pixel in the window's corner instead.
                .with_visible(true)
                .with_transparent(true)
                .with_background_color((0, 0, 0, 0))
                .with_focused(false)
                .with_autoplay(true)
                // A lean engine: one page process, no separate GPU process, capped script memory,
                // and Edge's extras off. (These replace wry's defaults, which are repeated here.)
                // Component updates stay on: Edge delivers Widevine through them.
                .with_additional_browser_args(concat!(
                    "--autoplay-policy=no-user-gesture-required ",
                    "--disable-backgrounding-occluded-windows --disable-renderer-backgrounding --disable-background-timer-throttling ",
                    "--disable-features=CalculateNativeWinOcclusion,msWebOOUI,msPdfOOUI,msSmartScreenProtection,Translate,OptimizationHints,MediaRouter,",
                    "AutofillServerCommunication,SpareRendererForSitePerProcess,IsolateOrigins,site-per-process,BackForwardCache ",
                    "--disable-site-isolation-trials --renderer-process-limit=1 ",
                    "--disable-gpu --disable-gpu-compositing --in-process-gpu ",
                    "--disable-extensions --disable-sync --disable-default-apps --no-first-run ",
                    "--js-flags=--max-old-space-size=96 --disk-cache-size=33554432"
                ))
                .with_devtools(false)
                .with_default_context_menus(false)
                .with_browser_accelerator_keys(false)
                // Hidden views are throttled by default, which would stall the player.
                .with_background_throttling(BackgroundThrottlingPolicy::Disabled)
                .with_bounds(wry::Rect { position: wry::dpi::LogicalPosition::new(0, 0).into(), size: wry::dpi::LogicalSize::new(1, 1).into() })
                .with_ipc_handler(move |req| {
                    if let Some(ev) = parse_event(req.body()) {
                        let _ = tx.send(ev);
                        ctx.request_repaint();
                    }
                })
                .build_as_child(window)
                .map_err(|e| format!("The Edge engine (WebView2) isn't available on this PC: {e}"))?;
            Ok(Self { view, _context: context, events })
        }

        pub fn events(&self) -> Vec<WebEvent> {
            self.events.try_iter().collect()
        }

        /// Low while paused (Edge trims its caches); normal while music plays, so sound is never affected.
        pub fn set_low_memory(&self, low: bool) {
            use webview2_com::Microsoft::Web::WebView2::Win32::{ICoreWebView2_19, COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW, COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL};
            use windows::core::Interface;
            use wry::WebViewExtWindows;
            if let Ok(v) = self.view.webview().cast::<ICoreWebView2_19>() {
                let level = if low { COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW } else { COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL };
                let _ = unsafe { v.SetMemoryUsageTargetLevel(level) };
            }
        }

        pub fn set_volume(&self, percent: u32) {
            let _ = self.view.evaluate_script(&format!("window.rustifyPlayer && window.rustifyPlayer.setVolume({})", percent.min(100) as f32 / 100.0));
        }

        pub fn give_token(&self, token: &str) {
            let js = format!("window.rustifyToken({})", serde_json::Value::String(token.to_string()));
            let _ = self.view.evaluate_script(&js);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn page_messages() {
        assert!(matches!(parse_event(r#"{"t":"token"}"#), Some(WebEvent::NeedToken)));
        assert!(matches!(parse_event(r#"{"t":"ready","id":"abc"}"#), Some(WebEvent::Ready(id)) if id == "abc"));
        assert!(parse_event(r#"{"t":"ready","id":""}"#).is_none());
        assert!(matches!(parse_event(r#"{"t":"error","kind":"account_error","message":"x"}"#), Some(WebEvent::Error { kind, .. }) if kind == "account_error"));
        assert!(parse_event("not json").is_none());
        assert!(describe_error("authentication_error", "").1);
        assert!(matches!(parse_event(r#"{"t":"log","m":"hi"}"#), Some(WebEvent::Log(m)) if m == "hi"));
        let song = r#"{"t":"state","track":{"id":"x","uri":"spotify:track:x","name":"Song","type":"track","duration_ms":1000,"artists":[{"name":"A","uri":"spotify:artist:a","id":"a"}],"album":{"name":"B","uri":"spotify:album:b","id":"b","images":[{"url":"https://i.scdn.co/image/1","width":300,"height":300}]}},"pos":1234,"paused":false}"#;
        assert!(matches!(parse_event(song), Some(WebEvent::State(t, 1234, false)) if t.uri == "spotify:track:x" && t.artists[0].name == "A" && t.image(300).is_some()));
        assert!(parse_event(r#"{"t":"state","track":{"uri":""},"pos":0,"paused":true}"#).is_none());
        assert!(matches!(parse_event(r#"{"t":"volume","v":35}"#), Some(WebEvent::Volume(35))));
    }
}
