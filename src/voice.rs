//! What can be told about a voice from what the microphone heard: how low and how high it goes,
//! how long it holds a note, how steady it is, its vibrato and how well it finds the notes. Also
//! the exercises to train it, and which songs suit a range. Nothing here listens or draws: it only
//! works on readings already taken (see app/voicecoach.rs).

use crate::i18n::t;
use crate::song::{NoteKind, Song};

/// One reading: when (seconds), MIDI pitch (None: no clear voice) and level (dB).
#[derive(Clone, Copy, Debug)]
pub struct Point {
    pub t: f32,
    pub midi: Option<f32>,
    pub db: f32,
}

/// The microphone gives a reading every 10 ms.
const DT: f32 = 0.01;

fn median(v: &mut [f32]) -> f32 {
    v.sort_by(f32::total_cmp);
    v.get(v.len() / 2).copied().unwrap_or(0.0)
}

/// A note that was held: from when, how long and its pitch.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Held {
    pub start: f32,
    pub len: f32,
    pub midi: f32,
}

/// The notes held for at least `min_len` seconds without leaving them by more than 0.8 semitones.
/// Gaps of a few hundredths are forgiven; slides and glitches are not notes.
pub fn held_notes(points: &[Point], min_len: f32) -> Vec<Held> {
    let mut out = vec![];
    let mut run: Vec<(f32, f32)> = vec![];
    let close = |run: &mut Vec<(f32, f32)>, out: &mut Vec<Held>| {
        if let (Some(a), Some(b)) = (run.first(), run.last()) {
            let len = b.0 - a.0 + DT;
            if len >= min_len {
                out.push(Held { start: a.0, len, midi: median(&mut run.iter().map(|x| x.1).collect::<Vec<_>>()) });
            }
        }
        run.clear();
    };
    for p in points {
        let Some(m) = p.midi else { continue };
        if let Some(&(last, _)) = run.last() {
            let near = &run[run.len().saturating_sub(30)..];
            let mean = near.iter().map(|x| x.1).sum::<f32>() / near.len() as f32;
            if p.t - last > 0.09 || (m - mean).abs() > 0.8 {
                close(&mut run, &mut out);
            }
        }
        run.push((p.t, m));
    }
    close(&mut run, &mut out);
    out
}

/// The longest stretch with sound (`on`), forgiving gaps of `gap` seconds: start and end.
pub fn longest(points: &[Point], gap: f32, on: impl Fn(&Point) -> bool) -> Option<(f32, f32)> {
    let mut best: Option<(f32, f32)> = None;
    let mut cur: Option<(f32, f32)> = None;
    for p in points.iter().filter(|p| on(p)) {
        cur = match cur {
            Some((a, b)) if p.t - b <= gap => Some((a, p.t)),
            _ => Some((p.t, p.t)),
        };
        if let Some((a, b)) = cur {
            if best.is_none_or(|(x, y)| b - a > y - x) {
                best = Some((a, b));
            }
        }
    }
    best
}

/// How a held note was: how much it wanders (cents), whether it sinks or climbs towards the end
/// (cents) and its vibrato (times per second, cents to each side), if it has one.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Steady {
    pub wander: f32,
    pub drift: f32,
    pub vibrato: Option<(f32, f32)>,
}

/// Moving average over `n` readings to each side.
fn smooth(v: &[f32], n: usize) -> Vec<f32> {
    (0..v.len())
        .map(|i| {
            let s = &v[i.saturating_sub(n)..(i + n + 1).min(v.len())];
            s.iter().sum::<f32>() / s.len() as f32
        })
        .collect()
}

pub fn steadiness(points: &[Point]) -> Option<Steady> {
    let v: Vec<f32> = points.iter().filter_map(|p| p.midi).collect();
    // the attack and the end of the breath don't count
    let v = v.get(25..v.len().saturating_sub(15))?;
    if v.len() < 60 {
        return None;
    }
    // jumps of an octave (the detector's, not the singer's) out
    let mid = median(&mut v.to_vec());
    let v: Vec<f32> = v.iter().copied().filter(|m| (m - mid).abs() < 3.0).collect();
    if v.len() < 60 {
        return None;
    }
    // the slow part is the note; the fast part around it, the vibrato
    let slow = smooth(&v, 12);
    let fast: Vec<f32> = smooth(&v, 1).iter().zip(&slow).map(|(a, b)| a - b).collect();
    let mean = slow.iter().sum::<f32>() / slow.len() as f32;
    let wander = (slow.iter().map(|x| (x - mean).powi(2)).sum::<f32>() / slow.len() as f32).sqrt() * 100.0;
    let third = slow.len() / 3;
    let avg = |s: &[f32]| s.iter().sum::<f32>() / s.len() as f32;
    let drift = (avg(&slow[slow.len() - third..]) - avg(&slow[..third])) * 100.0;
    let secs = v.len() as f32 * DT;
    let crossings = fast.windows(2).filter(|w| (w[0] >= 0.0) != (w[1] >= 0.0)).count();
    let rate = crossings as f32 / 2.0 / secs;
    let depth = (fast.iter().map(|x| x * x).sum::<f32>() / fast.len() as f32).sqrt() * std::f32::consts::SQRT_2 * 100.0;
    let vibrato = ((3.8..=8.0).contains(&rate) && depth >= 18.0).then_some((rate, depth));
    Some(Steady { wander, drift, vibrato })
}

/// The usual names of the voices, by where they sit. Only an orientation: what matters is which
/// notes are comfortable.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum VoiceType {
    Bass,
    Baritone,
    Tenor,
    Contralto,
    Mezzo,
    Soprano,
}

impl VoiceType {
    const ALL: [(VoiceType, f32, f32); 6] = [
        (VoiceType::Bass, 40.0, 64.0),
        (VoiceType::Baritone, 43.0, 67.0),
        (VoiceType::Tenor, 48.0, 72.0),
        (VoiceType::Contralto, 53.0, 77.0),
        (VoiceType::Mezzo, 57.0, 81.0),
        (VoiceType::Soprano, 60.0, 84.0),
    ];

    /// The one whose usual range is closest (None when too few notes were sung to say).
    pub fn of(lo: f32, hi: f32) -> Option<VoiceType> {
        if hi - lo < 9.0 {
            return None;
        }
        // the lowest note says more than the highest one (that one grows with training)
        let far = |x: &(VoiceType, f32, f32)| (x.1 - lo).abs() * 1.5 + (x.2 - hi).abs();
        VoiceType::ALL.iter().min_by(|a, b| far(a).total_cmp(&far(b))).map(|x| x.0)
    }

    pub fn label(self) -> &'static str {
        match self {
            VoiceType::Bass => t("Bajo"),
            VoiceType::Baritone => t("Barítono"),
            VoiceType::Tenor => t("Tenor"),
            VoiceType::Contralto => t("Contralto"),
            VoiceType::Mezzo => t("Mezzosoprano"),
            VoiceType::Soprano => t("Soprano"),
        }
    }
}

/// A note to sing: from when to when (seconds) and its pitch.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Target {
    pub t0: f32,
    pub t1: f32,
    pub midi: i32,
}

/// How a note came out: how much of it was in tune (0–1) and, if it was sung, how far from it
/// (cents; negative: too low).
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct NoteResult {
    pub credit: f32,
    pub off: Option<f32>,
}

/// Distance in semitones to a note, whatever the octave: low and high voices do the same exercise.
pub fn off_note(sung: f32, midi: i32) -> f32 {
    let d = (sung - midi as f32).rem_euclid(12.0);
    if d > 6.0 {
        d - 12.0
    } else {
        d
    }
}

/// How each note was sung, allowing `tol` cents. Everybody comes in a little late after hearing
/// the count, so the delay (up to 0.3 s) that suits it best is taken.
pub fn judge(targets: &[Target], points: &[Point], tol: f32) -> Vec<NoteResult> {
    let at = |late: f32| -> Vec<NoteResult> {
        targets
            .iter()
            .map(|g| {
                let len = g.t1 - g.t0;
                // (the slide into the note is forgiven)
                let (a, b) = (g.t0 + late + (len * 0.3).min(0.15), g.t1 + late);
                let i = points.partition_point(|p| p.t < a);
                let j = points.partition_point(|p| p.t < b).max(i);
                let mut off: Vec<f32> = points[i..j].iter().filter_map(|p| p.midi).map(|m| off_note(m, g.midi) * 100.0).collect();
                let need = ((b - a) / DT * 0.7).max(1.0);
                let ok = off.iter().filter(|o| o.abs() <= tol).count() as f32;
                // (a few loose readings are a noise, not a note)
                let off = (off.len() as f32 >= need * 0.2).then(|| median(&mut off));
                NoteResult { credit: if off.is_some() { (ok / need).min(1.0) } else { 0.0 }, off }
            })
            .collect()
    };
    let total = |v: &[NoteResult]| v.iter().map(|n| n.credit).sum::<f32>();
    let first = at(0.0);
    // it has to be a clear gain (a bit of the next note could look right by chance), and never so
    // late that it would be another note
    let clear = total(&first) + 0.2 * targets.len() as f32;
    let most = targets.iter().map(|g| g.t1 - g.t0).fold(0.5, f32::min) * 0.6;
    let mut best = first;
    for k in 1..=6 {
        let late = k as f32 * 0.05;
        if late > most {
            break;
        }
        let v = at(late);
        if total(&v) > clear.max(total(&best)) {
            best = v;
        }
    }
    best
}

/// Points out of 100.
pub fn score(v: &[NoteResult]) -> u32 {
    if v.is_empty() {
        return 0;
    }
    (v.iter().map(|n| n.credit).sum::<f32>() / v.len() as f32 * 100.0).round() as u32
}

/// The exercises.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Exercise {
    /// let the air out slowly («sss»)
    Breath,
    Long,
    Five,
    Arpeggio,
    Scale,
    Leaps,
    Agility,
    /// a melody by ear: its notes aren't shown
    Echo,
}

impl Exercise {
    pub const ALL: [Exercise; 8] = [Exercise::Breath, Exercise::Long, Exercise::Five, Exercise::Arpeggio, Exercise::Scale, Exercise::Leaps, Exercise::Agility, Exercise::Echo];
    /// A complete session, from the gentlest to the hardest.
    pub const ROUTINE: [Exercise; 5] = [Exercise::Breath, Exercise::Long, Exercise::Five, Exercise::Arpeggio, Exercise::Echo];

    /// How it is saved.
    pub fn key(self) -> &'static str {
        match self {
            Exercise::Breath => "aire",
            Exercise::Long => "nota_larga",
            Exercise::Five => "cinco_notas",
            Exercise::Arpeggio => "arpegio",
            Exercise::Scale => "escala",
            Exercise::Leaps => "saltos",
            Exercise::Agility => "agilidad",
            Exercise::Echo => "de_oido",
        }
    }

    pub fn from_key(k: &str) -> Option<Exercise> {
        Exercise::ALL.into_iter().find(|e| e.key() == k)
    }

    pub fn title(self) -> &'static str {
        match self {
            Exercise::Breath => t("Control del aire"),
            Exercise::Long => t("Nota larga"),
            Exercise::Five => t("Cinco notas"),
            Exercise::Arpeggio => t("Arpegio"),
            Exercise::Scale => t("Escala completa"),
            Exercise::Leaps => t("Saltos"),
            Exercise::Agility => t("Agilidad"),
            Exercise::Echo => t("Repetir de oído"),
        }
    }

    /// What is done and what it is good for.
    pub fn hint(self) -> &'static str {
        match self {
            Exercise::Breath => t("Coge aire y suéltalo muy despacio con un «sss» parejo, todo lo que aguantes. Da fuelle para las frases largas."),
            Exercise::Long => t("Una sola nota sostenida, sin que suba, baje ni tiemble. Da firmeza a la voz."),
            Exercise::Five => t("Cinco notas seguidas, subiendo y bajando. El calentamiento de siempre: suave y sin esfuerzo."),
            Exercise::Arpeggio => t("Sube a saltos hasta la octava y vuelve. Une la parte grave y la aguda de la voz."),
            Exercise::Scale => t("Do, re, mi… hasta la octava y vuelta. Para colocar bien cada nota."),
            Exercise::Leaps => t("Vuelve siempre a la misma nota y salta cada vez más lejos. Para acertar las notas a la primera."),
            Exercise::Agility => t("Notas cortas y rápidas. Para las canciones con muchas sílabas."),
            Exercise::Echo => t("Escucha una melodía y repítela sin ver las notas. Entrena el oído, que es la mitad de afinar."),
        }
    }

    /// Its notes: semitones over the first one, and how long each lasts (in beats).
    fn steps(self, seed: u64) -> Vec<(i32, f32)> {
        let even = |v: &[i32], len: f32| v.iter().map(|s| (*s, len)).collect::<Vec<_>>();
        match self {
            Exercise::Breath => vec![],
            Exercise::Long => vec![(0, 8.0)],
            Exercise::Five => even(&[0, 2, 4, 5, 7, 5, 4, 2, 0], 1.0),
            Exercise::Arpeggio => even(&[0, 4, 7, 12, 7, 4, 0], 1.0),
            Exercise::Scale => even(&[0, 2, 4, 5, 7, 9, 11, 12, 11, 9, 7, 5, 4, 2, 0], 1.0),
            Exercise::Leaps => even(&[0, 4, 0, 5, 0, 7, 0, 9, 0, 12, 0], 1.0),
            Exercise::Agility => even(&[0, 2, 4, 2, 0, 2, 4, 5, 7, 5, 4, 2, 0, 4, 7, 4, 0], 0.5),
            Exercise::Echo => {
                // notes of the scale, moving by small steps, back home at the end
                const SCALE: [i32; 6] = [0, 2, 4, 5, 7, 9];
                let (mut x, mut at) = (seed | 1, 0i32);
                let mut out = vec![(0, 1.0)];
                for _ in 0..4 {
                    x ^= x << 13;
                    x ^= x >> 7;
                    x ^= x << 17;
                    let step = [-2, -1, 1, 1, 2, 3][(x % 6) as usize];
                    let to = (at + step).clamp(0, SCALE.len() as i32 - 1);
                    at = if to == at { (at + 1) % SCALE.len() as i32 } else { to };
                    out.push((SCALE[at as usize], 1.0));
                }
                out.push((if at == 0 { 7 } else { 0 }, 1.5));
                out
            }
        }
    }

    /// How many semitones it goes over its first note.
    pub fn span(self) -> i32 {
        if self == Exercise::Echo {
            return 9;
        }
        self.steps(0).iter().map(|s| s.0).max().unwrap_or(0)
    }

    /// The notes to sing from `root`, with beats of `beat` seconds.
    pub fn targets(self, root: i32, beat: f32, seed: u64) -> Vec<Target> {
        let mut at = 0.0;
        self.steps(seed)
            .into_iter()
            .map(|(s, len)| {
                let g = Target { t0: at, t1: at + len * beat, midi: root + s };
                at = g.t1;
                g
            })
            .collect()
    }

    /// The first note that puts it in the middle of the comfortable part of a voice.
    pub fn root_for(self, range: Option<(f32, f32)>) -> i32 {
        let (lo, hi) = range.map_or((53.0, 67.0), comfortable);
        let root = ((lo + hi) / 2.0 - self.span() as f32 / 2.0).round();
        // (if it doesn't fit, better too high for a moment than notes that can't be heard)
        (root.max(lo) as i32).clamp(LOWEST, HIGHEST - self.span())
    }
}

/// The lowest and highest notes the microphone's detector follows well.
pub const LOWEST: i32 = 37;
pub const HIGHEST: i32 = 83;

/// The part of a range that is sung without effort: the ends are left out.
pub fn comfortable((lo, hi): (f32, f32)) -> (f32, f32) {
    let w = (hi - lo).max(0.0);
    (lo + (w * 0.12).min(3.0), hi - (w * 0.2).min(5.0))
}

/// From which to which note (MIDI) a song goes, leaving out the few highest and lowest moments.
/// None when it has no notes with a pitch.
pub fn span_of(song: &Song) -> Option<(i32, i32)> {
    let mut v: Vec<(i32, i64)> =
        song.notes.iter().filter(|n| matches!(n.kind, NoteKind::Normal | NoteKind::Golden)).map(|n| (n.pitch + 60, n.len.max(1) as i64)).collect();
    v.sort_unstable();
    let total: i64 = v.iter().map(|x| x.1).sum();
    let at = |share: f64| {
        let mut left = (total as f64 * share) as i64;
        v.iter()
            .find(|x| {
                left -= x.1;
                left < 0
            })
            .or(v.last())
            .map(|x| x.0)
    };
    Some((at(0.02)?, at(0.98)?))
}

/// How a song suits a voice.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Fit {
    Easy,
    Good,
    Hard,
    Out,
}

impl Fit {
    pub fn label(self) -> &'static str {
        match self {
            Fit::Easy => t("Muy cómoda"),
            Fit::Good => t("Te va bien"),
            Fit::Hard => t("Un reto"),
            Fit::Out => t("Se sale de tu voz"),
        }
    }
}

/// How a song that goes from `span.0` to `span.1` suits a voice. It can be sung in any octave, as in
/// the game: the best one is taken. Also how many semitones of room are left (negative: missing).
pub fn fit((a, b): (i32, i32), range: (f32, f32)) -> (Fit, f32) {
    let (clo, chi) = comfortable(range);
    // the room left at the tightest end, in the octave where it is largest
    let room = |lo: f32, hi: f32| (-4..=4).map(|o| (a as f32 + 12.0 * o as f32 - lo).min(hi - b as f32 - 12.0 * o as f32)).fold(f32::MIN, f32::max);
    let (easy, all) = (room(clo, chi), room(range.0, range.1));
    // (half a semitone of margin: nobody's limit is that exact)
    let fit = if easy >= -0.5 {
        Fit::Easy
    } else if all >= -0.5 {
        Fit::Good
    } else if all >= -3.5 {
        Fit::Hard
    } else {
        Fit::Out
    };
    (fit, all)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Readings every 10 ms of a voice whose pitch is `f(t)`.
    fn sing(from: f32, secs: f32, f: impl Fn(f32) -> Option<f32>) -> Vec<Point> {
        (0..(secs / DT) as usize).map(|i| from + i as f32 * DT).map(|t| Point { t, midi: f(t), db: if f(t).is_some() { -25.0 } else { -80.0 } }).collect()
    }

    #[test]
    fn only_notes_really_held_count_for_the_range() {
        let mut v = sing(0.0, 1.0, |_| Some(50.1));
        // a slide down and a short glitch very low: neither is a note
        v.extend(sing(1.0, 0.6, |t| Some(50.0 - (t - 1.0) * 20.0)));
        v.extend(sing(1.7, 0.1, |_| Some(30.0)));
        v.extend(sing(2.0, 0.8, |t| Some(43.0 + 0.2 * (t * 30.0).sin())));
        let h = held_notes(&v, 0.4);
        assert_eq!(h.len(), 2, "{h:?}");
        assert!((h[0].midi - 50.1).abs() < 0.1 && (h[1].midi - 43.0).abs() < 0.3);
        assert!((h[0].len - 1.0).abs() < 0.08);
    }

    #[test]
    fn the_longest_breath_forgives_small_gaps() {
        let mut v = sing(0.0, 2.0, |_| Some(60.0));
        v.extend(sing(2.1, 3.0, |_| Some(60.0)));
        v.extend(sing(7.0, 1.0, |_| Some(60.0)));
        let (a, b) = longest(&v, 0.25, |p| p.midi.is_some()).unwrap();
        assert!(a == 0.0 && (b - 5.09).abs() < 0.05);
        assert!(longest(&sing(0.0, 1.0, |_| None), 0.25, |p| p.midi.is_some()).is_none());
    }

    #[test]
    fn a_steady_voice_a_shaky_one_and_a_vibrato_are_told_apart() {
        let tau = std::f32::consts::TAU;
        let s = steadiness(&sing(0.0, 4.0, |_| Some(60.0))).unwrap();
        assert!(s.wander < 2.0 && s.vibrato.is_none() && s.drift.abs() < 2.0);
        // 5.5 times a second, 50 cents to each side: a vibrato over a steady note
        let s = steadiness(&sing(0.0, 4.0, |t| Some(60.0 + 0.5 * (t * 5.5 * tau).sin()))).unwrap();
        let (rate, depth) = s.vibrato.unwrap();
        assert!((rate - 5.5).abs() < 0.5 && (35.0..75.0).contains(&depth), "{rate} {depth}");
        assert!(s.wander < 15.0, "{}", s.wander);
        // slowly here and there: no vibrato, and it wanders
        let s = steadiness(&sing(0.0, 4.0, |t| Some(60.0 + 0.5 * (t * 0.8 * tau).sin()))).unwrap();
        assert!(s.vibrato.is_none() && s.wander > 25.0, "{s:?}");
        // sinking as the air runs out
        let s = steadiness(&sing(0.0, 4.0, |t| Some(60.0 - t * 0.2))).unwrap();
        assert!(s.drift < -35.0, "{}", s.drift);
        assert!(steadiness(&sing(0.0, 0.5, |_| Some(60.0))).is_none());
    }

    #[test]
    fn voices_get_their_usual_name() {
        assert_eq!(VoiceType::of(40.0, 63.0), Some(VoiceType::Bass));
        assert_eq!(VoiceType::of(44.0, 67.0), Some(VoiceType::Baritone));
        assert_eq!(VoiceType::of(48.0, 71.0), Some(VoiceType::Tenor));
        assert_eq!(VoiceType::of(60.0, 84.0), Some(VoiceType::Soprano));
        assert_eq!(VoiceType::of(50.0, 55.0), None);
    }

    #[test]
    fn exercises_are_judged_note_by_note() {
        let g = Exercise::Five.targets(55, 0.6, 1);
        assert_eq!((g.len(), g[4].midi, g[8].midi), (9, 62, 55));
        let note = |t: f32| g.iter().find(|n| t >= n.t0 && t < n.t1).map(|n| n.midi as f32);
        // well sung, and the same an octave lower and a little late
        assert!(score(&judge(&g, &sing(0.0, 6.0, note), 45.0)) >= 98);
        assert!(score(&judge(&g, &sing(0.0, 6.0, |t| note(t - 0.2).map(|m| m - 12.0)), 45.0)) >= 95);
        // always 60 cents low: nothing in tune, and it says by how much
        let r = judge(&g, &sing(0.0, 6.0, |t| note(t).map(|m| m - 0.6)), 45.0);
        assert!(score(&r) == 0 && r.iter().all(|n| (n.off.unwrap() + 60.0).abs() < 2.0));
        // one note missed
        let r = judge(&g, &sing(0.0, 6.0, |t| note(t).filter(|_| !(1.2..1.8).contains(&t))), 45.0);
        assert!(r[2].off.is_none() && r[1].credit > 0.9 && r[3].credit > 0.9);
        assert_eq!(score(&judge(&g, &[], 45.0)), 0);
    }

    #[test]
    fn exercises_fit_the_voice_that_sings_them() {
        for range in [(40.0, 62.0), (48.0, 70.0), (57.0, 80.0)] {
            let (lo, hi) = range;
            for e in Exercise::ALL {
                let root = e.root_for(Some(range));
                assert!(root as f32 >= lo && (root + e.span()) as f32 <= hi, "{e:?} {range:?}: {root}");
                assert_eq!(Exercise::from_key(e.key()), Some(e));
            }
        }
        // a melody by ear: always within its span, and never the same note twice in a row
        for seed in 1..200 {
            let g = Exercise::Echo.targets(60, 0.7, seed * 7919);
            assert!(g.len() == 6 && g.iter().all(|n| (60..=69).contains(&n.midi)));
            assert!(g.windows(2).all(|w| w[0].midi != w[1].midi), "{g:?}");
        }
    }

    #[test]
    fn songs_are_matched_to_a_voice_in_any_octave() {
        let range = (45.0, 67.0);
        assert_eq!(fit((52, 60), range).0, Fit::Easy);
        // the same song written two octaves higher is as easy
        assert_eq!(fit((76, 84), range), fit((52, 60), range));
        assert_eq!(fit((46, 66), range).0, Fit::Good);
        assert_eq!(fit((45, 70), range).0, Fit::Hard);
        assert_eq!(fit((40, 76), range).0, Fit::Out);
        // a single very high shout doesn't change what a song asks for
        let mut txt = String::from("#TITLE:T\n#ARTIST:A\n#MP3:a.mp3\n#BPM:240\n#GAP:0\n");
        for i in 0..100 {
            txt += &format!(": {} 4 {} la\n", i * 5, i % 8);
        }
        txt += ": 600 1 30 ¡eh!\nR 610 9 50 rap\nE\n";
        assert_eq!(span_of(&Song::from_txt(&txt).unwrap()), Some((60, 67)));
    }
}
