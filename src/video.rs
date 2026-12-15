//! Plays the song's video inside the full-screen preview: ffmpeg decodes small RGBA frames
//! from a given time into a pipe, and the preview shows the frame that matches the audio.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{sync_channel, Receiver};

pub const W: usize = 960;
pub const H: usize = 540;
const FPS: f64 = 20.0;

pub struct Frame {
    pub time: f64,
    pub rgba: Vec<u8>,
}

pub struct VideoStream {
    path: PathBuf,
    rx: Option<Receiver<Frame>>,
    child: Option<Child>,
    /// time of the first frame of the running decoder
    from: f64,
    /// time of the frame being shown
    pub shown: Option<f64>,
    pending: Option<Frame>,
}

impl VideoStream {
    pub fn new(path: &Path) -> Self {
        VideoStream { path: path.to_path_buf(), rx: None, child: None, from: 0.0, shown: None, pending: None }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    fn stop(&mut self) {
        self.rx = None;
        if let Some(mut c) = self.child.take() {
            let _ = c.kill();
            let _ = c.wait();
        }
        self.pending = None;
    }

    fn start(&mut self, ffmpeg: &Path, at: f64) {
        self.stop();
        let at = at.max(0.0);
        let mut c = Command::new(ffmpeg);
        c.args(["-hide_banner", "-loglevel", "error", "-ss"])
            .arg(format!("{at:.3}"))
            .arg("-i")
            .arg(&self.path)
            .args(["-an", "-sn", "-vf"])
            .arg(format!("fps={FPS},scale={W}:{H}:force_original_aspect_ratio=decrease,pad={W}:{H}:(ow-iw)/2:(oh-ih)/2"))
            .args(["-f", "rawvideo", "-pix_fmt", "rgba", "-"])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            c.creation_flags(0x0800_0000);
        }
        let Ok(mut child) = c.spawn() else { return };
        let Some(mut out) = child.stdout.take() else { return };
        let (tx, rx) = sync_channel::<Frame>(6);
        std::thread::spawn(move || {
            let mut k = 0u64;
            loop {
                let mut buf = vec![0u8; W * H * 4];
                if out.read_exact(&mut buf).is_err() {
                    break;
                }
                if tx.send(Frame { time: at + k as f64 / FPS, rgba: buf }).is_err() {
                    break;
                }
                k += 1;
            }
        });
        self.from = at;
        self.rx = Some(rx);
        self.child = Some(child);
    }

    /// The newest frame for video time `t`, if a new one is due. Restarts the decoder on jumps.
    pub fn frame_at(&mut self, ffmpeg: &Path, t: f64) -> Option<Frame> {
        let behind = self.shown.map(|s| t < s - 0.15).unwrap_or(false);
        let ahead = t > self.shown.unwrap_or(self.from) + 1.0 && t > self.from + 1.0;
        if self.rx.is_none() || behind || (ahead && self.shown.is_some()) {
            self.start(ffmpeg, t);
            self.shown = None;
        }
        let rx = self.rx.as_ref()?;
        let mut best: Option<Frame> = None;
        loop {
            let f = match self.pending.take() {
                Some(f) => f,
                None => match rx.try_recv() {
                    Ok(f) => f,
                    Err(_) => break,
                },
            };
            if f.time <= t + 0.5 / FPS || (self.shown.is_none() && best.is_none()) {
                best = Some(f);
            } else {
                self.pending = Some(f);
                break;
            }
        }
        if let Some(f) = &best {
            self.shown = Some(f.time);
        }
        best
    }
}

impl Drop for VideoStream {
    fn drop(&mut self) {
        self.stop();
    }
}
