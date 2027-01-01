//! More ways to play in the game: «Pasa el micro» (one microphone, a phrase each), «Modo
//! ensayo» (slower, repeat a phrase, see the note to sing), «Letra a ciegas» (some phrases from
//! memory, extra points), medals, and «Seguir sin parar» (the list goes on by itself).

use crate::i18n::{t, tf};

use super::medals::{medal, MEDALS};
use super::*;
use egui::{Align2, FontId, Rect, RichText};

/// Speeds offered in «Modo ensayo».
pub(super) const PRACTICE_SPEEDS: [f64; 5] = [0.5, 0.6, 0.75, 0.9, 1.0];
/// With «Seguir sin parar», seconds the scores stay before the next song starts.
const AUTO_NEXT_S: f32 = 12.0;
/// The most a song gives for the phrases sung from memory.
const BLIND_BONUS: f64 = 1000.0;
/// A note this well sung keeps a streak going.
const STREAK_HIT: f32 = 0.7;

#[derive(Default)]
pub(super) struct Modes {
    pub pass_mic: bool,
    pub blind: bool,
    pub practice: bool,
    pub practice_speed: f64,
    pub auto_next: bool,
    /// «Modo ensayo»: the phrase being repeated (index in the lines of the part shown)
    pub loop_line: Option<usize>,
    /// the playback speed before «Modo ensayo» changed it
    pub speed_before: Option<f64>,
    /// «Pasa el micro»: each phrase (first beat, end beat) and whose turn it is
    pub turns: Vec<(i32, i32, usize)>,
    /// «Letra a ciegas»: the phrases sung from memory (first beat, end beat)
    pub hidden: Vec<(i32, i32)>,
    /// when the scores showed up (for «Seguir sin parar»)
    pub auto_at: Option<std::time::Instant>,
    /// search box to add songs to the list from the scores screen
    pub add_search: String,
    pub medals: super::medals::Medals,
    /// medals won with the last song: (player, medal id)
    pub new_medals: Vec<(String, &'static str)>,
}

impl Modes {
    pub fn from_config(c: &Config) -> Modes {
        let speed = c.get_f32("juego_velocidad_ensayo", 0.75) as f64;
        Modes {
            pass_mic: c.get("juego_relevo") == Some("1"),
            blind: c.get("juego_ciegas") == Some("1"),
            practice: c.get("juego_ensayo") == Some("1"),
            practice_speed: PRACTICE_SPEEDS.iter().copied().find(|v| (v - speed).abs() < 0.01).unwrap_or(0.75),
            auto_next: c.get("juego_seguido") == Some("1"),
            medals: super::medals::Medals::load(),
            ..Default::default()
        }
    }

    pub fn to_config(&self, c: &mut Config) {
        let b = |x: bool| if x { "1" } else { "0" };
        c.set("juego_relevo", b(self.pass_mic));
        c.set("juego_ciegas", b(self.blind));
        c.set("juego_ensayo", b(self.practice));
        c.set("juego_velocidad_ensayo", format!("{:.2}", self.practice_speed));
        c.set("juego_seguido", b(self.auto_next));
    }
}

/// The span `(start, end, …)` whose start is the last one at or before `b`.
fn span_at<T: Copy>(spans: &[(i32, i32, T)], b: i32) -> Option<T> {
    let i = spans.partition_point(|s| s.0 <= b);
    i.checked_sub(1).map(|i| spans[i].2)
}

/// «Letra a ciegas»: which phrases are sung from memory (never the first two; then one in three).
pub(super) fn is_hidden_line(j: usize) -> bool {
    j >= 2 && j % 3 == 2
}

impl App {
    /// «Pasa el micro» is on in the song being sung.
    pub(super) fn pass_on(&self) -> bool {
        self.in_game() && self.game.modes.pass_mic && !self.game.listen && self.singers.len() > 1 && !self.duel_on()
    }

    pub(super) fn blind_on(&self) -> bool {
        self.in_game() && self.game.modes.blind && !self.game.listen
    }

    pub(super) fn practice_on(&self) -> bool {
        self.in_game() && self.game.modes.practice && !self.game.listen
    }

    /// «Pasa el micro»: whose turn the phrase starting at or before beat `b` is.
    pub(super) fn turn_at_beat(&self, b: i32) -> Option<usize> {
        span_at(&self.game.modes.turns, b)
    }

    /// «Letra a ciegas»: the note starting at beat `b` is in a phrase sung from memory.
    pub(super) fn hidden_at_beat(&self, b: i32) -> bool {
        let h = &self.game.modes.hidden;
        let i = h.partition_point(|s| s.0 <= b);
        i.checked_sub(1).map(|i| b < h[i].1).unwrap_or(false)
    }

    /// A song is about to start: work out the turns and the hidden phrases, and the speed.
    pub(super) fn modes_song_start(&mut self) {
        let n = self.singers.len().max(1);
        let lines = self.song.lines(self.active_player);
        let span = |l: &Vec<usize>| (self.song.notes[l[0]].start, self.song.line_end(l));
        let turns: Vec<(i32, i32, usize)> = lines.iter().filter(|l| !l.is_empty()).enumerate().map(|(j, l)| {
            let (a, b) = span(l);
            (a, b, j % n)
        }).collect();
        let mut hidden = vec![];
        let parts: Vec<u8> = if self.song.duet { vec![0, 1] } else { vec![self.active_player] };
        for p in parts {
            for (j, l) in self.song.lines(p).iter().filter(|l| !l.is_empty()).enumerate() {
                if is_hidden_line(j) {
                    hidden.push(span(l));
                }
            }
        }
        hidden.sort();
        let m = &mut self.game.modes;
        m.turns = turns;
        m.hidden = hidden;
        m.loop_line = None;
        m.new_medals.clear();
        m.auto_at = None;
        let practice = m.practice && !self.game.listen;
        if practice {
            if m.speed_before.is_none() {
                m.speed_before = Some(self.player.speed);
            }
            self.player.speed = m.practice_speed;
        } else if let Some(s) = m.speed_before.take() {
            self.player.speed = s;
        } else {
            self.player.speed = 1.0;
        }
    }

    /// Leaving the song: the speed goes back to what it was.
    pub(super) fn modes_song_end(&mut self) {
        if let Some(s) = self.game.modes.speed_before.take() {
            self.player.speed = s;
        }
        self.game.modes.loop_line = None;
        self.game.modes.auto_at = Some(std::time::Instant::now());
    }

    /// «Letra a ciegas»: extra points for what player `k` sang from memory (0 … BLIND_BONUS).
    pub(super) fn blind_bonus(&self, k: usize) -> u32 {
        self.blind_share(k).map(|s| (BLIND_BONUS * s as f64).round() as u32).unwrap_or(0)
    }

    /// Share of the hidden phrases player `k` sang in tune.
    fn blind_share(&self, k: usize) -> Option<f32> {
        if !self.blind_on() {
            return None;
        }
        let window = self.game.window;
        let (mut all, mut got) = (0.0_f64, 0.0_f64);
        for (i, n) in self.song.notes.iter().enumerate() {
            if n.kind == NoteKind::Freestyle || !self.sings_note(k, n) || !self.hidden_at_beat(n.start) || !game::in_window(window, n.start) {
                continue;
            }
            let w = n.len.max(1) as f64;
            all += w;
            got += w * self.note_hit_by(k, i).unwrap_or(0.0) as f64;
        }
        (all > 0.0).then(|| (got / all) as f32)
    }

    /// Called every frame while a song plays in «Modo ensayo»: keep a slowed song going (it is
    /// prepared in pieces) and repeat the chosen phrase. True when it restarted the sound.
    pub(super) fn practice_tick(&mut self, end: f64) -> bool {
        if !self.practice_on() {
            return false;
        }
        if !self.player.playing {
            if let Some(e) = self.player.ended_at {
                if e < end - 1.0 {
                    self.player.ended_at = None;
                    self.play_song(e);
                    return true;
                }
            }
            return false;
        }
        if let Some(j) = self.game.modes.loop_line {
            let lines = self.song.lines(self.active_player);
            if let Some(l) = lines.get(j).filter(|l| !l.is_empty()) {
                let a = self.song.beat_to_sec(self.song.notes[l[0]].start as f64);
                let b = self.song.beat_to_sec(self.song.line_end(l) as f64);
                if self.player.position() > b + 0.8 {
                    self.seek((a - 1.5).max(0.0));
                }
            }
        }
        false
    }

    /// Keys of «Modo ensayo» while singing: R repeat this phrase, ↑ ↓ speed, PgUp / PgDn phrase.
    pub(super) fn practice_keys(&mut self, ctx: &egui::Context) {
        if !self.practice_on() {
            return;
        }
        let pressed = |k: Key| ctx.input(|i| i.key_pressed(k));
        let lines = self.song.lines(self.active_player);
        let beat = self.song.sec_to_beat(self.player.position());
        let cur = self.song.line_at(&lines, beat);
        if pressed(Key::R) {
            self.game.modes.loop_line = if self.game.modes.loop_line.is_some() { None } else { Some(cur) };
        }
        let step = if pressed(Key::ArrowUp) { 1 } else if pressed(Key::ArrowDown) { -1 } else { 0 };
        if step != 0 {
            let at = PRACTICE_SPEEDS.iter().position(|v| (v - self.player.speed).abs() < 0.01).unwrap_or(2) as i32;
            let v = PRACTICE_SPEEDS[(at + step).clamp(0, PRACTICE_SPEEDS.len() as i32 - 1) as usize];
            self.game.modes.practice_speed = v;
            self.set_speed(v);
            self.save_config();
        }
        let jump = if pressed(Key::PageUp) { -1 } else if pressed(Key::PageDown) { 1 } else { 0 };
        if jump != 0 {
            let j = (cur as i32 + jump).clamp(0, (lines.len() as i32 - 1).max(0)) as usize;
            if let Some(&first) = lines.get(j).and_then(|l| l.first()) {
                if self.game.modes.loop_line.is_some() {
                    self.game.modes.loop_line = Some(j);
                }
                let a = self.song.beat_to_sec(self.song.notes[first].start as f64);
                self.seek((a - 1.5).max(0.0));
            }
        }
    }

    /// Drawn over the singing screen in «Modo ensayo»: the speed and keys, and the note to sing
    /// against the note being sung.
    pub(super) fn paint_practice(&self, p: &egui::Painter, full: Rect, beat: f64, lines: &[Vec<usize>], cur: usize) {
        if !self.practice_on() {
            return;
        }
        let shadow = Color32::from_black_alpha(210);
        let text = |at: Pos2, align: Align2, s: &str, size: f32, col: Color32| {
            p.text(at + Vec2::new(2.0, 2.0), align, s, FontId::proportional(size), shadow);
            p.text(at, align, s, FontId::proportional(size), col);
        };
        let looping = self.game.modes.loop_line.is_some();
        let pct = format!("{:.0} %", self.player.speed * 100.0);
        let head = if looping { tf("🎓 Ensayo · {} · 🔁 repitiendo esta frase", &[pct]) } else { tf("🎓 Ensayo · {}", &[pct]) };
        // on the left, under the notes: the speed and keys, then the note to sing
        let x = full.min.x + 36.0;
        let y = full.min.y + full.height() * 0.70;
        text(Pos2::new(x, y - 74.0), Align2::LEFT_CENTER, &head, 22.0, GOLD);
        text(Pos2::new(x, y - 48.0), Align2::LEFT_CENTER, t("R: repetir la frase · ⏶ ⏷: velocidad · RePág / AvPág: frase anterior / siguiente"), 15.0, Color32::from_white_alpha(200));
        // the note to sing now (or the next one of the phrase)
        let Some(line) = lines.get(cur) else { return };
        let target = line.iter().map(|&i| &self.song.notes[i]).find(|n| n.kind != NoteKind::Freestyle && (n.end() as f64) > beat);
        let Some(n) = target else { return };
        let midi = self.note_midi(n);
        text(Pos2::new(x, y), Align2::LEFT_CENTER, &tf("🎯 Toca: {}", &[song::midi_name(midi)]), 30.0, Color32::WHITE);
        // what the first player is singing right now
        let pos = self.song.beat_to_sec(beat);
        let k = if self.pass_on() { self.turn_at_beat(n.start).unwrap_or(0) } else { 0 };
        let heard = self.singers.get(k).and_then(|s| s.sing.last()).filter(|r| (pos - r.0).abs() < 0.3).map(|r| r.1);
        let (msg, col) = match heard {
            None => (t("🎤 Tú: —").to_string(), Color32::from_white_alpha(170)),
            Some(m) => {
                let d = self.off_by(m, n);
                let shown = (midi as f32 + d).round() as i32;
                let name = song::midi_name(shown);
                if self.sung_ok(m, n) {
                    (tf("🎤 Tú: {} ✔ ¡bien!", &[name]), Color32::from_rgb(90, 230, 120))
                } else if d > 0.0 {
                    (tf("🎤 Tú: {} ⬇ baja un poco", &[name]), Color32::from_rgb(255, 170, 80))
                } else {
                    (tf("🎤 Tú: {} ⬆ sube un poco", &[name]), Color32::from_rgb(255, 170, 80))
                }
            }
        };
        text(Pos2::new(x, y + 38.0), Align2::LEFT_CENTER, &msg, 26.0, col);
    }

    /// «Pasa el micro»: who sings this phrase, and a big «¡Pasa el micro a Ana!» before a new turn.
    pub(super) fn paint_turns(&self, p: &egui::Painter, full: Rect, pos: f64, lines: &[Vec<usize>], cur: usize) {
        if !self.pass_on() {
            return;
        }
        let Some(&first) = lines.get(cur).and_then(|l| l.first()) else { return };
        let start = self.song.notes[first].start;
        let Some(k) = self.turn_at_beat(start) else { return };
        let Some(s) = self.singers.get(k) else { return };
        let shadow = Color32::from_black_alpha(210);
        let small = tf("🎤 Canta: {}", std::slice::from_ref(&s.name));
        let at = Pos2::new(full.center().x, full.min.y + full.height() * 0.11);
        p.text(at + Vec2::new(2.0, 2.0), Align2::CENTER_CENTER, &small, FontId::proportional(30.0), shadow);
        p.text(at, Align2::CENTER_CENTER, &small, FontId::proportional(30.0), s.col());
        // a new turn coming: who gets the microphone
        let prev = cur.checked_sub(1).and_then(|c| lines.get(c)).and_then(|l| l.first()).and_then(|&i| self.turn_at_beat(self.song.notes[i].start));
        let wait = self.song.beat_to_sec(start as f64) - pos;
        if prev != Some(k) && prev.is_some() && wait > 0.0 {
            let fade = (wait / 0.4).clamp(0.0, 1.0) as f32;
            let txt = tf("🎤 ¡Pasa el micro a {}!", std::slice::from_ref(&s.name));
            super::extras::paint_banner(p, Pos2::new(full.center().x, full.min.y + full.height() * 0.34), &txt, 58.0, s.col(), fade);
        }
    }

    /// At the end of a song: the medals each player won with it.
    pub(super) fn award_medals(&mut self, pos: f64, end: f64) {
        self.game.modes.new_medals.clear();
        if self.practice_on() || self.game.listen || pos < end * 0.5 || self.game.difficulty == game::Difficulty::Sandbox {
            return;
        }
        let window = self.game.window;
        let song_key = super::stats::key(&self.song.artist, &self.song.title);
        let rounds = self.game.rounds.len() + 1;
        let mut won: Vec<(String, &'static str)> = vec![];
        for k in 0..self.players() {
            let Some(score) = self.score_of(k) else { continue };
            let name = self.singers[k].name.clone();
            let mut ids = vec!["primera"];
            for (pts, id) in [(7000, "p7000"), (8500, "p8500"), (9500, "p9500")] {
                if score >= pts {
                    ids.push(id);
                }
            }
            if matches!(self.game.difficulty, game::Difficulty::Hard | game::Difficulty::Strict) && score >= 8000 {
                ids.push("dificil");
            }
            let (mut run, mut best, mut golden) = (0, 0, false);
            for (i, n) in self.song.notes.iter().enumerate() {
                if n.kind == NoteKind::Freestyle || !self.sings_note(k, n) || !game::in_window(window, n.start) {
                    continue;
                }
                let h = self.note_hit_by(k, i).unwrap_or(0.0);
                if h >= STREAK_HIT {
                    run += 1;
                    best = best.max(run);
                } else {
                    run = 0;
                }
                if matches!(n.kind, NoteKind::Golden | NoteKind::RapGolden) && h >= 0.95 {
                    golden = true;
                }
            }
            if golden {
                ids.push("dorada");
            }
            if best >= 20 {
                ids.push("racha20");
            }
            if best >= 50 {
                ids.push("racha50");
            }
            if self.pass_on() && score >= 5000 {
                ids.push("relevo");
            }
            if self.blind_share(k).is_some_and(|s| s >= 0.8) {
                ids.push("ciegas");
            }
            if rounds >= 5 {
                ids.push("maraton");
            }
            let songs = self.game.modes.medals.sang(&name, &song_key);
            if songs >= 10 {
                ids.push("diez");
            }
            if songs >= 50 {
                ids.push("cincuenta");
            }
            for id in ids {
                if self.game.modes.medals.give(&name, id) {
                    won.push((name.clone(), id));
                }
            }
        }
        self.game.modes.medals.save();
        self.game.modes.new_medals = won;
    }

    /// The game's extra modes, with the difficulty (in the normal screen and in the kiosk).
    pub(super) fn game_modes_ui(&mut self, ui: &mut egui::Ui) {
        let (kiosk, dim) = (self.kiosk_on(), self.th.dim);
        // what each one does is written under it where there is room (in the kiosk, when hovering)
        let explain = |ui: &mut egui::Ui, what: &str| {
            if !kiosk {
                ui.horizontal(|ui| {
                    ui.add_space(22.0);
                    ui.add(egui::Label::new(RichText::new(what).color(dim)).wrap());
                });
                ui.add_space(8.0);
            }
        };
        let m = &mut self.game.modes;
        let mut changed = false;
        changed |= ui
            .checkbox(&mut m.pass_mic, t("🎤 Pasa el micro: un solo micrófono, una frase cada uno"))
            .on_hover_text(t("Los jugadores se turnan frase a frase con el micrófono del primero. Antes de cada turno sale quién canta, y cada uno se lleva los puntos de sus frases."))
            .changed();
        explain(ui, t("Los jugadores se turnan frase a frase con el micrófono del primero. Antes de cada turno sale quién canta, y cada uno se lleva los puntos de sus frases."));
        if m.pass_mic && self.singers.len() < 2 {
            ui.label(RichText::new(t("Elige al menos 2 jugadores para pasaros el micro.")).small().color(GOLD));
        } else if m.pass_mic && self.game.duel {
            ui.label(RichText::new(t("Con el duelo activado cada uno usa su micrófono: quita el duelo para pasaros el micro.")).small().color(GOLD));
        }
        let m = &mut self.game.modes;
        changed |= ui
            .checkbox(&mut m.blind, t("🙈 Letra a ciegas: algunas frases se cantan de memoria"))
            .on_hover_text(t("Una de cada tres frases (a partir de la tercera) esconde la letra. Lo que cantes bien en ellas da hasta 1000 puntos extra."))
            .changed();
        explain(ui, t("Una de cada tres frases (a partir de la tercera) esconde la letra. Lo que cantes bien en ellas da hasta 1000 puntos extra."));
        changed |= ui
            .checkbox(&mut m.practice, t("🎓 Modo ensayo: más despacio, repetir frases y ver qué nota dar"))
            .on_hover_text(t("La canción va más lenta sin cambiar el tono. Mientras cantas: R repite la frase en bucle, ⏶ ⏷ cambian la velocidad y RePág / AvPág saltan de frase. No cuenta para récords ni medallas."))
            .changed();
        explain(ui, t("La canción va más lenta sin cambiar el tono. Mientras cantas: R repite la frase en bucle, ⏶ ⏷ cambian la velocidad y RePág / AvPág saltan de frase. No cuenta para récords ni medallas."));
        if m.practice {
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new(t("Velocidad")).small());
                for v in PRACTICE_SPEEDS {
                    if ui.selectable_label((m.practice_speed - v).abs() < 0.01, format!("{:.0} %", v * 100.0)).clicked() {
                        m.practice_speed = v;
                        changed = true;
                    }
                }
            });
        }
        changed |= ui
            .checkbox(&mut m.auto_next, t("⏭ Seguir sin parar: la siguiente de la lista empieza sola"))
            .on_hover_text(t("Tras la puntuación, la siguiente canción de la lista arranca a los pocos segundos. En la pantalla de puntos puedes apuntar más canciones a la cola."))
            .changed();
        explain(ui, t("Tras la puntuación, la siguiente canción de la lista arranca a los pocos segundos. En la pantalla de puntos puedes apuntar más canciones a la cola."));
        if changed {
            self.save_config();
        }
    }

    /// The new medals of the last song, on the scores screen.
    pub(super) fn new_medals_ui(&self, ui: &mut egui::Ui) {
        for (name, id) in &self.game.modes.new_medals {
            let Some(m) = medal(id) else { continue };
            ui.label(RichText::new(tf("🏅 ¡Medalla nueva para {}: {} {}!", &[name.clone(), m.icon.to_string(), t(m.name).to_string()])).size(20.0).strong().color(GOLD))
                .on_hover_text(t(m.how));
        }
    }

    /// Everyone's medals: the ones won in colour, the rest faint (hover to see how to win them).
    pub(super) fn medals_ui(&mut self, ui: &mut egui::Ui) {
        let dim = self.th.dim;
        let mut names: Vec<String> = self.singers.iter().map(|s| s.name.clone()).collect();
        for (n, _) in self.game.modes.medals.names() {
            if !names.iter().any(|x| x.trim().eq_ignore_ascii_case(n.trim())) {
                names.push(n);
            }
        }
        for name in names {
            let got = MEDALS.iter().filter(|m| self.game.modes.medals.won(&name, m.id).is_some()).count();
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new(format!("{} ({}/{})", name, got, MEDALS.len())).strong());
                for m in &MEDALS {
                    let day = self.game.modes.medals.won(&name, m.id).map(str::to_string);
                    let txt = RichText::new(m.icon).size(22.0);
                    let txt = if day.is_some() { txt } else { txt.color(Color32::from_gray(70)) };
                    let tip = match &day {
                        Some(d) => format!("{} — {}\n{}", t(m.name), t(m.how), tf("Conseguida el {}", std::slice::from_ref(d))),
                        None => format!("{} — {}", t(m.name), t(m.how)),
                    };
                    ui.label(txt).on_hover_text(tip);
                }
            });
        }
        ui.label(RichText::new(t("Pasa el ratón por encima de cada medalla para ver cómo se consigue.")).small().color(dim));
    }

    /// On the scores screen: the countdown to the next song with «Seguir sin parar», and a box
    /// to put more songs at the end of the list.
    pub(super) fn queue_ui(&mut self, ui: &mut egui::Ui) {
        let next = self.game.current + 1;
        if self.game.modes.auto_next && next < self.game.playlist.len() {
            if let Some(at) = self.game.modes.auto_at {
                let left = AUTO_NEXT_S - at.elapsed().as_secs_f32();
                ui.horizontal(|ui| {
                    ui.label(RichText::new(tf("⏭ La siguiente empieza sola en {} s", &[left.max(0.0).ceil().to_string()])).size(18.0).color(GOLD));
                    if ui.button(t("⏸ Esperar")).on_hover_text(t("Para la cuenta atrás: la siguiente empezará cuando tú digas")).clicked() {
                        self.game.modes.auto_at = None;
                    }
                });
                if left <= 0.0 && !self.busy() {
                    self.game_load(next);
                    return;
                }
                ui.ctx().request_repaint_after(std::time::Duration::from_millis(200));
            }
        }
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.label(t("➕ Apuntar otra canción a la cola"));
            let r = ui.add(egui::TextEdit::singleline(&mut self.game.modes.add_search).hint_text(t("🔍 Buscar por artista o título")).desired_width(240.0));
            if r.has_focus() {
                // typing: the countdown waits
                self.game.modes.auto_at = None;
            }
        });
        let q = self.game.modes.add_search.trim().to_lowercase();
        if q.is_empty() {
            return;
        }
        let list = self.game_songs();
        let found: Vec<&crate::project::SongEntry> = list.iter().filter(|e| format!("{} {}", e.artist, e.title).to_lowercase().contains(&q)).take(6).collect();
        if found.is_empty() {
            ui.label(RichText::new(t("Ninguna canción coincide con la búsqueda o los filtros.")).small().color(self.th.dim));
        }
        let mut add = None;
        for e in found {
            let queued = self.game.playlist[self.game.current.min(self.game.playlist.len())..].iter().any(|x| x.txt == e.txt);
            ui.horizontal(|ui| {
                if ui.add_enabled(!queued, egui::Button::new(if queued { "✔" } else { "+" }).small()).clicked() {
                    add = Some(e.clone());
                }
                ui.label(format!("{} — {}", e.artist, e.title));
            });
        }
        if let Some(e) = add {
            self.game.playlist.push(e);
            self.status = t("Apuntada al final de la lista").into();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hidden_lines_and_spans() {
        let hidden: Vec<usize> = (0..10).filter(|&j| is_hidden_line(j)).collect();
        assert_eq!(hidden, vec![2, 5, 8]);
        let spans = [(0, 10, 0usize), (12, 20, 1), (25, 30, 2)];
        assert_eq!(span_at(&spans, -1), None);
        assert_eq!(span_at(&spans, 0), Some(0));
        assert_eq!(span_at(&spans, 11), Some(0));
        assert_eq!(span_at(&spans, 12), Some(1));
        assert_eq!(span_at(&spans, 99), Some(2));
    }
}
