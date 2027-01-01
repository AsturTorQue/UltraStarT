//! Microphone input with live pitch detection, to sing along and check the notes.
//! Linux: the system recorder (PipeWire / PulseAudio / ALSA) piped as raw float samples.
//! Windows/macOS: native audio input (cpal).

use crate::i18n::t;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use std::time::Instant;

pub const MIC_SR: u32 = 16000;
const WIN: usize = 1024;
const HOP: usize = 160; // 10 ms

/// One pitch reading: when it was heard, MIDI pitch (None = no clear voice) and level (dB).
#[derive(Clone, Copy, Debug)]
pub struct Reading {
    pub at: Instant,
    pub midi: Option<f32>,
    pub db: f32,
}

/// How a microphone is tuned, changed live while it listens: gain (dB, how much louder the
/// sound is made), gate (dB, how loud it must be to count as singing: lower = more sensitive)
/// and which channel of the input to listen to.
pub struct MicSettings {
    gain: AtomicU32,
    gate: AtomicU32,
    channel: AtomicU32,
    /// the input brings the same sound on both channels (or only one): it can't be split
    mono: AtomicBool,
    /// loudest sample heard so far on the left and right channels (f32 bits): a side that stays
    /// in total silence while the other one sings is not arriving at all
    peaks: [AtomicU32; 2],
}

/// Which channel of a stereo input is this player's: both mixed, only the left one or only the
/// right one. A two-microphone adapter (like SingStar's) is one stereo input with one
/// microphone on each side.
pub const CH_BOTH: u8 = 0;
pub const CH_LEFT: u8 = 1;
pub const CH_RIGHT: u8 = 2;

/// One sample of a frame of `n` channels (read with `at`): the chosen channel, or all mixed.
pub fn pick_by(n: usize, sel: u8, at: impl Fn(usize) -> f32) -> f32 {
    match sel {
        CH_LEFT if n > 0 => at(0),
        CH_RIGHT if n > 1 => at(1),
        CH_RIGHT if n == 1 => at(0),
        _ if n == 0 => 0.0,
        _ => (0..n).map(at).sum::<f32>() / n as f32,
    }
}

/// The same for a frame of floats.
pub fn pick(frame: &[f32], sel: u8) -> f32 {
    pick_by(frame.len(), sel, |i| frame[i])
}

pub const DEFAULT_GATE_DB: f32 = -55.0;

impl Default for MicSettings {
    fn default() -> Self {
        MicSettings::new(0.0, DEFAULT_GATE_DB)
    }
}

impl MicSettings {
    pub fn new(gain_db: f32, gate_db: f32) -> Self {
        let s = MicSettings { gain: AtomicU32::new(0), gate: AtomicU32::new(0), channel: AtomicU32::new(CH_BOTH as u32), mono: AtomicBool::new(false), peaks: [AtomicU32::new(0), AtomicU32::new(0)] };
        s.set(gain_db, gate_db);
        s
    }

    pub fn with_channel(self, ch: u8) -> Self {
        self.set_channel(ch);
        self
    }

    pub fn set_channel(&self, ch: u8) {
        self.channel.store(ch.min(CH_RIGHT) as u32, Ordering::Relaxed);
    }

    pub fn channel(&self) -> u8 {
        self.channel.load(Ordering::Relaxed) as u8
    }

    /// The input comes in mono (one channel, or the same sound on both): the two microphones
    /// of an adapter can't be told apart.
    pub fn is_mono(&self) -> bool {
        self.mono.load(Ordering::Relaxed)
    }

    /// Look at `frames` frames of `n` channels (sample `at(frame, channel)`) to see whether
    /// the left and right channels really differ. Silence decides nothing.
    pub fn watch_channels(&self, n: usize, frames: usize, at: impl Fn(usize, usize) -> f32) {
        if n < 2 {
            self.mono.store(true, Ordering::Relaxed);
            return;
        }
        let (mut differ, mut loud, mut pl, mut pr) = (false, false, 0f32, 0f32);
        for f in 0..frames {
            let (a, b) = (at(f, 0), at(f, 1));
            differ |= (a - b).abs() > 1e-5;
            loud |= a.abs() > 0.003;
            pl = pl.max(a.abs());
            pr = pr.max(b.abs());
        }
        if differ {
            self.mono.store(false, Ordering::Relaxed);
        } else if loud {
            self.mono.store(true, Ordering::Relaxed);
        }
        for (slot, v) in self.peaks.iter().zip([pl, pr]) {
            if v.is_finite() && v > f32::from_bits(slot.load(Ordering::Relaxed)) {
                slot.store(v.to_bits(), Ordering::Relaxed);
            }
        }
    }

    /// The side of a stereo input (CH_LEFT or CH_RIGHT) that has stayed in total silence while
    /// the other one has had real sound: its microphone isn't arriving (balance at zero in the
    /// system, an enhancement that drops it, or the microphone unplugged or switched off).
    pub fn silent_side(&self) -> Option<u8> {
        let [l, r] = [0, 1].map(|i| f32::from_bits(self.peaks[i].load(Ordering::Relaxed)));
        const SOUND: f32 = 0.05;
        const NOTHING: f32 = 0.0002;
        if l > SOUND && r < NOTHING {
            Some(CH_RIGHT)
        } else if r > SOUND && l < NOTHING {
            Some(CH_LEFT)
        } else {
            None
        }
    }

    pub fn set(&self, gain_db: f32, gate_db: f32) {
        self.gain.store(10f32.powf(gain_db / 20.0).to_bits(), Ordering::Relaxed);
        self.gate.store(gate_db.to_bits(), Ordering::Relaxed);
    }

    fn gain(&self) -> f32 {
        f32::from_bits(self.gain.load(Ordering::Relaxed))
    }

    /// How loud (dB) it must be to count as singing.
    pub fn gate_db(&self) -> f32 {
        self.gate()
    }

    fn gate(&self) -> f32 {
        f32::from_bits(self.gate.load(Ordering::Relaxed))
    }
}

pub struct Mic {
    pub rx: Receiver<Reading>,
    pub settings: Arc<MicSettings>,
    stop: Arc<AtomicBool>,
    #[cfg(target_os = "linux")]
    child: Option<std::process::Child>,
    #[cfg(not(target_os = "linux"))]
    _stream: Option<cpal::Stream>,
    pub source: String,
}

impl Drop for Mic {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        #[cfg(target_os = "linux")]
        if let Some(mut c) = self.child.take() {
            let _ = c.kill();
            let _ = c.wait();
        }
    }
}

/// Turns a stream of samples (16 kHz mono) into pitch readings.
pub struct Tracker {
    buf: Vec<f32>,
    since: usize,
    tx: Sender<Reading>,
    settings: Arc<MicSettings>,
}

impl Tracker {
    pub fn new(tx: Sender<Reading>, settings: Arc<MicSettings>) -> Self {
        Tracker { buf: Vec::with_capacity(WIN * 2), since: 0, tx, settings }
    }
    pub fn push(&mut self, samples: &[f32]) -> bool {
        let gain = self.settings.gain();
        for &s in samples {
            self.buf.push((s * gain).clamp(-1.0, 1.0));
            if self.buf.len() > WIN * 8 {
                self.buf.drain(..self.buf.len() - WIN);
            }
            self.since += 1;
            if self.since >= HOP && self.buf.len() >= WIN {
                self.since = 0;
                let (midi, db) = yin_gate(&self.buf[self.buf.len() - WIN..], self.settings.gate());
                if self.tx.send(Reading { at: Instant::now(), midi, db }).is_err() {
                    return false;
                }
            }
        }
        true
    }
}

/// Pitch of one 1024-sample frame at 16 kHz (YIN). Returns (MIDI, dB).
#[cfg_attr(not(test), allow(dead_code))]
pub fn yin(x: &[f32]) -> (Option<f32>, f32) {
    yin_gate(x, DEFAULT_GATE_DB)
}

/// The same, with sounds quieter than `gate` dB taken as silence.
pub fn yin_gate(x: &[f32], gate: f32) -> (Option<f32>, f32) {
    let e: f32 = x.iter().map(|v| v * v).sum::<f32>() / x.len() as f32;
    let db = 10.0 * (e + 1e-12).log10();
    if db < gate {
        return (None, db);
    }
    let w = 512usize;
    let tau_min = (MIC_SR as f32 / 1100.0) as usize;
    let tau_max = ((MIC_SR as f32 / 65.0) as usize).min(x.len() - w - 1);
    let mut d = vec![0.0f32; tau_max + 2];
    for tau in 1..=tau_max + 1 {
        let mut s = 0.0f32;
        for j in 0..w {
            let v = x[j] - x[j + tau];
            s += v * v;
        }
        d[tau] = s;
    }
    // cumulative mean normalised difference
    let mut run = 0.0f32;
    let mut cm = vec![1.0f32; tau_max + 2];
    for tau in 1..=tau_max + 1 {
        run += d[tau];
        cm[tau] = if run > 0.0 { d[tau] * tau as f32 / run } else { 1.0 };
    }
    let mut best = None;
    let mut tau = tau_min;
    while tau <= tau_max {
        if cm[tau] < 0.15 {
            while tau < tau_max && cm[tau + 1] < cm[tau] {
                tau += 1;
            }
            best = Some(tau);
            break;
        }
        tau += 1;
    }
    let Some(tau) = best else { return (None, db) };
    // parabolic interpolation
    let (a, b, c) = (cm[tau - 1], cm[tau], cm[tau + 1]);
    let den = a + c - 2.0 * b;
    let shift = if den.abs() > 1e-9 { 0.5 * (a - c) / den } else { 0.0 };
    let period = tau as f32 + shift.clamp(-1.0, 1.0);
    let hz = MIC_SR as f32 / period;
    (Some(69.0 + 12.0 * (hz / 440.0).log2()), db)
}

/// An audio input the person can choose (microphone, USB interface…).
#[derive(Clone, Debug, PartialEq)]
pub struct InputDevice {
    /// what is passed to the recorder / searched for
    pub id: String,
    /// what is shown
    pub name: String,
}

/// Parse `pactl list sources` (in English): inputs, without the "monitor" of each output.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub fn parse_pactl_sources(text: &str) -> Vec<InputDevice> {
    let mut out = vec![];
    let mut name: Option<String> = None;
    for line in text.lines() {
        let l = line.trim();
        if let Some(v) = l.strip_prefix("Name:") {
            name = Some(v.trim().to_string());
        } else if let Some(v) = l.strip_prefix("Description:") {
            if let Some(id) = name.take() {
                if !id.ends_with(".monitor") {
                    out.push(InputDevice { id, name: v.trim().to_string() });
                }
            }
        }
    }
    out
}

/// Which input the system uses by default (its id in `list_inputs`), if it says so.
pub fn default_input() -> Option<String> {
    #[cfg(target_os = "linux")]
    {
        let o = std::process::Command::new("pactl").arg("get-default-source").output().ok().filter(|o| o.status.success())?;
        Some(String::from_utf8_lossy(&o.stdout).trim().to_string()).filter(|s| !s.is_empty())
    }
    #[cfg(not(target_os = "linux"))]
    {
        use cpal::traits::{DeviceTrait, HostTrait};
        cpal::default_host().default_input_device().and_then(|d| d.name().ok())
    }
}

/// The audio inputs of this computer (empty if they can't be listed: the default one is used).
pub fn list_inputs() -> Vec<InputDevice> {
    #[cfg(target_os = "linux")]
    {
        std::process::Command::new("pactl")
            .args(["list", "sources"])
            .env("LC_ALL", "C")
            .output()
            .ok()
            .filter(|o| o.status.success())
            .map(|o| parse_pactl_sources(&String::from_utf8_lossy(&o.stdout)))
            .unwrap_or_default()
    }
    #[cfg(not(target_os = "linux"))]
    {
        use cpal::traits::{DeviceTrait, HostTrait};
        cpal::default_host()
            .input_devices()
            .map(|it| it.filter_map(|d| d.name().ok()).map(|n| InputDevice { id: n.clone(), name: n }).collect())
            .unwrap_or_default()
    }
}

impl Mic {
    /// Start listening to the chosen input ("" = the system's default microphone).
    pub fn start(device: &str, settings: Arc<MicSettings>) -> Result<Mic, String> {
        #[cfg(target_os = "linux")]
        {
            let rate = MIC_SR.to_string();
            let mut parec = vec!["--raw".into(), "--format=float32le".to_string(), format!("--rate={rate}"), "--channels=2".into(), "--latency-msec=20".into()];
            let mut pw = vec!["--rate".to_string(), rate.clone(), "--channels".into(), "2".into(), "--format".into(), "f32".into()];
            if !device.is_empty() {
                parec.push(format!("--device={device}"));
                pw.push("--target".into());
                pw.push(device.into());
            }
            pw.push("-".into());
            let mut candidates: Vec<(&str, Vec<String>)> = vec![("parec", parec), ("pw-record", pw)];
            if device.is_empty() {
                candidates.push(("arecord", vec!["-q".into(), "-f".into(), "FLOAT_LE".into(), "-r".into(), rate, "-c".into(), "2".into(), "-t".into(), "raw".into()]));
            }
            for (cmd, args) in candidates {
                let mut c = std::process::Command::new(cmd);
                c.args(&args);
                // two channels, so a two-microphone adapter can be split (a mono microphone
                // comes in on both)
                if let Ok(m) = Self::start_with(c, cmd, settings.clone(), 2) {
                    return Ok(m);
                }
            }
            Err(t("No se pudo abrir el micrófono (se necesita parec, pw-record o arecord)").into())
        }
        #[cfg(not(target_os = "linux"))]
        {
            native_start(device, settings)
        }
    }

    /// Read raw 32-bit float samples at 16 kHz, `channels` interleaved, from a program's output.
    #[cfg(target_os = "linux")]
    pub fn start_with(mut c: std::process::Command, name: &str, settings: Arc<MicSettings>, channels: usize) -> Result<Mic, String> {
        use std::io::Read;
        c.stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::null()).stdin(std::process::Stdio::null());
        let mut child = c.spawn().map_err(|e| e.to_string())?;
        let mut out = child.stdout.take().ok_or("stdout")?;
        // make sure it really produces sound data
        std::thread::sleep(std::time::Duration::from_millis(60));
        if let Ok(Some(_)) = child.try_wait() {
            return Err(format!("{name} terminó"));
        }
        let (tx, rx) = channel();
        let stop = Arc::new(AtomicBool::new(false));
        let stop2 = stop.clone();
        let set2 = settings.clone();
        std::thread::spawn(move || {
            let mut tr = Tracker::new(tx, set2.clone());
            let mut bytes = [0u8; 4096];
            let mut rest: Vec<u8> = vec![];
            while !stop2.load(Ordering::Relaxed) {
                let n = match out.read(&mut bytes) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => n,
                };
                rest.extend_from_slice(&bytes[..n]);
                let whole = rest.len() / 4 * 4;
                // whole frames only: a sample of each channel
                let frame = 4 * channels.max(1);
                let whole = whole / frame * frame;
                let raw: Vec<f32> = rest[..whole].as_chunks::<4>().0.iter().map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]])).collect();
                rest.drain(..whole);
                let n = channels.max(1);
                set2.watch_channels(n, raw.len() / n, |f, c| raw[f * n + c]);
                let sel = set2.channel();
                let samples: Vec<f32> = raw.chunks(channels.max(1)).map(|f| pick(f, sel)).collect();
                if !tr.push(&samples) {
                    break;
                }
            }
        });
        Ok(Mic { rx, settings, stop, child: Some(child), source: name.to_string() })
    }
}

#[cfg(not(target_os = "linux"))]
fn native_start(device: &str, settings: Arc<MicSettings>) -> Result<Mic, String> {
    use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
    let host = cpal::default_host();
    let chosen = if device.is_empty() {
        None
    } else {
        host.input_devices().ok().and_then(|mut it| it.find(|d| d.name().map(|n| n == device).unwrap_or(false)))
    };
    let dev = chosen.or_else(|| host.default_input_device()).ok_or(t("No se encontró ningún micrófono"))?;
    let cfg = dev.default_input_config().map_err(|e| e.to_string())?;
    let ch = cfg.channels() as usize;
    let sr = cfg.sample_rate().0 as f64;
    let fmt = cfg.sample_format();
    let config: cpal::StreamConfig = cfg.into();
    let (tx, rx) = channel();
    let stop = Arc::new(AtomicBool::new(false));
    let tracker = std::sync::Mutex::new((Tracker::new(tx, settings.clone()), 0.0f64));
    let step = sr / MIC_SR as f64;
    // mono + simple resampling to 16 kHz
    let feed = move |frames: &mut dyn Iterator<Item = f32>| {
        let Ok(mut g) = tracker.lock() else { return };
        let (tr, pos) = &mut *g;
        let mut out = vec![];
        for v in frames {
            *pos += 1.0;
            if *pos >= step {
                *pos -= step;
                out.push(v);
            }
        }
        tr.push(&out);
    };
    let feed = Arc::new(std::sync::Mutex::new(feed));
    let err_fn = |e| eprintln!("mic: {e}");
    let stream = match fmt {
        cpal::SampleFormat::F32 => {
            let f = feed.clone();
            let sel = settings.clone();
            dev.build_input_stream(
                &config,
                move |data: &[f32], _: &cpal::InputCallbackInfo| {
                    sel.watch_channels(ch, data.len() / ch.max(1), |f, c| data[f * ch + c]);
                    let sel = sel.channel();
                    let mut it = data.chunks(ch).map(|c| pick(c, sel));
                    if let Ok(f) = f.lock() {
                        (f)(&mut it);
                    }
                },
                err_fn,
                None,
            )
        }
        cpal::SampleFormat::I16 => {
            let f = feed.clone();
            let sel = settings.clone();
            dev.build_input_stream(
                &config,
                move |data: &[i16], _: &cpal::InputCallbackInfo| {
                    sel.watch_channels(ch, data.len() / ch.max(1), |f, c| data[f * ch + c] as f32 / 32768.0);
                    let sel = sel.channel();
                    let mut it = data.chunks(ch).map(|c| pick_by(c.len(), sel, |i| c[i] as f32 / 32768.0));
                    if let Ok(f) = f.lock() {
                        (f)(&mut it);
                    }
                },
                err_fn,
                None,
            )
        }
        cpal::SampleFormat::U16 => {
            let f = feed.clone();
            let sel = settings.clone();
            dev.build_input_stream(
                &config,
                move |data: &[u16], _: &cpal::InputCallbackInfo| {
                    sel.watch_channels(ch, data.len() / ch.max(1), |f, c| (data[f * ch + c] as f32 - 32768.0) / 32768.0);
                    let sel = sel.channel();
                    let mut it = data.chunks(ch).map(|c| pick_by(c.len(), sel, |i| (c[i] as f32 - 32768.0) / 32768.0));
                    if let Ok(f) = f.lock() {
                        (f)(&mut it);
                    }
                },
                err_fn,
                None,
            )
        }
        other => return Err(format!("{other:?}")),
    }
    .map_err(|e| e.to_string())?;
    stream.play().map_err(|e| e.to_string())?;
    Ok(Mic { rx, settings, stop, _stream: Some(stream), source: dev.name().unwrap_or_default() })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn lists_inputs_without_monitors() {
        let text = "Source #1\n\tState: SUSPENDED\n\tName: alsa_output.pci.analog-stereo.monitor\n\tDescription: Monitor of Built-in Audio\nSource #2\n\tName: alsa_input.usb-Focusrite.analog-stereo\n\tDescription: Scarlett 2i2 USB\n\tDriver: x\nSource #3\n\tName: alsa_input.pci.analog-stereo\n\tDescription: Built-in Audio Analog Stereo\n";
        let v = parse_pactl_sources(text);
        assert_eq!(v.len(), 2);
        assert_eq!(v[0], InputDevice { id: "alsa_input.usb-Focusrite.analog-stereo".into(), name: "Scarlett 2i2 USB".into() });
        assert_eq!(v[1].name, "Built-in Audio Analog Stereo");
    }

    #[test]
    fn each_player_can_take_one_side_of_a_stereo_input() {
        // a SingStar adapter: the blue microphone on the left, the red one on the right
        let frame = [0.25f32, -0.75];
        assert_eq!(pick(&frame, CH_BOTH), -0.25);
        assert_eq!(pick(&frame, CH_LEFT), 0.25);
        assert_eq!(pick(&frame, CH_RIGHT), -0.75);
        // a mono microphone gives the same on any side
        assert_eq!(pick(&[0.5], CH_RIGHT), 0.5);
        assert_eq!(pick(&[], CH_LEFT), 0.0);
        assert_eq!(pick_by(2, CH_RIGHT, |i| [100i16, -200][i] as f32), -200.0);
        // a stereo input with the same sound on both sides is really mono; silence decides nothing
        let m = MicSettings::default();
        m.watch_channels(2, 3, |_, _| 0.0);
        assert!(!m.is_mono());
        m.watch_channels(2, 3, |f, _| 0.1 * f as f32);
        assert!(m.is_mono());
        m.watch_channels(2, 3, |f, c| if c == 0 { 0.1 * f as f32 } else { 0.0 });
        assert!(!m.is_mono());
        m.watch_channels(1, 3, |_, _| 0.0);
        assert!(m.is_mono());
        // one side sings and the other stays in total silence: that side isn't arriving
        let m = MicSettings::default();
        assert_eq!(m.silent_side(), None);
        m.watch_channels(2, 3, |_, c| if c == 1 { 0.3 } else { 0.0 });
        assert_eq!(m.silent_side(), Some(CH_LEFT));
        m.watch_channels(2, 3, |_, c| if c == 0 { 0.01 } else { 0.0 });
        assert_eq!(m.silent_side(), None);
        let s = MicSettings::default().with_channel(CH_RIGHT);
        assert_eq!(s.channel(), CH_RIGHT);
        s.set_channel(9);
        assert_eq!(s.channel(), CH_RIGHT);
    }

    #[test]
    fn yin_finds_a_sung_pitch() {
        for midi in [48.0f32, 57.0, 64.0, 69.0, 76.0] {
            let hz = 440.0 * 2f32.powf((midi - 69.0) / 12.0);
            let x: Vec<f32> = (0..WIN)
                .map(|i| {
                    let t = i as f32 / MIC_SR as f32;
                    0.3 * (2.0 * std::f32::consts::PI * hz * t).sin() + 0.15 * (4.0 * std::f32::consts::PI * hz * t).sin()
                })
                .collect();
            let (m, _) = yin(&x);
            assert!((m.unwrap() - midi).abs() < 0.2, "{midi} → {m:?}");
        }
        assert!(yin(&vec![0.0; WIN]).0.is_none());
    }

    #[test]
    fn the_gate_and_the_gain_change_what_is_heard() {
        // a quiet A4 (about −43 dB): heard normally, silence with a stricter gate
        let x: Vec<f32> = (0..WIN).map(|i| 0.01 * (2.0 * std::f32::consts::PI * 440.0 * i as f32 / MIC_SR as f32).sin()).collect();
        assert!(yin_gate(&x, -55.0).0.is_some());
        assert!(yin_gate(&x, -35.0).0.is_none());
        // +12 dB of gain makes it loud enough again
        let (tx, rx) = channel();
        let mut tr = Tracker::new(tx, Arc::new(MicSettings::new(12.0, -35.0)));
        let long: Vec<f32> = x.iter().cycle().take(WIN * 2).cloned().collect();
        tr.push(&long);
        let r: Vec<Reading> = rx.try_iter().collect();
        assert!(r.iter().any(|r| r.midi.is_some()), "{:?}", r.iter().map(|r| r.db).collect::<Vec<_>>());
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn reads_raw_float_stream_from_a_program() {
        // stand-in for the microphone: ffmpeg playing an A4 as raw floats
        if std::process::Command::new("ffmpeg").arg("-version").output().is_err() {
            return;
        }
        let mut c = std::process::Command::new("ffmpeg");
        c.args(["-loglevel", "error", "-re", "-f", "lavfi", "-i", "sine=frequency=440:duration=1", "-f", "f32le", "-ar", "16000", "-ac", "1", "-"]);
        let mic = Mic::start_with(c, "ffmpeg", Arc::new(MicSettings::default()), 1).unwrap();
        let mut got = vec![];
        let t0 = Instant::now();
        while t0.elapsed().as_secs_f32() < 2.5 {
            if let Ok(r) = mic.rx.recv_timeout(std::time::Duration::from_millis(200)) {
                if let Some(m) = r.midi {
                    got.push(m);
                }
            }
        }
        assert!(got.len() > 40, "readings: {}", got.len());
        let mid = got[got.len() / 2];
        assert!((mid - 69.0).abs() < 0.3, "{mid}");
    }
}
