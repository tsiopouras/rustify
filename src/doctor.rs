//! "Fix it": checks each thing music depends on, and repairs what Rustify can repair itself.

use crate::net::Shield;
use parking_lot::Mutex;
use std::sync::Arc;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Verdict {
    Waiting,
    Running,
    Good,
    Fixed,
    Bad,
    Skipped,
}

#[derive(Clone, Debug)]
pub struct Check {
    pub name: &'static str,
    pub verdict: Verdict,
    pub note: String,
}

/// What this user uses: checks for anything else are skipped.
#[derive(Clone)]
pub struct Setup {
    pub free: bool,
    pub audius: bool,
    pub youtube: bool,
    pub lyrics: bool,
    pub spotify: Option<Arc<crate::api::Spotify>>,
    /// The in-app Spotify player: None = not used, Err = why it isn't running.
    /// (The bool: only signing in again helps.)
    pub in_app: Option<Result<(), (String, bool)>>,
}

pub struct Run {
    pub checks: Arc<Mutex<Vec<Check>>>,
    pub job: poll_promise::Promise<()>,
    /// The app has done its own part of the repairs.
    pub finished: bool,
}

const NAMES: [&str; 8] = ["Internet", "Storage", "Sound output", "Spotify", "Spotify player inside Rustify", "Audius", "YouTube (yt-dlp)", "Lyrics"];

type Outcome = (Verdict, String);

fn reach(shield: &Shield, url: &str) -> Result<(), String> {
    shield.check(url)?;
    let r = crate::net::agent().get(url).call().map_err(|e| e.to_string())?;
    if r.status().is_server_error() { Err(format!("it answered with an error (HTTP {})", r.status().as_u16())) } else { Ok(()) }
}

fn from(r: Result<(), String>, good: &str, bad: &str) -> Outcome {
    match r {
        Ok(()) => (Verdict::Good, good.into()),
        Err(e) => (Verdict::Bad, format!("{bad}: {e}")),
    }
}

fn storage() -> Outcome {
    for dir in [crate::config::config_dir(), crate::config::cache_dir()] {
        let probe = dir.join("write-test.tmp");
        let r = std::fs::create_dir_all(&dir).and_then(|_| std::fs::write(&probe, vec![0u8; 1 << 20]));
        let _ = std::fs::remove_file(&probe);
        if let Err(e) = r {
            return (Verdict::Bad, format!("Rustify can't save files ({e}). Free some disk space, or check that its folder isn't blocked."));
        }
    }
    (Verdict::Good, "Rustify can save your settings and songs.".into())
}

fn sound() -> Outcome {
    match rodio::DeviceSinkBuilder::open_default_sink() {
        Ok(mut s) => {
            s.log_on_drop(false);
            (Verdict::Good, "Your speakers or headphones are ready.".into())
        }
        Err(e) => (Verdict::Bad, format!("No sound output could be opened ({e}). Check that speakers or headphones are connected.")),
    }
}

fn youtube(shield: &Shield) -> Outcome {
    let search = || crate::free::youtube_search("never gonna give you up", 1).and_then(|v| if v.is_empty() { Err("YouTube returned nothing".into()) } else { Ok(()) });
    if crate::pclink::linked() {
        return match crate::pclink::hello().and_then(|name| search().map(|_| name)) {
            Ok(name) => (Verdict::Good, format!("{name} answers, and YouTube works there.")),
            Err(e) => (Verdict::Bad, e),
        };
    }
    let first = if crate::ytdlp::path().is_none() {
        Err("yt-dlp isn't installed".to_string())
    } else if !crate::ytdlp::has_deno() {
        Err("the helper yt-dlp needs is missing".into())
    } else {
        search()
    };
    let Err(problem) = first else { return (Verdict::Good, "yt-dlp works and YouTube answers.".into()) };
    if let Err(e) = crate::ytdlp::set_up(shield) {
        return (Verdict::Bad, format!("{problem}, and setting it up again failed: {e}"));
    }
    if crate::ytdlp::path().is_none() {
        crate::ytdlp::set_path(crate::ytdlp::locate(""));
    }
    match search() {
        Ok(()) => (Verdict::Fixed, format!("Set up again ({problem}). YouTube answers now.")),
        Err(e) => (Verdict::Bad, format!("yt-dlp is up to date, but YouTube still refuses: {e}")),
    }
}

pub fn start(ctx: &eframe::egui::Context, shield: Arc<Shield>, s: Setup) -> Run {
    let checks = Arc::new(Mutex::new(NAMES.iter().map(|n| Check { name: n, verdict: Verdict::Waiting, note: String::new() }).collect::<Vec<_>>()));
    let (list, ctx2) = (checks.clone(), ctx.clone());
    let job = crate::data::spawn(ctx, move || {
        let skip = |why: &str| (Verdict::Skipped, why.to_string());
        let mut online = true;
        for (i, name) in NAMES.iter().enumerate() {
            list.lock()[i].verdict = Verdict::Running;
            ctx2.request_repaint();
            let (verdict, note) = match i {
                0 => {
                    // Two unrelated services: one being down isn't "no internet".
                    let r = reach(&shield, crate::update::SITE).or_else(|_| reach(&shield, "https://api.deezer.com/infos"));
                    online = r.is_ok();
                    from(r, "Connected.", "Nothing could be reached. Check your connection")
                }
                1 => storage(),
                2 => sound(),
                _ if !online => skip("Needs the internet."),
                3 if s.free => skip("Not used in Free mode."),
                3 => match &s.spotify {
                    None => (Verdict::Bad, "You're not signed in to Spotify.".into()),
                    Some(sp) => match sp.me() {
                        Ok(_) => (Verdict::Good, "Signed in and answering.".into()),
                        Err(e) => (Verdict::Bad, e.to_string()),
                    },
                },
                4 => match &s.in_app {
                    None => skip("Not used with your settings."),
                    Some(Ok(())) => (Verdict::Good, "Running.".into()),
                    // The app starts it again when the checks are done.
                    Some(Err((e, true))) => (Verdict::Bad, format!("{e} Open Settings → Playback and press “Reconnect Spotify”.")),
                    Some(Err((e, false))) => (Verdict::Fixed, format!("It had stopped ({e}), so Rustify starts it again.")),
                },
                5 if !s.free || !s.audius => skip("Not used with your settings."),
                5 => from(crate::free::audius_trending(&shield).map(|_| ()), "Answering.", "Audius isn't answering"),
                6 if !s.free || !s.youtube => skip("The YouTube bridge is off."),
                6 => youtube(&shield),
                _ if !s.lyrics => skip("Lyrics are turned off."),
                _ => from(reach(&shield, "https://lrclib.net/api/search?q=hello"), "Answering.", "The lyrics service isn't answering"),
            };
            crate::report::log(format!("Fix it: {name}: {verdict:?} {note}"));
            let c = &mut list.lock()[i];
            (c.verdict, c.note) = (verdict, note);
        }
    });
    Run { checks, job, finished: false }
}
