//! Standard MIDI files (.mid / .kar): read melodies (and karaoke lyrics) to start a song
//! from, and write the song's notes back out as MIDI.

#[derive(Clone, Debug)]
pub struct MidiNote {
    pub track: usize,
    pub channel: u8,
    pub key: u8,
    pub start: u64,
    pub end: u64,
}

#[derive(Clone, Debug, Default)]
pub struct TrackInfo {
    pub name: String,
    pub notes: usize,
    pub channels: Vec<u8>,
    pub lo: u8,
    pub hi: u8,
    /// Lyric / text syllables with their tick.
    pub lyrics: Vec<(u64, String)>,
    /// Share of time with more than one note sounding (chords).
    pub polyphony: f32,
}

#[derive(Clone, Debug, Default)]
pub struct Midi {
    /// Ticks per quarter note (or ticks per second for SMPTE files, see `smpte`).
    pub division: u32,
    pub smpte: bool,
    /// (tick, microseconds per quarter)
    pub tempos: Vec<(u64, u32)>,
    pub tracks: Vec<TrackInfo>,
    pub notes: Vec<MidiNote>,
}

fn vlq(d: &[u8], p: &mut usize) -> Result<u64, String> {
    let mut v = 0u64;
    for _ in 0..4 {
        let b = *d.get(*p).ok_or(crate::i18n::t("El archivo MIDI está cortado"))?;
        *p += 1;
        v = (v << 7) | (b & 0x7f) as u64;
        if b & 0x80 == 0 {
            return Ok(v);
        }
    }
    Err("MIDI: número demasiado largo".into())
}

fn be32(d: &[u8], p: usize) -> Result<u32, String> {
    d.get(p..p + 4).map(|b| u32::from_be_bytes([b[0], b[1], b[2], b[3]])).ok_or_else(|| "MIDI truncado".into())
}

/// Text from MIDI meta events: usually Latin-1 or UTF-8.
fn text_of(b: &[u8]) -> String {
    match std::str::from_utf8(b) {
        Ok(s) => s.to_string(),
        Err(_) => b.iter().map(|&c| c as char).collect(),
    }
}

pub fn parse(d: &[u8]) -> Result<Midi, String> {
    if d.len() < 14 || &d[0..4] != b"MThd" {
        return Err(crate::i18n::t("No es un archivo MIDI").into());
    }
    let hlen = be32(d, 4)? as usize;
    let ntrk = u16::from_be_bytes([d[10], d[11]]) as usize;
    let div = u16::from_be_bytes([d[12], d[13]]);
    let mut m = Midi::default();
    if div & 0x8000 != 0 {
        // SMPTE: frames per second × ticks per frame = ticks per second
        let fps = (div >> 8) as u8 as i8;
        m.division = (fps.unsigned_abs() as u32 * (div & 0xff) as u32).max(1);
        m.smpte = true;
    } else {
        m.division = div.max(1) as u32;
    }
    let mut p = 8 + hlen;
    for ti in 0..ntrk {
        if p + 8 > d.len() {
            break;
        }
        let len = be32(d, p + 4)? as usize;
        if &d[p..p + 4] != b"MTrk" {
            p += 8 + len;
            continue;
        }
        let end = (p + 8 + len).min(d.len());
        let mut q = p + 8;
        p = end;
        let mut info = TrackInfo { lo: 127, ..Default::default() };
        let mut tick = 0u64;
        let mut running = 0u8;
        let mut open: std::collections::HashMap<(u8, u8), Vec<u64>> = Default::default();
        let mut has_lyric_events = false;
        let mut texts: Vec<(u64, String)> = vec![];
        while q < end {
            tick += vlq(d, &mut q)?;
            let mut st = *d.get(q).ok_or(crate::i18n::t("El archivo MIDI está cortado"))?;
            if st & 0x80 != 0 {
                q += 1;
                if st < 0xf0 {
                    running = st;
                }
            } else {
                st = running;
            }
            match st {
                0xff => {
                    let ty = *d.get(q).ok_or(crate::i18n::t("El archivo MIDI está cortado"))?;
                    q += 1;
                    let l = vlq(d, &mut q)? as usize;
                    let data = d.get(q..(q + l).min(end)).unwrap_or(&[]);
                    q += l;
                    match ty {
                        0x51 if data.len() == 3 => m.tempos.push((tick, ((data[0] as u32) << 16) | ((data[1] as u32) << 8) | data[2] as u32)),
                        0x03 if info.name.is_empty() => info.name = text_of(data).trim().to_string(),
                        0x05 => {
                            has_lyric_events = true;
                            info.lyrics.push((tick, text_of(data)));
                        }
                        0x01 => texts.push((tick, text_of(data))),
                        0x2f => break,
                        _ => {}
                    }
                }
                0xf0 | 0xf7 => {
                    let l = vlq(d, &mut q)? as usize;
                    q += l;
                }
                _ => {
                    let kind = st & 0xf0;
                    let ch = st & 0x0f;
                    let n = if matches!(kind, 0xc0 | 0xd0) { 1 } else { 2 };
                    let a = *d.get(q).unwrap_or(&0);
                    let b = *d.get(q + 1).unwrap_or(&0);
                    q += n;
                    let on = kind == 0x90 && b > 0;
                    let off = kind == 0x80 || (kind == 0x90 && b == 0);
                    if on {
                        open.entry((ch, a)).or_default().push(tick);
                    } else if off {
                        if let Some(start) = open.get_mut(&(ch, a)).and_then(|v| if v.is_empty() { None } else { Some(v.remove(0)) }) {
                            if tick > start {
                                m.notes.push(MidiNote { track: ti, channel: ch, key: a, start, end: tick });
                            }
                        }
                    }
                }
            }
        }
        // karaoke (.kar) files keep the lyrics in text events, after the "@" headers
        if !has_lyric_events {
            info.lyrics = texts.into_iter().filter(|(_, s)| !s.starts_with('@') && !s.is_empty()).collect();
        }
        m.tracks.push(info);
    }
    // in order first: the first tempo may be written in any of the tracks
    m.tempos.sort_by_key(|t| t.0);
    if m.tempos.first().is_none_or(|t| t.0 > 0) {
        m.tempos.insert(0, (0, 500_000));
    }
    m.notes.sort_by_key(|n| (n.start, n.key));
    for (ti, info) in m.tracks.iter_mut().enumerate() {
        let notes: Vec<&MidiNote> = m.notes.iter().filter(|n| n.track == ti).collect();
        info.notes = notes.len();
        for n in &notes {
            info.lo = info.lo.min(n.key);
            info.hi = info.hi.max(n.key);
            if !info.channels.contains(&n.channel) {
                info.channels.push(n.channel);
            }
        }
        if notes.is_empty() {
            info.lo = 0;
        }
        let total: u64 = notes.iter().map(|n| n.end - n.start).sum();
        let mut overlap = 0u64;
        for w in notes.windows(2) {
            if w[1].start < w[0].end {
                overlap += w[0].end.min(w[1].end) - w[1].start;
            }
        }
        info.polyphony = if total > 0 { overlap as f32 / total as f32 } else { 0.0 };
    }
    Ok(m)
}

impl Midi {
    /// Seconds at a tick, following tempo changes.
    pub fn sec(&self, tick: u64) -> f64 {
        if self.smpte {
            return tick as f64 / self.division as f64;
        }
        let mut t = 0.0;
        let mut last_tick = 0u64;
        let mut us = 500_000u32;
        for &(tk, tempo) in &self.tempos {
            if tk >= tick {
                break;
            }
            t += (tk - last_tick) as f64 * us as f64 / 1e6 / self.division as f64;
            last_tick = tk;
            us = tempo;
        }
        t + (tick - last_tick) as f64 * us as f64 / 1e6 / self.division as f64
    }

    /// Tempo at the start, in quarter notes per minute.
    pub fn bpm(&self) -> f64 {
        60_000_000.0 / self.tempos.first().map(|t| t.1).unwrap_or(500_000).max(1) as f64
    }

    /// The track that most likely holds the sung melody.
    pub fn guess_melody(&self) -> Option<usize> {
        let score = |i: usize, t: &TrackInfo| -> f32 {
            if t.notes == 0 {
                return -1.0;
            }
            let n = t.name.to_lowercase();
            let mut s = (t.notes as f32).ln();
            if !t.lyrics.is_empty() {
                s += 20.0;
            }
            if ["vocal", "voice", "voz", "melod", "lead", "canto", "sing", "chant", "stimme", "voce"].iter().any(|k| n.contains(k)) {
                s += 10.0;
            }
            if t.channels.contains(&9) {
                s -= 30.0; // drums
            }
            if t.lo >= 40 && t.hi <= 88 {
                s += 3.0;
            }
            s -= t.polyphony * 10.0;
            let _ = i;
            s
        };
        (0..self.tracks.len()).filter(|&i| self.tracks[i].notes > 0).max_by(|&a, &b| score(a, &self.tracks[a]).total_cmp(&score(b, &self.tracks[b])))
    }

    /// The melody of a track: one note at a time (the highest when there are chords).
    pub fn melody(&self, track: usize) -> Vec<MidiNote> {
        let mut out: Vec<MidiNote> = vec![];
        for n in self.notes.iter().filter(|n| n.track == track && n.channel != 9 || (n.track == track && self.tracks[track].channels == [9])) {
            if let Some(last) = out.last_mut() {
                if n.start < last.end {
                    if n.start == last.start {
                        if n.key > last.key {
                            *last = n.clone();
                        }
                        continue;
                    }
                    last.end = n.start;
                }
            }
            out.push(n.clone());
        }
        out
    }

    /// Lyrics of a track matched to melody notes: (syllable, starts a new line).
    pub fn lyric_for(&self, track: usize, notes: &[MidiNote]) -> Vec<Option<(String, bool)>> {
        let lyr = &self.tracks[track].lyrics;
        let mut out = vec![None; notes.len()];
        if lyr.is_empty() {
            return out;
        }
        let mut k = 0usize;
        let mut new_line = false;
        for (i, n) in notes.iter().enumerate() {
            // collect lyric events up to this note's start (a little tolerance)
            let tol = self.division as u64 / 16;
            let mut text = String::new();
            while k < lyr.len() && lyr[k].0 <= n.start + tol {
                let mut s = lyr[k].1.clone();
                if s.starts_with('\\') || s.starts_with('/') {
                    new_line = true;
                    s.remove(0);
                }
                if s.ends_with('\r') || s.ends_with('\n') {
                    text.push_str(s.trim_end_matches(['\r', '\n']));
                    out[i] = Some((std::mem::take(&mut text), new_line));
                    new_line = false;
                    // the line ends after this note
                    if let Some(Some(x)) = out.get_mut(i) {
                        x.0.push('\n');
                    }
                    k += 1;
                    continue;
                }
                text.push_str(&s);
                k += 1;
            }
            if !text.is_empty() {
                out[i] = Some((text, new_line));
                new_line = false;
            }
        }
        out
    }
}

/// Write notes as a type-1 MIDI file: tempo track + melody (+ lyrics).
pub fn write(bpm_quarter: f64, notes: &[(f64, f64, u8, String)]) -> Vec<u8> {
    const DIV: u32 = 480;
    let us = (60_000_000.0 / bpm_quarter.max(1.0)).round() as u32;
    let ticks = |s: f64| (s * DIV as f64 * bpm_quarter / 60.0).round().max(0.0) as u64;
    fn put_vlq(out: &mut Vec<u8>, mut v: u64) {
        let mut buf = vec![(v & 0x7f) as u8];
        v >>= 7;
        while v > 0 {
            buf.push(((v & 0x7f) as u8) | 0x80);
            v >>= 7;
        }
        buf.reverse();
        out.extend(buf);
    }
    let mut t0 = vec![0u8];
    t0.extend([0xff, 0x51, 3, (us >> 16) as u8, (us >> 8) as u8, us as u8]);
    t0.extend([0, 0xff, 0x2f, 0]);
    // events: (tick, order, bytes)
    let mut ev: Vec<(u64, u8, Vec<u8>)> = vec![];
    let name = b"Voz";
    ev.push((0, 0, [&[0xff, 0x03, name.len() as u8][..], name].concat()));
    for (s, e, key, text) in notes {
        let a = ticks(*s);
        let b = ticks(*e).max(a + 1);
        if !text.is_empty() {
            let tb = text.as_bytes();
            let mut v = vec![0xff, 0x05];
            put_vlq(&mut v, tb.len() as u64);
            v.extend(tb);
            ev.push((a, 1, v));
        }
        ev.push((a, 2, vec![0x90, *key, 100]));
        ev.push((b, 0, vec![0x80, *key, 0]));
    }
    ev.sort_by_key(|e| (e.0, e.1));
    let mut t1 = vec![];
    let mut last = 0u64;
    for (tk, _, bytes) in ev {
        put_vlq(&mut t1, tk - last);
        last = tk;
        t1.extend(bytes);
    }
    t1.extend([0, 0xff, 0x2f, 0]);
    let mut out = b"MThd".to_vec();
    out.extend(6u32.to_be_bytes());
    out.extend(1u16.to_be_bytes());
    out.extend(2u16.to_be_bytes());
    out.extend((DIV as u16).to_be_bytes());
    for t in [t0, t1] {
        out.extend(b"MTrk");
        out.extend((t.len() as u32).to_be_bytes());
        out.extend(t);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_first_tempo_may_be_in_any_track() {
        let track = |body: &[u8]| {
            let mut v = b"MTrk".to_vec();
            v.extend((body.len() as u32).to_be_bytes());
            v.extend_from_slice(body);
            v
        };
        let mut d = b"MThd\0\0\0\x06\0\x01\0\x02\0\x60".to_vec();
        // the first track changes the tempo later on; the second one says the tempo of the start
        d.extend(track(&[0x60, 0xff, 0x51, 3, 0x0f, 0x42, 0x40, 0, 0xff, 0x2f, 0]));
        d.extend(track(&[0, 0xff, 0x51, 3, 0x06, 0x1a, 0x80, 0, 0x90, 60, 90, 0x60, 0x80, 60, 0, 0, 0xff, 0x2f, 0]));
        let m = parse(&d).unwrap();
        assert!((m.bpm() - 150.0).abs() < 0.01, "{}", m.bpm());
        // cut anywhere, or with any byte changed, it is refused or read: never a crash
        for n in 0..d.len() {
            let _ = parse(&d[..n]);
            for b in [0u8, 0x7f, 0x80, 0xff] {
                let mut e = d.clone();
                e[n] = b;
                if let Ok(m) = parse(&e) {
                    let _ = (m.bpm(), m.guess_melody().map(|t| m.melody(t)));
                }
            }
        }
    }

    #[test]
    fn roundtrip_melody_and_lyrics() {
        let notes = vec![
            (0.5, 1.0, 64u8, "Ho".to_string()),
            (1.0, 1.5, 67, "la ".to_string()),
            (2.0, 3.0, 69, "mun".to_string()),
            (3.0, 3.5, 67, "do\n".to_string()),
        ];
        let bytes = write(120.0, &notes);
        let m = parse(&bytes).unwrap();
        assert!((m.bpm() - 120.0).abs() < 0.01);
        let tr = m.guess_melody().unwrap();
        let mel = m.melody(tr);
        assert_eq!(mel.len(), 4);
        assert_eq!(mel.iter().map(|n| n.key).collect::<Vec<_>>(), vec![64, 67, 69, 67]);
        assert!((m.sec(mel[2].start) - 2.0).abs() < 0.01);
        assert!((m.sec(mel[2].end) - 3.0).abs() < 0.01);
        let ly = m.lyric_for(tr, &mel);
        assert_eq!(ly[0].as_ref().unwrap().0, "Ho");
        assert_eq!(ly[1].as_ref().unwrap().0, "la ");
        assert!(ly[3].as_ref().unwrap().0.ends_with('\n'));
    }

    #[test]
    fn chords_keep_the_top_note() {
        let notes = vec![(0.0, 1.0, 60u8, String::new()), (0.0, 1.0, 64, String::new()), (0.0, 1.0, 67, String::new()), (1.0, 2.0, 65, String::new())];
        let m = parse(&write(100.0, &notes)).unwrap();
        let mel = m.melody(1);
        assert_eq!(mel.iter().map(|n| n.key).collect::<Vec<_>>(), vec![67, 65]);
    }
}
