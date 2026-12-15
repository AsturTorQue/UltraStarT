//! Playback. Windows/macOS: native audio output (cpal). Linux: the system's
//! command-line player (PipeWire / PulseAudio / ALSA / ffplay) fed a temporary WAV.

use crate::i18n::{t, tf};

use std::time::Instant;

pub struct Player {
    pub playing: bool,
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
    #[cfg(not(target_os = "linux"))]
    native: Option<native::Native>,
}

impl Default for Player {
    fn default() -> Self {
        Player {
            playing: false,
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
            #[cfg(not(target_os = "linux"))]
            native: None,
        }
    }
}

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
    }

    /// Play `samples` (mono, `sr`) starting at `from` seconds; `samples` start at 0 s.
    #[allow(dead_code)]
    pub fn play(&mut self, samples: Vec<f32>, sr: u32, from: f64) {
        self.play_buf(samples, sr, 1, from, 0.0);
    }

    /// Play interleaved `samples` with `ch` channels (1 or 2) from `from` seconds into the
    /// buffer; the buffer's first sample is at song time `offset`.
    pub fn play_buf(&mut self, samples: Vec<f32>, sr: u32, ch: u16, from: f64, offset: f64) {
        self.stop_keep_pos();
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
            let path = std::env::temp_dir().join("ultrastar_creador_play.wav");
            if let Err(e) = crate::audio::write_wav_ch(&path, &samples[start * ch as usize..], sr, ch) {
                self.last_error = Some(tf("No se pudo preparar el audio: {}", &[(e).to_string()]));
                return;
            }
            let p = path.to_string_lossy().to_string();
            let candidates: Vec<(&str, Vec<String>)> = vec![
                ("pw-play", vec![p.clone()]),
                ("paplay", vec![p.clone()]),
                ("aplay", vec!["-q".into(), p.clone()]),
                ("ffplay", vec!["-nodisp".into(), "-autoexit".into(), "-loglevel".into(), "quiet".into(), p.clone()]),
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

    fn stop_keep_pos(&mut self) {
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
        #[cfg(target_os = "linux")]
        if let Some(c) = self.child.as_mut() {
            if let Ok(Some(_)) = c.try_wait() {
                self.child = None;
                self.playing = false;
                self.paused_pos = 0.0;
                return;
            }
        }
        #[cfg(not(target_os = "linux"))]
        if self.native.as_ref().map(|n| n.finished()).unwrap_or(false) {
            self.native = None;
            self.playing = false;
            self.paused_pos = 0.0;
            return;
        }
        if self.position() > duration + 0.5 {
            self.stop();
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
                        let mut st = s2.lock().unwrap();
                        for frame in data.chunks_mut(ch) {
                            let v = next(&mut st);
                            put(frame, v, |x| x);
                        }
                    },
                    err_fn,
                    None,
                ),
                cpal::SampleFormat::I16 => device.build_output_stream(
                    &config,
                    move |data: &mut [i16], _: &cpal::OutputCallbackInfo| {
                        let mut st = s2.lock().unwrap();
                        for frame in data.chunks_mut(ch) {
                            let v = next(&mut st);
                            put(frame, v, |x| (x.clamp(-1.0, 1.0) * 32767.0) as i16);
                        }
                    },
                    err_fn,
                    None,
                ),
                cpal::SampleFormat::U16 => device.build_output_stream(
                    &config,
                    move |data: &mut [u16], _: &cpal::OutputCallbackInfo| {
                        let mut st = s2.lock().unwrap();
                        for frame in data.chunks_mut(ch) {
                            let v = next(&mut st);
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

        pub fn finished(&self) -> bool {
            self.state.lock().map(|s| s.pos as usize + 1 >= s.buf.len() / s.ch).unwrap_or(true)
        }

        pub fn position(&self) -> f64 {
            self.state.lock().map(|s| s.pos / self.src_sr).unwrap_or(0.0)
        }
    }
}
