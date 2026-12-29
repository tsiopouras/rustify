//! Spotify Soloist: Spotify's own headless player, run as a small background program.
//!
//! The user downloads it from Spotify (Rustify never ships it), adds their own Soloist key and
//! pairs it once from any Spotify app. From then on it is a Spotify Connect device. Rustify picks
//! what plays through the Web API, as with any device, and follows and steers the player over the
//! control connection it offers on this computer.
//! https://developer.spotify.com/documentation/soloist

use crate::api::Track;
use parking_lot::Mutex;
use serde_json::{Value, json};
use std::io::{BufRead, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant, SystemTime};

pub const DOWNLOADS_PAGE: &str = "https://developer.spotify.com/documentation/soloist/reference/downloads-and-updates";
pub const KEY_PAGE: &str = "https://developer.spotify.com/dashboard/soloist";

/// Audio quality levels as Spotify's clients number them. 0 leaves the choice to Spotify.
pub const QUALITIES: [(u8, &str); 5] = [(0, "Automatic"), (2, "Normal"), (3, "High"), (4, "Very high"), (5, "Lossless")];

/// Spotify's archive for this computer, if it makes one.
fn archive() -> Option<&'static str> {
    Some(match (std::env::consts::OS, std::env::consts::ARCH) {
        ("windows", "x86_64") => "soloist_release_windows_x86_64.zip",
        ("linux", "x86_64") => "soloist_release_x86_64.tar.gz",
        ("linux", "aarch64") => "soloist_release_arm64.tar.gz",
        ("macos", "aarch64") => "soloist_release_osx_arm64.tar.gz",
        _ => return None,
    })
}

pub fn supported() -> bool {
    archive().is_some()
}

fn exe_name() -> &'static str {
    if cfg!(windows) { "soloist.exe" } else { "soloist" }
}

fn program_dir() -> PathBuf {
    crate::config::cache_dir().join("soloist")
}

fn exe() -> PathBuf {
    program_dir().join(exe_name())
}

/// Its key and sign-in live here, apart from the program and its cache.
fn data_dir() -> PathBuf {
    crate::config::config_dir().join("soloist")
}

pub fn installed() -> bool {
    exe().is_file()
}

/// The name in Spotify's device list. It has this computer's name in it, so two computers with
/// Rustify can be told apart.
pub fn device_name() -> String {
    let pc = crate::player::this_pc_name();
    if pc.is_empty() { "Rustify".into() } else { format!("Rustify ({pc})") }
}

fn quiet(exe: &Path) -> Command {
    #[allow(unused_mut)]
    let mut cmd = Command::new(exe);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // no console window
    }
    cmd
}

/// Get the newest build straight from Spotify. `got` counts the bytes received.
pub fn install(shield: &crate::net::Shield, got: &AtomicU64) -> Result<(), String> {
    let archive = archive().ok_or("Spotify has no Soloist for this kind of computer.")?;
    let dir = program_dir();
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let (packed, fresh) = (dir.join("download"), dir.join("fresh.exe"));
    // Spotify publishes no checksum for these: HTTPS to Spotify's own server is the check.
    crate::ytdlp::download(shield, &format!("https://soloist-builds.spotifycdn.com/{archive}"), "", &packed, Some(got))?;
    let unpacked = if archive.ends_with(".zip") {
        crate::ytdlp::unzip_one(&packed, exe_name(), &fresh)
    } else {
        std::fs::File::open(&packed)
            .map_err(|e| e.to_string())
            .and_then(|f| crate::update::untar_one(flate2::read::GzDecoder::new(f), exe_name()))
            .and_then(|b| std::fs::write(&fresh, b).map_err(|e| e.to_string()))
    };
    let _ = std::fs::remove_file(&packed);
    unpacked?;
    crate::ytdlp::make_runnable(&fresh)?;
    // Only a build that starts replaces the one in use.
    let works = quiet(&fresh).arg("--version").stdin(Stdio::null()).output().is_ok_and(|o| o.status.success());
    if !works {
        let _ = std::fs::remove_file(&fresh);
        return Err("Spotify's player was downloaded, but it doesn't start on this computer.".into());
    }
    std::fs::rename(&fresh, exe()).map_err(|e| format!("Couldn't replace the old Soloist ({e})."))
}

/// Builds stop working 90 days after Spotify made them.
fn update_due() -> bool {
    let age = std::fs::metadata(exe()).and_then(|m| m.modified()).ok().and_then(|t| SystemTime::now().duration_since(t).ok());
    age.is_some_and(|a| a > Duration::from_secs(40 * 86_400))
}

/// Hand the user's key to Soloist, which keeps it. It goes through standard input, never the
/// command line, and Rustify stores no copy.
pub fn save_key(key: &str) -> Result<(), String> {
    let key = key.trim();
    if key.is_empty() || key.len() > 4096 || !key.bytes().all(|b| b.is_ascii_graphic()) {
        return Err("That doesn't look like a Soloist key. Copy the whole key from Spotify's page.".into());
    }
    let data = data_dir();
    std::fs::create_dir_all(&data).map_err(|e| e.to_string())?;
    let mut child = quiet(&exe()).arg("setup-api-key").arg("--data-dir").arg(&data).stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().map_err(|e| format!("Couldn't start Soloist: {e}"))?;
    if let Some(mut i) = child.stdin.take() {
        i.write_all(format!("{key}\n").as_bytes()).map_err(|e| e.to_string())?;
    }
    match child.wait() {
        Ok(s) if s.success() => Ok(()),
        _ => Err("Soloist couldn't save the key. Close other Soloist programs and try again.".into()),
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Options {
    pub quality: u8,
    pub normalize: bool,
    pub exclusive: bool,
    pub volume: u32,
}

/// `text` with the quality lines replaced. Soloist reads the same preference file as Spotify's
/// other clients; its command line has no option for this. `changed`: also drop the note that an
/// earlier choice was handed to Spotify's servers, or it would keep winning.
fn with_quality(text: &str, quality: u8, changed: bool) -> String {
    const KEYS: [&str; 2] = ["audio.play_bitrate_enumeration", "audio.play_bitrate_non_metered_enumeration"];
    const MOVED: &str = "audio.play_bitrate_non_metered_migrated";
    let ours = |l: &str| l.split('=').next().is_some_and(|k| KEYS.contains(&k) || (changed && k == MOVED));
    let mut out: String = text.lines().filter(|l| !ours(l)).map(|l| format!("{l}\n")).collect();
    if quality > 0 {
        for k in KEYS {
            out.push_str(&format!("{k}={quality}\n"));
        }
    }
    out
}

fn write_quality(data: &Path, quality: u8) {
    let settings = data.join("settings");
    let (chosen, now) = (data.join("rustify-quality"), quality.to_string());
    let changed = std::fs::read_to_string(&chosen).ok().as_ref() != Some(&now);
    let _ = std::fs::create_dir_all(&settings);
    let users = std::fs::read_dir(settings.join("Users")).into_iter().flatten().flatten().map(|u| u.path().join("prefs")).filter(|p| p.is_file());
    for p in std::iter::once(settings.join("prefs")).chain(users) {
        let old = match std::fs::read_to_string(&p) {
            Ok(t) => t,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
            Err(_) => continue,
        };
        let new = with_quality(&old, quality, changed);
        if new != old {
            let part = p.with_extension("part");
            let _ = std::fs::write(&part, new).and_then(|_| std::fs::rename(&part, &p));
        }
    }
    if changed {
        let _ = std::fs::write(chosen, now);
    }
}

#[derive(Debug)]
pub enum Event {
    /// Signed in to Spotify (paired) or not.
    LoggedIn(bool),
    /// (song, position ms, paused)
    State(Box<Track>, u64, bool),
    Volume(u32),
    /// What Spotify is really streaming, e.g. "Lossless, 24-bit". Empty: not known.
    Quality(String),
    /// It stopped and is being started again.
    Lost,
    /// It won't run.
    Failed(String),
    Log(String),
}

/// Playback commands for the running player, while it's the one playing.
static LINE: Mutex<Option<Sender<Value>>> = Mutex::new(None);
static ACTIVE: AtomicBool = AtomicBool::new(false);

/// Steer the player directly: quicker than through Spotify's servers. False when it isn't playing
/// here, and the Web API should do it.
pub fn control(command: &str, fields: Value) -> bool {
    ACTIVE.load(Ordering::Relaxed) && LINE.lock().as_ref().is_some_and(|l| l.send(message(command, fields)).is_ok())
}

fn message(command: &str, fields: Value) -> Value {
    let mut m = json!({ "type": "command", "command": command });
    if let (Some(m), Value::Object(f)) = (m.as_object_mut(), fields) {
        m.extend(f);
    }
    m
}

pub struct Soloist {
    events: Receiver<Event>,
    line: Sender<Value>,
    stop: Arc<AtomicBool>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl Soloist {
    pub fn start(ctx: &eframe::egui::Context, shield: Arc<crate::net::Shield>, options: Options) -> Self {
        let (tx, events) = channel();
        let (line, commands) = channel();
        let stop = Arc::new(AtomicBool::new(false));
        *LINE.lock() = Some(line.clone());
        let (ctx, s) = (ctx.clone(), stop.clone());
        let emit = move |e| {
            let _ = tx.send(e);
            ctx.request_repaint();
        };
        let thread = std::thread::Builder::new().name("soloist".into()).spawn(move || supervise(&shield, options, &emit, &commands, &s)).ok();
        Self { events, line, stop, thread }
    }

    pub fn events(&self) -> Vec<Event> {
        self.events.try_iter().collect()
    }

    pub fn set_volume(&self, v: u32) {
        let _ = self.line.send(message("set_volume", json!({ "volume": v.min(100) })));
    }

    /// Make it the device Spotify plays on (it then shows up in the Web API's device list).
    pub fn activate(&self) {
        let _ = self.line.send(message("activate", json!({})));
    }
}

impl Drop for Soloist {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        *LINE.lock() = None;
        ACTIVE.store(false, Ordering::Relaxed);
        // It notices within a moment; the program must be gone before a new one can start.
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

enum End {
    Stopped,
    /// Exit code 10: this build is past its 90 days.
    Expired,
    Quit(String),
}

fn supervise(shield: &Arc<crate::net::Shield>, mut options: Options, emit: &dyn Fn(Event), commands: &Receiver<Value>, stop: &AtomicBool) {
    let mut fails = 0;
    if update_due() {
        emit(Event::Log("getting Spotify's newest Soloist".into()));
        if let Err(e) = install(shield, &AtomicU64::new(0)) {
            emit(Event::Log(e)); // The old one may well still work.
        }
    }
    loop {
        let began = Instant::now();
        let end = session(&mut options, emit, commands, stop);
        ACTIVE.store(false, Ordering::Relaxed);
        if stop.load(Ordering::Relaxed) {
            return;
        }
        if began.elapsed() > Duration::from_secs(120) {
            fails = 0;
        }
        fails += 1;
        match end {
            End::Stopped => return,
            End::Expired if fails < 3 => {
                emit(Event::Log("this Soloist build expired; getting the newest".into()));
                if let Err(e) = install(shield, &AtomicU64::new(0)) {
                    return emit(Event::Failed(format!("Spotify's Soloist builds last 90 days, and updating it failed: {e}")));
                }
            }
            End::Expired => return emit(Event::Failed("Spotify's current Soloist build has expired. Try again later.".into())),
            End::Quit(why) if fails > 3 => return emit(Event::Failed(why)),
            End::Quit(why) => {
                emit(Event::Log(why));
                emit(Event::Lost);
                pause(stop, Duration::from_secs(fails));
            }
        }
    }
}

fn pause(stop: &AtomicBool, d: Duration) {
    let t = Instant::now();
    while t.elapsed() < d && !stop.load(Ordering::Relaxed) {
        std::thread::sleep(Duration::from_millis(40));
    }
}

/// The program, stopped whenever we let go of it.
struct Running {
    child: Child,
    #[cfg(windows)]
    _job: Option<job::Job>,
}

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// A Soloist left over from a Rustify that was ended by force still uses our folder: end it.
fn end_leftover(data: &Path) {
    let read = |f: &str| std::fs::read_to_string(data.join(f)).ok().and_then(|s| s.trim().parse::<u32>().ok());
    if let (Some(port), Some(pid)) = (read("ws.port").and_then(|p| u16::try_from(p).ok()), read("soloist.pid"))
        && connect(port).is_ok() {
            let _ = if cfg!(windows) {
                quiet(Path::new("taskkill")).args(["/F", "/PID", &pid.to_string()]).stdout(Stdio::null()).stderr(Stdio::null()).status()
            } else {
                quiet(Path::new("kill")).arg(pid.to_string()).status()
            };
            std::thread::sleep(Duration::from_millis(400));
        }
    let _ = std::fs::remove_file(data.join("ws.port"));
}

type Socket = tungstenite::WebSocket<TcpStream>;

fn connect(port: u16) -> Result<Socket, String> {
    let addr = std::net::SocketAddr::from(([127, 0, 0, 1], port));
    let s = TcpStream::connect_timeout(&addr, Duration::from_secs(2)).map_err(|e| e.to_string())?;
    let _ = s.set_nodelay(true);
    s.set_read_timeout(Some(Duration::from_secs(3))).map_err(|e| e.to_string())?;
    s.set_write_timeout(Some(Duration::from_secs(3))).map_err(|e| e.to_string())?;
    let (ws, _) = tungstenite::client(format!("ws://127.0.0.1:{port}/"), s).map_err(|e| e.to_string())?;
    // Short waits, so commands go out quickly.
    ws.get_ref().set_read_timeout(Some(Duration::from_millis(50))).map_err(|e| e.to_string())?;
    Ok(ws)
}

/// Run the program once: from start to its end, or until we stop it.
fn session(options: &mut Options, emit: &dyn Fn(Event), commands: &Receiver<Value>, stop: &AtomicBool) -> End {
    let data = data_dir();
    let _ = std::fs::create_dir_all(&data);
    end_leftover(&data);
    write_quality(&data, options.quality);
    let mut cmd = quiet(&exe());
    cmd.args(["--device-name", &device_name(), "--integrator-name", "rustify", "--ws", "127.0.0.1:0", "--cache-size", "1024"]);
    cmd.args(["--initial-volume", &options.volume.to_string(), "--volume-normalization", if options.normalize { "normal" } else { "off" }]);
    cmd.arg("--data-dir").arg(&data).arg("--cache-dir").arg(program_dir().join("cache"));
    if options.exclusive {
        cmd.arg("--exclusive");
    }
    let mut run = match cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn() {
        Ok(child) => Running {
            #[cfg(windows)]
            _job: job::Job::holding(&child),
            child,
        },
        Err(e) => return End::Quit(format!("Couldn't start Spotify's Soloist: {e}")),
    };
    // Its messages must be read or it would stall; the last one says why it stopped.
    let last = Arc::new(Mutex::new(String::new()));
    let pipes: [Option<Box<dyn std::io::Read + Send>>; 2] = [run.child.stdout.take().map(|p| Box::new(p) as _), run.child.stderr.take().map(|p| Box::new(p) as _)];
    for p in pipes.into_iter().flatten() {
        let last = last.clone();
        std::thread::spawn(move || {
            for l in std::io::BufReader::new(p).lines().map_while(Result::ok) {
                if !l.trim().is_empty() {
                    *last.lock() = plain(&l);
                }
            }
        });
    }
    let ended = |run: &mut Running| -> Option<End> {
        let code = run.child.try_wait().ok()??;
        std::thread::sleep(Duration::from_millis(50));
        Some(if code.code() == Some(10) { End::Expired } else { End::Quit(format!("Spotify's Soloist stopped: {}", last.lock())) })
    };
    let began = Instant::now();
    let mut ws = loop {
        if stop.load(Ordering::Relaxed) {
            return End::Stopped;
        }
        if let Some(e) = ended(&mut run) {
            return e;
        }
        if let Some(port) = std::fs::read_to_string(data.join("ws.port")).ok().and_then(|p| p.trim().parse().ok())
            && let Ok(ws) = connect(port) {
                break ws;
            }
        if began.elapsed() > Duration::from_secs(20) {
            return End::Quit("Spotify's Soloist started but doesn't answer.".into());
        }
        std::thread::sleep(Duration::from_millis(50));
    };
    // Commands meant for an earlier run are out of date.
    while commands.try_recv().is_ok() {}
    let mut now = Now::default();
    loop {
        if stop.load(Ordering::Relaxed) {
            return End::Stopped;
        }
        while let Ok(c) = commands.try_recv() {
            if let Some(v) = c["volume"].as_u64() {
                options.volume = v as u32;
            }
            if ws.send(tungstenite::Message::text(c.to_string())).is_err() {
                break;
            }
        }
        match ws.read() {
            Ok(tungstenite::Message::Text(t)) => {
                for e in now.take(&t) {
                    if let Event::Volume(v) = e {
                        options.volume = v;
                    }
                    emit(e);
                }
            }
            Ok(_) => {}
            Err(tungstenite::Error::Io(e)) if matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) => {}
            Err(_) => {
                std::thread::sleep(Duration::from_millis(200));
                return ended(&mut run).unwrap_or_else(|| End::Quit("The connection to Spotify's Soloist closed.".into()));
            }
        }
    }
}

/// A log line without its date and time.
fn plain(l: &str) -> String {
    let rest = l.get(23..).and_then(|r| r.strip_prefix(": ")).filter(|_| l.starts_with(|c: char| c.is_ascii_digit()));
    rest.unwrap_or(l).trim_start_matches("Error: ").trim().chars().take(200).collect()
}

/// What the player last told us, put together from its messages.
#[derive(Default)]
struct Now {
    track: Option<Track>,
    pos: u64,
    at_ms: u64,
    moving: bool,
    playing: bool,
    active: bool,
    quality: String,
}

impl Now {
    fn take(&mut self, text: &str) -> Vec<Event> {
        let Ok(v) = serde_json::from_str::<Value>(text) else { return Vec::new() };
        let mut out = Vec::new();
        let status = |s: &Value| matches!(s.as_str(), Some("playing" | "buffering"));
        match v["type"].as_str().unwrap_or("") {
            "auth_state" => {
                self.set_active(v["is_active"].as_bool().unwrap_or(false));
                return vec![Event::LoggedIn(v["logged_in"].as_bool().unwrap_or(false))];
            }
            "playback_state" => {
                self.track = track(&v["item"]).or(self.track.take());
                self.playing = status(&v["status"]);
                self.position(&v["position"]);
                self.set_active(v["is_active"].as_bool().unwrap_or(self.active));
                out.extend(v["volume"].as_u64().map(|x| Event::Volume(x.min(100) as u32)));
                let q = quality(&v["audio_quality"]);
                if q != self.quality {
                    self.quality = q.clone();
                    out.push(Event::Quality(q));
                }
            }
            "track_changed" => {
                self.track = track(&v["item"]).or(self.track.take());
                (self.pos, self.at_ms, self.moving) = (0, now_ms(), false);
            }
            "playback_changed" => {
                // Hold the position reached so far; a new one follows.
                (self.pos, self.at_ms) = (self.position_now(), now_ms());
                self.playing = status(&v["status"]);
                self.moving &= self.playing;
            }
            "position_sync" => self.position(&v["position"]),
            "device_changed" => self.set_active(v["is_active"].as_bool().unwrap_or(false)),
            "volume_changed" => return v["volume"].as_u64().map(|x| Event::Volume(x.min(100) as u32)).into_iter().collect(),
            "error" => return vec![Event::Log(v["message"].as_str().unwrap_or("Soloist reported an error").chars().take(200).collect())],
            _ => return out,
        }
        if let Some(t) = &self.track {
            out.push(Event::State(Box::new(t.clone()), self.position_now(), !(self.playing && self.active)));
        }
        out
    }

    fn set_active(&mut self, on: bool) {
        self.active = on;
        ACTIVE.store(on, Ordering::Relaxed);
    }

    fn position(&mut self, p: &Value) {
        if let Some(ms) = p["position_ms"].as_f64() {
            self.pos = ms.max(0.0) as u64;
            self.at_ms = p["timestamp_ms"].as_f64().unwrap_or(0.0) as u64;
            self.moving = p["speed"].as_f64().unwrap_or(0.0) > 0.0;
        }
    }

    fn position_now(&self) -> u64 {
        let since = if self.moving { now_ms().saturating_sub(self.at_ms) } else { 0 };
        let end = self.track.as_ref().map(|t| t.duration_ms).filter(|d| *d > 0).unwrap_or(u64::MAX);
        (self.pos + since).min(end)
    }
}

fn now_ms() -> u64 {
    SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

fn quality(q: &Value) -> String {
    let depth = q["source_bit_depth"].as_u64().map(|d| format!(", {d}-bit")).unwrap_or_default();
    match q["tier"].as_str().unwrap_or("") {
        "low" => "Low".into(),
        "normal" => "Normal".into(),
        "high" => "High".into(),
        "very_high" => "Very high".into(),
        "lossless" => format!("Lossless{depth}"),
        _ => String::new(),
    }
}

/// A Soloist entity as one of the Web API's songs or episodes.
fn track(e: &Value) -> Option<Track> {
    let uri = e["uri"].as_str().filter(|u| !u.is_empty())?;
    let kind = e["entity_type"].as_str().unwrap_or("track");
    let d = &e["decorations"];
    let id = |u: &Value| u.as_str().and_then(|u| u.rsplit(':').next()).unwrap_or("").to_string();
    let named = |e: &Value| json!({ "id": id(&e["uri"]), "uri": e["uri"].as_str().unwrap_or(""), "name": e["decorations"]["identity"]["name"].as_str().unwrap_or("") });
    let images: Vec<Value> = d["visual_identity"]["cover"].as_array().into_iter().flatten().filter_map(|c| {
        let px = match c["size"].as_str()? {
            "small" => 64,
            "default" => 300,
            "large" => 640,
            _ => 1000,
        };
        Some(json!({ "url": c["url"].as_str()?, "width": px, "height": px }))
    }).collect();
    let artists: Vec<Value> = d["creators"].as_array().into_iter().flatten().map(|c| named(&c["entity"])).collect();
    let mut t = json!({
        "id": id(&e["uri"]), "uri": uri, "type": kind, "name": d["identity"]["name"].as_str().unwrap_or(""),
        "duration_ms": d["playback"]["duration_ms"].as_f64().unwrap_or(0.0) as u64,
        "explicit": d["playback"]["content_ratings"].as_array().is_some_and(|r| r.iter().any(|x| x == "explicit")),
        "artists": artists,
    });
    let mut parent = named(&d["parent"]["entity"]);
    if kind == "episode" {
        t["images"] = json!(images);
        t["show"] = parent;
    } else {
        parent["images"] = json!(images);
        t["album"] = parent;
    }
    serde_json::from_value(t).ok()
}

/// Windows ends Soloist together with Rustify, even when Rustify is closed from the Task Manager.
#[cfg(windows)]
mod job {
    use std::os::windows::io::AsRawHandle;
    use windows::Win32::Foundation::{CloseHandle, HANDLE};
    use windows::Win32::System::JobObjects::*;

    pub struct Job(HANDLE);

    impl Job {
        pub fn holding(child: &std::process::Child) -> Option<Self> {
            // SAFETY: plain Win32 calls on a job we own and a child that is still held open.
            unsafe {
                let job = Job(CreateJobObjectW(None, None).ok()?);
                let mut info = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
                info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
                SetInformationJobObject(job.0, JobObjectExtendedLimitInformation, &info as *const _ as *const _, size_of_val(&info) as u32).ok()?;
                AssignProcessToJobObject(job.0, HANDLE(child.as_raw_handle())).ok()?;
                Some(job)
            }
        }
    }

    impl Drop for Job {
        fn drop(&mut self) {
            // SAFETY: the handle is ours and closed once.
            unsafe {
                let _ = CloseHandle(self.0);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SONG: &str = r#"{"uri":"spotify:track:abc","entity_type":"track","decorations":{"identity":{"name":"My Song"},"visual_identity":{"cover":[{"url":"https://i.scdn.co/image/1","size":"large"}]},"parent":{"entity":{"uri":"spotify:album:al","entity_type":"album","decorations":{"identity":{"name":"Album"}}}},"creators":[{"entity":{"uri":"spotify:artist:ar","entity_type":"artist","decorations":{"identity":{"name":"Artist"}}}}],"playback":{"duration_ms":210000,"content_ratings":["explicit"]}}}"#;

    #[test]
    fn follows_the_player() {
        let mut n = Now::default();
        assert!(matches!(n.take(r#"{"type":"auth_state","logged_in":true,"is_active":true,"device_name":"x"}"#)[..], [Event::LoggedIn(true)]));
        let ts = now_ms() - 1000;
        let state = format!(r#"{{"type":"playback_state","status":"playing","audio_quality":{{"tier":"lossless","source_bit_depth":24}},"item":{SONG},"position":{{"position_ms":45000,"timestamp_ms":{ts},"speed":1.0}},"volume":65,"is_active":true}}"#);
        let ev = n.take(&state);
        assert!(matches!(ev[0], Event::Volume(65)));
        assert!(matches!(&ev[1], Event::Quality(q) if q == "Lossless, 24-bit"));
        let Event::State(t, pos, paused) = &ev[2] else { panic!() };
        assert!((46_000..47_000).contains(pos) && !paused);
        assert_eq!((t.id.as_str(), t.name.as_str(), t.artists[0].name.as_str(), t.duration_ms, t.explicit), ("abc", "My Song", "Artist", 210_000, true));
        assert_eq!((t.album.as_ref().unwrap().name.as_str(), t.image(300)), ("Album", Some("https://i.scdn.co/image/1")));
        // Paused: the position stays where it got to.
        assert!(matches!(n.take(r#"{"type":"playback_changed","status":"paused"}"#)[..], [Event::State(_, p, true)] if p >= 46_000));
        // Playback moved to another device: not playing here any more.
        n.take(r#"{"type":"playback_changed","status":"playing"}"#);
        assert!(matches!(n.take(r#"{"type":"device_changed","is_active":false}"#)[..], [Event::State(_, _, true)]));
        assert!(n.take("not json").is_empty() && n.take(r#"{"type":"command_result","command":"pause"}"#).is_empty());
        ACTIVE.store(false, Ordering::Relaxed);
    }

    #[test]
    fn quality_lines_replace_only_themselves() {
        let old = "a.b=1\naudio.play_bitrate_enumeration=2\n";
        assert_eq!(with_quality("audio.play_bitrate_non_metered_migrated=true\n", 0, true), "");
        assert_eq!(with_quality("audio.play_bitrate_non_metered_migrated=true\n", 0, false), "audio.play_bitrate_non_metered_migrated=true\n");
        assert_eq!(with_quality(old, 5, false), "a.b=1\naudio.play_bitrate_enumeration=5\naudio.play_bitrate_non_metered_enumeration=5\n");
        assert_eq!(with_quality(old, 0, false), "a.b=1\n");
        assert_eq!(with_quality(&with_quality(old, 5, false), 5, false), with_quality(old, 5, false));
    }

    #[test]
    fn log_lines_and_keys() {
        assert_eq!(plain("2026-12-29 16:10:57.226: Error: no luck"), "no luck");
        assert_eq!(plain("Error: API key setup is incomplete."), "API key setup is incomplete.");
        assert!(save_key("two words").is_err() && save_key("").is_err());
    }
}
