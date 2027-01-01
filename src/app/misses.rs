//! «📊 ¿Dónde se ha fallado?»: after a song in the game, an optional look at where each player
//! lost points: the hardest phrases, high or long notes, singing sharp or flat, and which part
//! of the song.

use super::*;
use crate::i18n::{t, tf};
use egui::RichText;

/// Below this share a note counts as missed.
const OK_HIT: f32 = 0.5;
/// Two shares this far apart are worth mentioning.
const GAP: f32 = 0.15;

pub(super) struct MissReport {
    pub name: String,
    pub col: Color32,
    /// (notes sung well, notes that count)
    pub well: (usize, usize),
    /// notes nothing was heard on
    pub silent: usize,
    /// (golden notes sung well, golden notes)
    pub golden: (usize, usize),
    /// on average, how many semitones above (+) or below (−) the notes
    pub tendency: Option<f32>,
    /// share sung in each third of the song
    pub thirds: [Option<f32>; 3],
    /// (high notes, the rest)
    pub high: Option<(f32, f32)>,
    /// (long notes, the rest)
    pub long: Option<(f32, f32)>,
    /// the hardest phrases: (second it starts, its words, share)
    pub worst: Vec<(f64, String, f32)>,
}

/// One note as the report sees it.
#[derive(Clone, Copy, Debug)]
pub(super) struct NoteResult {
    pub start: i32,
    pub len: i32,
    pub pitch: i32,
    pub golden: bool,
    /// share sung in tune (None: nothing heard)
    pub hit: Option<f32>,
}

/// Weighted share (by length) of a group of notes.
fn share(v: &[&NoteResult]) -> Option<f32> {
    let all: f32 = v.iter().map(|n| n.len.max(1) as f32).sum();
    (all > 0.0).then(|| v.iter().map(|n| n.hit.unwrap_or(0.0) * n.len.max(1) as f32).sum::<f32>() / all)
}

/// The value at fraction `q` (0…1) of the sorted values.
fn quantile(mut v: Vec<i32>, q: f32) -> i32 {
    v.sort_unstable();
    v[((v.len() - 1) as f32 * q).round() as usize]
}

/// Share sung in each third, and (high notes, the rest) and (long notes, the rest).
type Groups = ([Option<f32>; 3], Option<(f32, f32)>, Option<(f32, f32)>);

/// Thirds of the song, high notes and long notes against the rest.
pub(super) fn groups(notes: &[NoteResult]) -> Groups {
    let mut thirds = [None; 3];
    if let (Some(a), Some(b)) = (notes.iter().map(|n| n.start).min(), notes.iter().map(|n| n.start + n.len).max()) {
        let span = (b - a).max(1) as f32;
        for (p, slot) in thirds.iter_mut().enumerate() {
            let part: Vec<&NoteResult> = notes.iter().filter(|n| (((n.start - a) as f32 / span) * 3.0).min(2.0) as usize == p).collect();
            *slot = share(&part);
        }
    }
    let split = |key: &dyn Fn(&NoteResult) -> i32, min_range: i32| -> Option<(f32, f32)> {
        if notes.len() < 10 {
            return None;
        }
        let vals: Vec<i32> = notes.iter().map(key).collect();
        let (lo, hi) = (*vals.iter().min()?, *vals.iter().max()?);
        if hi - lo < min_range {
            return None;
        }
        // the top fifth; when many notes share that value, only those above it
        let mut cut = quantile(vals, 0.8);
        if notes.iter().filter(|n| key(n) >= cut).count() * 2 > notes.len() {
            cut += 1;
        }
        let top: Vec<&NoteResult> = notes.iter().filter(|n| key(n) >= cut).collect();
        let rest: Vec<&NoteResult> = notes.iter().filter(|n| key(n) < cut).collect();
        if top.len() < 3 || rest.len() < 3 {
            return None;
        }
        Some((share(&top)?, share(&rest)?))
    };
    (thirds, split(&|n| n.pitch, 4), split(&|n| n.len, 4))
}

/// What to say about singing sharp or flat.
pub(super) fn tendency_text(d: f32) -> String {
    let n = format!("{:+.1}", d).replace('.', if crate::i18n::lang() == 1 { "." } else { "," });
    if d >= 0.25 {
        tf("Tiendes a cantar algo alto ({} semitonos): relaja un poco la voz", &[n])
    } else if d <= -0.25 {
        tf("Tiendes a cantar algo bajo ({} semitonos): apoya más la voz y abre la boca", &[n])
    } else {
        t("La afinación está centrada: ni alta ni baja").to_string()
    }
}

/// Which third is weakest, if one clearly is.
pub(super) fn weakest_third(th: &[Option<f32>; 3]) -> Option<usize> {
    let v: Vec<(usize, f32)> = th.iter().enumerate().filter_map(|(i, s)| s.map(|s| (i, s))).collect();
    let min = v.iter().min_by(|a, b| a.1.total_cmp(&b.1))?;
    let max = v.iter().max_by(|a, b| a.1.total_cmp(&b.1))?;
    (max.1 - min.1 >= GAP).then_some(min.0)
}

fn pct(x: f32) -> String {
    format!("{:.0} %", x * 100.0)
}

impl App {
    /// Work out the report for every player of the song just sung.
    fn miss_reports(&self) -> Vec<MissReport> {
        let until = self.song.sec_to_beat(self.game.ended_at);
        let window = self.game.window;
        let mut out = vec![];
        for k in 0..self.players().min(self.singers.len()) {
            let s = &self.singers[k];
            if s.sing.is_empty() {
                continue;
            }
            // the notes this player had to sing, up to where the song stopped
            let counted: Vec<usize> = (0..self.song.notes.len())
                .filter(|&i| {
                    let n = &self.song.notes[i];
                    n.kind != NoteKind::Freestyle && self.sings_note(k, n) && (n.end() as f64) <= until + 0.5 && super::game::in_window(window, n.start)
                })
                .collect();
            if counted.is_empty() {
                continue;
            }
            let res: Vec<NoteResult> = counted
                .iter()
                .map(|&i| {
                    let n = &self.song.notes[i];
                    NoteResult { start: n.start, len: n.len, pitch: n.pitch, golden: matches!(n.kind, NoteKind::Golden | NoteKind::RapGolden), hit: self.note_hit_by(k, i) }
                })
                .collect();
            let well = res.iter().filter(|n| n.hit.unwrap_or(0.0) >= OK_HIT).count();
            let silent = res.iter().filter(|n| n.hit.is_none()).count();
            let golden = (res.iter().filter(|n| n.golden && n.hit.unwrap_or(0.0) >= OK_HIT).count(), res.iter().filter(|n| n.golden).count());
            // sharp or flat: the readings near each note (an octave off doesn't count)
            let (mut sum, mut cnt) = (0.0_f32, 0usize);
            for &i in &counted {
                let n = &self.song.notes[i];
                if self.by_rhythm(n) {
                    continue;
                }
                let (t0, t1) = (self.song.beat_to_sec(n.start as f64), self.song.beat_to_sec(n.end() as f64));
                let a = s.sing.partition_point(|x| x.0 < t0);
                let b = s.sing.partition_point(|x| x.0 < t1);
                for r in &s.sing[a..b.max(a)] {
                    let d = Self::sung_diff(r.1, n.pitch + 60);
                    if d.abs() <= 3.0 {
                        sum += d;
                        cnt += 1;
                    }
                }
            }
            let tendency = (cnt >= 20).then(|| sum / cnt as f32);
            let (thirds, high, long) = groups(&res);
            // the hardest phrases of this player's part
            let part = if self.song.duet { s.part } else { 0 };
            let mut worst: Vec<(f64, String, f32)> = self
                .song
                .lines(part)
                .into_iter()
                .filter(|l| l.iter().any(|i| counted.contains(i)))
                .filter_map(|l| {
                    let sh = self.phrase_share(k, &l)?;
                    let words: String = l.iter().map(|&i| self.song.notes[i].text.replace('~', "")).collect::<String>().trim().to_string();
                    let words: String = if words.chars().count() > 48 { format!("{}…", words.chars().take(47).collect::<String>().trim_end()) } else { words };
                    Some((self.song.beat_to_sec(self.song.notes[l[0]].start as f64), words, sh))
                })
                .filter(|w| w.2 < 0.8)
                .collect();
            worst.sort_by(|a, b| a.2.total_cmp(&b.2));
            worst.truncate(3);
            out.push(MissReport { name: s.name.clone(), col: s.col(), well: (well, res.len()), silent, golden, tendency, thirds, high, long, worst });
        }
        out
    }

    /// The folded «¿Dónde se ha fallado?» section of the results.
    pub(super) fn misses_ui(&mut self, ui: &mut egui::Ui, dim: Color32) {
        let resp = egui::CollapsingHeader::new(RichText::new(t("📊 ¿Dónde se ha fallado?")).strong()).id_salt("game_misses").default_open(false).show(ui, |ui| {
            if self.game.misses.is_none() {
                self.game.misses = Some(self.miss_reports());
            }
            let reports = self.game.misses.as_ref().unwrap();
            if reports.is_empty() {
                ui.label(RichText::new(t("No hay nada que analizar: nadie cantó en esta canción.")).color(dim));
                return;
            }
            for r in reports {
                ui.add_space(6.0);
                ui.label(RichText::new(&r.name).size(18.0).strong().color(r.col));
                let mut line = |txt: String, strong: bool| {
                    let rt = RichText::new(format!("• {txt}"));
                    ui.label(if strong { rt.strong() } else { rt });
                };
                let (w, all) = r.well;
                let mut first = tf("Notas bien cantadas: {} de {} ({})", &[w.to_string(), all.to_string(), pct(w as f32 / all.max(1) as f32)]);
                if r.silent > 0 {
                    first.push_str(&format!(" · {}", tf("{} sin cantar", &[r.silent.to_string()])));
                }
                if r.golden.1 > 0 {
                    first.push_str(&format!(" · {}", tf("doradas: {} de {}", &[r.golden.0.to_string(), r.golden.1.to_string()])));
                }
                line(first, false);
                if let Some(d) = r.tendency {
                    line(tendency_text(d), d.abs() >= 0.25);
                }
                if r.thirds.iter().filter(|x| x.is_some()).count() == 3 {
                    let names = [t("principio"), t("mitad"), t("final")];
                    let parts: Vec<String> = r.thirds.iter().zip(names).map(|(s, n)| format!("{n} {}", pct(s.unwrap_or(0.0)))).collect();
                    let mut txt = tf("Por partes: {}", &[parts.join(" · ")]);
                    if let Some(p) = weakest_third(&r.thirds) {
                        txt.push_str(&format!(" — {}", [t("cuesta más el principio"), t("cuesta más la mitad"), t("cuesta más el final")][p]));
                    }
                    line(txt, weakest_third(&r.thirds).is_some());
                }
                if let Some((hi, rest)) = r.high {
                    if hi + GAP <= rest {
                        line(tf("Las notas agudas cuestan más ({} frente a {})", &[pct(hi), pct(rest)]), true);
                    } else if hi >= rest + GAP {
                        line(tf("Las notas graves cuestan más ({} frente a {})", &[pct(rest), pct(hi)]), true);
                    }
                }
                if let Some((lg, rest)) = r.long {
                    if lg + GAP <= rest {
                        line(tf("Las notas largas se escapan ({} frente a {}): aguanta el aire hasta el final de la nota", &[pct(lg), pct(rest)]), true);
                    } else if lg >= rest + GAP {
                        line(tf("Las notas cortas y rápidas cuestan más ({} frente a {})", &[pct(rest), pct(lg)]), true);
                    }
                }
                if !r.worst.is_empty() {
                    ui.label(RichText::new(t("Las frases más difíciles:")).color(dim));
                    for (at, words, sh) in &r.worst {
                        let m = (*at / 60.0) as u32;
                        let sec = (*at - m as f64 * 60.0) as u32;
                        ui.label(format!("   {m}:{sec:02}  «{words}» — {}", pct(*sh)));
                    }
                }
            }
        });
        resp.header_response.on_hover_text(t("Un análisis de lo que más ha costado a cada jugador en esta canción"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn note(start: i32, len: i32, pitch: i32, hit: Option<f32>) -> NoteResult {
        NoteResult { start, len, pitch, golden: false, hit }
    }

    #[test]
    fn finds_what_went_wrong() {
        // 30 notes: the high ones (pitch 12) and the last third are missed
        let mut v = vec![];
        for i in 0..30 {
            let high = i % 5 == 0;
            let hit = if high || i >= 20 { Some(0.1) } else { Some(0.9) };
            v.push(note(i * 4, if i % 7 == 0 { 12 } else { 3 }, if high { 12 } else { 2 }, hit));
        }
        let (thirds, high, _long) = groups(&v);
        let th: Vec<f32> = thirds.iter().map(|x| x.unwrap()).collect();
        assert!(th[2] < th[0] && th[2] < th[1], "{th:?}");
        assert_eq!(weakest_third(&thirds), Some(2));
        let (hi, rest) = high.unwrap();
        assert!(hi + GAP <= rest, "{hi} {rest}");
        // all the same: nothing stands out
        let flat: Vec<NoteResult> = (0..30).map(|i| note(i * 4, 3, i % 7, Some(0.8))).collect();
        let (thirds, high, long) = groups(&flat);
        assert_eq!(weakest_third(&thirds), None);
        let (h, r) = high.unwrap();
        assert!((h - r).abs() < 0.01);
        assert!(long.is_none(), "every note has the same length");
        // too few notes for high/long
        assert!(groups(&flat[..5]).1.is_none());
        // sharp, flat, centred
        assert!(tendency_text(0.6).contains("alto"));
        assert!(tendency_text(-0.6).contains("bajo"));
        assert!(tendency_text(0.1).contains("centrada"));
    }
}
