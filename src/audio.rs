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
        let len = channels.iter().map(std::vec::Vec::len).min().unwrap_or(0);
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
            let tmp = crate::files::new_temp_file("dec.wav");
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
                    // (it may turn into stereo halfway: the new channel starts like the first)
                    let so_far = chans.first().cloned().unwrap_or_default();
                    chans.resize(keep, so_far);
                }
                for frame in sb.samples().chunks_exact(nch) {
                    for (c, ch) in chans.iter_mut().enumerate() {
                        ch.push(frame[c.min(nch - 1)]);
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

/// Play interleaved audio slower (`speed` < 1) or faster (> 1) without changing its pitch
/// (WSOLA: overlapping 40 ms pieces, each one placed where it best continues the previous).
pub fn time_stretch(buf: &[f32], ch: usize, sr: u32, speed: f64) -> Vec<f32> {
    let ch = ch.max(1);
    let frames = buf.len() / ch;
    let speed = speed.clamp(0.1, 8.0);
    let n = ((0.04 * sr as f64) as usize).max(64) & !1;
    let hs = n / 2;
    let ha = hs as f64 * speed;
    let delta = (0.012 * sr as f64) as isize;
    if frames < n * 2 {
        return buf.to_vec();
    }
    // mono, averaged over 4 samples, to find the best place quickly
    const DEC: usize = 4;
    let mono: Vec<f32> = (0..frames).map(|i| (0..ch).map(|c| buf[i * ch + c]).sum::<f32>() / ch as f32).collect();
    let dec: Vec<f32> = mono.chunks(DEC).map(|c| c.iter().sum::<f32>() / c.len() as f32).collect();
    let win: Vec<f32> = (0..n).map(|i| (0.5 - 0.5 * (2.0 * std::f64::consts::PI * i as f64 / n as f64).cos()) as f32).collect();
    let out_frames = (frames as f64 / speed) as usize + n;
    let mut out = vec![0.0f32; out_frames * ch];
    let corr = |a: usize, b: usize, len: usize, sig: &[f32], step: usize| -> f32 {
        let mut s = 0.0;
        let mut k = 0;
        while k < len {
            s += sig[a + k] * sig[b + k];
            k += step;
        }
        s
    };
    let mut prev: usize = 0;
    let mut k = 0usize;
    loop {
        let nominal = (k as f64 * ha) as isize;
        let o = k * hs;
        if nominal as usize + n >= frames || o + n > out_frames {
            break;
        }
        let pos = if k == 0 {
            0
        } else {
            // the piece that would naturally follow the previous one
            let natural = prev + hs;
            let lo = (nominal - delta).max(0) as usize;
            let hi = ((nominal + delta) as usize).min(frames - n - 1);
            if natural + hs >= frames || lo > hi {
                nominal as usize
            } else {
                let len = hs / DEC;
                let (nd, mut best, mut best_v) = (natural / DEC, nominal as usize, f32::MIN);
                let mut p = lo / DEC;
                while p <= hi / DEC {
                    if p + len < dec.len() && nd + len < dec.len() {
                        let v = corr(nd, p, len, &dec, 2);
                        if v > best_v {
                            best_v = v;
                            best = p * DEC;
                        }
                    }
                    p += 1;
                }
                // refine to the exact sample
                let (a, b) = (best.saturating_sub(DEC).max(lo), (best + DEC).min(hi));
                let mut fine = best;
                let mut fine_v = f32::MIN;
                for q in a..=b {
                    if q + hs < frames && natural + hs < frames {
                        let v = corr(natural, q, hs, &mono, 4);
                        if v > fine_v {
                            fine_v = v;
                            fine = q;
                        }
                    }
                }
                fine
            }
        };
        for i in 0..n {
            for c in 0..ch {
                out[(o + i) * ch + c] += buf[(pos + i) * ch + c] * win[i];
            }
        }
        prev = pos;
        k += 1;
    }
    let used = (k * hs + hs).min(out_frames);
    out.truncate(used * ch);
    out
}

/// Demo song: a sung-like melody over a simple drum beat, plus its lyrics.
pub struct DemoSong {
    pub audio: AudioData,
    pub lyrics: String,
}

/// The example song: «Asturias, patria querida», a traditional Asturian song (public domain),
/// sung by a synthetic voice over a simple beat, so the example has no copyrighted recording.
pub fn make_demo() -> DemoSong {
    let sr = 22050u32;
    let tempo = 96.0;
    let q = 60.0 / tempo; // quarter note seconds
    let start = 5.0 * q; // two bars of 3/4 before the first beat, minus the pick-up
    // F major. (midi, quarters, syllable); midi 0 is a rest, "" a note held on the same syllable
    const C4: i32 = 60;
    const F4: i32 = 65;
    const G4: i32 = 67;
    const A4: i32 = 69;
    const BB4: i32 = 70;
    const C5: i32 = 72;
    const CS5: i32 = 73;
    const D5: i32 = 74;
    const E5: i32 = 76;
    let lines: Vec<Vec<(i32, f64, &str)>> = vec![
        // Asturias, patria querida,
        vec![(C4, 1.0, "As"), (A4, 1.0, "tu"), (A4, 1.0, "rias "), (BB4, 0.5, "pa"), (A4, 0.25, "tria "), (BB4, 0.25, "que"), (C5, 0.5, "ri"), (D5, 0.5, "da "), (C5, 1.0, ""), (0, 0.5, "")],
        // Asturias de mis amores,
        vec![(C5, 0.5, "As"), (D5, 1.0, "tu"), (BB4, 1.0, "rias "), (D5, 0.5, "de "), (C5, 0.25, "mis "), (BB4, 0.25, "a"), (C5, 0.5, "mo"), (C5, 0.25, "res "), (BB4, 0.25, ""), (A4, 1.0, ""), (0, 0.5, "")],
        // quién estuviera en Asturias
        vec![(C4, 0.5, "quién "), (A4, 1.0, "es"), (A4, 1.0, "tu"), (BB4, 0.5, "vie"), (A4, 0.25, "ra "), (BB4, 0.25, "en "), (C5, 0.5, "As"), (D5, 0.5, "tu"), (C5, 1.0, "rias "), (0, 0.5, "")],
        // en todas las ocasiones.
        vec![(C5, 0.5, "en "), (D5, 1.0, "to"), (BB4, 1.0, "das "), (D5, 0.5, "las "), (C5, 0.25, "o"), (BB4, 0.25, "ca"), (C5, 0.5, "sio"), (C5, 0.25, "nes "), (BB4, 0.25, ""), (A4, 1.0, "")],
        // Tengo de subir al árbol,
        vec![(F4, 0.5, "Ten"), (F4, 0.25, "go "), (F4, 0.25, "de "), (D5, 0.5, "su"), (D5, 0.25, "bir "), (CS5, 0.25, "al "), (D5, 0.5, "ár"), (D5, 0.5, "bol ")],
        // tengo de coger la flor
        vec![(E5, 0.5, "ten"), (E5, 0.25, "go "), (D5, 0.25, "de "), (C5, 0.5, "co"), (A4, 0.25, "ger "), (BB4, 0.25, "la "), (C5, 1.0, "flor ")],
        // y dársela a mi morena,
        vec![(D5, 0.5, "y "), (D5, 0.25, "dár"), (C5, 0.25, "se"), (BB4, 0.5, "la "), (G4, 0.25, "a "), (A4, 0.25, "mi "), (BB4, 0.5, "mo"), (BB4, 0.25, "re"), (BB4, 0.25, "na ")],
        // que la ponga en el balcón,
        vec![(C5, 0.5, "que "), (C5, 0.25, "la "), (C5, 0.25, "pon"), (D5, 0.5, "ga "), (C5, 0.25, "en "), (BB4, 0.25, "el "), (A4, 0.5, "bal"), (A4, 0.5, "cón ")],
        // que la ponga en el balcón,
        vec![(F4, 0.5, "que "), (F4, 0.25, "la "), (F4, 0.25, "pon"), (D5, 0.5, "ga "), (D5, 0.25, "en "), (CS5, 0.25, "el "), (D5, 0.5, "bal"), (D5, 0.5, "cón ")],
        // que la deje de poner,
        vec![(E5, 0.5, "que "), (E5, 0.25, "la "), (D5, 0.25, "de"), (C5, 0.5, "je "), (A4, 0.25, "de "), (BB4, 0.25, "po"), (C5, 1.0, "ner ")],
        // tengo de subir al árbol
        vec![(D5, 0.5, "ten"), (D5, 0.25, "go "), (C5, 0.25, "de "), (BB4, 0.5, "su"), (G4, 0.25, "bir "), (A4, 0.25, "al "), (BB4, 0.5, "ár"), (BB4, 0.5, "bol ")],
        // y la flor he de coger.
        vec![(C5, 0.5, "y "), (C5, 0.25, "la "), (C5, 0.25, "flor "), (D5, 0.5, "he "), (C5, 0.25, "de "), (BB4, 0.25, "co"), (A4, 3.0, "ger ")],
    ];
    let mut lyrics = String::new();
    let mut events = vec![];
    let mut t = start;
    for ln in &lines {
        let mut line = String::new();
        for &(m, d, syl) in ln {
            if m > 0 {
                events.push((t, d * q * 0.9, m));
            }
            t += d * q;
            if !syl.is_empty() {
                line.push_str(syl);
                if !syl.ends_with(' ') {
                    line.push('-');
                }
            } else if m > 0 {
                // Held note (melisma): it gets «~» joined to the previous syllable.
                if line.ends_with(' ') {
                    line.pop();
                    line.push_str("-~ ");
                } else {
                    line.push_str("~-");
                }
            }
        }
        lyrics.push_str(line.trim());
        lyrics.push('\n');
    }
    let total = t + 3.0 * q;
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

#[cfg(test)]
mod tests {
    #[test]
    fn stretch_keeps_pitch() {
        let sr = 44100u32;
        let secs = 180.0;
        let n = (secs * sr as f64) as usize;
        // stereo 440 Hz
        let buf: Vec<f32> = (0..n).flat_map(|i| {
            let v = (2.0 * std::f64::consts::PI * 440.0 * i as f64 / sr as f64).sin() as f32 * 0.5;
            [v, v]
        }).collect();
        for speed in [0.125, 0.5, 0.75, 1.5, 8.0] {
            let t0 = std::time::Instant::now();
            let out = super::time_stretch(&buf, 2, sr, speed);
            let el = t0.elapsed().as_secs_f64();
            let frames = out.len() / 2;
            let want = n as f64 / speed;
            assert!((frames as f64 - want).abs() < 0.01 * want, "len {frames} want {want}");
            // frequency from zero crossings in the middle
            let mid: Vec<f32> = out.iter().step_by(2).skip(frames / 2).take(sr as usize).copied().collect();
            let zc = mid.windows(2).filter(|w| w[0] <= 0.0 && w[1] > 0.0).count();
            println!("speed {speed}: {zc} Hz, {el:.2} s");
            assert!((zc as i32 - 440).abs() <= 3, "freq {zc}");
            assert!(el < 15.0, "too slow {el}");
        }
    }
}
