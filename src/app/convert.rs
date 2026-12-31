//! «🔁 Convertir audio y vídeo»: a small converter in the Tools menu. Pick some files and a format;
//! ffmpeg makes a copy next to them (or in another folder). It never overwrites anything.

use super::*;
use crate::i18n::{t, tf};
use egui::RichText;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

/// A target format: what it is called, the file extension ("" = keep the original's) and the
/// ffmpeg options.
pub(super) struct Preset {
    pub name: &'static str,
    pub video: bool,
    pub ext: &'static str,
    pub args: &'static [&'static str],
}

pub(super) const PRESETS: &[Preset] = &[
    Preset { name: "MP3 (calidad alta, 320 kbps)", video: false, ext: "mp3", args: &["-vn", "-c:a", "libmp3lame", "-b:a", "320k"] },
    Preset { name: "MP3 (192 kbps, más pequeño)", video: false, ext: "mp3", args: &["-vn", "-c:a", "libmp3lame", "-b:a", "192k"] },
    Preset { name: "OGG Vorbis", video: false, ext: "ogg", args: &["-vn", "-c:a", "libvorbis", "-q:a", "6"] },
    Preset { name: "M4A (AAC)", video: false, ext: "m4a", args: &["-vn", "-c:a", "aac", "-b:a", "256k"] },
    Preset { name: "WAV (sin pérdida, ocupa mucho)", video: false, ext: "wav", args: &["-vn", "-c:a", "pcm_s16le"] },
    Preset { name: "FLAC (sin pérdida)", video: false, ext: "flac", args: &["-vn", "-c:a", "flac"] },
    Preset {
        name: "MP4 (H.264 + AAC, se abre en todas partes)",
        video: true,
        ext: "mp4",
        args: &["-c:v", "libx264", "-preset", "medium", "-crf", "20", "-pix_fmt", "yuv420p", "-c:a", "aac", "-b:a", "192k", "-movflags", "+faststart"],
    },
    Preset {
        name: "MP4 para UltraStar (vídeo sin sonido, hasta 720p)",
        video: true,
        ext: "mp4",
        args: &["-an", "-c:v", "libx264", "-preset", "medium", "-crf", "22", "-pix_fmt", "yuv420p", "-vf", "scale=-2:'min(720,ih)'", "-movflags", "+faststart"],
    },
    Preset {
        name: "WebM (VP9 + Opus)",
        video: true,
        ext: "webm",
        args: &["-c:v", "libvpx-vp9", "-crf", "32", "-b:v", "0", "-row-mt", "1", "-c:a", "libopus", "-b:a", "160k"],
    },
    Preset { name: "Quitar el sonido al vídeo (rápido, sin recomprimir)", video: true, ext: "", args: &["-an", "-c:v", "copy"] },
];

/// Files the converter can open.
const INPUT_EXTS: &[&str] = &["mp3", "ogg", "opus", "m4a", "aac", "wav", "flac", "wma", "webm", "mp4", "m4v", "mkv", "avi", "mov", "flv", "mpg", "mpeg", "wmv", "3gp", "ts"];

// ------------------------------------------------------------ custom settings

/// File type of the copy.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Cont {
    Mp4,
    Mkv,
    Webm,
    Mov,
    Mp3,
    M4a,
    Ogg,
    Opus,
    Flac,
    Wav,
}

impl Cont {
    pub const ALL: [Cont; 10] = [Cont::Mp4, Cont::Mkv, Cont::Webm, Cont::Mov, Cont::Mp3, Cont::M4a, Cont::Ogg, Cont::Opus, Cont::Flac, Cont::Wav];
    pub fn ext(self) -> &'static str {
        match self {
            Cont::Mp4 => "mp4",
            Cont::Mkv => "mkv",
            Cont::Webm => "webm",
            Cont::Mov => "mov",
            Cont::Mp3 => "mp3",
            Cont::M4a => "m4a",
            Cont::Ogg => "ogg",
            Cont::Opus => "opus",
            Cont::Flac => "flac",
            Cont::Wav => "wav",
        }
    }
    pub fn has_video(self) -> bool {
        matches!(self, Cont::Mp4 | Cont::Mkv | Cont::Webm | Cont::Mov)
    }
    pub fn allows_v(self, v: VCodec) -> bool {
        use VCodec::*;
        match self {
            Cont::Mkv => true,
            Cont::Mp4 => true,
            Cont::Webm => matches!(v, Vp9 | Av1 | Copy | VCodec::None),
            Cont::Mov => matches!(v, H264 | Hevc | Copy | VCodec::None),
            _ => v == VCodec::None,
        }
    }
    pub fn allows_a(self, a: ACodec) -> bool {
        use ACodec::*;
        match self {
            Cont::Mkv => true,
            Cont::Mp4 => matches!(a, Aac | Mp3 | Opus | Flac | Copy | ACodec::None),
            Cont::Webm => matches!(a, Opus | Vorbis | Copy | ACodec::None),
            Cont::Mov => matches!(a, Aac | Mp3 | Pcm | Copy | ACodec::None),
            Cont::Mp3 => matches!(a, Mp3 | Copy),
            Cont::M4a => matches!(a, Aac | Copy),
            Cont::Ogg => matches!(a, Vorbis | Opus | Flac | Copy),
            Cont::Opus => matches!(a, Opus | Copy),
            Cont::Flac => matches!(a, Flac | Copy),
            Cont::Wav => matches!(a, Pcm),
        }
    }
    /// What each file type uses unless you pick something else.
    pub fn defaults(self) -> (VCodec, ACodec) {
        match self {
            Cont::Mp4 | Cont::Mov => (VCodec::H264, ACodec::Aac),
            Cont::Mkv => (VCodec::Hevc, ACodec::Opus),
            Cont::Webm => (VCodec::Vp9, ACodec::Opus),
            Cont::Mp3 => (VCodec::None, ACodec::Mp3),
            Cont::M4a => (VCodec::None, ACodec::Aac),
            Cont::Ogg => (VCodec::None, ACodec::Vorbis),
            Cont::Opus => (VCodec::None, ACodec::Opus),
            Cont::Flac => (VCodec::None, ACodec::Flac),
            Cont::Wav => (VCodec::None, ACodec::Pcm),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum VCodec {
    H264,
    Hevc,
    Av1,
    Vp9,
    /// keep the video as it is (fast, no quality loss)
    Copy,
    None,
}

impl VCodec {
    pub const ALL: [VCodec; 6] = [VCodec::H264, VCodec::Hevc, VCodec::Av1, VCodec::Vp9, VCodec::Copy, VCodec::None];
    pub fn name(self) -> &'static str {
        match self {
            VCodec::H264 => "H.264 (AVC)",
            VCodec::Hevc => "H.265 (HEVC)",
            VCodec::Av1 => "AV1",
            VCodec::Vp9 => "VP9",
            VCodec::Copy => t("Copiar sin recomprimir"),
            VCodec::None => t("Sin vídeo"),
        }
    }
    pub fn encodes(self) -> bool {
        matches!(self, VCodec::H264 | VCodec::Hevc | VCodec::Av1 | VCodec::Vp9)
    }
    /// Highest quality number (lower = better and bigger) and a sensible default.
    pub fn crf_range(self) -> (u32, u32) {
        match self {
            VCodec::H264 => (51, 20),
            VCodec::Hevc => (51, 24),
            VCodec::Av1 => (63, 30),
            _ => (63, 31),
        }
    }
    /// How ffmpeg names this codec in its graphics card encoders (h264_nvenc, hevc_qsv…).
    fn hw_prefix(self) -> Option<&'static str> {
        match self {
            VCodec::H264 => Some("h264"),
            VCodec::Hevc => Some("hevc"),
            VCodec::Av1 => Some("av1"),
            VCodec::Vp9 => Some("vp9"),
            _ => None,
        }
    }
    /// The ffmpeg encoder to use on `hw`, from those available (empty list = don't know: assume the usual one).
    /// For graphics cards, `encoders` should only list the ones that were tried and work.
    pub fn encoder(self, encoders: &str, hw: Hw) -> Option<String> {
        let has = |e: &str| encoders.is_empty() || encoders.split_whitespace().any(|w| w == e);
        if let Some(suffix) = hw.suffix() {
            let e = format!("{}_{suffix}", self.hw_prefix()?);
            // a graphics card encoder is only offered when it was really tried
            return (encoders.split_whitespace().any(|w| w == e)).then_some(e);
        }
        let cands: &[&str] = match self {
            VCodec::H264 => &["libx264"],
            VCodec::Hevc => &["libx265"],
            VCodec::Av1 => &["libsvtav1", "libaom-av1"],
            VCodec::Vp9 => &["libvpx-vp9"],
            _ => &[],
        };
        cands.iter().copied().find(|e| has(e)).map(str::to_string)
    }
}

/// What does the video encoding: the processor or a graphics card.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Hw {
    Cpu,
    Nvidia,
    Intel,
    Amd,
    /// Linux: AMD and Intel cards through VA-API
    Vaapi,
    Apple,
}

impl Hw {
    pub const ALL: [Hw; 6] = [Hw::Cpu, Hw::Nvidia, Hw::Intel, Hw::Amd, Hw::Vaapi, Hw::Apple];
    pub fn name(self) -> &'static str {
        match self {
            Hw::Cpu => t("CPU (procesador)"),
            Hw::Nvidia => "GPU NVIDIA (NVENC)",
            Hw::Intel => "GPU Intel (Quick Sync)",
            Hw::Amd => "GPU AMD (AMF)",
            Hw::Vaapi => t("GPU AMD/Intel (VA-API, Linux)"),
            Hw::Apple => "GPU Apple (VideoToolbox)",
        }
    }
    fn suffix(self) -> Option<&'static str> {
        match self {
            Hw::Cpu => None,
            Hw::Nvidia => Some("nvenc"),
            Hw::Intel => Some("qsv"),
            Hw::Amd => Some("amf"),
            Hw::Vaapi => Some("vaapi"),
            Hw::Apple => Some("videotoolbox"),
        }
    }
    /// Every graphics card encoder name ffmpeg might have, as (codec, hw, name).
    pub fn all_encoders() -> Vec<(VCodec, Hw, String)> {
        let mut v = vec![];
        for hw in Hw::ALL {
            for c in [VCodec::H264, VCodec::Hevc, VCodec::Av1, VCodec::Vp9] {
                if let (Some(s), Some(p)) = (hw.suffix(), c.hw_prefix()) {
                    v.push((c, hw, format!("{p}_{s}")));
                }
            }
        }
        v
    }
}

/// Try a graphics card encoder for half a second: having it in ffmpeg doesn't mean this computer's card can use it.
pub(super) fn hw_works(ffmpeg: &Path, v: VCodec, hw: Hw, enc: &str) -> bool {
    let c = Custom { v, hw, cont: Cont::Mkv, a: ACodec::None, crf: v.crf_range().1, ..Custom::default() };
    let mut cmd = std::process::Command::new(ffmpeg);
    cmd.args(["-hide_banner", "-loglevel", "error", "-nostdin", "-f", "lavfi", "-i", "color=c=gray:s=320x240:r=10:d=0.5"]);
    cmd.args(c.video_args(enc)).args(["-f", "null", "-"]);
    cmd.stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let Ok(mut child) = cmd.spawn() else { return false };
    // a stuck driver must not hang the check
    let t0 = std::time::Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(s)) => return s.success(),
            Ok(None) if t0.elapsed().as_secs() < 15 => std::thread::sleep(std::time::Duration::from_millis(50)),
            _ => {
                let _ = child.kill();
                return false;
            }
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum ACodec {
    Aac,
    Mp3,
    Opus,
    Vorbis,
    Flac,
    Pcm,
    Copy,
    None,
}

impl ACodec {
    pub const ALL: [ACodec; 8] = [ACodec::Aac, ACodec::Mp3, ACodec::Opus, ACodec::Vorbis, ACodec::Flac, ACodec::Pcm, ACodec::Copy, ACodec::None];
    pub fn name(self) -> &'static str {
        match self {
            ACodec::Aac => "AAC",
            ACodec::Mp3 => "MP3",
            ACodec::Opus => "Opus",
            ACodec::Vorbis => "Vorbis",
            ACodec::Flac => t("FLAC (sin pérdida)"),
            ACodec::Pcm => t("PCM (WAV, sin comprimir)"),
            ACodec::Copy => t("Copiar sin recomprimir"),
            ACodec::None => t("Sin sonido"),
        }
    }
    fn encoder(self) -> Option<&'static str> {
        match self {
            ACodec::Aac => Some("aac"),
            ACodec::Mp3 => Some("libmp3lame"),
            ACodec::Opus => Some("libopus"),
            ACodec::Vorbis => Some("libvorbis"),
            ACodec::Flac => Some("flac"),
            ACodec::Pcm => Some("pcm_s16le"),
            _ => None,
        }
    }
    /// Lossy codecs take a bitrate.
    pub fn uses_bitrate(self) -> bool {
        matches!(self, ACodec::Aac | ACodec::Mp3 | ACodec::Opus | ACodec::Vorbis)
    }
}

/// Every setting of «Personalizado».
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Custom {
    pub cont: Cont,
    pub v: VCodec,
    pub a: ACodec,
    /// video: a fixed bitrate instead of constant quality
    pub by_bitrate: bool,
    pub crf: u32,
    pub vkbps: u32,
    /// 0 fast, 1 normal, 2 slow (smaller files)
    pub speed: u8,
    /// 0 = keep
    pub height: u32,
    pub fps: u32,
    pub akbps: u32,
    pub arate: u32,
    /// 0 keep, 1 mono, 2 stereo
    pub channels: u8,
    /// processor or graphics card
    pub hw: Hw,
    /// 10-bit colour (HEVC and AV1): smoother gradients, no banding in dark scenes
    pub ten_bit: bool,
}

impl Default for Custom {
    fn default() -> Self {
        Custom { cont: Cont::Mp4, v: VCodec::H264, a: ACodec::Aac, by_bitrate: false, crf: 20, vkbps: 4000, speed: 1, height: 0, fps: 0, akbps: 192, arate: 0, channels: 0, hw: Hw::Cpu, ten_bit: false }
    }
}

impl Custom {
    /// Change the file type, keeping the codecs when they still fit.
    pub fn set_cont(&mut self, c: Cont) {
        self.cont = c;
        let (dv, da) = c.defaults();
        if !c.allows_v(self.v) || (c.has_video() && self.v == VCodec::None) {
            self.set_v(dv);
        }
        if !c.allows_a(self.a) {
            self.a = da;
        }
    }
    pub fn set_v(&mut self, v: VCodec) {
        if v != self.v && v.encodes() {
            self.crf = v.crf_range().1;
        }
        self.v = v;
    }

    fn missing(&self, v: VCodec) -> String {
        if self.hw == Hw::Cpu {
            tf("Este ffmpeg no puede crear {}", &[v.name().to_string()])
        } else {
            tf("{} no puede crear {} en este equipo: elige otro códec o la CPU", &[self.hw.name().to_string(), v.name().to_string()])
        }
    }

    /// The video options for encoder `enc` (quality or bitrate, speed, size, frame rate).
    pub fn video_args(&self, enc: &str) -> Vec<String> {
        let mut a: Vec<String> = vec!["-c:v".into(), enc.into()];
        let mut add = |xs: &[&str]| a.extend(xs.iter().map(std::string::ToString::to_string));
        let s = self.speed.min(2) as usize;
        let v = self.v;
        let crf = self.crf.min(v.crf_range().0);
        // graphics cards with a 0…255 scale for AV1
        let q255 = (crf * 4).min(255).to_string();
        let q = crf.to_string();
        let kb = format!("{}k", self.vkbps.max(100));
        // 8 or 10 bits: the processor and Apple use one name, the graphics cards another
        let deep = self.ten_bit && matches!(v, VCodec::Hevc | VCodec::Av1);
        let (pix_sw, pix_hw) = if deep { ("yuv420p10le", "p010le") } else { ("yuv420p", "nv12") };
        if deep && v == VCodec::Hevc && self.hw != Hw::Cpu {
            add(&["-profile:v", "main10"]);
        }
        let mut filters: Vec<String> = vec![];
        if self.height > 0 {
            filters.push(format!("scale=-2:'min({},ih)'", self.height));
        }
        match self.hw {
            Hw::Cpu => {
                if self.by_bitrate {
                    add(&["-b:v", &kb]);
                } else if enc == "libvpx-vp9" || enc == "libaom-av1" {
                    add(&["-crf", &q, "-b:v", "0"]);
                } else {
                    add(&["-crf", &q]);
                }
                match enc {
                    "libx264" | "libx265" => add(&["-preset", ["veryfast", "medium", "slow"][s]]),
                    "libsvtav1" => add(&["-preset", ["10", "7", "4"][s]]),
                    "libaom-av1" => add(&["-cpu-used", ["8", "5", "3"][s], "-row-mt", "1"]),
                    "libvpx-vp9" => add(&["-deadline", "good", "-cpu-used", ["5", "2", "1"][s], "-row-mt", "1"]),
                    _ => {}
                }
                add(&["-pix_fmt", pix_sw]);
            }
            Hw::Nvidia => {
                if self.by_bitrate {
                    add(&["-b:v", &kb]);
                } else {
                    add(&["-rc", "vbr", "-cq", &q, "-b:v", "0"]);
                }
                add(&["-preset", ["p2", "p4", "p6"][s], "-pix_fmt", if deep { pix_hw } else { "yuv420p" }]);
            }
            Hw::Intel => {
                if self.by_bitrate {
                    add(&["-b:v", &kb]);
                } else {
                    add(&["-global_quality", &q]);
                }
                add(&["-preset", ["veryfast", "medium", "veryslow"][s], "-pix_fmt", pix_hw]);
            }
            Hw::Amd => {
                if self.by_bitrate {
                    add(&["-b:v", &kb]);
                } else {
                    let qq = if v == VCodec::Av1 { &q255 } else { &q };
                    add(&["-rc", "cqp", "-qp_i", qq, "-qp_p", qq]);
                }
                add(&["-quality", ["speed", "balanced", "quality"][s], "-pix_fmt", pix_hw]);
            }
            Hw::Vaapi => {
                // the picture goes up to the card first
                add(&["-vaapi_device", "/dev/dri/renderD128"]);
                if self.by_bitrate {
                    add(&["-rc_mode", "VBR", "-b:v", &kb]);
                } else {
                    let qq = if v == VCodec::Av1 { &q255 } else { &q };
                    add(&["-rc_mode", "CQP", "-qp", qq]);
                }
                filters.push(if deep { "format=p010".into() } else { "format=nv12".into() });
                filters.push("hwupload".into());
            }
            Hw::Apple => {
                if self.by_bitrate {
                    add(&["-b:v", &kb]);
                } else {
                    // 1…100, higher is better
                    let max = v.crf_range().0.max(1);
                    let vt = (100 - crf * 100 / max).clamp(1, 100).to_string();
                    add(&["-q:v", &vt]);
                }
                add(&["-pix_fmt", if deep { pix_hw } else { "yuv420p" }]);
            }
        }
        if v == VCodec::Hevc && matches!(self.cont, Cont::Mp4 | Cont::Mov) {
            // so Apple devices play it
            add(&["-tag:v", "hvc1"]);
        }
        if !filters.is_empty() {
            a.extend(["-vf".into(), filters.join(",")]);
        }
        if self.fps > 0 {
            a.extend(["-r".into(), self.fps.to_string()]);
        }
        a
    }

    /// The ffmpeg options for these settings (`encoders`: what `ffmpeg -encoders` lists, with only
    /// the graphics card encoders that were tried and work).
    pub fn args(&self, encoders: &str) -> Result<Vec<String>, String> {
        let mut a: Vec<String> = vec![];
        let mut push = |xs: &[&str]| a.extend(xs.iter().map(std::string::ToString::to_string));
        if !self.cont.allows_v(self.v) || !self.cont.allows_a(self.a) {
            return Err(t("Esa combinación no cabe en ese tipo de archivo").into());
        }
        if self.v == VCodec::None && self.a == ACodec::None {
            return Err(t("Sin vídeo y sin sonido no queda nada que guardar").into());
        }
        // video
        match self.v {
            VCodec::None => push(&["-vn"]),
            VCodec::Copy => push(&["-c:v", "copy"]),
            v => {
                let enc = v.encoder(encoders, self.hw).ok_or_else(|| self.missing(v))?;
                a.extend(self.video_args(&enc));
            }
        }
        // sound
        match self.a {
            ACodec::None => a.push("-an".into()),
            ACodec::Copy => a.extend(["-c:a".into(), "copy".into()]),
            ac => {
                a.extend(["-c:a".into(), ac.encoder().unwrap_or("aac").into()]);
                if ac.uses_bitrate() {
                    a.extend(["-b:a".into(), format!("{}k", self.akbps.clamp(32, 512))]);
                }
                if self.arate > 0 {
                    // Opus only works at 48 kHz (and some lower rates)
                    let rate = if ac == ACodec::Opus { 48000 } else { self.arate };
                    a.extend(["-ar".into(), rate.to_string()]);
                }
                if self.channels > 0 {
                    a.extend(["-ac".into(), self.channels.to_string()]);
                }
            }
        }
        if matches!(self.cont, Cont::Mp4 | Cont::Mov | Cont::M4a) {
            a.extend(["-movflags".into(), "+faststart".into()]);
        }
        Ok(a)
    }
}

/// A file and its tracks.
type FileStreams = (PathBuf, Vec<StreamInfo>);
/// Extension, ffmpeg options, a description and the part kept (start, end).
pub(super) type Plan = (&'static str, Vec<String>, String, (f64, Option<f64>));

/// How one file went.
#[derive(Clone)]
pub(super) enum Outcome {
    Waiting,
    Working(f32),
    Done(PathBuf),
    Failed(String),
    Cancelled,
}

#[derive(Default)]
pub(super) struct ConverterState {
    pub show: bool,
    pub files: Vec<PathBuf>,
    pub preset: usize,
    /// None: next to each original
    pub out_dir: Option<PathBuf>,
    /// one per file while (and after) converting
    pub outcomes: Arc<Mutex<Vec<Outcome>>>,
    pub running: Option<Arc<AtomicBool>>,
    /// «Personalizado» instead of a ready-made format
    pub custom_mode: bool,
    pub custom: Custom,
    /// what this ffmpeg can encode (`ffmpeg -encoders`), asked once in the background
    pub encoders: Arc<Mutex<Option<String>>>,
    pub encoders_asked: bool,
    /// the graphics card encoders have all been tried
    pub hw_checked: Arc<AtomicBool>,
    /// trimming, loudness and tracks (both modes)
    pub extras: Extras,
    /// the tracks of the first file in the list (asked to ffmpeg in the background)
    pub streams: Arc<Mutex<Option<FileStreams>>>,
    pub streams_asked: Option<PathBuf>,
}

/// Options that go with any format.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Extras {
    /// «1:23», «83» or empty
    pub from: String,
    pub to: String,
    /// same loudness for every song (EBU R128)
    pub normalize: bool,
    /// None: the main one
    pub audio_track: Option<usize>,
    /// None: no subtitles
    pub sub_track: Option<usize>,
}

/// A track inside a file: its number among those of its kind, language and a short description.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct StreamInfo {
    pub audio: bool,
    pub n: usize,
    pub lang: String,
    pub desc: String,
    pub title: String,
}

impl StreamInfo {
    pub fn label(&self) -> String {
        let mut s = format!("{}", self.n + 1);
        if !self.lang.is_empty() && self.lang != "und" {
            s.push_str(&format!(" · {}", self.lang));
        }
        if !self.title.is_empty() {
            s.push_str(&format!(" · {}", self.title));
        }
        s.push_str(&format!(" ({})", self.desc));
        s
    }
}

/// Audio and subtitle tracks from what `ffmpeg -i file` prints.
pub(super) fn parse_streams(text: &str) -> Vec<StreamInfo> {
    let mut v: Vec<StreamInfo> = vec![];
    let (mut na, mut ns) = (0, 0);
    let mut last_was_stream = false;
    for line in text.lines() {
        let l = line.trim();
        if let Some(rest) = l.strip_prefix("Stream #") {
            last_was_stream = false;
            let audio = rest.contains(": Audio: ");
            let sub = rest.contains(": Subtitle: ");
            if !audio && !sub {
                continue;
            }
            let head = rest.split(": ").next().unwrap_or("");
            let lang = head.rsplit_once('(').and_then(|(_, r)| r.strip_suffix(')')).unwrap_or("").to_string();
            let body = rest.split(if audio { ": Audio: " } else { ": Subtitle: " }).nth(1).unwrap_or("");
            // codec and, for sound, the layout (stereo, 5.1…)
            let parts: Vec<&str> = body.split(", ").collect();
            let codec = parts.first().map(|c| c.split_whitespace().next().unwrap_or("")).unwrap_or("");
            let desc = if audio { [codec, parts.get(2).copied().unwrap_or("")].iter().filter(|x| !x.is_empty()).cloned().collect::<Vec<_>>().join(", ") } else { codec.to_string() };
            let n = if audio { na } else { ns };
            if audio {
                na += 1;
            } else {
                ns += 1;
            }
            v.push(StreamInfo { audio, n, lang, desc, title: String::new() });
            last_was_stream = true;
        } else if last_was_stream && l.starts_with("title") {
            if let (Some(s), Some((_, title))) = (v.last_mut(), l.split_once(':')) {
                s.title = title.trim().chars().take(40).collect();
            }
        } else if !l.starts_with("Metadata:") && !l.contains(':') {
            last_was_stream = false;
        }
    }
    v
}

/// Seconds from «1:23», «1:02:03.5» or «83» (empty = not set).
pub(super) fn parse_time(s: &str) -> Result<Option<f64>, ()> {
    let s = s.trim().replace(',', ".");
    if s.is_empty() {
        return Ok(None);
    }
    let mut total = 0.0;
    for p in s.split(':') {
        let x: f64 = p.trim().parse().map_err(|_| ())?;
        if x < 0.0 {
            return Err(());
        }
        total = total * 60.0 + x;
    }
    Ok(Some(total))
}

impl Extras {
    /// The part kept, in seconds.
    pub fn trim(&self) -> Result<(f64, Option<f64>), String> {
        let bad = || t("No entiendo el tiempo del recorte: escríbelo como 1:23 o 83").to_string();
        let a = parse_time(&self.from).map_err(|_| bad())?.unwrap_or(0.0);
        let b = parse_time(&self.to).map_err(|_| bad())?;
        if let Some(b) = b {
            if b <= a {
                return Err(t("El final del recorte tiene que ir después del principio").into());
            }
        }
        Ok((a, b))
    }

    /// ffmpeg options added to the format's: which tracks, trimming, loudness. `args` are the
    /// format's own (to see whether it has sound or copies it).
    pub fn args(&self, format_args: &[String], cont_ext: &str) -> Result<Vec<String>, String> {
        let has = |x: &str| format_args.iter().any(|a| a == x);
        let copies_audio = format_args.windows(2).any(|w| w[0] == "-c:a" && w[1] == "copy");
        let no_audio = has("-an");
        let no_video = has("-vn");
        let mut a: Vec<String> = vec![];
        // tracks: once one is chosen every kind needs its own -map
        if self.audio_track.is_some() || self.sub_track.is_some() {
            if !no_video {
                a.extend(["-map".into(), "0:v:0?".into()]);
            }
            if !no_audio {
                a.extend(["-map".into(), format!("0:a:{}?", self.audio_track.unwrap_or(0))]);
            }
        }
        match self.sub_track {
            Some(n) if !no_video => {
                a.extend(["-map".into(), format!("0:s:{n}?")]);
                let codec = match cont_ext {
                    "mp4" | "mov" => "mov_text",
                    "webm" => "webvtt",
                    _ => "copy",
                };
                a.extend(["-c:s".into(), codec.into()]);
            }
            _ => a.push("-sn".into()),
        }
        let (from, to) = self.trim()?;
        if from > 0.0 {
            a.extend(["-ss".into(), format!("{from:.3}")]);
        }
        if let Some(to) = to {
            a.extend(["-to".into(), format!("{to:.3}")]);
        }
        if self.normalize && !no_audio {
            if copies_audio {
                return Err(t("Para igualar el volumen hay que recomprimir el sonido: elige un códec en vez de «Copiar»").into());
            }
            a.extend(["-af".into(), "loudnorm=I=-16:TP=-1.5:LRA=11".into()]);
            // loudnorm works at 192 kHz: bring it back to a normal rate
            if !has("-ar") {
                a.extend(["-ar".into(), "48000".into()]);
            }
        }
        Ok(a)
    }
}

impl ConverterState {
    /// The extension, ffmpeg options, a description and the part kept, for what is chosen now.
    pub fn plan(&self) -> Result<Plan, String> {
        let (ext, mut args, what) = if self.custom_mode {
            let enc = self.encoders.lock().unwrap().clone().unwrap_or_default();
            let args = self.custom.args(&enc)?;
            (self.custom.cont.ext(), args, format!("{:?}", self.custom))
        } else {
            let p = &PRESETS[self.preset.min(PRESETS.len() - 1)];
            (p.ext, p.args.iter().map(std::string::ToString::to_string).collect::<Vec<_>>(), p.name.to_string())
        };
        let cont = if ext.is_empty() { self.files.first().and_then(|f| f.extension()).map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default() } else { ext.to_string() };
        let extra = self.extras.args(&args, &cont)?;
        // tracks and trimming go before the codecs; it reads better and ffmpeg doesn't mind
        args.splice(0..0, extra);
        Ok((ext, args, what, self.extras.trim()?))
    }
}

/// Where the copy goes: same name with the new extension; if that file exists (or is the
/// original), «name (convertido).ext», «name (convertido 2).ext»…
pub(super) fn output_path(input: &Path, dir: &Path, ext: &str, exists: &dyn Fn(&Path) -> bool) -> PathBuf {
    let stem = input.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| "audio".into());
    let ext = if ext.is_empty() { input.extension().map(|e| e.to_string_lossy().to_string()).unwrap_or_default() } else { ext.to_string() };
    let with = |name: String| if ext.is_empty() { dir.join(name) } else { dir.join(format!("{name}.{ext}")) };
    let first = with(stem.clone());
    if first != input && !exists(&first) {
        return first;
    }
    for n in 1.. {
        let p = with(if n == 1 { format!("{stem} ({})", t("convertido")) } else { format!("{stem} ({} {n})", t("convertido")) });
        if p != input && !exists(&p) {
            return p;
        }
    }
    unreachable!()
}

/// Seconds in an ffmpeg time such as «00:03:21.45».
fn hms(s: &str) -> Option<f64> {
    let mut parts = s.trim().split(':');
    let h: f64 = parts.next()?.parse().ok()?;
    let m: f64 = parts.next()?.parse().ok()?;
    let sec: f64 = parts.next()?.parse().ok()?;
    Some(h * 3600.0 + m * 60.0 + sec)
}

/// From one line of ffmpeg's messages: the input's length («Duration: …») or how far it got («time=…»).
fn parse_line(line: &str) -> (Option<f64>, Option<f64>) {
    let dur = line.split("Duration: ").nth(1).and_then(|r| hms(r.split(',').next()?));
    let at = line.rsplit("time=").next().filter(|_| line.contains("time=")).and_then(|r| hms(r.split_whitespace().next()?));
    (dur, at)
}

/// Convert one file, calling `progress` with 0…1. Stops (and deletes the half-made file) if `stop` is set.
/// `trim`: the part kept (start, end) in seconds, so the progress bar knows the real length.
fn convert_one(ffmpeg: &Path, input: &Path, output: &Path, args: &[String], trim: (f64, Option<f64>), stop: &AtomicBool, progress: &dyn Fn(f32)) -> Result<(), String> {
    use std::io::Read;
    let mut c = std::process::Command::new(ffmpeg);
    c.arg("-hide_banner").arg("-nostdin").arg("-i").arg(input).args(args).arg("-n").arg(output);
    c.stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000);
    }
    let mut child = c.spawn().map_err(|e| e.to_string())?;
    let mut err = child.stderr.take().ok_or("ffmpeg")?;
    let mut buf = [0u8; 4096];
    let mut line = String::new();
    let mut last_lines: Vec<String> = vec![];
    let mut total = 0.0_f64;
    loop {
        if stop.load(Ordering::Relaxed) {
            let _ = child.kill();
            let _ = child.wait();
            let _ = std::fs::remove_file(output);
            return Err(String::new());
        }
        let n = match err.read(&mut buf) {
            Ok(0) | Err(_) => break,
            Ok(n) => n,
        };
        for ch in String::from_utf8_lossy(&buf[..n]).chars() {
            if ch == '\n' || ch == '\r' {
                let (d, at) = parse_line(&line);
                if let Some(d) = d {
                    total = (trim.1.map_or(d, |e| e.min(d)) - trim.0).max(0.1);
                }
                if let (Some(at), true) = (at, total > 0.0) {
                    progress((at / total).clamp(0.0, 1.0) as f32);
                }
                if !line.trim().is_empty() && !line.contains("time=") {
                    last_lines.push(line.trim().to_string());
                    if last_lines.len() > 4 {
                        last_lines.remove(0);
                    }
                }
                line.clear();
            } else {
                line.push(ch);
            }
        }
    }
    let status = child.wait().map_err(|e| e.to_string())?;
    if status.success() {
        Ok(())
    } else {
        let _ = std::fs::remove_file(output);
        Err(last_lines.iter().rev().find(|l| !l.starts_with("Conversion failed")).cloned().unwrap_or_else(|| tf("ffmpeg terminó con error ({})", &[status.to_string()])))
    }
}

/// Trimming, loudness and tracks: for any format.
fn extras_ui(ui: &mut egui::Ui, x: &mut Extras, streams: Option<&[StreamInfo]>, files: usize, dim: egui::Color32) {
    ui.add_space(4.0);
    egui::Grid::new("conv_extras").num_columns(2).spacing([12.0, 6.0]).show(ui, |ui| {
        ui.label(t("✂ Recortar"));
        ui.horizontal(|ui| {
            ui.label(t("desde"));
            ui.add(egui::TextEdit::singleline(&mut x.from).desired_width(70.0).hint_text("0:00"));
            ui.label(t("hasta"));
            ui.add(egui::TextEdit::singleline(&mut x.to).desired_width(70.0).hint_text(t("el final")));
            if (!x.from.is_empty() || !x.to.is_empty()) && ui.small_button("✖").on_hover_text(t("Sin recorte")).clicked() {
                x.from.clear();
                x.to.clear();
            }
        })
        .response
        .on_hover_text(t("Minutos y segundos, como 1:23 o 0:45.5. Vacío = desde el principio o hasta el final."));
        ui.end_row();

        ui.label(t("🔊 Volumen"));
        ui.checkbox(&mut x.normalize, t("Igualar el volumen (todas suenan igual de fuerte)"))
            .on_hover_text(t("Ajusta cada canción a la misma sonoridad (EBU R128, −16 LUFS), sin que sature. El sonido se vuelve a comprimir."));
        ui.end_row();

        // tracks, when the first file has more than one audio or any subtitles
        if let Some(list) = streams {
            let audios: Vec<&StreamInfo> = list.iter().filter(|s| s.audio).collect();
            let subs: Vec<&StreamInfo> = list.iter().filter(|s| !s.audio).collect();
            if audios.len() > 1 {
                ui.label(t("Pista de audio"));
                let name = |n: Option<usize>| match n {
                    None => tf("Principal ({})", &[audios.first().map(|s| s.label()).unwrap_or_default()]),
                    Some(i) => audios.get(i).map(|s| s.label()).unwrap_or_else(|| (i + 1).to_string()),
                };
                egui::ComboBox::from_id_salt("conv_atrack").width(260.0).selected_text(name(x.audio_track)).show_ui(ui, |ui| {
                    ui.selectable_value(&mut x.audio_track, None, name(None));
                    for s in &audios {
                        ui.selectable_value(&mut x.audio_track, Some(s.n), s.label());
                    }
                });
                ui.end_row();
            }
            if !subs.is_empty() {
                ui.label(t("Subtítulos"));
                let name = |n: Option<usize>| match n {
                    None => t("Sin subtítulos").to_string(),
                    Some(i) => subs.get(i).map(|s| s.label()).unwrap_or_else(|| (i + 1).to_string()),
                };
                egui::ComboBox::from_id_salt("conv_strack").width(260.0).selected_text(name(x.sub_track)).show_ui(ui, |ui| {
                    ui.selectable_value(&mut x.sub_track, None, name(None));
                    for s in &subs {
                        ui.selectable_value(&mut x.sub_track, Some(s.n), s.label());
                    }
                })
                .response
                .on_hover_text(t("Se guardan como pista que se puede activar (no quemados en la imagen). En MP4 y WebM solo valen los de texto."));
                ui.end_row();
            }
            if (audios.len() > 1 || !subs.is_empty()) && files > 1 {
                ui.label("");
                ui.label(RichText::new(t("Las pistas se ven en el primer archivo; en los demás se usa el mismo número de pista si lo tienen.")).small().color(dim));
                ui.end_row();
            }
        }
    });
}

/// The «⚙ Personalizado» settings.
fn custom_ui(ui: &mut egui::Ui, c: &mut Custom, encoders: &str, checking: bool, dim: egui::Color32) {
    let known = !encoders.is_empty();
    egui::Grid::new("conv_custom").num_columns(2).spacing([12.0, 6.0]).show(ui, |ui| {
        // file type
        ui.label(t("Tipo de archivo"));
        let mut cont = c.cont;
        egui::ComboBox::from_id_salt("conv_cont").width(200.0).selected_text(format!(".{}", c.cont.ext())).show_ui(ui, |ui| {
            for has_video in [true, false] {
                ui.label(RichText::new(if has_video { t("Vídeo") } else { t("Solo audio") }).strong());
                for k in Cont::ALL.iter().filter(|k| k.has_video() == has_video) {
                    ui.selectable_value(&mut cont, *k, format!(".{}", k.ext()));
                }
            }
        });
        if cont != c.cont {
            c.set_cont(cont);
        }
        ui.end_row();

        // video
        if c.cont.has_video() {
            ui.label(t("Vídeo"));
            let mut v = c.v;
            egui::ComboBox::from_id_salt("conv_v").width(200.0).selected_text(c.v.name()).show_ui(ui, |ui| {
                for k in VCodec::ALL.iter().filter(|k| c.cont.allows_v(**k)) {
                    let missing = k.encodes() && known && Hw::ALL.iter().all(|h| k.encoder(encoders, *h).is_none());
                    let r = ui.add_enabled(!missing, egui::SelectableLabel::new(v == *k, k.name()));
                    let r = r.on_disabled_hover_text(t("Tu ffmpeg no trae este códec"));
                    if r.clicked() {
                        v = *k;
                    }
                }
            });
            if v != c.v {
                c.set_v(v);
                // the graphics card can't make this one: back to the processor
                if known && c.v.encodes() && c.v.encoder(encoders, c.hw).is_none() {
                    c.hw = Hw::Cpu;
                }
            }
            ui.end_row();
            if c.v.encodes() {
                ui.label(t("Codificar con"));
                ui.horizontal(|ui| {
                    // the processor always; graphics cards only when they were tried and work here
                    let usable: Vec<Hw> = Hw::ALL.into_iter().filter(|h| *h == Hw::Cpu || [VCodec::H264, VCodec::Hevc, VCodec::Av1, VCodec::Vp9].iter().any(|v| v.encoder(encoders, *h).is_some())).collect();
                    egui::ComboBox::from_id_salt("conv_hw").width(200.0).selected_text(c.hw.name()).show_ui(ui, |ui| {
                        for h in &usable {
                            let can = c.v.encoder(encoders, *h).is_some() || !known;
                            let r = ui.add_enabled(can, egui::SelectableLabel::new(c.hw == *h, h.name()));
                            let r = r.on_disabled_hover_text(tf("Esta tarjeta no puede crear {}", &[c.v.name().to_string()]));
                            if r.clicked() {
                                c.hw = *h;
                            }
                        }
                    })
                    .response
                    .on_hover_text(t("La CPU da la mejor calidad por tamaño; la GPU (tarjeta gráfica) es mucho más rápida y deja el ordenador libre."));
                    if checking {
                        ui.add(egui::Spinner::new());
                        ui.label(RichText::new(t("probando la tarjeta gráfica…")).small().color(dim));
                    } else if usable.len() == 1 {
                        ui.label(RichText::new(t("No se encontró una GPU que funcione con ffmpeg")).small().color(dim));
                    }
                });
                ui.end_row();
                ui.label(t("Calidad del vídeo"));
                ui.horizontal(|ui| {
                    ui.radio_value(&mut c.by_bitrate, false, t("Calidad constante"))
                        .on_hover_text(t("Recomendado: cada parte del vídeo recibe lo que necesita. Número más bajo = mejor imagen y archivo más grande."));
                    ui.radio_value(&mut c.by_bitrate, true, t("Bitrate fijo")).on_hover_text(t("Para cuando necesitas un tamaño concreto"));
                });
                ui.end_row();
                ui.label("");
                if c.by_bitrate {
                    ui.add(egui::Slider::new(&mut c.vkbps, 300..=40000).logarithmic(true).suffix(" kbps"));
                } else {
                    let (max, def) = c.v.crf_range();
                    ui.horizontal(|ui| {
                        ui.add(egui::Slider::new(&mut c.crf, 0..=max).text("CRF"));
                        if c.crf != def && ui.small_button(t("Normal")).clicked() {
                            c.crf = def;
                        }
                    });
                }
                ui.end_row();
                ui.label(t("Velocidad"));
                ui.horizontal(|ui| {
                    ui.selectable_value(&mut c.speed, 0, t("Rápida"));
                    ui.selectable_value(&mut c.speed, 1, t("Normal"));
                    ui.selectable_value(&mut c.speed, 2, t("Lenta (archivo más pequeño)"));
                });
                ui.end_row();
                if matches!(c.v, VCodec::Hevc | VCodec::Av1) {
                    ui.label(t("Color"));
                    ui.checkbox(&mut c.ten_bit, t("10 bits (degradados más suaves)"))
                        .on_hover_text(t("Evita las «bandas» en cielos y escenas oscuras, con casi el mismo tamaño. Algunos televisores y móviles antiguos no lo reproducen."));
                    ui.end_row();
                }
                ui.label(t("Resolución"));
                let name = |h: u32| if h == 0 { t("Como el original").to_string() } else { format!("{h}p") };
                egui::ComboBox::from_id_salt("conv_h").width(200.0).selected_text(name(c.height)).show_ui(ui, |ui| {
                    for h in [0, 2160, 1440, 1080, 720, 480, 360] {
                        ui.selectable_value(&mut c.height, h, name(h));
                    }
                })
                .response
                .on_hover_text(t("Nunca se agranda: solo se reduce si el original es mayor"));
                ui.end_row();
                ui.label(t("Fotogramas por segundo"));
                let name = |f: u32| if f == 0 { t("Como el original").to_string() } else { f.to_string() };
                egui::ComboBox::from_id_salt("conv_fps").width(200.0).selected_text(name(c.fps)).show_ui(ui, |ui| {
                    for f in [0, 24, 25, 30, 50, 60] {
                        ui.selectable_value(&mut c.fps, f, name(f));
                    }
                });
                ui.end_row();
            }
        }

        // sound
        ui.label(t("Sonido"));
        egui::ComboBox::from_id_salt("conv_a").width(200.0).selected_text(c.a.name()).show_ui(ui, |ui| {
            for k in ACodec::ALL.iter().filter(|k| c.cont.allows_a(**k)) {
                ui.selectable_value(&mut c.a, *k, k.name());
            }
        });
        ui.end_row();
        if c.a.uses_bitrate() {
            ui.label(t("Bitrate del sonido"));
            egui::ComboBox::from_id_salt("conv_ab").width(200.0).selected_text(format!("{} kbps", c.akbps)).show_ui(ui, |ui| {
                for k in [64, 96, 128, 160, 192, 256, 320] {
                    ui.selectable_value(&mut c.akbps, k, format!("{k} kbps"));
                }
            });
            ui.end_row();
        }
        if !matches!(c.a, ACodec::Copy | ACodec::None) {
            ui.label(t("Frecuencia"));
            let name = |r: u32| if r == 0 { t("Como el original").to_string() } else { format!("{} Hz", r) };
            egui::ComboBox::from_id_salt("conv_ar").width(200.0).selected_text(name(c.arate)).show_ui(ui, |ui| {
                if c.a == ACodec::Opus && c.arate == 44100 {
                    c.arate = 48000;
                }
                for r in [0, 44100, 48000].into_iter().filter(|r| !(c.a == ACodec::Opus && *r == 44100)) {
                    ui.selectable_value(&mut c.arate, r, name(r));
                }
            });
            ui.end_row();
            ui.label(t("Canales"));
            ui.horizontal(|ui| {
                ui.selectable_value(&mut c.channels, 0, t("Como el original"));
                ui.selectable_value(&mut c.channels, 2, t("Estéreo"));
                ui.selectable_value(&mut c.channels, 1, t("Mono"));
            });
            ui.end_row();
        }
    });
    if !known {
        ui.label(RichText::new(t("Comprobando qué códecs trae tu ffmpeg…")).small().color(dim));
    }
}

impl App {
    pub(super) fn open_converter(&mut self) {
        self.converter.show = true;
    }

    fn converter_add_files(&mut self) {
        if let Some(v) = rfd::FileDialog::new().add_filter(t("Audio y vídeo"), INPUT_EXTS).add_filter(t("Todos los archivos"), &["*"]).pick_files() {
            if self.converter.running.is_none() {
                self.converter.outcomes.lock().unwrap().clear();
            }
            for p in v {
                if !self.converter.files.contains(&p) {
                    self.converter.files.push(p);
                }
            }
        }
    }

    fn converter_start(&mut self) {
        let Some(ffmpeg) = tools::find_ffmpeg() else { return };
        let files = self.converter.files.clone();
        let (ext, args, what, trim) = match self.converter.plan() {
            Ok(x) => x,
            Err(e) => {
                self.status = e;
                return;
            }
        };
        let out_dir = self.converter.out_dir.clone();
        let outcomes = self.converter.outcomes.clone();
        *outcomes.lock().unwrap() = vec![Outcome::Waiting; files.len()];
        let stop = Arc::new(AtomicBool::new(false));
        self.converter.running = Some(stop.clone());
        crate::debug::log(format!("convertir: {} archivo(s) a {what}: {}", files.len(), args.join(" ")));
        std::thread::spawn(move || {
            // files being written now, so two with the same name don't pick the same output
            let mut taken: Vec<PathBuf> = vec![];
            for (i, input) in files.iter().enumerate() {
                let set = |o: Outcome| {
                    if let Some(x) = outcomes.lock().unwrap().get_mut(i) {
                        *x = o;
                    }
                };
                if stop.load(Ordering::Relaxed) {
                    set(Outcome::Cancelled);
                    continue;
                }
                set(Outcome::Working(0.0));
                let dir = out_dir.clone().or_else(|| input.parent().map(Path::to_path_buf)).unwrap_or_default();
                let output = output_path(input, &dir, ext, &|p| p.exists() || taken.iter().any(|t| t == p));
                taken.push(output.clone());
                let r = convert_one(&ffmpeg, input, &output, &args, trim, &stop, &|f| set(Outcome::Working(f)));
                set(match r {
                    Ok(()) => Outcome::Done(output),
                    Err(e) if e.is_empty() => Outcome::Cancelled,
                    Err(e) => Outcome::Failed(e),
                });
            }
            // the window sees the end when every file has an outcome
            stop.store(true, Ordering::Relaxed);
        });
    }

    pub(super) fn converter_window(&mut self, ctx: &egui::Context) {
        let mut open = self.converter.show;
        let dim = self.th.dim;
        // finished? (the worker sets the flag at the end; a cancel sets it earlier)
        let outcomes: Vec<Outcome> = self.converter.outcomes.lock().unwrap().clone();
        let working = outcomes.iter().any(|o| matches!(o, Outcome::Waiting | Outcome::Working(_)));
        if let Some(stop) = &self.converter.running {
            if !working && stop.load(Ordering::Relaxed) {
                self.converter.running = None;
                let ok = outcomes.iter().filter(|o| matches!(o, Outcome::Done(_))).count();
                self.status = tf("Conversión terminada: {} de {} archivos", &[ok.to_string(), outcomes.len().to_string()]);
            } else {
                ctx.request_repaint_after(std::time::Duration::from_millis(100));
            }
        }
        let running = self.converter.running.is_some();
        // which encoders this ffmpeg has (AV1, HEVC, graphics card…), once
        if !self.converter.encoders_asked && self.has_ffmpeg {
            self.converter.encoders_asked = true;
            if let Some(ff) = tools::find_ffmpeg() {
                let slot = self.converter.encoders.clone();
                let done = self.converter.hw_checked.clone();
                std::thread::spawn(move || {
                    let list = tools::ffmpeg_encoders(&ff);
                    // just the names, one word each
                    let names: Vec<String> = list.lines().filter_map(|l| l.split_whitespace().nth(1)).map(str::to_string).collect();
                    let hw = Hw::all_encoders();
                    let is_hw = |n: &str| hw.iter().any(|(_, _, e)| e == n);
                    // the processor ones are ready at once…
                    let mut usable: Vec<String> = names.iter().filter(|n| !is_hw(n)).cloned().collect();
                    *slot.lock().unwrap() = Some(usable.join(" "));
                    // …the graphics card ones only if they really work here
                    for (v, h, e) in hw.clone() {
                        if names.contains(&e) && hw_works(&ff, v, h, &e) {
                            usable.push(e);
                            *slot.lock().unwrap() = Some(usable.join(" "));
                        }
                    }
                    crate::debug::log(format!("convertir: GPU que funcionan: {}", usable.iter().filter(|n| is_hw(n)).cloned().collect::<Vec<_>>().join(", ")));
                    done.store(true, Ordering::Relaxed);
                });
            }
        }
        // the tracks of the first file (audio languages, subtitles)
        let first = self.converter.files.first().cloned();
        if first != self.converter.streams_asked {
            self.converter.streams_asked = first.clone();
            self.converter.extras.audio_track = None;
            self.converter.extras.sub_track = None;
            *self.converter.streams.lock().unwrap() = None;
            if let (Some(f), Some(ff)) = (first, tools::find_ffmpeg()) {
                let slot = self.converter.streams.clone();
                std::thread::spawn(move || {
                    let mut c = std::process::Command::new(ff);
                    c.args(["-hide_banner", "-nostdin", "-i"]).arg(&f);
                    c.stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::piped());
                    #[cfg(windows)]
                    {
                        use std::os::windows::process::CommandExt;
                        c.creation_flags(0x0800_0000);
                    }
                    let text = c.output().map(|o| String::from_utf8_lossy(&o.stderr).to_string()).unwrap_or_default();
                    *slot.lock().unwrap() = Some((f, parse_streams(&text)));
                });
                ctx.request_repaint_after(std::time::Duration::from_millis(300));
            }
        }
        let checking = self.converter.encoders_asked && !self.converter.hw_checked.load(Ordering::Relaxed);
        if checking {
            ctx.request_repaint_after(std::time::Duration::from_millis(250));
        }
        Win::new(t("🔁 Convertir audio y vídeo")).id(egui::Id::new("converter_window")).open(&mut open).default_width(620.0).vscroll(true).show(ctx, |ui| {
            ui.label(RichText::new(t("Pasa canciones y vídeos a otro formato con ffmpeg. Se crea una copia: el original no se toca y nunca se sobrescribe nada.")).small().color(dim));
            ui.add_space(4.0);
            if !self.has_ffmpeg {
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(t("Hace falta ffmpeg para convertir.")).color(crate::theme::warn()));
                    let installing = self.job.as_ref().filter(|j| j.label == t("Instalando ffmpeg")).map(|j| j.progress.get());
                    match installing {
                        Some(p) => {
                            ui.add(egui::Spinner::new());
                            ui.label(tf("Instalando… {} %", &[format!("{:.0}", p * 100.0)]));
                        }
                        None => {
                            if ui.add_enabled(!self.busy(), egui::Button::new(t("Instalar ffmpeg (unos 80 MB)"))).clicked() {
                                self.start_install_ffmpeg();
                            }
                        }
                    }
                });
                ui.add_space(4.0);
            }

            // the files
            ui.horizontal(|ui| {
                if ui.add_enabled(!running, egui::Button::new(t("➕ Añadir archivos…"))).clicked() {
                    self.converter_add_files();
                }
                if !self.converter.files.is_empty() && ui.add_enabled(!running, egui::Button::new(t("Vaciar la lista"))).clicked() {
                    self.converter.files.clear();
                    self.converter.outcomes.lock().unwrap().clear();
                }
            });
            if self.converter.files.is_empty() {
                ui.label(RichText::new(t("Todavía no hay archivos: pulsa «Añadir archivos…».")).color(dim));
            }
            let mut remove = None;
            egui::ScrollArea::vertical().max_height(220.0).auto_shrink([false, true]).show(ui, |ui| {
                egui::Grid::new("conv_files").num_columns(3).spacing([10.0, 4.0]).striped(true).show(ui, |ui| {
                    for (i, f) in self.converter.files.iter().enumerate() {
                        let name = f.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                        ui.label(&name).on_hover_text(f.display().to_string());
                        match outcomes.get(i) {
                            Some(Outcome::Working(p)) => {
                                ui.add(egui::ProgressBar::new(*p).desired_width(180.0).show_percentage());
                            }
                            Some(Outcome::Waiting) => {
                                ui.label(RichText::new(t("En espera")).color(dim));
                            }
                            Some(Outcome::Done(out)) => {
                                ui.horizontal(|ui| {
                                    let out_name = out.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                                    ui.label(RichText::new(format!("✔ {out_name}")).color(self.th.accent)).on_hover_text(out.display().to_string());
                                    if ui.small_button("📂").on_hover_text(t("Abrir la carpeta")).clicked() {
                                        if let Some(d) = out.parent() {
                                            tools::open_folder(d);
                                        }
                                    }
                                });
                            }
                            Some(Outcome::Failed(e)) => {
                                ui.label(RichText::new(t("✖ No se pudo")).color(egui::Color32::from_rgb(255, 110, 110))).on_hover_text(e);
                            }
                            Some(Outcome::Cancelled) => {
                                ui.label(RichText::new(t("Cancelado")).color(dim));
                            }
                            None => {
                                ui.label("");
                            }
                        }
                        if !running && ui.small_button("✖").on_hover_text(t("Quitar de la lista")).clicked() {
                            remove = Some(i);
                        }
                        ui.end_row();
                    }
                });
            });
            if let Some(i) = remove {
                self.converter.files.remove(i);
                self.converter.outcomes.lock().unwrap().clear();
            }

            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.add_enabled_ui(!running, |ui| {
                    ui.selectable_value(&mut self.converter.custom_mode, false, t("Formatos listos"));
                    ui.selectable_value(&mut self.converter.custom_mode, true, t("⚙ Personalizado"))
                        .on_hover_text(t("Elige tú el tipo de archivo, los códecs (H.264, HEVC, AV1, VP9, Opus…), la calidad o el bitrate, la resolución…"));
                });
            });
            let encoders = self.converter.encoders.lock().unwrap().clone();
            if self.converter.custom_mode {
                ui.add_enabled_ui(!running, |ui| custom_ui(ui, &mut self.converter.custom, encoders.as_deref().unwrap_or(""), checking, dim));
            }
            egui::Grid::new("conv_opts").num_columns(2).spacing([12.0, 8.0]).show(ui, |ui| {
                if !self.converter.custom_mode {
                    ui.label(t("Formato"));
                    let cur = self.converter.preset.min(PRESETS.len() - 1);
                    ui.add_enabled_ui(!running, |ui| {
                        egui::ComboBox::from_id_salt("conv_preset").width(360.0).selected_text(t(PRESETS[cur].name)).show_ui(ui, |ui| {
                            for video in [false, true] {
                                ui.label(RichText::new(if video { t("Vídeo") } else { t("Solo audio") }).strong().color(self.th.accent));
                                for (i, p) in PRESETS.iter().enumerate().filter(|(_, p)| p.video == video) {
                                    ui.selectable_value(&mut self.converter.preset, i, t(p.name));
                                }
                            }
                        });
                    });
                    ui.end_row();
                }
                ui.label(t("Guardar en"));
                ui.add_enabled_ui(!running, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        let mut beside = self.converter.out_dir.is_none();
                        if ui.radio_value(&mut beside, true, t("La misma carpeta que el original")).clicked() {
                            self.converter.out_dir = None;
                        }
                        let other = match &self.converter.out_dir {
                            Some(d) => d.display().to_string(),
                            None => t("Otra carpeta…").to_string(),
                        };
                        if ui.radio(!beside, other).clicked() {
                            if let Some(d) = rfd::FileDialog::new().pick_folder() {
                                self.converter.out_dir = Some(d);
                            }
                        }
                    });
                });
                ui.end_row();
            });
            let streams = self.converter.streams.lock().unwrap().clone();
            ui.add_enabled_ui(!running, |ui| extras_ui(ui, &mut self.converter.extras, streams.as_ref().map(|s| s.1.as_slice()), self.converter.files.len(), dim));
            let video = if self.converter.custom_mode { self.converter.custom.v.encodes() } else { PRESETS[self.converter.preset.min(PRESETS.len() - 1)].video };
            if video {
                ui.label(RichText::new(t("Convertir vídeo puede tardar varios minutos por canción.")).small().color(dim));
            }
            let plan = self.converter.plan();
            match &plan {
                Err(e) => {
                    ui.label(RichText::new(format!("⚠ {e}")).color(crate::theme::warn()));
                }
                Ok((ext, args, _, _)) => {
                    egui::CollapsingHeader::new(RichText::new(t("Ver la orden de ffmpeg")).small()).id_salt("conv_cmd").show(ui, |ui| {
                        let cmd = format!("ffmpeg -i <{}> {} <{}.{}>", t("archivo"), args.join(" "), t("archivo"), ext);
                        ui.add(egui::Label::new(RichText::new(cmd).monospace().small()).wrap());
                    });
                }
            }

            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if running {
                    let done = outcomes.iter().filter(|o| !matches!(o, Outcome::Waiting | Outcome::Working(_))).count();
                    let cur = outcomes.iter().find_map(|o| if let Outcome::Working(p) = o { Some(*p) } else { None }).unwrap_or(0.0);
                    let total = outcomes.len().max(1) as f32;
                    ui.add(egui::ProgressBar::new((done as f32 + cur) / total).desired_width(260.0).text(tf("{} de {}", &[(done + 1).min(outcomes.len()).to_string(), outcomes.len().to_string()])));
                    if ui.button(t("⏹ Cancelar")).clicked() {
                        if let Some(s) = &self.converter.running {
                            s.store(true, Ordering::Relaxed);
                        }
                    }
                } else {
                    let can = self.has_ffmpeg && !self.converter.files.is_empty() && plan.is_ok();
                    let b = egui::Button::new(RichText::new(t("▶ Convertir")).strong().color(egui::Color32::WHITE)).fill(self.th.accent);
                    if ui.add_enabled(can, b).clicked() {
                        self.converter_start();
                    }
                }
            });
        });
        // closing the window stops the conversion
        if !open {
            if let Some(s) = &self.converter.running {
                s.store(true, Ordering::Relaxed);
            }
        }
        self.converter.show = open;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn copies_never_overwrite_anything() {
        let dir = Path::new("/m");
        let none = |_: &Path| false;
        assert_eq!(output_path(Path::new("/m/Canción.webm"), dir, "mp3", &none), PathBuf::from("/m/Canción.mp3"));
        // same format as the original: never the original itself
        let out = output_path(Path::new("/m/a.mp3"), dir, "mp3", &none);
        assert!(out != Path::new("/m/a.mp3") && out.to_string_lossy().ends_with(").mp3"));
        // taken names are skipped
        let taken = |p: &Path| p == Path::new("/m/a.ogg");
        let out = output_path(Path::new("/m/a.mp3"), dir, "ogg", &taken);
        assert!(out != Path::new("/m/a.ogg") && out.extension().unwrap() == "ogg");
        // keeping the extension
        let out = output_path(Path::new("/m/v.mkv"), dir, "", &none);
        assert_eq!(out.extension().unwrap(), "mkv");
        assert!(out != Path::new("/m/v.mkv"));
    }

    #[test]
    fn reads_length_and_progress_from_ffmpeg() {
        assert_eq!(parse_line("  Duration: 00:03:21.50, start: 0.000000, bitrate: 128 kb/s").0, Some(201.5));
        let (_, at) = parse_line("size=    1024kB time=00:01:00.25 bitrate= 139.3kbits/s speed=40x");
        assert_eq!(at, Some(60.25));
        assert_eq!(parse_line("Stream #0:0: Audio: mp3"), (None, None));
    }

    /// Really converts with every format (only where ffmpeg is installed).
    #[test]
    fn converts_a_real_file_with_every_format() {
        let Some(ff) = tools::find_ffmpeg() else { return };
        let dir = std::env::temp_dir().join(format!("ust-conv-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let src = dir.join("prueba.mkv");
        let ok = std::process::Command::new(&ff)
            .args(["-hide_banner", "-loglevel", "error", "-f", "lavfi", "-i", "testsrc=size=1280x960:rate=10:duration=2", "-f", "lavfi", "-i", "sine=frequency=440:duration=2", "-c:v", "mpeg4", "-c:a", "pcm_s16le", "-shortest", "-y"])
            .arg(&src)
            .status()
            .map(|s| s.success())
            .unwrap_or(false);
        if !ok {
            return;
        }
        let stop = AtomicBool::new(false);
        for p in PRESETS {
            let out = output_path(&src, &dir, p.ext, &|x| x.exists());
            let last = std::cell::Cell::new(0.0_f32);
            let r = convert_one(&ff, &src, &out, &p.args.iter().map(|s| s.to_string()).collect::<Vec<_>>(), (0.0, None), &stop, &|f| last.set(f));
            // an ffmpeg without that encoder can't make it: say which, don't fail
            match r {
                Ok(()) => assert!(std::fs::metadata(&out).map(|m| m.len() > 0).unwrap_or(false), "{}", p.name),
                Err(e) => eprintln!("{}: {e}", p.name),
            }
        }
        // custom settings: every video codec, with different sound, sizes and bitrates
        let enc: String = tools::ffmpeg_encoders(&ff).lines().filter_map(|l| l.split_whitespace().nth(1)).collect::<Vec<_>>().join(" ");
        let mut combos = vec![];
        // the graphics card encoders that work on this computer
        for (v, hw, e) in Hw::all_encoders() {
            if enc.split_whitespace().any(|w| w == e) && hw_works(&ff, v, hw, &e) {
                eprintln!("GPU que funciona aquí: {e}");
                let mut c = Custom { hw, height: 480, ..Custom::default() };
                c.set_cont(Cont::Mkv);
                c.set_v(v);
                combos.push(c);
            }
        }
        for cont in [Cont::Mp4, Cont::Mkv, Cont::Webm, Cont::Mov] {
            for v in VCodec::ALL.into_iter().filter(|v| cont.allows_v(*v) && *v != VCodec::None && !(cont == Cont::Webm && *v == VCodec::Copy)) {
                let mut c = Custom::default();
                c.set_cont(cont);
                c.set_v(v);
                c.speed = 0;
                c.height = 480;
                c.by_bitrate = v == VCodec::Vp9;
                combos.push(c);
            }
        }
        for cont in [Cont::Mp3, Cont::M4a, Cont::Ogg, Cont::Opus, Cont::Flac, Cont::Wav] {
            let mut c = Custom::default();
            c.set_cont(cont);
            c.arate = 44100;
            c.channels = 1;
            combos.push(c);
        }
        for c in combos {
            let args = c.args(&enc).unwrap_or_else(|e| panic!("{c:?}: {e}"));
            let out = output_path(&src, &dir, c.cont.ext(), &|x| x.exists());
            match convert_one(&ff, &src, &out, &args, (0.0, None), &stop, &|_| {}) {
                Ok(()) => assert!(std::fs::metadata(&out).map(|m| m.len() > 0).unwrap_or(false)),
                Err(e) => panic!("{:?} {:?} {:?}: {e}", c.cont, c.v, c.a),
            }
        }
        // the original is untouched
        assert!(src.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn custom_settings_make_the_right_options() {
        let enc = "libx264 libx265 libsvtav1 libaom-av1 libvpx-vp9 h264_nvenc aac libopus";
        let mut c = Custom::default();
        c.set_cont(Cont::Mkv);
        c.set_v(VCodec::Av1);
        c.a = ACodec::Opus;
        c.akbps = 128;
        c.height = 1080;
        let a = c.args(enc).unwrap().join(" ");
        assert!(a.contains("-c:v libsvtav1") && a.contains("-crf 30") && a.contains("-c:a libopus -b:a 128k") && a.contains("min(1080,ih)"), "{a}");
        // HEVC in MP4 gets the tag Apple needs
        c.set_cont(Cont::Mp4);
        c.set_v(VCodec::Hevc);
        assert!(c.args(enc).unwrap().join(" ").contains("-tag:v hvc1"));
        // a fixed bitrate
        c.by_bitrate = true;
        c.vkbps = 2500;
        assert!(c.args(enc).unwrap().join(" ").contains("-b:v 2500k"));
        // graphics card when it is there
        c.hw = Hw::Nvidia;
        c.set_v(VCodec::H264);
        assert!(c.args(enc).unwrap().join(" ").contains("h264_nvenc"));
        // a graphics card that can't make AV1 here says so
        c.set_v(VCodec::Av1);
        assert!(c.args(enc).is_err());
        // each card gets its own quality options
        c.by_bitrate = false;
        c.set_v(VCodec::Hevc);
        for (hw, enc, want) in [
            (Hw::Intel, "hevc_qsv", "-global_quality"),
            (Hw::Amd, "hevc_amf", "-qp_i"),
            (Hw::Vaapi, "hevc_vaapi", "hwupload"),
            (Hw::Apple, "hevc_videotoolbox", "-q:v"),
            (Hw::Nvidia, "hevc_nvenc", "-cq"),
        ] {
            c.hw = hw;
            let a = c.args(&format!("aac {enc}")).unwrap().join(" ");
            assert!(a.contains(enc) && a.contains(want), "{a}");
        }
        // a WebM only takes VP9/AV1 and Opus/Vorbis: switching fixes the codecs
        c.set_cont(Cont::Webm);
        assert!(Cont::Webm.allows_v(c.v) && Cont::Webm.allows_a(c.a));
        // audio-only files drop the video
        c.set_cont(Cont::Opus);
        assert_eq!((c.v, c.a), (VCodec::None, ACodec::Opus));
        assert!(c.args(enc).unwrap().contains(&"-vn".to_string()));
        // a codec this ffmpeg lacks
        let mut d = Custom::default();
        d.set_v(VCodec::Av1);
        assert!(d.args("libx264 aac").is_err());
        // nothing left
        d.set_v(VCodec::None);
        d.a = ACodec::None;
        assert!(d.args(enc).is_err());
    }

    #[test]
    fn reads_tracks_and_times() {
        let txt = "Input #0, matroska,webm, from 'a.mkv':\n  Duration: 00:03:00.00, start: 0.000000, bitrate: 1 kb/s\n  Stream #0:0: Video: h264 (High), yuv420p, 1920x1080\n  Stream #0:1(spa): Audio: aac (LC), 48000 Hz, stereo, fltp (default)\n    Metadata:\n      title           : Castellano\n  Stream #0:2(eng): Audio: ac3, 48000 Hz, 5.1(side), fltp\n  Stream #0:3(spa): Subtitle: subrip (default)\n  Stream #0:4[0x1100](jpn): Audio: mp3, 44100 Hz, mono\n";
        let s = parse_streams(txt);
        assert_eq!(s.len(), 4);
        assert_eq!((s[0].audio, s[0].n, s[0].lang.as_str(), s[0].title.as_str()), (true, 0, "spa", "Castellano"));
        assert_eq!(s[0].desc, "aac, stereo");
        assert_eq!((s[1].n, s[1].lang.as_str(), s[1].desc.as_str()), (1, "eng", "ac3, 5.1(side)"));
        assert_eq!((s[2].audio, s[2].n, s[2].desc.as_str()), (false, 0, "subrip"));
        assert_eq!((s[3].n, s[3].lang.as_str()), (2, "jpn"));
        assert!(s[1].title.is_empty());

        assert_eq!(parse_time(""), Ok(None));
        assert_eq!(parse_time("83"), Ok(Some(83.0)));
        assert_eq!(parse_time("1:23"), Ok(Some(83.0)));
        assert_eq!(parse_time("1:02:03,5"), Ok(Some(3723.5)));
        assert!(parse_time("abc").is_err());

        let mut x = Extras { from: "1:00".into(), to: "0:30".into(), ..Default::default() };
        assert!(x.trim().is_err());
        x.to = "2:00".into();
        let fmt: Vec<String> = ["-c:v", "libx264", "-c:a", "aac"].iter().map(|s| s.to_string()).collect();
        x.normalize = true;
        x.audio_track = Some(1);
        x.sub_track = Some(0);
        let a = x.args(&fmt, "mp4").unwrap().join(" ");
        assert!(a.contains("-map 0:v:0? -map 0:a:1? -map 0:s:0? -c:s mov_text"), "{a}");
        assert!(a.contains("-ss 60.000 -to 120.000") && a.contains("loudnorm") && a.contains("-ar 48000"), "{a}");
        // copying the sound can't be normalized
        let copy: Vec<String> = ["-c:v", "copy", "-c:a", "copy"].iter().map(|s| s.to_string()).collect();
        assert!(x.args(&copy, "mkv").is_err());
        // nothing chosen: no subtitles, nothing else
        assert_eq!(Extras::default().args(&fmt, "mp4").unwrap(), vec!["-sn".to_string()]);
    }

    /// Two audio tracks and subtitles, trimmed, normalized and in 10 bits (only where ffmpeg is installed).
    #[test]
    fn tracks_trim_loudness_and_ten_bits_really_work() {
        let Some(ff) = tools::find_ffmpeg() else { return };
        let dir = std::env::temp_dir().join(format!("ust-conv2-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let srt = dir.join("s.srt");
        std::fs::write(&srt, "1\n00:00:00,000 --> 00:00:03,000\nHola\n").unwrap();
        let src = dir.join("pistas.mkv");
        let ok = std::process::Command::new(&ff)
            .args(["-hide_banner", "-loglevel", "error", "-f", "lavfi", "-i", "testsrc=size=640x360:rate=10:duration=3", "-f", "lavfi", "-i", "sine=frequency=440:duration=3", "-f", "lavfi", "-i", "sine=frequency=880:duration=3", "-i"])
            .arg(&srt)
            .args(["-map", "0", "-map", "1", "-map", "2", "-map", "3", "-c:v", "mpeg4", "-c:a", "pcm_s16le", "-c:s", "srt", "-metadata:s:a:1", "language=eng", "-y"])
            .arg(&src)
            .status()
            .map(|s| s.success())
            .unwrap_or(false);
        if !ok {
            return;
        }
        let info = |p: &Path| {
            let o = std::process::Command::new(&ff).arg("-hide_banner").arg("-i").arg(p).output().unwrap();
            String::from_utf8_lossy(&o.stderr).to_string()
        };
        // the tracks are found
        let s = parse_streams(&info(&src));
        assert_eq!(s.iter().filter(|x| x.audio).count(), 2);
        assert_eq!(s.iter().filter(|x| !x.audio).count(), 1);
        let enc: String = tools::ffmpeg_encoders(&ff).lines().filter_map(|l| l.split_whitespace().nth(1)).collect::<Vec<_>>().join(" ");
        let stop = AtomicBool::new(false);
        let x = Extras { from: "0:00.5".into(), to: "2".into(), normalize: true, audio_track: Some(1), sub_track: Some(0) };
        let mut cases = vec![];
        for (cont, v) in [(Cont::Mkv, VCodec::Hevc), (Cont::Mp4, VCodec::Av1), (Cont::Webm, VCodec::Vp9)] {
            let mut c = Custom::default();
            c.set_cont(cont);
            c.set_v(v);
            c.ten_bit = true;
            c.speed = 0;
            cases.push(c);
        }
        for (v, hw, e) in Hw::all_encoders() {
            if matches!(v, VCodec::Hevc) && enc.split_whitespace().any(|w| w == e) && hw_works(&ff, v, hw, &e) {
                let mut c = Custom { hw, ten_bit: true, ..Custom::default() };
                c.set_cont(Cont::Mkv);
                c.set_v(v);
                cases.push(c);
            }
        }
        for c in cases {
            let mut args = c.args(&enc).unwrap();
            args.splice(0..0, x.args(&args, c.cont.ext()).unwrap());
            let out = output_path(&src, &dir, c.cont.ext(), &|p| p.exists());
            if let Err(e) = convert_one(&ff, &src, &out, &args, x.trim().unwrap(), &stop, &|_| {}) {
                panic!("{:?} {:?} {:?}: {e}\n{}", c.cont, c.v, c.hw, args.join(" "));
            }
            let got = info(&out);
            let st = parse_streams(&got);
            // one sound (the second, English) and the subtitles
            assert_eq!(st.iter().filter(|x| x.audio).count(), 1, "{got}");
            assert_eq!(st[0].lang, "eng", "{got}");
            assert_eq!(st.iter().filter(|x| !x.audio).count(), 1, "{got}");
            // 1.5 seconds kept, 10-bit picture, normal sample rate
            let dur = got.lines().find_map(|l| parse_line(l).0).unwrap();
            assert!((dur - 1.5).abs() < 0.25, "{dur} {got}");
            // 10 bits is only offered for HEVC and AV1
            if c.v != VCodec::Vp9 {
                assert!(got.contains("10le") || got.contains("p010"), "{got}");
            }
            assert!(got.contains("48000 Hz"), "{got}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn every_format_has_options() {
        for p in PRESETS {
            assert!(!p.args.is_empty(), "{}", p.name);
        }
        assert!(PRESETS.iter().any(|p| p.video) && PRESETS.iter().any(|p| !p.video));
    }
}
