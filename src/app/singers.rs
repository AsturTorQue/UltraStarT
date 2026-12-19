//! Singing along with one or more microphones, like UltraStar: every player has a name, an
//! audio input, a colour and (in duets) the part they sing, and gets their own score.

use crate::i18n::{t, tf};

use super::*;
use egui::{Rect, RichText};

pub(super) const MAX_SINGERS: usize = 6;

/// One colour per player (the first one is the usual green).
pub(super) const SINGER_COLORS: [Color32; MAX_SINGERS] = [
    Color32::from_rgb(70, 230, 110),
    Color32::from_rgb(255, 170, 60),
    Color32::from_rgb(90, 170, 255),
    Color32::from_rgb(240, 100, 200),
    Color32::from_rgb(250, 230, 90),
    Color32::from_rgb(170, 120, 255),
];
const OFF_KEY: Color32 = Color32::from_rgb(255, 80, 80);

/// Microphone gain and gate (sensitivity) ranges, in dB.
const GAIN_MIN: f32 = -12.0;
const GAIN_MAX: f32 = 24.0;
const GATE_MIN: f32 = -75.0;
const GATE_MAX: f32 = -30.0;

/// A microphone being tried out in the players window: which player, the microphone, its level
/// (dB) and the note it hears.
pub(super) struct MicTest {
    pub k: usize,
    pub mic: crate::mic::Mic,
    pub level: f32,
    pub midi: Option<f32>,
}

pub(super) struct Singer {
    pub name: String,
    /// audio input ("" = the system's default)
    pub device: String,
    /// duet part this player sings (0 = singer 1, 1 = singer 2)
    pub part: u8,
    /// index into SINGER_COLORS
    pub color: usize,
    pub mic: Option<crate::mic::Mic>,
    /// what this microphone heard while playing: (song time, MIDI pitch), in time order
    pub sing: Vec<(f64, f32)>,
    pub level: f32,
    /// how much louder the microphone is made (dB)
    pub gain_db: f32,
    /// quieter than this (dB) counts as silence: lower = more sensitive
    pub gate_db: f32,
}

impl Singer {
    pub fn new(k: usize, device: &str) -> Self {
        Singer {
            name: tf("Jugador {}", &[(k + 1).to_string()]),
            device: device.to_string(),
            part: (k % 2) as u8,
            color: k % MAX_SINGERS,
            mic: None,
            sing: vec![],
            level: -90.0,
            gain_db: 0.0,
            gate_db: crate::mic::DEFAULT_GATE_DB,
        }
    }

    pub fn mic_settings(&self) -> std::sync::Arc<crate::mic::MicSettings> {
        std::sync::Arc::new(crate::mic::MicSettings::new(self.gain_db, self.gate_db))
    }

    pub fn col(&self) -> Color32 {
        SINGER_COLORS[self.color % MAX_SINGERS]
    }
}

/// Players as saved in the settings: one per entry, fields name, input, part, colour.
pub(super) fn singers_from_config(saved: Option<&str>, first_device: &str) -> Vec<Singer> {
    let mut out: Vec<Singer> = saved
        .unwrap_or("")
        .split('\u{1e}')
        .filter(|e| !e.is_empty())
        .take(MAX_SINGERS)
        .enumerate()
        .map(|(k, e)| {
            let f: Vec<&str> = e.split('\u{1f}').collect();
            let mut s = Singer::new(k, f.get(1).copied().unwrap_or(""));
            if let Some(n) = f.first().filter(|n| !n.trim().is_empty()) {
                s.name = n.to_string();
            }
            s.part = f.get(2).and_then(|v| v.parse().ok()).unwrap_or(s.part).min(1);
            s.color = f.get(3).and_then(|v| v.parse().ok()).unwrap_or(s.color) % MAX_SINGERS;
            s.gain_db = f.get(4).and_then(|v| v.parse().ok()).unwrap_or(0.0f32).clamp(GAIN_MIN, GAIN_MAX);
            s.gate_db = f.get(5).and_then(|v| v.parse().ok()).unwrap_or(crate::mic::DEFAULT_GATE_DB).clamp(GATE_MIN, GATE_MAX);
            s
        })
        .collect();
    if out.is_empty() {
        out.push(Singer::new(0, first_device));
    }
    out
}

pub(super) fn singers_to_config(v: &[Singer]) -> String {
    v.iter()
        .map(|s| format!("{}\u{1f}{}\u{1f}{}\u{1f}{}\u{1f}{:.0}\u{1f}{:.0}", s.name.replace(['\u{1e}', '\u{1f}'], " "), s.device, s.part, s.color, s.gain_db, s.gate_db))
        .collect::<Vec<_>>()
        .join("\u{1e}")
}

/// A new player with the first «Jugador N» name and the first colour nobody is using.
pub(super) fn next_singer(v: &[Singer], device: &str) -> Singer {
    let n = (0..MAX_SINGERS * 2).find(|n| !v.iter().any(|s| s.name.trim() == tf("Jugador {}", &[(n + 1).to_string()]))).unwrap_or(v.len());
    let mut s = Singer::new(n, device);
    s.part = (v.len() % 2) as u8;
    if let Some(c) = (0..MAX_SINGERS).find(|c| !v.iter().any(|x| x.color == *c)) {
        s.color = c;
    }
    s
}

impl App {
    /// How many players sing: all of them in the game; in the editor only the first one, with one microphone.
    pub(super) fn players(&self) -> usize {
        if self.screen == Screen::Game {
            // «Solo escuchar»: nobody sings, so no lanes, names or scores
            if self.game.listen {
                0
            } else {
                self.singers.len()
            }
        } else {
            self.singers.len().min(1)
        }
    }

    /// Some microphone is listening.
    pub(super) fn singing(&self) -> bool {
        self.singers.iter().any(|s| s.mic.is_some())
    }

    /// Something has been sung (by anyone).
    pub(super) fn has_sung(&self) -> bool {
        self.singers.iter().any(|s| !s.sing.is_empty())
    }

    pub(super) fn toggle_mic(&mut self) {
        if self.singing() {
            for s in &mut self.singers {
                s.mic = None;
            }
            self.status = t("Micrófono apagado").into();
            return;
        }
        let mut ok = 0;
        let mut errors = vec![];
        let n = self.players();
        self.mic_test = None;
        for s in self.singers.iter_mut().take(n) {
            match crate::mic::Mic::start(&s.device, s.mic_settings()) {
                Ok(m) => {
                    s.mic = Some(m);
                    s.sing.clear();
                    ok += 1;
                }
                Err(e) => errors.push(format!("{}: {e}", s.name)),
            }
        }
        self.status = if !errors.is_empty() {
            tf("Error: {}", &[errors.join(" · ")])
        } else if ok == 1 {
            let src = self.singers.iter().find_map(|s| s.mic.as_ref().map(|m| m.source.clone())).unwrap_or_default();
            tf("Micrófono encendido ({}). Pulsa reproducir y canta.", &[src])
        } else {
            tf("{} micrófonos encendidos. Pulsa reproducir y cantad.", &[ok.to_string()])
        };
    }

    /// Collect what each microphone heard and place it on the song's timeline.
    pub(super) fn mic_tick(&mut self) {
        let now = std::time::Instant::now();
        let pos = self.player.position();
        let lat = self.mic_latency_ms as f64 / 1000.0;
        let listening = self.player.playing && self.audition.is_none();
        for s in &mut self.singers {
            let Some(m) = &s.mic else { continue };
            let got: Vec<_> = m.rx.try_iter().collect();
            for r in got {
                s.level = r.db;
                if !listening {
                    continue;
                }
                let t = pos - now.duration_since(r.at).as_secs_f64() - lat;
                if let Some(&(last, _)) = s.sing.last() {
                    if t < last - 0.3 {
                        // sang over again from an earlier point: forget what came after
                        s.sing.retain(|&(x, _)| x < t);
                    }
                }
                if let Some(midi) = r.midi {
                    s.sing.push((t, midi));
                }
            }
        }
    }

    /// Distance in semitones between a sung pitch and a note, ignoring octaves.
    pub(super) fn sung_diff(sung: f32, note_midi: i32) -> f32 {
        let d = (sung - note_midi as f32).rem_euclid(12.0);
        if d > 6.0 {
            d - 12.0
        } else {
            d
        }
    }

    /// Show a sung pitch in the octave closest to the note.
    pub(super) fn sung_display(sung: f32, note_midi: i32) -> f32 {
        note_midi as f32 + Self::sung_diff(sung, note_midi)
    }

    /// Does player `k` sing note `n`? (in a duet, only the notes of their part)
    pub(super) fn sings_note(&self, k: usize, n: &song::Note) -> bool {
        !self.song.duet || self.singers.get(k).map(|s| s.part == n.player).unwrap_or(false)
    }

    /// How many semitones from the note still count as in tune (the game's difficulty while playing).
    pub(super) fn sing_tol(&self) -> f32 {
        if self.in_game() {
            self.game.difficulty.rules().0
        } else {
            self.sing_tolerance
        }
    }

    /// Share of note `i` that player `k` sang in tune (None if they sang nothing there).
    pub(super) fn note_hit_by(&self, k: usize, i: usize) -> Option<f32> {
        let n = self.song.notes.get(i)?;
        let sing = &self.singers.get(k)?.sing;
        if !self.sings_note(k, n) {
            return None;
        }
        let t0 = self.song.beat_to_sec(n.start as f64);
        let t1 = self.song.beat_to_sec(n.end() as f64);
        let a = sing.partition_point(|x| x.0 < t0);
        let b = sing.partition_point(|x| x.0 < t1);
        if b <= a {
            return None;
        }
        // readings come every 10 ms: compare with the note's length
        let expected = ((t1 - t0) / 0.01).max(1.0);
        if self.in_game() {
            // game mode: closer to the note gives more, and some of the note may be missed
            let (tol, need) = self.game.difficulty.rules();
            let got: f32 = sing[a..b].iter().map(|x| game::reading_credit(Self::sung_diff(x.1, n.pitch + 60), tol)).sum();
            return Some((got as f64 / (expected * need as f64)).min(1.0) as f32);
        }
        let ok = sing[a..b].iter().filter(|x| Self::sung_diff(x.1, n.pitch + 60).abs() <= self.sing_tolerance).count();
        Some((ok as f64 / expected).min(1.0) as f32)
    }

    /// UltraStar-style score out of 10000 for what player `k` has sung so far.
    pub(super) fn score_of(&self, k: usize) -> Option<u32> {
        if self.singers.get(k)?.sing.is_empty() {
            return None;
        }
        let mut total = 0.0;
        let mut got = 0.0;
        // a short song in the game: only its notes count
        let window = if self.in_game() { self.game.window } else { None };
        for (i, n) in self.song.notes.iter().enumerate() {
            if !self.sings_note(k, n) || window.map(|(a, b)| n.start < a || n.start >= b).unwrap_or(false) {
                continue;
            }
            let w = match n.kind {
                NoteKind::Freestyle => continue,
                NoteKind::Golden | NoteKind::RapGolden => 2.0,
                _ => 1.0,
            } * n.len as f64;
            total += w;
            if let Some(h) = self.note_hit_by(k, i) {
                got += w * h as f64;
            }
        }
        (total > 0.0).then(|| (10000.0 * got / total).round() as u32)
    }

    /// Colour for something player `k` sang: theirs when in tune; with one player, green / red.
    pub(super) fn sung_color(&self, k: usize, ok: bool) -> Color32 {
        let c = self.singers.get(k).map(|s| s.col()).unwrap_or(RAP);
        match (self.players() > 1, ok) {
            (_, true) => c,
            (false, false) => OFF_KEY,
            (true, false) => c.gamma_multiply(0.6),
        }
    }

    /// The «Cantar» button, the players button and, while singing, each player's level and score.
    pub(super) fn mic_bar(&mut self, ui: &mut egui::Ui) {
        let on = self.singing();
        let label = if on { t("🎤 Cantando") } else { t("🎤 Cantar") };
        let b = egui::Button::new(RichText::new(label).color(if on { Color32::WHITE } else { self.th.text })).fill(if on { RAP.linear_multiply(0.7) } else { self.th.panel });
        if ui.add(b).on_hover_text(t("Canta con el micrófono mientras suena la canción: verás tu tono sobre las notas y una puntuación")).clicked() {
            self.toggle_mic();
        }
        let n = self.players();
        let (txt, tip) = if n > 1 { (format!("👥 {n}"), t("Jugadores y micrófonos")) } else { ("⏷".to_string(), t("Elegir el micrófono")) };
        if ui.button(txt).on_hover_text(tip).clicked() {
            self.show_singers = !self.show_singers;
        }
        if on {
            for k in 0..n {
                let (lvl, col, on_k) = {
                    let s = &self.singers[k];
                    (((s.level + 60.0) / 50.0).clamp(0.0, 1.0), s.col(), s.mic.is_some())
                };
                if !on_k {
                    continue;
                }
                let (r, _) = ui.allocate_exact_size(Vec2::new(if n > 1 { 22.0 } else { 40.0 }, 10.0), egui::Sense::hover());
                ui.painter().rect_filled(r, 3.0, self.th.extreme);
                ui.painter().rect_filled(Rect::from_min_size(r.min, Vec2::new(r.width() * lvl, r.height())), 3.0, col);
                if let Some(s) = self.score_of(k) {
                    let txt = if n > 1 { s.to_string() } else { tf("{} puntos", &[s.to_string()]) };
                    ui.label(RichText::new(txt).strong().color(if n > 1 { col } else { GOLD })).on_hover_text(&self.singers[k].name);
                }
            }
        }
    }

    /// «Ajustes del micrófono»: for each player, the gain and the sensitivity (changed live),
    /// and a test with a level meter and the note it hears. Returns whether something changed.
    fn mic_tuning_ui(&mut self, ui: &mut egui::Ui, shown: usize) -> bool {
        let mut changed = false;
        let dim = self.th.dim;
        // what the microphone being tried has heard
        if let Some(mt) = &mut self.mic_test {
            for r in mt.mic.rx.try_iter() {
                mt.level = r.db;
                mt.midi = r.midi;
            }
            ui.ctx().request_repaint();
        }
        egui::CollapsingHeader::new(RichText::new(t("🎤 Ajustes del micrófono")).strong()).id_salt("mic_tuning").show(ui, |ui| {
            ui.label(RichText::new(t("Ganancia: sube si se te oye poco, baja si satura. Sensibilidad: más alta para voces suaves, más baja si se cuela el ruido o la música. Pulsa «Probar» y canta: la barra debe pasar la raya blanca cuando cantas y quedarse por debajo en silencio.")).small().color(dim));
            for k in 0..shown.min(self.singers.len()) {
                ui.add_space(4.0);
                let (name, col) = (self.singers[k].name.clone(), self.singers[k].col());
                ui.horizontal(|ui| {
                    ui.label(RichText::new(&name).strong().color(col));
                    let testing = self.mic_test.as_ref().map(|m| m.k == k).unwrap_or(false);
                    let label = if testing { t("⏹ Parar la prueba") } else { t("🎤 Probar") };
                    if ui.add_enabled(!self.singing(), egui::Button::new(label)).on_disabled_hover_text(t("Apaga «Cantar» para probar")).clicked() {
                        if testing {
                            self.mic_test = None;
                        } else {
                            let s = &self.singers[k];
                            self.mic_test = None;
                            match crate::mic::Mic::start(&s.device, s.mic_settings()) {
                                Ok(mic) => self.mic_test = Some(MicTest { k, mic, level: -90.0, midi: None }),
                                Err(e) => self.status = tf("Error: {}", &[e]),
                            }
                        }
                    }
                    if ui.small_button(t("Restablecer")).clicked() {
                        self.singers[k].gain_db = 0.0;
                        self.singers[k].gate_db = crate::mic::DEFAULT_GATE_DB;
                        changed = true;
                    }
                });
                let s = &mut self.singers[k];
                let mut sens = -s.gate_db;
                let a = ui.add(egui::Slider::new(&mut s.gain_db, GAIN_MIN..=GAIN_MAX).step_by(1.0).suffix(" dB").text(t("Ganancia")));
                let b = ui.add(egui::Slider::new(&mut sens, -GATE_MAX..=-GATE_MIN).step_by(1.0).show_value(false).text(t("Sensibilidad"))).on_hover_text(t("Más a la derecha: capta voces más suaves (y también más ruido)"));
                if a.changed() || b.changed() {
                    s.gate_db = -sens;
                    changed = true;
                }
                // the change is heard at once
                let set = (s.gain_db, s.gate_db);
                if let Some(m) = &s.mic {
                    m.settings.set(set.0, set.1);
                }
                if let Some(mt) = self.mic_test.as_ref().filter(|m| m.k == k) {
                    mt.mic.settings.set(set.0, set.1);
                    // level meter: −80 … 0 dB, with the sensitivity as a white line
                    let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width().min(420.0), 16.0), egui::Sense::hover());
                    let f = |db: f32| ((db + 80.0) / 80.0).clamp(0.0, 1.0);
                    let p = ui.painter();
                    p.rect_filled(r, 4.0, self.th.extreme);
                    let heard = mt.level >= set.1;
                    let fill = if mt.level > -3.0 { OFF_KEY } else if heard { col } else { dim };
                    p.rect_filled(Rect::from_min_size(r.min, Vec2::new(r.width() * f(mt.level), r.height())), 4.0, fill);
                    let gx = r.min.x + r.width() * f(set.1);
                    p.line_segment([egui::pos2(gx, r.min.y - 2.0), egui::pos2(gx, r.max.y + 2.0)], egui::Stroke::new(2.0_f32, Color32::WHITE));
                    let txt = match mt.midi {
                        Some(m) if heard => tf("Se oye: {} ({} dB)", &[crate::song::midi_name(m.round() as i32), format!("{:.0}", mt.level)]),
                        _ if mt.level > -3.0 => t("¡Satura! Baja la ganancia").to_string(),
                        _ if heard => tf("Se oye sonido, pero no una nota clara ({} dB)", &[format!("{:.0}", mt.level)]),
                        _ => tf("Silencio ({} dB)", &[format!("{:.0}", mt.level)]),
                    };
                    ui.label(RichText::new(txt).color(if heard { col } else { dim }));
                }
            }
        });
        changed
    }

    /// Window to set up the players: name, microphone, colour and duet part.
    pub(super) fn singers_window(&mut self, ctx: &egui::Context) {
        let mut open = self.show_singers;
        let mut changed = false;
        let mut restart = false;
        let dim = self.th.dim;
        // in the editor there is one microphone; players are for the game
        let solo = self.screen != Screen::Game;
        if self.singers.is_empty() {
            self.singers.push(next_singer(&self.singers, ""));
        }
        let shown = if solo { 1 } else { self.singers.len() };
        egui::Window::new(if solo { t("🎤 Micrófono") } else { t("🎤 Jugadores") })
            .id(egui::Id::new("singers_window"))
            .open(&mut open)
            .default_width(if solo { 560.0 } else { 760.0 }).min_width(if solo { 480.0 } else { 700.0 })
            .show(ctx, |ui| {
                if solo {
                    ui.label(RichText::new(t("Elige el micrófono con el que cantas para probar la canción. Para jugar con varios jugadores, usa el Modo Juego.")).small().color(dim));
                } else {
                    ui.label(RichText::new(t("Como en UltraStar: cada jugador canta con su micrófono, se ve en su color sobre las notas y tiene su propia puntuación. Con varios micrófonos USB, elige uno para cada jugador.")).small().color(dim));
                }
                ui.add_space(4.0);
                if self.mic_inputs.is_empty() {
                    self.mic_inputs = crate::mic::list_inputs();
                }
                let inputs = self.mic_inputs.clone();
                let input_name = |id: &str| -> String {
                    if id.is_empty() {
                        t("Predeterminada del sistema").to_string()
                    } else {
                        inputs.iter().find(|d| d.id == id).map(|d| d.name.clone()).unwrap_or_else(|| id.to_string())
                    }
                };
                let duet = self.song.duet;
                let (p1, p2) = (
                    if self.song.p1_name.trim().is_empty() { t("Cantante 1").to_string() } else { self.song.p1_name.clone() },
                    if self.song.p2_name.trim().is_empty() { t("Cantante 2").to_string() } else { self.song.p2_name.clone() },
                );
                let mut remove = None;
                let count = self.singers.len();
                egui::Grid::new("singers").num_columns(5).spacing([8.0, 6.0]).show(ui, |ui| {
                    for (k, s) in self.singers.iter_mut().enumerate().take(shown) {
                        if solo {
                            ui.label(t("Micrófono:"));
                        } else {
                            // colour: click to change
                            let (r, resp) = ui.allocate_exact_size(Vec2::splat(18.0), egui::Sense::click());
                            ui.painter().circle_filled(r.center(), 8.0, s.col());
                            if resp.on_hover_text(t("Cambiar el color")).clicked() {
                                s.color = (s.color + 1) % MAX_SINGERS;
                                changed = true;
                            }
                            changed |= ui.add_sized([200.0, 24.0], egui::TextEdit::singleline(&mut s.name).hint_text(t("Nombre"))).changed();
                        }
                        let before = s.device.clone();
                        egui::ComboBox::from_id_salt(("singer_dev", k)).width(260.0).selected_text(input_name(&s.device)).show_ui(ui, |ui| {
                            ui.selectable_value(&mut s.device, String::new(), t("Predeterminada del sistema"));
                            for d in &inputs {
                                ui.selectable_value(&mut s.device, d.id.clone(), &d.name).on_hover_text(&d.id);
                            }
                        });
                        if s.device != before {
                            changed = true;
                            restart |= s.mic.is_some();
                        }
                        if duet {
                            if solo {
                                ui.label(t("Canto la parte de:"));
                            }
                            egui::ComboBox::from_id_salt(("singer_part", k)).selected_text(if s.part == 0 { p1.as_str() } else { p2.as_str() }).show_ui(ui, |ui| {
                                changed |= ui.selectable_value(&mut s.part, 0, p1.as_str()).changed();
                                changed |= ui.selectable_value(&mut s.part, 1, p2.as_str()).changed();
                            });
                        } else {
                            ui.label("");
                        }
                        if !solo && count > 1 && ui.small_button("✖").on_hover_text(t("Quitar este jugador")).clicked() {
                            remove = Some(k);
                        }
                        ui.end_row();
                    }
                });
                if let Some(k) = remove {
                    self.singers.remove(k);
                    changed = true;
                }
                ui.horizontal_wrapped(|ui| {
                    if !solo && ui.add_enabled(self.singers.len() < MAX_SINGERS, egui::Button::new(t("+ Añadir jugador"))).clicked() {
                        // a free name and colour and, if there is one, a microphone nobody uses yet
                        let used: Vec<&str> = self.singers.iter().map(|s| s.device.as_str()).collect();
                        let dev = inputs.iter().find(|d| !used.contains(&d.id.as_str())).map(|d| d.id.clone()).unwrap_or_default();
                        let s = next_singer(&self.singers, &dev);
                        self.singers.push(s);
                        changed = true;
                        restart |= self.singing();
                    }
                    if ui.button(t("↻ Buscar entradas otra vez")).on_hover_text(t("Por si acabas de conectar un micrófono")).clicked() {
                        self.mic_inputs = crate::mic::list_inputs();
                    }
                    if self.has_sung() && ui.button(t("Borrar lo cantado")).on_hover_text(t("Empieza las puntuaciones de cero")).clicked() {
                        for s in &mut self.singers {
                            s.sing.clear();
                        }
                    }
                });
                if inputs.is_empty() {
                    ui.label(RichText::new(t("No se pudo ver la lista: se usa la entrada predeterminada (cámbiala en los ajustes de sonido del sistema).")).small().color(dim));
                }
                let mut devs: Vec<&str> = self.singers.iter().map(|s| s.device.as_str()).collect();
                devs.sort();
                if !solo && devs.windows(2).any(|w| w[0] == w[1]) && self.singers.len() > 1 {
                    ui.label(RichText::new(t("Hay jugadores con el mismo micrófono: se oirán igual y sacarán la misma puntuación.")).small().color(GOLD));
                }
                if duet && !solo {
                    ui.label(RichText::new(t("Dueto: cada jugador solo puntúa las notas de su cantante.")).small().color(dim));
                }
                changed |= self.mic_tuning_ui(ui, shown);
                // scores so far
                if self.has_sung() && !solo {
                    ui.separator();
                    let mut rank: Vec<(usize, u32)> = (0..self.singers.len()).filter_map(|k| self.score_of(k).map(|s| (k, s))).collect();
                    rank.sort_by_key(|r| std::cmp::Reverse(r.1));
                    for (pos, (k, sc)) in rank.iter().enumerate() {
                        let s = &self.singers[*k];
                        ui.label(RichText::new(format!("{}. {} — {}", pos + 1, s.name, sc)).color(s.col()).strong());
                    }
                }
            });
        self.show_singers = open;
        if !open {
            self.mic_test = None;
        }
        if changed {
            self.save_config();
        }
        if restart {
            // start again so every player listens to the right microphone
            self.toggle_mic();
            self.toggle_mic();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn players_are_saved_and_read_back() {
        let mut v = vec![Singer::new(0, ""), Singer::new(1, "alsa_input.usb-mic")];
        v[0].name = "Ana".into();
        v[1].part = 1;
        v[1].color = 4;
        let back = singers_from_config(Some(&singers_to_config(&v)), "");
        assert_eq!(back.len(), 2);
        assert_eq!(back[0].name, "Ana");
        assert_eq!(back[1].device, "alsa_input.usb-mic");
        assert_eq!((back[1].part, back[1].color), (1, 4));
        // nothing saved yet: one player with the old microphone setting
        let one = singers_from_config(None, "mic-viejo");
        assert_eq!(one.len(), 1);
        assert_eq!(one[0].device, "mic-viejo");
    }

    #[test]
    fn new_players_never_repeat_a_name_or_colour() {
        // two players, the first one removed: only «Jugador 2» is left
        let mut v = vec![Singer::new(1, "")];
        v[0].color = 1;
        v.push(next_singer(&v, ""));
        v.push(next_singer(&v, ""));
        let names: Vec<&str> = v.iter().map(|s| s.name.as_str()).collect();
        assert_eq!(names, [tf("Jugador {}", &["2".into()]), tf("Jugador {}", &["1".into()]), tf("Jugador {}", &["3".into()])]);
        let mut cols: Vec<usize> = v.iter().map(|s| s.color).collect();
        cols.dedup();
        assert_eq!(cols.len(), 3);
    }

    #[test]
    fn closer_to_the_note_scores_more() {
        let tol = game::Difficulty::Normal.rules().0;
        assert_eq!(game::reading_credit(0.0, tol), 1.0);
        assert!(game::reading_credit(0.3, tol) > game::reading_credit(0.8, tol));
        assert_eq!(game::reading_credit(1.5, tol), 0.0);
        // easy forgives a note that hard doesn't count at all
        assert!(game::reading_credit(1.5, game::Difficulty::Easy.rules().0) > 0.0);
        assert_eq!(game::reading_credit(0.7, game::Difficulty::Hard.rules().0), 0.0);
    }
}
