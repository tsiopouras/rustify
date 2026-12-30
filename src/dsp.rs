//! Sound for everything Rustify decodes itself (Free mode, the YouTube bridge, your files):
//! a 10-band equalizer, karaoke (singer reduced), volume levelling, sample-accurate fades
//! for crossfading, and a tap that feeds the visualizer.

use parking_lot::{Mutex, RwLock};
use rodio::source::SeekError;
use rodio::{ChannelCount, SampleRate, Source};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;

/// Equalizer band centres (Hz).
pub const BANDS: [f32; 10] = [31.0, 62.0, 125.0, 250.0, 500.0, 1000.0, 2000.0, 4000.0, 8000.0, 16000.0];

/// Presets: name and gains (dB) per band.
pub const PRESETS: [(&str, [f32; 10]); 7] = [
    ("Flat", [0.0; 10]),
    ("Bass boost", [6.0, 5.0, 4.0, 2.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0]),
    ("Treble boost", [0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 2.5, 4.0, 5.0, 6.0]),
    ("Vocal", [-2.0, -2.0, -1.0, 1.0, 3.0, 4.0, 3.0, 1.0, 0.0, -1.0]),
    ("Rock", [4.0, 3.0, 2.0, 0.0, -1.0, 0.0, 2.0, 3.0, 4.0, 4.0]),
    ("Electronic", [5.0, 4.0, 1.0, 0.0, -2.0, 1.0, 0.0, 1.0, 4.0, 5.0]),
    ("Acoustic", [2.0, 2.0, 1.0, 1.0, 2.0, 2.0, 3.0, 3.0, 2.0, 1.0]),
];

/// Settings shared with the audio thread.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FxSettings {
    pub eq_on: bool,
    pub eq: [f32; 10],
    pub karaoke: bool,
}

impl Default for FxSettings {
    fn default() -> Self {
        Self { eq_on: false, eq: [0.0; 10], karaoke: false }
    }
}

/// Shared between the UI and every playing song.
#[derive(Default)]
pub struct Shared {
    pub settings: RwLock<FxSettings>,
    /// Bumped on every settings change, so filters recompute only then.
    pub version: AtomicU64,
    /// The most recent mono samples, for the visualizer.
    pub viz: Mutex<VizBuf>,
}

impl Shared {
    pub fn set(&self, s: FxSettings) {
        *self.settings.write() = s;
        self.version.fetch_add(1, Ordering::Relaxed);
    }
}

pub const VIZ_LEN: usize = 2048;

pub struct VizBuf {
    pub samples: Vec<f32>,
    pub write: usize,
    pub rate: u32,
}

impl Default for VizBuf {
    fn default() -> Self {
        Self { samples: vec![0.0; VIZ_LEN], write: 0, rate: 44_100 }
    }
}

impl VizBuf {
    /// The last `n` samples, oldest first.
    pub fn latest(&self, n: usize) -> Vec<f32> {
        let n = n.min(VIZ_LEN);
        (0..n).map(|i| self.samples[(self.write + VIZ_LEN - n + i) % VIZ_LEN]).collect()
    }
}

/// When a song fades out (crossfade), counted in frames from its start.
#[derive(Default)]
pub struct FadeOut {
    /// u64::MAX = not fading.
    pub start: AtomicU64,
    pub len: AtomicU64,
}

impl FadeOut {
    pub fn new() -> Arc<Self> {
        Arc::new(Self { start: AtomicU64::new(u64::MAX), len: AtomicU64::new(1) })
    }
}

/// RBJ peaking-EQ biquad.
#[derive(Clone, Copy, Default)]
struct Biquad {
    b0: f32,
    b1: f32,
    b2: f32,
    a1: f32,
    a2: f32,
    z1: f32,
    z2: f32,
}

impl Biquad {
    fn peaking(freq: f32, gain_db: f32, rate: f32) -> Self {
        let q = 1.1;
        let a = 10f32.powf(gain_db / 40.0);
        let w = 2.0 * std::f32::consts::PI * (freq / rate).min(0.49);
        let alpha = w.sin() / (2.0 * q);
        let a0 = 1.0 + alpha / a;
        Self {
            b0: (1.0 + alpha * a) / a0,
            b1: -2.0 * w.cos() / a0,
            b2: (1.0 - alpha * a) / a0,
            a1: -2.0 * w.cos() / a0,
            a2: (1.0 - alpha / a) / a0,
            z1: 0.0,
            z2: 0.0,
        }
    }

    #[inline]
    fn run(&mut self, x: f32) -> f32 {
        let y = self.b0 * x + self.z1;
        self.z1 = self.b1 * x - self.a1 * y + self.z2;
        self.z2 = self.b2 * x - self.a2 * y;
        y
    }

    /// RBJ low-pass / high-pass, Butterworth (Q = 0.707).
    fn pass(freq: f32, rate: f32, high: bool) -> Self {
        let w = 2.0 * std::f32::consts::PI * (freq / rate).min(0.49);
        let alpha = w.sin() / (2.0 * std::f32::consts::FRAC_1_SQRT_2);
        let c = w.cos();
        let a0 = 1.0 + alpha;
        let (b0, b1) = if high { ((1.0 + c) / 2.0, -(1.0 + c)) } else { ((1.0 - c) / 2.0, 1.0 - c) };
        Self { b0: b0 / a0, b1: b1 / a0, b2: b0 / a0, a1: -2.0 * c / a0, a2: (1.0 - alpha) / a0, z1: 0.0, z2: 0.0 }
    }

    /// New coefficients, same state (no click when a slider moves).
    fn retune(&mut self, other: Biquad) {
        let (z1, z2) = (self.z1, self.z2);
        *self = other;
        self.z1 = z1;
        self.z2 = z2;
    }
}

const KARAOKE_LOW: f32 = 150.0;
const KARAOKE_HIGH: f32 = 8000.0;
/// How much of the centre's voice range karaoke takes away.
const KARAOKE_DEPTH: f32 = 0.9;

/// Soft limiter: transparent below 0.9, rounds off peaks above.
#[inline]
fn limit(x: f32) -> f32 {
    let a = x.abs();
    if a <= 0.9 { x } else { x.signum() * (0.9 + 0.1 * ((a - 0.9) / 0.1).tanh()) }
}

/// The effects chain around a decoded song.
pub struct Fx<S: Source> {
    inner: S,
    channels: usize,
    rate: u32,
    shared: Arc<Shared>,
    seen: u64,
    filters: Vec<[Biquad; 10]>,
    /// Karaoke: each channel's bass (below 150 Hz) and air (above 8 kHz), which are kept, and the
    /// voice range's running power: left, right and shared.
    kar_low: [Biquad; 2],
    kar_high: [Biquad; 2],
    kar_power: [f32; 3],
    kar_smooth: f32,
    settings: FxSettings,
    /// Volume levelling for this song (1.0 = off).
    gain: f32,
    /// Fade-in length in frames (0 = none) and the fade-out control.
    fade_in: u64,
    fade_out: Arc<FadeOut>,
    frame_no: u64,
    frame: [f32; 8],
    out_at: usize,
    viz: [f32; 256],
    viz_len: usize,
    done: bool,
}

impl<S: Source> Fx<S> {
    pub fn new(inner: S, shared: Arc<Shared>, gain: f32, fade_in: Duration, fade_out: Arc<FadeOut>) -> Self {
        let channels = (inner.channels().get() as usize).clamp(1, 8);
        let rate = inner.sample_rate().get();
        shared.viz.lock().rate = rate;
        let mut fx = Self {
            inner,
            channels,
            rate,
            shared,
            seen: u64::MAX,
            filters: vec![[Biquad::default(); 10]; channels],
            kar_low: [Biquad::pass(KARAOKE_LOW, rate as f32, false); 2],
            kar_high: [Biquad::pass(KARAOKE_HIGH, rate as f32, true); 2],
            kar_power: [0.0; 3],
            // About 60 ms: fast enough to follow a singer, slow enough not to pump.
            kar_smooth: 1.0 - (-1.0 / (0.06 * rate as f32)).exp(),
            settings: FxSettings::default(),
            gain,
            fade_in: (fade_in.as_secs_f32() * rate as f32) as u64,
            fade_out,
            frame_no: 0,
            frame: [0.0; 8],
            out_at: usize::MAX,
            viz: [0.0; 256],
            viz_len: 0,
            done: false,
        };
        fx.refresh(true);
        fx
    }

    fn refresh(&mut self, force: bool) {
        let v = self.shared.version.load(Ordering::Relaxed);
        if v == self.seen && !force {
            return;
        }
        self.seen = v;
        self.settings = *self.shared.settings.read();
        for ch in &mut self.filters {
            for (i, f) in ch.iter_mut().enumerate() {
                f.retune(Biquad::peaking(BANDS[i], self.settings.eq[i], self.rate as f32));
            }
        }
    }

    /// Read and process one whole frame (one sample per channel).
    fn next_frame(&mut self) -> bool {
        if self.frame_no % 1024 == 0 {
            self.refresh(false);
        }
        for c in 0..self.channels {
            match self.inner.next() {
                Some(s) => self.frame[c] = s,
                None => return false,
            }
        }
        // Karaoke: lead vocals sit in the centre (the same in both channels) and in the voice range.
        // Take away the voice range's shared part, as much as the two channels really match right
        // now: a centred singer goes, a guitar on one side stays. Bass and air are split off
        // subtractively and never touched, so nothing is phase-flipped or hollowed out.
        if self.settings.karaoke && self.channels >= 2 {
            let mut voice = [0.0f32; 2];
            for c in 0..2 {
                let x = self.frame[c];
                let low = self.kar_low[c].run(x);
                let high = self.kar_high[c].run(x - low);
                voice[c] = x - low - high;
            }
            let k = self.kar_smooth;
            let p = &mut self.kar_power;
            p[0] += k * (voice[0] * voice[0] - p[0]);
            p[1] += k * (voice[1] * voice[1] - p[1]);
            p[2] += k * (voice[0] * voice[1] - p[2]);
            let shared = (p[2] / p[0].max(p[1]).max(1e-9)).clamp(0.0, 1.0);
            let centre = (voice[0] + voice[1]) * 0.5 * shared * KARAOKE_DEPTH;
            self.frame[0] -= centre;
            self.frame[1] -= centre;
        }
        let mut env = self.gain;
        if self.fade_in > 0 && self.frame_no < self.fade_in {
            env *= self.frame_no as f32 / self.fade_in as f32;
        }
        let start = self.fade_out.start.load(Ordering::Relaxed);
        if self.frame_no >= start {
            let len = self.fade_out.len.load(Ordering::Relaxed).max(1);
            let k = (self.frame_no - start) as f32 / len as f32;
            if k >= 1.0 {
                return false;
            }
            env *= 1.0 - k;
        }
        let mut mono = 0.0;
        for c in 0..self.channels {
            let mut x = self.frame[c];
            if self.settings.eq_on {
                for f in &mut self.filters[c] {
                    x = f.run(x);
                }
            }
            x = limit(x * env);
            self.frame[c] = x;
            mono += x;
        }
        self.viz[self.viz_len] = mono / self.channels as f32;
        self.viz_len += 1;
        if self.viz_len == self.viz.len() {
            self.flush_viz();
        }
        self.frame_no += 1;
        true
    }

    fn flush_viz(&mut self) {
        let mut v = self.shared.viz.lock();
        for &s in &self.viz[..self.viz_len] {
            let w = v.write;
            v.samples[w] = s;
            v.write = (w + 1) % VIZ_LEN;
        }
        self.viz_len = 0;
    }
}

impl<S: Source> Iterator for Fx<S> {
    type Item = f32;

    fn next(&mut self) -> Option<f32> {
        if self.done {
            return None;
        }
        if self.out_at >= self.channels {
            // A damaged file the decoder trips over ends the song, not the app.
            if !crate::data::guarded(|| self.next_frame()).unwrap_or(false) {
                self.done = true;
                return None;
            }
            self.out_at = 0;
        }
        let s = self.frame[self.out_at];
        self.out_at += 1;
        Some(s)
    }
}

impl<S: Source> Source for Fx<S> {
    fn current_span_len(&self) -> Option<usize> {
        self.inner.current_span_len()
    }
    fn channels(&self) -> ChannelCount {
        self.inner.channels()
    }
    fn sample_rate(&self) -> SampleRate {
        self.inner.sample_rate()
    }
    fn total_duration(&self) -> Option<Duration> {
        self.inner.total_duration()
    }
    fn try_seek(&mut self, pos: Duration) -> Result<(), SeekError> {
        self.inner.try_seek(pos)?;
        self.frame_no = (pos.as_secs_f64() * self.rate as f64) as u64;
        self.out_at = usize::MAX;
        for f in self.kar_low.iter_mut().chain(self.kar_high.iter_mut()) {
            f.z1 = 0.0;
            f.z2 = 0.0;
        }
        self.kar_power = [0.0; 3];
        for ch in &mut self.filters {
            for f in ch.iter_mut() {
                f.z1 = 0.0;
                f.z2 = 0.0;
            }
        }
        Ok(())
    }
}

/// Volume levelling: a gain that brings the song's loudness (RMS of its first 45 s, quiet
/// parts ignored) to a common level. Returns 1.0 if it can't be measured.
pub fn level_gain(media: &crate::free::Media) -> f32 {
    let Some(dec) = media.open().ok().and_then(|r| rodio::Decoder::new(r).ok()) else { return 1.0 };
    let rate = dec.sample_rate().get() as usize * dec.channels().get() as usize;
    let (mut sum, mut n) = (0f64, 0usize);
    let mut block = (0f64, 0usize);
    for s in dec.take(rate * 45) {
        block.0 += (s * s) as f64;
        block.1 += 1;
        if block.1 == 4096 {
            let ms = block.0 / 4096.0;
            // Skip near-silence (intros, gaps) so it doesn't make songs louder than they are.
            if ms > 1e-5 {
                sum += block.0;
                n += 4096;
            }
            block = (0.0, 0);
        }
    }
    if n == 0 {
        return 1.0;
    }
    let rms = (sum / n as f64).sqrt() as f32;
    (0.16 / rms.max(1e-4)).clamp(0.35, 2.5)
}

/// In-place radix-2 FFT of `re`/`im` (length a power of two).
pub fn fft(re: &mut [f32], im: &mut [f32]) {
    let n = re.len();
    let mut j = 0;
    for i in 1..n {
        let mut bit = n >> 1;
        while j & bit != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j |= bit;
        if i < j {
            re.swap(i, j);
            im.swap(i, j);
        }
    }
    let mut len = 2;
    while len <= n {
        let ang = -2.0 * std::f32::consts::PI / len as f32;
        for start in (0..n).step_by(len) {
            for k in 0..len / 2 {
                let (wr, wi) = ((ang * k as f32).cos(), (ang * k as f32).sin());
                let (a, b) = (start + k, start + k + len / 2);
                let (xr, xi) = (re[b] * wr - im[b] * wi, re[b] * wi + im[b] * wr);
                re[b] = re[a] - xr;
                im[b] = im[a] - xi;
                re[a] += xr;
                im[a] += xi;
            }
        }
        len <<= 1;
    }
}

/// `bands` log-spaced levels (0..1) from the latest samples, for the visualizer bars.
pub fn spectrum(samples: &[f32], rate: u32, bands: usize) -> Vec<f32> {
    let n = samples.len().next_power_of_two().min(2048);
    let mut re: Vec<f32> = (0..n).map(|i| samples.get(i).copied().unwrap_or(0.0) * (0.5 - 0.5 * (2.0 * std::f32::consts::PI * i as f32 / n as f32).cos())).collect();
    let mut im = vec![0.0; n];
    fft(&mut re, &mut im);
    let bin_hz = rate as f32 / n as f32;
    (0..bands)
        .map(|b| {
            let lo = 40.0 * (16_000f32 / 40.0).powf(b as f32 / bands as f32);
            let hi = 40.0 * (16_000f32 / 40.0).powf((b + 1) as f32 / bands as f32);
            let (i0, i1) = ((lo / bin_hz) as usize, ((hi / bin_hz) as usize).max(lo as usize / bin_hz as usize + 1));
            let mut peak = 0f32;
            for i in i0.max(1)..i1.min(n / 2) {
                peak = peak.max((re[i] * re[i] + im[i] * im[i]).sqrt());
            }
            // To decibels, then 0..1 over a 60 dB range.
            let db = 20.0 * (peak / (n as f32 / 4.0)).max(1e-6).log10();
            ((db + 60.0) / 60.0).clamp(0.0, 1.0)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fft_finds_a_sine() {
        let n = 1024;
        let rate = 8000.0;
        let freq = 1000.0;
        let mut re: Vec<f32> = (0..n).map(|i| (2.0 * std::f32::consts::PI * freq * i as f32 / rate).sin()).collect();
        let mut im = vec![0.0; n];
        fft(&mut re, &mut im);
        let mag: Vec<f32> = (0..n / 2).map(|i| (re[i] * re[i] + im[i] * im[i]).sqrt()).collect();
        let peak = mag.iter().enumerate().max_by(|a, b| a.1.total_cmp(b.1)).unwrap().0;
        assert_eq!(peak, (freq / rate * n as f32) as usize);
    }

    #[test]
    fn eq_boosts_its_band() {
        // A +12 dB band at 1 kHz should raise a 1 kHz tone by ~4x in amplitude.
        let rate = 44_100.0;
        let mut f = Biquad::peaking(1000.0, 12.0, rate);
        let mut peak = 0f32;
        for i in 0..44_100 {
            let y = f.run((2.0 * std::f32::consts::PI * 1000.0 * i as f32 / rate).sin());
            if i > 4000 {
                peak = peak.max(y.abs());
            }
        }
        assert!((3.6..4.4).contains(&peak), "{peak}");
        // …and leave a far-away tone almost alone.
        let mut f = Biquad::peaking(1000.0, 12.0, rate);
        let mut far = 0f32;
        for i in 0..44_100 {
            let y = f.run((2.0 * std::f32::consts::PI * 60.0 * i as f32 / rate).sin());
            if i > 4000 {
                far = far.max(y.abs());
            }
        }
        assert!((0.95..1.2).contains(&far), "{far}");
    }

    #[test]
    fn limiter_and_karaoke() {
        assert_eq!(limit(0.5), 0.5);
        assert!(limit(3.0) <= 1.0 && limit(3.0) > 0.95 && limit(0.95) < 0.95);
        // Karaoke: a centred 1 kHz voice drops to a tenth; a centred 60 Hz bass and anything only
        // on one side pass at full level.
        let run = |f: f32, l_gain: f32, r_gain: f32| -> (f32, f32) {
            let rate = 44_100.0;
            let n = 44_100;
            let mut buf = Vec::with_capacity(n * 2);
            for i in 0..n {
                let x = (2.0 * std::f32::consts::PI * f * i as f32 / rate).sin() * 0.5;
                buf.push(x * l_gain);
                buf.push(x * r_gain);
            }
            let src = rodio::buffer::SamplesBuffer::new(std::num::NonZero::new(2).unwrap(), std::num::NonZero::new(44_100).unwrap(), buf);
            let shared = Arc::new(Shared::default());
            shared.set(FxSettings { karaoke: true, ..Default::default() });
            let out: Vec<f32> = Fx::new(src, shared, 1.0, Duration::ZERO, FadeOut::new()).collect();
            // Peak of each channel over the second half (after the filters settle).
            let peak = |ch: usize| out.iter().skip(n).skip(ch).step_by(2).fold(0f32, |m, s| m.max(s.abs()));
            (peak(0), peak(1))
        };
        let (voice, _) = run(1000.0, 1.0, 1.0);
        assert!(voice < 0.1, "voice {voice}");
        let (bass, _) = run(60.0, 1.0, 1.0);
        assert!(bass > 0.4, "bass {bass}");
        let (left, right) = run(1000.0, 1.0, 0.0);
        assert!(left > 0.45 && right < 0.01, "left-only {left} {right}");
    }
}
