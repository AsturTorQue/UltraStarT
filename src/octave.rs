//! The real octave of a song. Many .txt files have the right melody written one, two or even five
//! octaves away from the voice (UltraStar never looks at the octave, so nobody notices). For the
//! «Estricto» difficulty the game listens to the song and finds how far the written notes are.
//!
//! For each octave the melody could be in: is it a possible register for a voice, and do the
//! partials a voice would have there stand out of the music? The weights come from 124 songs whose
//! octave was known (an AI voice detector); it gets them all right, also when fitted on one half
//! and tried on the other.

use crate::song::{NoteKind, Song};
use rustfft::{num_complex::Complex32, FftPlanner};

/// Seconds of sound looked at in the middle of each note.
const WIN_S: f32 = 0.256;
/// How many notes are looked at, spread over the song.
const MAX_NOTES: usize = 300;
/// The partials looked at (times the note's frequency) and what each one says. The halves (0.5,
/// 1.5, 2.5) belong to a voice an octave lower, so they count against.
const PARTIALS: [(f32, f32); 8] = [(0.5, -0.43), (1.0, 0.47), (1.5, -0.73), (2.0, 0.77), (2.5, -0.63), (3.0, 1.66), (4.0, 0.09), (5.0, 1.14)];

/// How usual it is that the middle note of a sung melody is `r` semitones from middle C.
fn register(r: f32) -> f32 {
    -1.32 * r * r / 100.0 + 0.36 * r / 10.0
}

/// How much a partial at `bin` stands out of the sound around it (None: outside what is heard).
fn stands_out(mag: &[f32], bin: f32) -> Option<f32> {
    if bin < 8.0 || bin > mag.len() as f32 - 40.0 {
        return None;
    }
    let r = (bin * 0.03).max(1.5);
    let peak = mag[(bin - r).round() as usize..((bin + r).round() as usize + 1).min(mag.len())].iter().cloned().fold(f32::MIN, f32::max);
    let mut around = mag[(bin * 0.84) as usize..((bin * 1.19) as usize + 2).min(mag.len())].to_vec();
    around.sort_by(f32::total_cmp);
    Some(peak - around[around.len() / 2])
}

/// Octaves to add to the written notes (read as C4 = 0) to have them where the voice sings.
pub fn real_octave(song: &Song, mono: &[f32], sr: u32) -> i32 {
    let notes: Vec<_> = song.notes.iter().filter(|n| matches!(n.kind, NoteKind::Normal | NoteKind::Golden)).collect();
    if notes.is_empty() {
        return 0;
    }
    let mut pitches: Vec<i32> = notes.iter().map(|n| n.pitch).collect();
    pitches.sort_unstable();
    let median = pitches[pitches.len() / 2];
    // the octaves that put the melody where a voice can be
    let first = (-20 - median).div_euclid(12) + i32::from((-20 - median).rem_euclid(12) != 0);
    let options: Vec<i32> = (first..).take_while(|k| median + 12 * k <= 18).collect();

    let n = (WIN_S * sr as f32) as usize;
    let fft = FftPlanner::<f32>::new().plan_fft_forward(n.max(1));
    let bin_hz = sr as f32 / n.max(1) as f32;
    // the same loudness and the same upper limit (8 kHz) whatever the sample rate
    let scale = 4096.0 / n.max(1) as f32;
    let top = ((8000.0 / bin_hz) as usize + 1).min(n / 2 + 1);
    let mut sums = vec![[(0.0_f32, 0_u32); PARTIALS.len()]; options.len()];
    let long: Vec<_> = notes.iter().filter(|x| song.beat_to_sec(x.end() as f64) - song.beat_to_sec(x.start as f64) >= 0.1).collect();
    for x in long.iter().step_by((long.len() / MAX_NOTES).max(1)) {
        let mid = ((song.beat_to_sec(x.start as f64) + song.beat_to_sec(x.end() as f64)) / 2.0 * sr as f64) as i64 - n as i64 / 2;
        let a = mid.max(0) as usize;
        let Some(s) = mono.get(a..a + n) else { continue };
        if s.iter().all(|v| v.abs() < 1e-3) {
            continue;
        }
        let mut buf: Vec<Complex32> = s.iter().enumerate().map(|(i, v)| Complex32::new(v * (0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / (n - 1) as f32).cos()), 0.0)).collect();
        fft.process(&mut buf);
        let mag: Vec<f32> = buf[..top].iter().map(|c| (c.norm() * scale + 1e-4).ln()).collect();
        for (k, sum) in options.iter().zip(&mut sums) {
            let bin = crate::audio::midi_to_hz((x.pitch + 60 + 12 * k) as f64) as f32 / bin_hz;
            for ((times, _), acc) in PARTIALS.iter().zip(sum.iter_mut()) {
                if let Some(v) = stands_out(&mag, bin * times) {
                    *acc = (acc.0 + v, acc.1 + 1);
                }
            }
        }
    }
    let score = |i: usize| {
        let sound: f32 = PARTIALS.iter().zip(&sums[i]).map(|((_, w), (v, c))| w * v / (*c).max(1) as f32).sum();
        register((median + 12 * options[i]) as f32) + sound
    };
    (0..options.len()).max_by(|&a, &b| score(a).total_cmp(&score(b))).map_or(0, |i| options[i])
}

/// The detector sometimes jumps an octave for an instant. Looks at the last readings (time, MIDI)
/// and puts the one in the middle of them back with its neighbours.
pub fn undo_jump(sing: &mut [(f64, f32)]) {
    const W: usize = 7;
    let Some(a) = sing.len().checked_sub(W) else { return };
    let last = &mut sing[a..];
    if last[W - 1].0 - last[0].0 > 0.15 {
        return;
    }
    let mut v: Vec<f32> = last.iter().map(|x| x.1).collect();
    v.sort_by(f32::total_cmp);
    let x = &mut last[W / 2].1;
    let octaves = ((v[W / 2] - *x) / 12.0).round();
    if octaves != 0.0 && (v[W / 2] - *x - 12.0 * octaves).abs() < 1.0 {
        *x += 12.0 * octaves;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::song::Note;

    /// A made-up song: a melody around middle C sung with a voice's partials over a bass, its
    /// notes written `octaves` away.
    fn made_up(octaves: i32, silent: bool) -> (Song, Vec<f32>) {
        let sr = 22050.0_f32;
        let mut song = Song { bpm: 240.0, gap: 0.0, ..Song::default() };
        let mut mono = vec![0.0_f32; 20 * 22050];
        for i in 0..36 {
            let pitch = [0, 2, 4, 5, 7, 4, 2, -3][i as usize % 8];
            song.notes.push(Note::new(i * 8, 7, pitch + 12 * octaves, "la "));
            let (a, b) = (song.beat_to_sec((i * 8) as f64), song.beat_to_sec((i * 8 + 7) as f64));
            let hz = crate::audio::midi_to_hz((pitch + 60) as f64) as f32;
            for k in (a * sr as f64) as usize..((b * sr as f64) as usize).min(mono.len()) {
                let t = k as f32 / sr * std::f32::consts::TAU;
                let voice: f32 = (1..8).map(|h| (t * hz * h as f32).sin() / h as f32).sum();
                mono[k] = if silent { 0.0 } else { 0.2 * voice + 0.2 * (t * 65.4).sin() };
            }
        }
        (song, mono)
    }

    #[test]
    fn finds_the_octave_however_it_is_written() {
        for o in [-2, -1, 0, 1, 2, 5] {
            let (song, mono) = made_up(o, false);
            assert_eq!(real_octave(&song, &mono, 22050), -o, "written {o} octaves away");
        }
        // nothing to hear: where a voice usually is; and no notes or no sound at all
        let (song, mono) = made_up(5, true);
        assert_eq!(real_octave(&song, &mono, 22050), -5);
        assert_eq!(real_octave(&song, &[], 44100), -5);
        assert_eq!(real_octave(&Song::default(), &mono, 22050), 0);
    }

    #[test]
    fn an_instant_an_octave_away_is_put_back() {
        let feed = |v: &[f32]| {
            let mut s: Vec<(f64, f32)> = vec![];
            for (i, m) in v.iter().enumerate() {
                s.push((i as f64 * 0.01, *m));
                undo_jump(&mut s);
            }
            s.iter().map(|x| x.1).collect::<Vec<_>>()
        };
        let fixed = feed(&[60.0, 60.0, 60.0, 60.0, 72.1, 48.0, 60.0, 60.0, 60.0, 60.0]);
        assert!(fixed.iter().all(|m| (m - 60.0).abs() < 0.2), "{fixed:?}");
        // a real leap of the melody stays
        let leap: Vec<f32> = [[60.0; 8], [72.0; 8]].concat();
        assert_eq!(feed(&leap), leap);
    }

    /// UST_LIST: a file with one .txt path per line; UST_OUT: where the answers go.
    #[test]
    #[ignore]
    fn octave_of_real_songs() {
        let (Ok(list), Ok(out)) = (std::env::var("UST_LIST"), std::env::var("UST_OUT")) else { return };
        let list: Vec<String> = std::fs::read_to_string(list).unwrap().lines().map(str::to_string).collect();
        let next = std::sync::atomic::AtomicUsize::new(0);
        std::thread::scope(|s| {
            for _ in 0..8 {
                s.spawn(|| loop {
                    let i = next.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                    let Some(txt) = list.get(i) else { break };
                    let p = std::path::Path::new(txt);
                    let Ok((text, _)) = crate::textenc::read(p) else { continue };
                    let Ok(song) = Song::from_txt(&text) else { continue };
                    let audio = p.parent().unwrap().join(&song.audio_file);
                    let Ok(a) = crate::audio::load_audio(&audio) else { continue };
                    let t0 = std::time::Instant::now();
                    let octave = real_octave(&song, &a.mono, a.sr);
                    let secs = t0.elapsed().as_secs_f32();
                    let real: Vec<_> = song.notes.iter().filter(|n| matches!(n.kind, NoteKind::Normal | NoteKind::Golden)).collect();
                    let mut ps: Vec<i32> = real.iter().map(|n| n.pitch).collect();
                    ps.sort_unstable();
                    let notes: Vec<_> = real.iter().map(|n| (song.beat_to_sec(n.start as f64), song.beat_to_sec(n.end() as f64), n.pitch + 60)).collect();
                    let j = serde_json::json!({"txt": txt, "audio": audio.to_string_lossy(), "median": ps.get(ps.len() / 2), "octave": octave, "secs": secs, "notes": notes});
                    std::fs::write(format!("{out}/{i}.json"), j.to_string()).unwrap();
                });
            }
        });
    }
}
