//! Check the lyrics on the notes against what is really sung: the words Whisper (or the
//! synced lyrics from the internet) heard, with their times. Finds words placed too early or
//! too late, and words on the notes that nobody sings there.

use super::*;
use egui::RichText;

/// A word put on the notes, matched (or not) with a word heard in the audio.
#[derive(Clone, Debug)]
pub(crate) struct WordCheck {
    /// the word as it reads on the notes
    pub text: String,
    /// first note of the word
    pub note: usize,
    /// when the word starts on the notes (s)
    pub at: f64,
    /// the heard word it matches and how many seconds the notes are late (+) or early (−)
    pub heard: Option<(String, f64)>,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct LyricsReport {
    pub words: Vec<WordCheck>,
    /// usual difference between the notes and the voice (median), in seconds
    pub median_offset: f64,
}

impl LyricsReport {
    pub fn ok(&self, limit: f64) -> usize {
        self.words.iter().filter(|w| matches!(w.heard, Some((_, d)) if (d - self.median_offset).abs() <= limit)).count()
    }
    pub fn problems(&self, limit: f64) -> Vec<&WordCheck> {
        self.words.iter().filter(|w| !matches!(w.heard, Some((_, d)) if (d - self.median_offset).abs() <= limit)).collect()
    }
}

#[derive(Default)]
pub(crate) struct LyricsCheckState {
    pub show: bool,
    pub report: LyricsReport,
    /// seconds of difference allowed before a word counts as misplaced
    pub limit: f64,
}

/// Lower case letters and digits only, so «¡Hola,» and «hola» are the same word.
fn norm(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .map(|c| match c {
            'á' | 'à' | 'â' | 'ä' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'í' | 'ì' | 'î' | 'ï' => 'i',
            'ó' | 'ò' | 'ô' | 'ö' => 'o',
            'ú' | 'ù' | 'û' | 'ü' => 'u',
            c => c,
        })
        .collect()
}

/// How alike two words are, 0..1 (1 = the same).
fn similar(a: &str, b: &str) -> f64 {
    if a.is_empty() || b.is_empty() {
        return 0.0;
    }
    if a == b {
        return 1.0;
    }
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    for i in 1..=a.len() {
        let mut cur = vec![i; b.len() + 1];
        for j in 1..=b.len() {
            let cost = if a[i - 1] == b[j - 1] { 0 } else { 1 };
            cur[j] = (prev[j] + 1).min(cur[j - 1] + 1).min(prev[j - 1] + cost);
        }
        prev = cur;
    }
    1.0 - prev[b.len()] as f64 / a.len().max(b.len()) as f64
}

/// The words on the notes of one singer: syllables joined until one ends in a space or a
/// phrase ends. Held notes («~») belong to the word before.
pub(crate) fn words_on_notes(song: &Song, player: u8) -> Vec<(String, usize, f64)> {
    let mut out = vec![];
    for line in song.lines(player) {
        let mut cur = String::new();
        let mut first: Option<usize> = None;
        for (k, &i) in line.iter().enumerate() {
            let n = &song.notes[i];
            let txt = n.text.as_str();
            if txt.trim() == "~" || txt.trim().is_empty() {
                continue;
            }
            if txt.starts_with(' ') && !cur.trim().is_empty() {
                out.push((cur.trim().to_string(), first.unwrap(), song.beat_to_sec(song.notes[first.unwrap()].start as f64)));
                cur.clear();
                first = None;
            }
            if first.is_none() {
                first = Some(i);
            }
            cur.push_str(txt.trim_start());
            if txt.ends_with(' ') || k + 1 == line.len() {
                out.push((cur.trim().to_string(), first.unwrap(), song.beat_to_sec(song.notes[first.unwrap()].start as f64)));
                cur.clear();
                first = None;
            }
        }
        if let Some(f) = first {
            if !cur.trim().is_empty() {
                out.push((cur.trim().to_string(), f, song.beat_to_sec(song.notes[f].start as f64)));
            }
        }
    }
    out
}

/// Line up the words on the notes with the heard words (in order, allowing words missing on
/// either side) and measure how far apart in time each matched pair is.
pub(crate) fn compare(song: &Song, player: u8, heard: &[Word]) -> LyricsReport {
    let mine = words_on_notes(song, player);
    let theirs: Vec<(String, f64)> = heard.iter().map(|w| (norm(&w.text), w.start)).filter(|(t, _)| !t.is_empty()).collect();
    let norms: Vec<String> = mine.iter().map(|w| norm(&w.0)).collect();
    let (n, m) = (mine.len(), theirs.len());
    // best order-keeping matching, by how alike the words are and how close in time
    let score = |i: usize, j: usize| -> f64 {
        // (far apart in time: no need to compare the letters, which takes longer)
        let dt = (mine[i].2 - theirs[j].1).abs();
        if dt > 8.0 {
            return f64::NEG_INFINITY;
        }
        let s = similar(&norms[i], &theirs[j].0);
        if s < 0.6 {
            return f64::NEG_INFINITY;
        }
        s + 0.5 * (1.0 - (dt / 8.0))
    };
    let mut best = vec![vec![0.0f64; m + 1]; n + 1];
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            let mut b = best[i + 1][j].max(best[i][j + 1]);
            let s = score(i, j);
            if s.is_finite() {
                b = b.max(s + best[i + 1][j + 1]);
            }
            best[i][j] = b;
        }
    }
    let mut words: Vec<WordCheck> = mine.iter().map(|(t, note, at)| WordCheck { text: t.clone(), note: *note, at: *at, heard: None }).collect();
    let (mut i, mut j) = (0, 0);
    while i < n && j < m {
        let s = score(i, j);
        if s.is_finite() && (best[i][j] - (s + best[i + 1][j + 1])).abs() < 1e-9 {
            words[i].heard = Some((heard_text(heard, &theirs[j].0), mine[i].2 - theirs[j].1));
            i += 1;
            j += 1;
        } else if (best[i][j] - best[i + 1][j]).abs() < 1e-9 {
            i += 1;
        } else {
            j += 1;
        }
    }
    let mut offs: Vec<f64> = words.iter().filter_map(|w| w.heard.as_ref().map(|h| h.1)).collect();
    offs.sort_by(f64::total_cmp);
    let median_offset = if offs.is_empty() { 0.0 } else { offs[offs.len() / 2] };
    LyricsReport { words, median_offset }
}

fn heard_text(heard: &[Word], normed: &str) -> String {
    heard.iter().find(|w| norm(&w.text) == normed).map(|w| w.text.trim().to_string()).unwrap_or_else(|| normed.to_string())
}

impl App {
    pub(super) fn open_lyrics_check(&mut self) {
        if self.whisper_words.is_empty() {
            self.status = t("Para comprobar la letra hace falta saber qué se oye: transcribe con Whisper o busca la letra sincronizada").into();
            return;
        }
        self.lyrics_check.report = compare(&self.song, self.active_player, &self.whisper_words);
        if self.lyrics_check.limit <= 0.0 {
            self.lyrics_check.limit = 0.5;
        }
        self.lyrics_check.show = true;
        win::raise(t("🔎 ¿Casa la letra con lo que se oye?"));
    }

    pub(super) fn lyrics_check_window(&mut self, ctx: &egui::Context) {
        let mut open = self.lyrics_check.show;
        let mut go = None;
        let mut again = false;
        let dim = self.th.dim;
        Win::new(t("🔎 ¿Casa la letra con lo que se oye?")).open(&mut open).default_width(500.0).default_height(460.0).show(ctx, |ui| {
            let st = &mut self.lyrics_check;
            let total = st.report.words.len();
            if total == 0 {
                ui.label(t("Las notas aún no tienen letra: pulsa «Poner letra en las notas»."));
                return;
            }
            let ok = st.report.ok(st.limit);
            let pct = ok * 100 / total.max(1);
            let col = if pct >= 85 { RAP } else if pct >= 60 { crate::theme::warn() } else { Color32::from_rgb(240, 100, 90) };
            ui.label(RichText::new(tf("{} de {} palabras están donde se cantan ({} %)", &[ok.to_string(), total.to_string(), pct.to_string()])).size(16.0).strong().color(col));
            let med = st.report.median_offset;
            if med.abs() >= 0.15 {
                let msg = if med > 0.0 {
                    tf("En general la letra va {} s tarde respecto a la voz.", &[format!("{:.2}", med)])
                } else {
                    tf("En general la letra va {} s adelantada respecto a la voz.", &[format!("{:.2}", -med)])
                };
                ui.label(RichText::new(msg).color(crate::theme::warn())).on_hover_text(t("Si casi todas las palabras van igual de desplazadas, revisa el GAP (o «Mover la letra»). Whisper también puede marcar las palabras un poco antes o después."));
            }
            ui.horizontal(|ui| {
                ui.label(t("Margen"));
                ui.add(egui::Slider::new(&mut st.limit, 0.2..=1.5).suffix(" s").max_decimals(2))
                    .on_hover_text(t("Cuánto se puede separar una palabra de donde se oye antes de marcarla"));
                if ui.button(t("↻ Volver a comprobar")).clicked() {
                    again = true;
                }
            });
            ui.label(RichText::new(t("Compara la letra de las notas con las palabras que oyó Whisper (o la letra sincronizada). Whisper también se equivoca: úsalo como pista, no como verdad.")).small().color(dim));
            ui.separator();
            let probs = st.report.problems(st.limit);
            if probs.is_empty() {
                ui.colored_label(RAP, t("✔ Todas las palabras caen donde se cantan"));
            }
            egui::ScrollArea::vertical().max_height(300.0).show(ui, |ui| {
                egui::Grid::new("lyr_check").striped(true).num_columns(3).show(ui, |ui| {
                    for w in probs.iter().take(300) {
                        if ui.button(format!("{}  {}", fmt_time(w.at), w.text)).on_hover_text(t("Ir a esta palabra")).clicked() {
                            go = Some(w.note);
                        }
                        match &w.heard {
                            Some((h, d)) => {
                                let d = d - med;
                                let when = if d > 0.0 { tf("{} s tarde", &[format!("{:.2}", d)]) } else { tf("{} s antes", &[format!("{:.2}", -d)]) };
                                ui.label(RichText::new(when).color(crate::theme::warn()));
                                ui.label(RichText::new(tf("se oye «{}»", std::slice::from_ref(h))).color(dim));
                            }
                            None => {
                                ui.label(RichText::new(t("no se oye aquí")).color(Color32::from_rgb(240, 100, 90)));
                                ui.label(RichText::new(t("¿palabra equivocada, de más o en otro sitio?")).color(dim));
                            }
                        }
                        ui.end_row();
                    }
                });
            });
        });
        if again {
            self.lyrics_check.report = compare(&self.song, self.active_player, &self.whisper_words);
        }
        if let Some(i) = go {
            self.focus_note(i);
        }
        self.lyrics_check.show = open;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn w(text: &str, start: f64) -> Word {
        Word { text: text.into(), start, end: start + 0.3, line_end: false }
    }

    #[test]
    fn finds_misplaced_and_unheard_words() {
        let mut s = Song::default();
        s.bpm = 300.0; // 1 beat = 0.05 s
        s.gap = 0.0;
        // «hola ca-ri-ño mío» at 1 s, 2 s (three syllables), 3 s and 4 s
        for (start, text, br) in [(20, "ho", false), (24, "la ", false), (40, "ca", false), (44, "ri", false), (48, "ño ", false), (60, "~", false), (80, "mí", false), (84, "o ", true)] {
            s.notes.push(Note { start, len: 3, pitch: 0, text: text.into(), kind: NoteKind::Normal, line_break_after: br, player: 0 });
        }
        let words = words_on_notes(&s, 0);
        assert_eq!(words.iter().map(|w| w.0.as_str()).collect::<Vec<_>>(), vec!["hola", "cariño", "mío"]);
        // heard: «hola» on time, «cariño» 1.5 s later, «mío» not at all (something else sung)
        let heard = vec![w("¡Hola!", 1.0), w("cariño,", 3.5), w("vida", 4.0)];
        let r = compare(&s, 0, &heard);
        assert_eq!(r.words.len(), 3);
        assert!(matches!(r.words[0].heard, Some((_, d)) if d.abs() < 0.01));
        assert!(matches!(r.words[1].heard, Some((_, d)) if (d + 1.5).abs() < 0.01));
        assert!(r.words[2].heard.is_none());
        assert_eq!(r.problems(0.5).len(), 2);
    }
}
