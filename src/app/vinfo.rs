//! What a video file is (container, codec, picture size and length), read from its headers
//! without decoding anything and without ffmpeg: MP4/MOV/M4V, MKV/WebM and AVI. Other
//! containers only give their name.

use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct VideoInfo {
    /// MP4, MKV, WebM, AVI…
    pub container: String,
    /// H.264, VP9… (empty: unknown)
    pub codec: String,
    pub width: u32,
    pub height: u32,
    pub secs: Option<f64>,
    pub bytes: u64,
}

impl VideoInfo {
    /// «H.264 · MP4 · 1280×720»
    pub fn describe(&self) -> String {
        let mut parts = vec![];
        if !self.codec.is_empty() {
            parts.push(self.codec.clone());
        }
        parts.push(self.container.clone());
        if self.width > 0 && self.height > 0 {
            parts.push(format!("{}×{}", self.width, self.height));
        }
        parts.join(" · ")
    }

    /// «H.264 · 720p», for a narrow column
    pub fn short(&self) -> String {
        let name = if self.codec.is_empty() { &self.container } else { &self.codec };
        if self.height > 0 {
            format!("{name} · {}p", self.height)
        } else {
            name.clone()
        }
    }

    /// The bitrate (the whole file: picture and the sound it may carry), from its size and
    /// length; `fallback` is the length to use when the file doesn't say it.
    pub fn kbps(&self, fallback: Option<f64>) -> Option<u32> {
        let s = self.secs.or(fallback).filter(|s| *s > 0.5)?;
        Some((self.bytes as f64 * 8.0 / s / 1000.0).round() as u32)
    }
}

fn be16(b: &[u8], i: usize) -> u32 {
    b.get(i..i + 2).map(|x| u16::from_be_bytes([x[0], x[1]]) as u32).unwrap_or(0)
}
fn be32(b: &[u8], i: usize) -> u64 {
    b.get(i..i + 4).map(|x| u32::from_be_bytes([x[0], x[1], x[2], x[3]]) as u64).unwrap_or(0)
}
fn be64(b: &[u8], i: usize) -> u64 {
    b.get(i..i + 8).map(|x| u64::from_be_bytes(x.try_into().unwrap())).unwrap_or(0)
}
fn le32(b: &[u8], i: usize) -> u64 {
    b.get(i..i + 4).map(|x| u32::from_le_bytes([x[0], x[1], x[2], x[3]]) as u64).unwrap_or(0)
}

pub(crate) fn probe(path: &Path) -> Option<VideoInfo> {
    let mut f = std::fs::File::open(path).ok()?;
    let bytes = f.metadata().ok()?.len();
    let mut head = vec![0u8; 12];
    let n = f.read(&mut head).ok()?;
    head.truncate(n);
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase();
    let mut v = if head.len() >= 8 && &head[4..8] == b"ftyp" {
        let mut v = mp4(&mut f, bytes).unwrap_or_default();
        v.container = match ext.as_str() {
            "mov" => "MOV".into(),
            "m4v" => "M4V".into(),
            _ => "MP4".into(),
        };
        v
    } else if head.starts_with(&[0x1A, 0x45, 0xDF, 0xA3]) {
        let mut buf = vec![];
        f.seek(SeekFrom::Start(0)).ok()?;
        (&mut f).take(4 << 20).read_to_end(&mut buf).ok()?;
        mkv(&buf)
    } else if head.len() >= 12 && &head[0..4] == b"RIFF" && &head[8..12] == b"AVI " {
        let mut buf = vec![];
        f.seek(SeekFrom::Start(0)).ok()?;
        (&mut f).take(256 << 10).read_to_end(&mut buf).ok()?;
        avi(&buf)
    } else {
        let name = match ext.as_str() {
            "mpg" | "mpeg" | "vob" => "MPEG",
            "ts" | "m2ts" => "MPEG-TS",
            "" => "?",
            e => return Some(VideoInfo { container: e.to_uppercase(), bytes, ..Default::default() }),
        };
        VideoInfo { container: name.into(), ..Default::default() }
    };
    v.bytes = bytes;
    Some(v)
}

// ------------------------------------------------------------------ MP4 / MOV

/// Find the «moov» box (at the start or at the end of the file) and read what it says.
fn mp4(f: &mut std::fs::File, len: u64) -> Option<VideoInfo> {
    let mut pos = 0u64;
    while pos + 8 <= len {
        f.seek(SeekFrom::Start(pos)).ok()?;
        let mut h = [0u8; 16];
        f.read_exact(&mut h[..8]).ok()?;
        let mut size = be32(&h, 0);
        let kind = [h[4], h[5], h[6], h[7]];
        let mut hl = 8;
        if size == 1 {
            f.read_exact(&mut h[8..16]).ok()?;
            size = be64(&h, 8);
            hl = 16;
        } else if size == 0 {
            size = len - pos;
        }
        if size < hl {
            return None;
        }
        if &kind == b"moov" {
            if size > 64 << 20 {
                return None;
            }
            let mut b = vec![0u8; (size - hl) as usize];
            f.read_exact(&mut b).ok()?;
            let mut v = VideoInfo::default();
            mp4_boxes(&b, &mut v, false);
            return Some(v);
        }
        pos = pos.checked_add(size)?;
    }
    None
}

/// The boxes inside `b` (one level), going into those that hold others.
fn mp4_boxes(b: &[u8], v: &mut VideoInfo, video_track: bool) {
    let mut i = 0;
    while i + 8 <= b.len() {
        let mut size = be32(b, i) as usize;
        let kind = &b[i + 4..i + 8];
        let mut hl = 8;
        if size == 1 {
            size = be64(b, i + 8) as usize;
            hl = 16;
        } else if size == 0 {
            size = b.len() - i;
        }
        if size < hl || size > b.len() - i {
            return;
        }
        let body = &b[i + hl..i + size];
        match kind {
            b"mvhd" => {
                let (scale, dur) = if body.first() == Some(&1) { (be32(body, 20), be64(body, 24)) } else { (be32(body, 12), be32(body, 16)) };
                if scale > 0 && dur > 0 {
                    v.secs = Some(dur as f64 / scale as f64);
                }
            }
            b"trak" => {
                // only the picture track: its handler says «vide»
                let is_video = find_handler(body) == Some(*b"vide");
                if is_video && v.codec.is_empty() {
                    mp4_boxes(body, v, true);
                }
            }
            b"mdia" | b"minf" | b"stbl" if video_track => mp4_boxes(body, v, true),
            b"stsd" if video_track && body.len() >= 8 + 36 => {
                let e = &body[8..];
                let fourcc: [u8; 4] = e[4..8].try_into().unwrap();
                v.codec = codec_name(&fourcc);
                v.width = be16(e, 32);
                v.height = be16(e, 34);
            }
            _ => {}
        }
        i += size;
    }
}

/// The handler type of a «trak» (mdia → hdlr).
fn find_handler(trak: &[u8]) -> Option<[u8; 4]> {
    let w = trak.windows(4).position(|w| w == b"hdlr")?;
    // size(4) «hdlr»(4) version+flags(4) pre_defined(4) handler(4)
    let at = w + 4 + 8;
    trak.get(at..at + 4).map(|x| x.try_into().unwrap())
}

fn codec_name(fourcc: &[u8; 4]) -> String {
    match fourcc {
        b"avc1" | b"avc3" | b"H264" | b"h264" | b"X264" | b"x264" | b"AVC1" => "H.264".into(),
        b"hvc1" | b"hev1" | b"HEVC" | b"H265" => "H.265".into(),
        b"av01" | b"AV01" => "AV1".into(),
        b"vp09" | b"VP90" => "VP9".into(),
        b"vp08" | b"VP80" => "VP8".into(),
        b"mp4v" | b"XVID" | b"xvid" | b"DIVX" | b"divx" | b"DX50" | b"FMP4" | b"MP4V" => "MPEG-4".into(),
        b"mpg2" | b"MPG2" | b"mp2v" => "MPEG-2".into(),
        b"DIV3" | b"div3" | b"MP43" | b"mp43" | b"DIV4" | b"div4" => "DivX 3".into(),
        b"MP42" | b"mp42" => "MPEG-4 v2".into(),
        b"s263" | b"H263" => "H.263".into(),
        b"jpeg" | b"mjpa" | b"MJPG" | b"mjpg" => "MJPEG".into(),
        b"WMV3" | b"WMV2" | b"WMV1" => "WMV".into(),
        b"apcn" | b"apch" | b"apcs" | b"apco" | b"ap4h" => "ProRes".into(),
        _ => String::from_utf8_lossy(fourcc).trim().to_string(),
    }
}

// ------------------------------------------------------------------ MKV / WebM

/// An EBML number: (value, length). `keep_marker` for element ids.
fn vint(b: &[u8], i: usize, keep_marker: bool) -> Option<(u64, usize)> {
    let first = *b.get(i)?;
    let len = first.leading_zeros() as usize + 1;
    if len > 8 || i + len > b.len() {
        return None;
    }
    let mut v = if keep_marker { first as u64 } else { (first as u64) & ((1u64 << (8 - len)) - 1) };
    for k in 1..len {
        v = (v << 8) | b[i + k] as u64;
    }
    // all ones: unknown size
    if !keep_marker && v == (1u64 << (7 * len)) - 1 {
        v = u64::MAX;
    }
    Some((v, len))
}

fn ebml_uint(b: &[u8]) -> u64 {
    b.iter().take(8).fold(0, |a, x| (a << 8) | *x as u64)
}

fn mkv(b: &[u8]) -> VideoInfo {
    let mut v = VideoInfo { container: "MKV".into(), ..Default::default() };
    let mut scale = 1_000_000u64;
    let mut dur = None;
    mkv_walk(b, &mut v, &mut scale, &mut dur, false);
    if let Some(d) = dur {
        v.secs = Some(d * scale as f64 / 1e9);
    }
    v
}

fn mkv_walk(b: &[u8], v: &mut VideoInfo, scale: &mut u64, dur: &mut Option<f64>, in_video_track: bool) {
    let mut i = 0;
    // the values of one track entry are only known at its end
    while i < b.len() {
        let Some((id, il)) = vint(b, i, true) else { return };
        let Some((size, sl)) = vint(b, i + il, false) else { return };
        let start = i + il + sl;
        let end = if size == u64::MAX { b.len() } else { (start as u64 + size).min(b.len() as u64) as usize };
        let body = &b[start..end];
        match id {
            0x1A45DFA3 => {
                // the EBML header: WebM says so here
                if body.windows(4).any(|w| w == b"webm") {
                    v.container = "WebM".into();
                }
            }
            0x18538067 | 0x1549A966 | 0x1654AE6B => mkv_walk(body, v, scale, dur, false),
            0x1F43B675 => return, // clusters: the picture itself, nothing more to read
            0x2AD7B1 => *scale = ebml_uint(body).max(1),
            0x4489 => {
                *dur = match body.len() {
                    4 => Some(f32::from_be_bytes(body.try_into().unwrap()) as f64),
                    8 => Some(f64::from_be_bytes(body.try_into().unwrap())),
                    _ => *dur,
                }
            }
            0xAE => {
                // a track: is it the picture?
                let mut t = VideoInfo::default();
                let mut kind = 0;
                let mut j = 0;
                while j < body.len() {
                    let Some((id2, l1)) = vint(body, j, true) else { break };
                    let Some((s2, l2)) = vint(body, j + l1, false) else { break };
                    let st = j + l1 + l2;
                    let en = (st as u64 + s2).min(body.len() as u64) as usize;
                    let x = &body[st..en];
                    match id2 {
                        0x83 => kind = ebml_uint(x),
                        0x86 => t.codec = mkv_codec(&String::from_utf8_lossy(x)),
                        0xE0 => mkv_walk(x, &mut t, scale, dur, true),
                        _ => {}
                    }
                    j = en;
                }
                if kind == 1 && v.codec.is_empty() {
                    v.codec = t.codec;
                    v.width = t.width;
                    v.height = t.height;
                }
            }
            0xB0 if in_video_track => v.width = ebml_uint(body) as u32,
            0xBA if in_video_track => v.height = ebml_uint(body) as u32,
            _ => {}
        }
        if end <= i {
            return;
        }
        i = end;
    }
}

fn mkv_codec(id: &str) -> String {
    let id = id.trim_end_matches('\0');
    match id {
        "V_MPEG4/ISO/AVC" => "H.264".into(),
        "V_MPEGH/ISO/HEVC" => "H.265".into(),
        "V_VP8" => "VP8".into(),
        "V_VP9" => "VP9".into(),
        "V_AV1" => "AV1".into(),
        "V_THEORA" => "Theora".into(),
        "V_MPEG2" => "MPEG-2".into(),
        "V_MJPEG" => "MJPEG".into(),
        x if x.starts_with("V_MPEG4/ISO/") => "MPEG-4".into(),
        x => x.trim_start_matches("V_").to_string(),
    }
}

// ------------------------------------------------------------------ AVI

fn avi(b: &[u8]) -> VideoInfo {
    let mut v = VideoInfo { container: "AVI".into(), ..Default::default() };
    if let Some(p) = b.windows(4).position(|w| w == b"avih") {
        let d = p + 8;
        let us = le32(b, d);
        let frames = le32(b, d + 16);
        v.width = le32(b, d + 32) as u32;
        v.height = le32(b, d + 36) as u32;
        if us > 0 && frames > 0 {
            v.secs = Some(us as f64 * frames as f64 / 1e6);
        }
    }
    // the picture stream: «strh» of type «vids», then its «strf» (BITMAPINFOHEADER)
    let mut from = 0;
    while let Some(p) = b[from..].windows(4).position(|w| w == b"strh").map(|p| p + from) {
        if b.get(p + 8..p + 12) == Some(b"vids") {
            let handler: [u8; 4] = b.get(p + 12..p + 16).and_then(|x| x.try_into().ok()).unwrap_or([0; 4]);
            let comp = b[p..].windows(4).position(|w| w == b"strf").map(|q| q + p + 8 + 16).and_then(|at| b.get(at..at + 4)).and_then(|x| <[u8; 4]>::try_from(x).ok());
            let cc = comp.filter(|c| c.iter().all(u8::is_ascii_graphic)).unwrap_or(handler);
            v.codec = codec_name(&cc);
            break;
        }
        from = p + 4;
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Make tiny videos with ffmpeg (if there is one) and read them back.
    #[test]
    fn reads_what_a_video_is() {
        let Some(ff) = crate::tools::find_ffmpeg() else { return };
        let dir = std::env::temp_dir().join(format!("ust_vinfo_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for (name, args, codec, container) in [
            ("a.mp4", vec!["-c:v", "libx264"], "H.264", "MP4"),
            ("a.webm", vec!["-c:v", "libvpx-vp9"], "VP9", "WebM"),
            ("a.mkv", vec!["-c:v", "libx264"], "H.264", "MKV"),
            ("a.avi", vec!["-c:v", "mpeg4", "-vtag", "XVID"], "MPEG-4", "AVI"),
        ] {
            let out = dir.join(name);
            let ok = std::process::Command::new(&ff)
                .args(["-y", "-loglevel", "error", "-f", "lavfi", "-i", "testsrc=size=320x240:rate=25:duration=3"])
                .args(&args)
                .arg(&out)
                .status()
                .map(|s| s.success())
                .unwrap_or(false);
            if !ok {
                continue; // this ffmpeg lacks the encoder
            }
            let v = probe(&out).unwrap();
            assert_eq!(v.codec, codec, "{name}: {v:?}");
            assert_eq!(v.container, container, "{name}");
            assert_eq!((v.width, v.height), (320, 240), "{name}");
            let s = v.secs.unwrap_or(0.0);
            assert!((s - 3.0).abs() < 0.3, "{name}: {s}");
            assert!(v.kbps(None).is_some());
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}
