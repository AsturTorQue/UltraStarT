//! Playback. Windows/macOS: native audio output (cpal). Linux: the system's
//! command-line player (PipeWire / PulseAudio / ALSA / ffplay) fed a temporary WAV.

#[cfg(target_os = "linux")]
use crate::i18n::{t, tf};

use std::sync::atomic::{AtomicU32, Ordering as VolOrdering};
use std::time::Instant;

/// Volume of everything that sounds (1 = as it is), changed live while playing.
static VOLUME: AtomicU32 = AtomicU32::new(0x3f80_0000); // 1.0

pub fn set_volume(v: f32) {
    VOLUME.store(v.clamp(0.0, 1.0).to_bits(), VolOrdering::Relaxed);
}

pub fn volume() -> f32 {
    f32::from_bits(VOLUME.load(VolOrdering::Relaxed))
}

/// `block` (interleaved, `ch` channels) as bytes for the system's player, at the volume of this
/// moment: looked at every few milliseconds and changed little by little, so moving it is heard at
/// once and doesn't click. `last` is the volume the block before ended with.
#[cfg(target_os = "linux")]
fn at_volume(piece: &[f32], ch: usize, last: &mut f32, now: f32) -> Vec<u8> {
    let frames = (piece.len() / ch).max(1) as f32;
    let from = *last;
    *last = now;
    piece.iter().enumerate().flat_map(|(i, v)| (v * (from + (now - from) * ((i / ch) as f32 + 1.0) / frames)).to_le_bytes()).collect()
}

pub struct Player {
    pub playing: bool,
    /// Where the audio was when it ran out by itself (the position goes back to 0 then);
    /// cleared when something is played again.
    pub ended_at: Option<f64>,
    start_instant: Instant,
    start_pos: f64,
    paused_pos: f64,
    /// Time (s) of the first sample of the buffer being played.
    offset: f64,
    pub last_error: Option<String>,
    /// Playback speed (1 = normal); the pitch doesn't change.
    pub speed: f64,
    /// Speed of what is sounding now.
    cur_speed: f64,
    /// Buffer time (s) where playback started (native output).
    buf_start: f64,
    #[cfg(target_os = "linux")]
    child: Option<std::process::Child>,
    /// what the system's player reads (each player has its own: two may sound in turn)
    #[cfg(target_os = "linux")]
    file: std::path::PathBuf,
    #[cfg(not(target_os = "linux"))]
    native: Option<native::Native>,
    /// streaming: tells the threads preparing the song to stop
    stream_stop: std::sync::Arc<std::sync::atomic::AtomicBool>,
    /// streaming: set when every block of the song has been handed to the output (only the
    /// built-in output reads it; on Linux the system player says when it ends)
    #[cfg_attr(target_os = "linux", allow(dead_code))]
    stream_done: std::sync::Arc<std::sync::atomic::AtomicBool>,
}

impl Default for Player {
    fn default() -> Self {
        Player {
            playing: false,
            ended_at: None,
            start_instant: Instant::now(),
            start_pos: 0.0,
            paused_pos: 0.0,
            offset: 0.0,
            last_error: None,
            speed: 1.0,
            cur_speed: 1.0,
            buf_start: 0.0,
            #[cfg(target_os = "linux")]
            child: None,
            #[cfg(target_os = "linux")]
            file: crate::files::new_temp_file("sonido.wav"),
            #[cfg(not(target_os = "linux"))]
            native: None,
            stream_stop: Default::default(),
            stream_done: std::sync::Arc::new(std::sync::atomic::AtomicBool::new(true)),
        }
    }
}

/// How many one-second blocks are kept ready ahead of what is sounding.
const STREAM_QUEUE: usize = 30;

impl Player {
    pub fn position(&self) -> f64 {
        if self.playing {
            #[cfg(not(target_os = "linux"))]
            if let Some(n) = &self.native {
                return self.offset + self.buf_start + (n.position() - self.buf_start) * self.cur_speed;
            }
            self.start_pos + self.start_instant.elapsed().as_secs_f64() * self.cur_speed
        } else {
            self.paused_pos
        }
    }

    pub fn seek_paused(&mut self, pos: f64) {
        self.paused_pos = pos.max(0.0);
        self.ended_at = None;
    }

    /// Play interleaved `samples` with `ch` channels (1 or 2) from `from` seconds into the
    /// buffer; the buffer's first sample is at song time `offset`.
    pub fn play_buf(&mut self, samples: Vec<f32>, sr: u32, ch: u16, from: f64, offset: f64) {
        self.stop_keep_pos();
        self.ended_at = None;
        self.last_error = None;
        let ch = ch.max(1);
        let frames = samples.len() / ch as usize;
        let mut start = ((from.max(0.0)) * sr as f64) as usize;
        if start >= frames {
            return;
        }
        let from = from + offset;
        self.offset = offset;
        self.cur_speed = 1.0;
        self.buf_start = start as f64 / sr as f64;
        let mut samples = samples;
        if (self.speed - 1.0).abs() > 0.01 {
            // stretch a piece of the song from here: up to 6 minutes of listening when slow,
            // more song when fast (enough to practise, and quick to prepare)
            let secs = (360.0 * self.speed).min(90.0 * self.speed.max(1.0));
            let end = (start + (secs * sr as f64) as usize).min(frames);
            samples = crate::audio::time_stretch(&samples[start * ch as usize..end * ch as usize], ch as usize, sr, self.speed);
            start = 0;
            self.offset = from;
            self.buf_start = 0.0;
            self.cur_speed = self.speed;
        }
        #[cfg(target_os = "linux")]
        {
            let path = self.file.clone();
            let vol = volume();
            let part: Vec<f32> = samples[start * ch as usize..].iter().map(|x| x * vol).collect();
            if let Err(e) = crate::audio::write_wav_ch(&path, &part, sr, ch) {
                self.last_error = Some(tf("No se pudo preparar el audio: {}", &[(e).to_string()]));
                return;
            }
            let p = path.to_string_lossy().to_string();
            let candidates: Vec<(&str, Vec<String>)> = vec![
                ("pw-play", vec![p.clone()]),
                ("paplay", vec![p.clone()]),
                ("aplay", vec!["-q".into(), p.clone()]),
                ("ffplay", vec!["-nodisp".into(), "-autoexit".into(), "-loglevel".into(), "quiet".into(), p]),
            ];
            for (cmd, args) in candidates {
                if let Ok(child) = std::process::Command::new(cmd)
                    .args(&args)
                    .stdout(std::process::Stdio::null())
                    .stderr(std::process::Stdio::null())
                    .spawn()
                {
                    self.child = Some(child);
                    self.playing = true;
                    self.start_pos = from;
                    self.start_instant = Instant::now();
                    return;
                }
            }
            self.last_error = Some(t("No se encontró ningún reproductor de audio (pw-play, paplay, aplay o ffplay)").into());
        }
        #[cfg(not(target_os = "linux"))]
        {
            match native::Native::start(samples, sr, ch as usize, start) {
                Ok(n) => {
                    self.native = Some(n);
                    self.playing = true;
                    self.start_pos = from;
                    self.start_instant = Instant::now();
                }
                Err(e) => self.last_error = Some(e),
            }
        }
    }

    /// Start playing a song little by little: `first` (interleaved, `ch` channels) begins at song
    /// time `offset`, and `more` gives the next blocks (None when the song ends). The blocks are
    /// prepared on their own thread, up to half a minute ahead, so the sound never runs out and
    /// never falls behind the cursor, whatever the screen is doing.
    pub fn play_stream(&mut self, first: Vec<f32>, sr: u32, ch: u16, offset: f64, more: Box<dyn FnMut() -> Option<Vec<f32>> + Send>) {
        use std::sync::atomic::{AtomicBool, Ordering};
        use std::sync::Arc;
        self.stop_keep_pos();
        self.ended_at = None;
        self.last_error = None;
        let ch = ch.max(1);
        self.offset = offset;
        self.cur_speed = 1.0;
        self.buf_start = 0.0;
        let stop = Arc::new(AtomicBool::new(false));
        let done = Arc::new(AtomicBool::new(false));
        #[cfg(target_os = "linux")]
        {
            use std::io::Write;
            use std::process::{Command, Stdio};
            let (r, c) = (sr.to_string(), ch.to_string());
            let layout = if ch == 1 { "mono" } else { "stereo" };
            let candidates: Vec<(&str, Vec<String>)> = vec![
                ("pw-cat", vec!["--playback".into(), "--raw".into(), "--format".into(), "f32".into(), "--rate".into(), r.clone(), "--channels".into(), c.clone(), "-".into()]),
                ("pacat", vec!["--playback".into(), "--raw".into(), "--format=float32le".into(), format!("--rate={r}"), format!("--channels={c}")]),
                ("aplay", vec!["-q".into(), "-t".into(), "raw".into(), "-f".into(), "FLOAT_LE".into(), "-r".into(), r.clone(), "-c".into(), c, "-".into()]),
                ("ffplay", vec!["-nodisp".into(), "-autoexit".into(), "-loglevel".into(), "quiet".into(), "-f".into(), "f32le".into(), "-ar".into(), r, "-ch_layout".into(), layout.into(), "-i".into(), "-".into()]),
            ];
            let mut more = Some(more);
            for (cmd, args) in candidates {
                let Ok(mut child) = Command::new(cmd).args(&args).stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::null()).spawn() else { continue };
                // a player that doesn't understand the options quits straight away: try the next one
                std::thread::sleep(std::time::Duration::from_millis(40));
                if let Ok(Some(_)) = child.try_wait() {
                    continue;
                }
                let Some(mut stdin) = child.stdin.take() else { continue };
                let Some(mut more) = more.take() else { break };
                // one thread prepares blocks (up to STREAM_QUEUE ahead), another feeds the player
                let (tx, rx) = std::sync::mpsc::sync_channel::<Vec<f32>>(STREAM_QUEUE);
                let stop2 = stop.clone();
                std::thread::spawn(move || {
                    while !stop2.load(Ordering::Relaxed) {
                        match more() {
                            Some(b) => {
                                if tx.send(b).is_err() {
                                    break;
                                }
                            }
                            None => break,
                        }
                    }
                });
                let stop3 = stop.clone();
                // (20 ms at a time: what is already written can't change its volume)
                let piece = (sr as usize / 50).max(1) * ch as usize;
                std::thread::spawn(move || {
                    let mut vol = volume();
                    for block in std::iter::once(first).chain(rx) {
                        for p in block.chunks(piece) {
                            if stop3.load(Ordering::Relaxed) || stdin.write_all(&at_volume(p, ch as usize, &mut vol, volume())).is_err() {
                                return;
                            }
                        }
                    }
                    // closing stdin lets the player finish what it has and quit
                });
                self.child = Some(child);
                self.stream_stop = stop;
                self.playing = true;
                self.start_pos = offset;
                self.start_instant = Instant::now();
                return;
            }
            let _ = done;
            self.last_error = Some(t("No se encontró ningún reproductor de audio (pw-play, paplay, aplay o ffplay)").into());
        }
        #[cfg(not(target_os = "linux"))]
        {
            match native::Native::start(first, sr, ch as usize, 0) {
                Ok(n) => {
                    let feed = n.feed();
                    let (stop2, done2) = (stop.clone(), done.clone());
                    let mut more = more;
                    std::thread::spawn(move || {
                        while !stop2.load(Ordering::Relaxed) {
                            if feed.ahead_s() < STREAM_QUEUE as f64 {
                                match more() {
                                    Some(b) => feed.append(b),
                                    None => break,
                                }
                            } else {
                                std::thread::sleep(std::time::Duration::from_millis(50));
                            }
                        }
                        done2.store(true, Ordering::Relaxed);
                    });
                    self.native = Some(n);
                    self.stream_stop = stop;
                    self.stream_done = done;
                    self.playing = true;
                    self.start_pos = offset;
                    self.start_instant = Instant::now();
                }
                Err(e) => self.last_error = Some(e),
            }
        }
    }

    /// Play `samples` (mono) from their start, following the volume while they sound.
    pub fn play_live(&mut self, samples: Vec<f32>, sr: u32) {
        let block = (sr as usize / 4).max(1);
        let mut at = 0;
        // (on both sides: with more bytes per second, less sound waits in the system's queue)
        let mut next = move || {
            let end = (at + block).min(samples.len());
            let out: Vec<f32> = samples[at..end].iter().flat_map(|v| [*v, *v]).collect();
            at = end;
            (!out.is_empty()).then_some(out)
        };
        let Some(first) = next() else { return self.stop() };
        self.play_stream(first, sr, 2, 0.0, Box::new(next));
    }

    fn stop_keep_pos(&mut self) {
        self.ended_at = None;
        self.stream_stop.store(true, std::sync::atomic::Ordering::Relaxed);
        #[cfg(target_os = "linux")]
        if let Some(mut c) = self.child.take() {
            let _ = c.kill();
            let _ = c.wait();
        }
        #[cfg(not(target_os = "linux"))]
        {
            self.native = None;
        }
        self.playing = false;
    }

    pub fn pause(&mut self) {
        if self.playing {
            self.paused_pos = self.position();
        }
        self.stop_keep_pos();
    }

    pub fn stop(&mut self) {
        self.stop_keep_pos();
        self.paused_pos = 0.0;
    }

    /// Detect natural end of playback.
    pub fn poll(&mut self, duration: f64) {
        if !self.playing {
            return;
        }
        let at = self.position();
        #[cfg(target_os = "linux")]
        if let Some(c) = self.child.as_mut() {
            if let Ok(Some(_)) = c.try_wait() {
                self.ended_at = Some(at);
                self.child = None;
                self.playing = false;
                self.paused_pos = 0.0;
                return;
            }
        }
        #[cfg(not(target_os = "linux"))]
        if self.stream_done.load(std::sync::atomic::Ordering::Relaxed) && self.native.as_ref().map(|n| n.finished()).unwrap_or(false) {
            self.ended_at = Some(at);
            self.native = None;
            self.playing = false;
            self.paused_pos = 0.0;
            return;
        }
        if at > duration + 0.5 {
            self.stop();
            self.ended_at = Some(at);
        }
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        self.stop_keep_pos();
    }
}

#[cfg(not(target_os = "linux"))]
mod native {
    use crate::i18n::{t, tf};
    use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
    use std::sync::{Arc, Mutex};

    struct State {
        buf: Vec<f32>,
        ch: usize,
        pos: f64,
        step: f64,
    }

    pub struct Feed {
        state: Arc<Mutex<State>>,
        src_sr: f64,
    }

    impl Feed {
        /// Seconds of sound ready and not played yet.
        pub fn ahead_s(&self) -> f64 {
            self.state.lock().map(|s| (s.buf.len() / s.ch) as f64 - s.pos).unwrap_or(0.0).max(0.0) / self.src_sr
        }

        pub fn append(&self, block: Vec<f32>) {
            if let Ok(mut s) = self.state.lock() {
                s.buf.extend_from_slice(&block);
            }
        }
    }

    pub struct Native {
        _stream: cpal::Stream,
        state: Arc<Mutex<State>>,
        src_sr: f64,
    }

    impl Native {
        pub fn start(buf: Vec<f32>, sr: u32, src_ch: usize, start: usize) -> Result<Native, String> {
            let host = cpal::default_host();
            let device = host.default_output_device().ok_or(t("No hay salida de audio"))?;
            let supported = device.default_output_config().map_err(|e| e.to_string())?;
            let fmt = supported.sample_format();
            let config: cpal::StreamConfig = supported.into();
            let ch = config.channels as usize;
            let dev_sr = config.sample_rate.0 as f64;
            let state = Arc::new(Mutex::new(State { buf, ch: src_ch.max(1), pos: start as f64, step: sr as f64 / dev_sr }));
            let err_fn = |e| eprintln!("audio: {e}");
            /// Next frame as (left, right), linearly interpolated.
            fn next(st: &mut State) -> (f32, f32) {
                let i = st.pos as usize;
                let c = st.ch;
                let frames = st.buf.len() / c;
                let v = if i + 1 < frames {
                    let f = (st.pos - i as f64) as f32;
                    let at = |k: usize, j: usize| st.buf[k * c + j.min(c - 1)];
                    (at(i, 0) * (1.0 - f) + at(i + 1, 0) * f, at(i, 1) * (1.0 - f) + at(i + 1, 1) * f)
                } else {
                    (0.0, 0.0)
                };
                st.pos += st.step;
                v
            }
            fn put<T: Copy>(frame: &mut [T], (l, r): (f32, f32), conv: impl Fn(f32) -> T) {
                let n = frame.len();
                for (k, s) in frame.iter_mut().enumerate() {
                    *s = conv(if n == 1 { (l + r) * 0.5 } else if k % 2 == 0 { l } else { r });
                }
            }
            let s2 = state.clone();
            let stream = match fmt {
                cpal::SampleFormat::F32 => device.build_output_stream(
                    &config,
                    move |data: &mut [f32], _: &cpal::OutputCallbackInfo| {
                        let mut st = crate::files::lock(&s2);
                        let vol = super::volume();
                        for frame in data.chunks_mut(ch) {
                            let (l, r) = next(&mut st);
                            let v = (l * vol, r * vol);
                            put(frame, v, |x| x);
                        }
                    },
                    err_fn,
                    None,
                ),
                cpal::SampleFormat::I16 => device.build_output_stream(
                    &config,
                    move |data: &mut [i16], _: &cpal::OutputCallbackInfo| {
                        let mut st = crate::files::lock(&s2);
                        let vol = super::volume();
                        for frame in data.chunks_mut(ch) {
                            let (l, r) = next(&mut st);
                            let v = (l * vol, r * vol);
                            put(frame, v, |x| (x.clamp(-1.0, 1.0) * 32767.0) as i16);
                        }
                    },
                    err_fn,
                    None,
                ),
                cpal::SampleFormat::U16 => device.build_output_stream(
                    &config,
                    move |data: &mut [u16], _: &cpal::OutputCallbackInfo| {
                        let mut st = crate::files::lock(&s2);
                        let vol = super::volume();
                        for frame in data.chunks_mut(ch) {
                            let (l, r) = next(&mut st);
                            let v = (l * vol, r * vol);
                            put(frame, v, |x| ((x.clamp(-1.0, 1.0) * 32767.0) as i32 + 32768) as u16);
                        }
                    },
                    err_fn,
                    None,
                ),
                other => return Err(tf("Formato de salida no soportado: {}", &[format!("{:?}", other)])),
            }
            .map_err(|e| e.to_string())?;
            stream.play().map_err(|e| e.to_string())?;
            Ok(Native { _stream: stream, state, src_sr: sr as f64 })
        }

        /// A handle to add more sound at the end while it plays (streaming).
        pub fn feed(&self) -> Feed {
            Feed { state: self.state.clone(), src_sr: self.src_sr }
        }

        pub fn finished(&self) -> bool {
            self.state.lock().map(|s| s.pos as usize + 1 >= s.buf.len() / s.ch).unwrap_or(true)
        }

        pub fn position(&self) -> f64 {
            self.state.lock().map(|s| s.pos / self.src_sr).unwrap_or(0.0)
        }
    }
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;

    #[test]
    fn the_volume_changes_while_it_sounds_and_without_jumps() {
        let read = |b: Vec<u8>| -> Vec<f32> { b.as_chunks::<4>().0.iter().map(|x| f32::from_le_bytes(*x)).collect() };
        let mut last = 1.0;
        let ones = vec![1.0f32; 200];
        // turned down to 20 %: it gets there by the end of the piece, little by little
        let a = read(at_volume(&ones, 2, &mut last, 0.2));
        assert!((a[199] - 0.2).abs() < 1e-5 && a[0] > 0.98 && a[0] == a[1]);
        assert!(a.windows(2).all(|w| (w[0] - w[1]).abs() < 0.01));
        // and the next piece stays there
        let b = read(at_volume(&ones, 2, &mut last, 0.2));
        assert!(b.iter().all(|v| (v - 0.2).abs() < 1e-5));
    }
}
