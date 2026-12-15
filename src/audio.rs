//! Audio decoding (any common format), waveform overview, WAV writing and demo synthesis.

use crate::i18n::{t, tf};

use std::path::{Path, PathBuf};
use symphonia::core::audio::SampleBuffer;
use symphonia::core::codecs::{DecoderOptions, CODEC_TYPE_NULL};
use symphonia::core::errors::Error as SymError;
use symphonia::core::formats::FormatOptions;
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;
use symphonia::core::probe::Hint;

pub struct AudioData {
    pub sr: u32,
    /// one or two channels
    pub channels: Vec<Vec<f32>>,
    pub mono: Vec<f32>,
    pub path: Option<PathBuf>,
    /// (min, max) per block of `peak_block` samples of the mono mix
    pub peaks: Vec<(f32, f32)>,
    pub peak_block: usize,
}

impl AudioData {
    pub fn from_channels(sr: u32, channels: Vec<Vec<f32>>, path: Option<PathBuf>) -> AudioData {
        let len = channels.iter().map(|c| c.len()).min().unwrap_or(0);
        let mut mono = vec![0.0f32; len];
        let k = channels.len().max(1) as f32;
        for ch in &channels {
            for i in 0..len {
                mono[i] += ch[i] / k;
            }
        }
        let peak_block = 256;
        let peaks = mono
            .chunks(peak_block)
            .map(|c| {
                let mut lo = 0.0f32;
                let mut hi = 0.0f32;
                for &v in c {
                    lo = lo.min(v);
                    hi = hi.max(v);
                }
                (lo, hi)
            })
            .collect();
        AudioData { sr, channels, mono, path, peaks, peak_block }
    }

    pub fn duration(&self) -> f64 {
        self.mono.len() as f64 / self.sr as f64
    }

    pub fn file_name(&self) -> String {
        self.path
            .as_ref()
            .and_then(|p| p.file_name())
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_else(|| "ejemplo.wav".into())
    }
}

pub fn load_audio(path: &Path) -> Result<AudioData, String> {
    match load_audio_native(path) {
        Ok(a) => Ok(a),
        Err(e) => {
            // formats like Opus: let ffmpeg decode them, keep the original path
            let tmp = std::env::temp_dir().join(format!("ultrastar_creador_dec_{}.wav", std::process::id()));
            if crate::tools::decode_to_wav(path, &tmp).is_err() {
                return Err(e);
            }
            let r = load_audio_native(&tmp);
            let _ = std::fs::remove_file(&tmp);
            let mut a = r?;
            a.path = Some(path.to_path_buf());
            Ok(a)
        }
    }
}

fn load_audio_native(path: &Path) -> Result<AudioData, String> {
    let file = std::fs::File::open(path).map_err(|e| tf("No se pudo abrir: {}", &[(e).to_string()]))?;
    let mss = MediaSourceStream::new(Box::new(file), Default::default());
    let mut hint = Hint::new();
    if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
        hint.with_extension(ext);
    }
    let probed = symphonia::default::get_probe()
        .format(&hint, mss, &FormatOptions::default(), &MetadataOptions::default())
        .map_err(|e| tf("Formato no reconocido: {}", &[(e).to_string()]))?;
    let mut format = probed.format;
    let track = format
        .tracks()
        .iter()
        .find(|t| t.codec_params.codec != CODEC_TYPE_NULL)
        .ok_or(t("El archivo no tiene pista de audio"))?;
    let track_id = track.id;
    let mut decoder = symphonia::default::get_codecs()
        .make(&track.codec_params, &DecoderOptions::default())
        .map_err(|e| tf("Códec no soportado: {}", &[(e).to_string()]))?;
    let mut sr = track.codec_params.sample_rate.unwrap_or(44100);
    let mut chans: Vec<Vec<f32>> = vec![];
    loop {
        let packet = match format.next_packet() {
            Ok(p) => p,
            Err(SymError::IoError(_)) => break,
            Err(SymError::ResetRequired) => break,
            Err(e) => return Err(tf("Error leyendo audio: {}", &[(e).to_string()])),
        };
        if packet.track_id() != track_id {
            continue;
        }
        match decoder.decode(&packet) {
            Ok(buf) => {
                let spec = *buf.spec();
                sr = spec.rate;
                let nch = spec.channels.count().max(1);
                let mut sb = SampleBuffer::<f32>::new(buf.capacity() as u64, spec);
                sb.copy_interleaved_ref(buf);
                let keep = nch.min(2);
                if chans.len() < keep {
                    chans.resize(keep, vec![]);
                }
                for frame in sb.samples().chunks(nch) {
                    for c in 0..keep {
                        chans[c].push(frame[c]);
                    }
                }
            }
            Err(SymError::DecodeError(_)) => continue,
            Err(SymError::IoError(_)) => break,
            Err(e) => return Err(tf("Error decodificando: {}", &[(e).to_string()])),
        }
    }
    if chans.is_empty() || chans[0].is_empty() {
        return Err(t("El audio está vacío").into());
    }
    Ok(AudioData::from_channels(sr, chans, Some(path.to_path_buf())))
}

pub fn write_wav(path: &Path, samples: &[f32], sr: u32) -> std::io::Result<()> {
    write_wav_ch(path, samples, sr, 1)
}

/// Write interleaved samples with `ch` channels as 16-bit WAV.
pub fn write_wav_ch(path: &Path, samples: &[f32], sr: u32, ch: u16) -> std::io::Result<()> {
    use std::io::Write;
    let mut f = std::io::BufWriter::new(std::fs::File::create(path)?);
    let data_len = (samples.len() * 2) as u32;
    f.write_all(b"RIFF")?;
    f.write_all(&(36 + data_len).to_le_bytes())?;
    f.write_all(b"WAVEfmt ")?;
    f.write_all(&16u32.to_le_bytes())?;
    f.write_all(&1u16.to_le_bytes())?;
    f.write_all(&ch.to_le_bytes())?;
    f.write_all(&sr.to_le_bytes())?;
    f.write_all(&(sr * 2 * ch as u32).to_le_bytes())?;
    f.write_all(&(2 * ch).to_le_bytes())?;
    f.write_all(&16u16.to_le_bytes())?;
    f.write_all(b"data")?;
    f.write_all(&data_len.to_le_bytes())?;
    for &s in samples {
        let v = (s.clamp(-1.0, 1.0) * 32767.0) as i16;
        f.write_all(&v.to_le_bytes())?;
    }
    f.flush()
}

pub fn midi_to_hz(m: f64) -> f64 {
    440.0 * 2f64.powf((m - 69.0) / 12.0)
}

/// Demo song: a sung-like melody over a simple drum beat, plus its lyrics.
pub struct DemoSong {
    pub audio: AudioData,
    pub lyrics: String,
}

pub fn make_demo() -> DemoSong {
    let sr = 22050u32;
    let tempo = 100.0;
    let q = 60.0 / tempo; // quarter note seconds
    let start = 2.0 * q * 2.0; // two bars intro (4 quarters)
    // (midi, quarters)
    let phrases: Vec<Vec<(i32, f64, &str)>> = vec![
        vec![(64, 0.5, "Es"), (64, 0.5, "ta "), (67, 1.0, "es "), (69, 0.5, "u"), (67, 0.5, "na "), (64, 1.0, "can"), (62, 2.0, "ción ")],
        vec![(60, 0.5, "pa"), (62, 0.5, "ra "), (64, 1.0, "can"), (64, 0.5, "tar "), (67, 0.5, "con"), (69, 1.0, "mi"), (67, 2.0, "go ")],
        vec![(72, 0.5, "ca"), (71, 0.5, "da "), (69, 1.0, "no"), (67, 1.0, "ta "), (69, 0.5, "y "), (67, 0.5, "ca"), (64, 1.0, "da "), (62, 1.0, "voz ")],
        vec![(60, 0.5, "sue"), (62, 0.5, "na "), (64, 1.0, "en "), (62, 0.5, "el "), (60, 0.5, "co"), (62, 1.0, "ra"), (60, 3.0, "zón ")],
    ];
    let mut lyrics = String::new();
    let mut events = vec![];
    let mut t = start;
    for ph in &phrases {
        let mut line = String::new();
        for &(m, d, syl) in ph {
            events.push((t, d * q * 0.92, m));
            t += d * q;
            line.push_str(syl);
            if !syl.ends_with(' ') {
                line.push('-');
            }
        }
        t += 2.0 * q;
        lyrics.push_str(line.trim());
        lyrics.push('\n');
    }
    let total = t + 2.0 * q;
    let n = (total * sr as f64) as usize;
    let mut out = vec![0.0f32; n];
    // voice
    for &(t0, dur, m) in &events {
        let f = midi_to_hz(m as f64);
        let s0 = (t0 * sr as f64) as usize;
        let len = (dur * sr as f64) as usize;
        let mut ph = 0.0f64;
        for i in 0..len {
            if s0 + i >= n {
                break;
            }
            let tt = i as f64 / sr as f64;
            let vib = 1.0 + 0.004 * (2.0 * std::f64::consts::PI * 5.5 * tt).sin() * (tt / 0.3).min(1.0);
            ph += 2.0 * std::f64::consts::PI * f * vib / sr as f64;
            let env = (tt / 0.03).min(1.0) * ((dur - tt) / 0.05).clamp(0.0, 1.0);
            let v = ph.sin() + 0.5 * (2.0 * ph).sin() + 0.3 * (3.0 * ph).sin() + 0.15 * (4.0 * ph).sin();
            out[s0 + i] += (0.18 * env * v) as f32;
        }
    }
    // drums: kick every quarter, hat on eighths
    let mut beat = 0.0;
    let mut k = 0;
    let mut seed = 12345u32;
    while beat < total {
        let s0 = (beat * sr as f64) as usize;
        if k % 2 == 0 {
            for i in 0..(0.15 * sr as f64) as usize {
                if s0 + i >= n {
                    break;
                }
                let tt = i as f64 / sr as f64;
                let f = 50.0 + 80.0 * (-tt * 30.0).exp();
                out[s0 + i] += (0.5 * (-tt * 18.0).exp() * (2.0 * std::f64::consts::PI * f * tt).sin()) as f32;
            }
        }
        for i in 0..(0.03 * sr as f64) as usize {
            if s0 + i >= n {
                break;
            }
            seed = seed.wrapping_mul(1103515245).wrapping_add(12345);
            let r = (seed >> 16) as f32 / 32768.0 - 1.0;
            let tt = i as f32 / sr as f32;
            out[s0 + i] += 0.06 * (-tt * 120.0).exp() * r;
        }
        beat += q / 2.0;
        k += 1;
    }
    DemoSong { audio: AudioData::from_channels(sr, vec![out], None), lyrics }
}
