//! Microphone input with live pitch detection, to sing along and check the notes.
//! Linux: the system recorder (PipeWire / PulseAudio / ALSA) piped as raw float samples.
//! Windows/macOS: native audio input (cpal).

use crate::i18n::t;
use std::sync::atomic::{AtomicBool, Ordering};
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

pub struct Mic {
    pub rx: Receiver<Reading>,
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
}

impl Tracker {
    pub fn new(tx: Sender<Reading>) -> Self {
        Tracker { buf: Vec::with_capacity(WIN * 2), since: 0, tx }
    }
    pub fn push(&mut self, samples: &[f32]) -> bool {
        for &s in samples {
            self.buf.push(s);
            if self.buf.len() > WIN * 8 {
                self.buf.drain(..self.buf.len() - WIN);
            }
            self.since += 1;
            if self.since >= HOP && self.buf.len() >= WIN {
                self.since = 0;
                let (midi, db) = yin(&self.buf[self.buf.len() - WIN..]);
                if self.tx.send(Reading { at: Instant::now(), midi, db }).is_err() {
                    return false;
                }
            }
        }
        true
    }
}

/// Pitch of one 1024-sample frame at 16 kHz (YIN). Returns (MIDI, dB).
pub fn yin(x: &[f32]) -> (Option<f32>, f32) {
    let e: f32 = x.iter().map(|v| v * v).sum::<f32>() / x.len() as f32;
    let db = 10.0 * (e + 1e-12).log10();
    if db < -55.0 {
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
    pub fn start(device: &str) -> Result<Mic, String> {
        #[cfg(target_os = "linux")]
        {
            let rate = MIC_SR.to_string();
            let mut parec = vec!["--raw".into(), "--format=float32le".to_string(), format!("--rate={rate}"), "--channels=1".into(), "--latency-msec=20".into()];
            let mut pw = vec!["--rate".to_string(), rate.clone(), "--channels".into(), "1".into(), "--format".into(), "f32".into()];
            if !device.is_empty() {
                parec.push(format!("--device={device}"));
                pw.push("--target".into());
                pw.push(device.into());
            }
            pw.push("-".into());
            let mut candidates: Vec<(&str, Vec<String>)> = vec![("parec", parec), ("pw-record", pw)];
            if device.is_empty() {
                candidates.push(("arecord", vec!["-q".into(), "-f".into(), "FLOAT_LE".into(), "-r".into(), rate.clone(), "-c".into(), "1".into(), "-t".into(), "raw".into()]));
            }
            for (cmd, args) in candidates {
                let mut c = std::process::Command::new(cmd);
                c.args(&args);
                if let Ok(m) = Self::start_with(c, cmd) {
                    return Ok(m);
                }
            }
            Err(t("No se pudo abrir el micrófono (se necesita parec, pw-record o arecord)").into())
        }
        #[cfg(not(target_os = "linux"))]
        {
            native_start(device)
        }
    }

    /// Read raw 32-bit float mono samples at 16 kHz from a program's output.
    #[cfg(target_os = "linux")]
    pub fn start_with(mut c: std::process::Command, name: &str) -> Result<Mic, String> {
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
        std::thread::spawn(move || {
            let mut tr = Tracker::new(tx);
            let mut bytes = [0u8; 4096];
            let mut rest: Vec<u8> = vec![];
            while !stop2.load(Ordering::Relaxed) {
                let n = match out.read(&mut bytes) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => n,
                };
                rest.extend_from_slice(&bytes[..n]);
                let whole = rest.len() / 4 * 4;
                let samples: Vec<f32> = rest[..whole].as_chunks::<4>().0.iter().map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]])).collect();
                rest.drain(..whole);
                if !tr.push(&samples) {
                    break;
                }
            }
        });
        Ok(Mic { rx, stop, child: Some(child), source: name.to_string() })
    }
}

#[cfg(not(target_os = "linux"))]
fn native_start(device: &str) -> Result<Mic, String> {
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
    let tracker = std::sync::Mutex::new((Tracker::new(tx), 0.0f64));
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
            dev.build_input_stream(
                &config,
                move |data: &[f32], _: &cpal::InputCallbackInfo| {
                    let mut it = data.chunks(ch).map(|c| c.iter().sum::<f32>() / ch as f32);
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
            dev.build_input_stream(
                &config,
                move |data: &[i16], _: &cpal::InputCallbackInfo| {
                    let mut it = data.chunks(ch).map(|c| c.iter().map(|&v| v as f32 / 32768.0).sum::<f32>() / ch as f32);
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
            dev.build_input_stream(
                &config,
                move |data: &[u16], _: &cpal::InputCallbackInfo| {
                    let mut it = data.chunks(ch).map(|c| c.iter().map(|&v| (v as f32 - 32768.0) / 32768.0).sum::<f32>() / ch as f32);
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
    Ok(Mic { rx, stop, _stream: Some(stream), source: dev.name().unwrap_or_default() })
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

    #[cfg(target_os = "linux")]
    #[test]
    fn reads_raw_float_stream_from_a_program() {
        // stand-in for the microphone: ffmpeg playing an A4 as raw floats
        if std::process::Command::new("ffmpeg").arg("-version").output().is_err() {
            return;
        }
        let mut c = std::process::Command::new("ffmpeg");
        c.args(["-loglevel", "error", "-re", "-f", "lavfi", "-i", "sine=frequency=440:duration=1", "-f", "f32le", "-ar", "16000", "-ac", "1", "-"]);
        let mic = Mic::start_with(c, "ffmpeg").unwrap();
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
