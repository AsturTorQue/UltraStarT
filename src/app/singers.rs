//! Singing along with one or more microphones, like UltraStar: every player has a name, an
//! audio input, a colour and (in duets) the part they sing, and gets their own score.

use crate::i18n::{t, tf};

use super::*;
use egui::{Rect, RichText};

pub(super) const MAX_SINGERS: usize = 6;
/// How many players who left are remembered.
pub(super) const MAX_SPARE: usize = 24;

/// Colours players can pick (the first one is the usual green). New ones go at the end, so
/// saved players keep theirs.
pub(super) const SINGER_COLORS: [Color32; 12] = [
    Color32::from_rgb(70, 230, 110),
    Color32::from_rgb(255, 170, 60),
    Color32::from_rgb(90, 170, 255),
    Color32::from_rgb(240, 100, 200),
    Color32::from_rgb(250, 230, 90),
    Color32::from_rgb(170, 120, 255),
    Color32::from_rgb(240, 55, 55),
    Color32::from_rgb(60, 220, 215),
    Color32::from_rgb(235, 235, 235),
    Color32::from_rgb(175, 240, 60),
    Color32::from_rgb(190, 125, 75),
    Color32::from_rgb(60, 90, 235),
];
const OFF_KEY: Color32 = Color32::from_rgb(255, 80, 80);

/// Microphone gain and gate (sensitivity) ranges, in dB.
const GAIN_MIN: f32 = -12.0;
const GAIN_MAX: f32 = 24.0;
const GATE_MIN: f32 = -75.0;
const GATE_MAX: f32 = -30.0;

/// The sections of the players and their microphones.
#[derive(Clone, Copy, PartialEq, Default)]
pub(crate) enum PlayersTab {
    #[default]
    People,
    Notes,
}

impl PlayersTab {
    pub(super) const ALL: [PlayersTab; 2] = [PlayersTab::People, PlayersTab::Notes];

    pub(super) fn title(self) -> &'static str {
        match self {
            PlayersTab::People => t("👥 Jugadores"),
            PlayersTab::Notes => t("🔥 Duelo y notas"),
        }
    }
}

/// Something to do with the players, clicked in their list.
#[derive(Clone, Copy)]
enum PlayersChange {
    Remove(usize),
    New,
    /// one of those who left (their place in `spare_singers`)
    Back(usize),
    Forget(usize),
}

/// A microphone being tried out in the players window: which player, the microphone, its level
/// (dB) and the note it hears.
pub(super) struct MicTest {
    pub k: usize,
    pub mic: crate::mic::Mic,
    pub level: f32,
    pub midi: Option<f32>,
    /// what it hears is only another player's voice leaking in (doesn't count)
    pub bleed: bool,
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
    /// which side of a stereo input is theirs (mic::CH_BOTH / CH_LEFT / CH_RIGHT): two players
    /// can share a two-microphone adapter
    pub channel: u8,
    /// the settings of their microphone are unfolded
    pub open: bool,
}

impl Singer {
    pub fn new(k: usize, device: &str) -> Self {
        Singer {
            name: tf("Jugador {}", &[(k + 1).to_string()]),
            device: device.to_string(),
            part: (k % 2) as u8,
            color: k % SINGER_COLORS.len(),
            mic: None,
            sing: vec![],
            level: -90.0,
            gain_db: 0.0,
            gate_db: crate::mic::DEFAULT_GATE_DB,
            channel: crate::mic::CH_BOTH,
            open: false,
        }
    }

    pub fn mic_settings(&self) -> std::sync::Arc<crate::mic::MicSettings> {
        std::sync::Arc::new(crate::mic::MicSettings::new(self.gain_db, self.gate_db).with_channel(self.channel))
    }

    pub fn col(&self) -> Color32 {
        SINGER_COLORS[self.color % SINGER_COLORS.len()]
    }
}

/// Players as saved in the settings: one per entry, fields name, input, part, colour.
pub(super) fn singers_from_config(saved: Option<&str>, first_device: &str) -> Vec<Singer> {
    let mut out = read_singers(saved, MAX_SINGERS);
    if out.is_empty() {
        out.push(Singer::new(0, first_device));
    }
    out
}

/// The players written in `saved` (none if there is nothing), up to `max`.
pub(super) fn read_singers(saved: Option<&str>, max: usize) -> Vec<Singer> {
    saved
        .unwrap_or("")
        .split('\u{1e}')
        .filter(|e| !e.is_empty())
        .take(max)
        .enumerate()
        .map(|(k, e)| {
            let f: Vec<&str> = e.split('\u{1f}').collect();
            let mut s = Singer::new(k, f.get(1).copied().unwrap_or(""));
            if let Some(n) = f.first().filter(|n| !n.trim().is_empty()) {
                s.name = n.to_string();
            }
            s.part = f.get(2).and_then(|v| v.parse().ok()).unwrap_or(s.part).min(1);
            s.color = f.get(3).and_then(|v| v.parse().ok()).unwrap_or(s.color) % SINGER_COLORS.len();
            s.gain_db = f.get(4).and_then(|v| v.parse().ok()).unwrap_or(0.0f32).clamp(GAIN_MIN, GAIN_MAX);
            s.gate_db = f.get(5).and_then(|v| v.parse().ok()).unwrap_or(crate::mic::DEFAULT_GATE_DB).clamp(GATE_MIN, GATE_MAX);
            s.channel = f.get(6).and_then(|v| v.parse().ok()).unwrap_or(crate::mic::CH_BOTH).min(crate::mic::CH_RIGHT);
            s
        })
        .collect()
}

pub(super) fn singers_to_config(v: &[Singer]) -> String {
    v.iter()
        .map(|s| format!("{}\u{1f}{}\u{1f}{}\u{1f}{}\u{1f}{:.0}\u{1f}{:.0}\u{1f}{}", s.name.replace(['\u{1e}', '\u{1f}'], " "), s.device, s.part, s.color, s.gain_db, s.gate_db, s.channel))
        .collect::<Vec<_>>()
        .join("\u{1e}")
}

/// How player `k`'s microphone is heard: the gain and the sensitivity (changed live) and, while it
/// is being tried, what it hears. Returns whether something changed.
fn tuning_ui(ui: &mut egui::Ui, k: usize, s: &mut Singer, tests: &[MicTest], th: &crate::theme::Theme) -> bool {
    let (mut changed, dim) = (false, th.dim);
    let test = tests.iter().find(|m| m.k == k);
    if let Some(mt) = test {
        let heard = mt.level >= s.gate_db && !mt.bleed;
        let db = format!("{:.0}", mt.level);
        let txt = match mt.midi {
            _ if mt.bleed => tf("Eco de otro micrófono, no cuenta ({} dB)", &[db]),
            Some(m) if heard => tf("Se oye: {} ({} dB)", &[crate::song::midi_name(m.round() as i32), db]),
            _ if mt.level > -3.0 => t("¡Satura! Baja la ganancia").to_string(),
            _ if heard => tf("Se oye sonido, pero no una nota clara ({} dB)", &[db]),
            _ => tf("Silencio ({} dB)", &[db]),
        };
        ui.label(RichText::new(txt).color(if heard { s.col() } else { dim }));
    }
    ui.scope(|ui| {
        ui.spacing_mut().slider_width = (ui.available_width() - 220.0).clamp(100.0, 420.0);
        let mut sens = -s.gate_db;
        let a = ui.add(egui::Slider::new(&mut s.gain_db, GAIN_MIN..=GAIN_MAX).step_by(1.0).fixed_decimals(0).suffix(" dB").text(t("Ganancia")));
        let b = ui.add(egui::Slider::new(&mut sens, -GATE_MAX..=-GATE_MIN).step_by(1.0).show_value(false).text(t("Sensibilidad"))).on_hover_text(t("Más a la derecha: capta voces más suaves (y también más ruido)"));
        if a.changed() || b.changed() {
            s.gate_db = -sens;
            changed = true;
        }
        if (s.gain_db != 0.0 || s.gate_db != crate::mic::DEFAULT_GATE_DB) && ui.small_button(t("Restablecer")).clicked() {
            s.gain_db = 0.0;
            s.gate_db = crate::mic::DEFAULT_GATE_DB;
            changed = true;
        }
    });
    // the change is heard at once
    for m in s.mic.iter().chain(test.map(|mt| &mt.mic)) {
        m.settings.set(s.gain_db, s.gate_db);
    }
    kit::note(ui, t("Ganancia: sube si se te oye poco, baja si satura. Sensibilidad: más alta para voces suaves, más baja si se cuela el ruido o la música. Pulsa «Probar» y canta: la barra debe pasar la raya blanca cuando cantas y quedarse por debajo en silencio."), dim);
    changed
}

/// How a channel choice is shown.
fn channel_name(c: u8) -> &'static str {
    match c {
        crate::mic::CH_LEFT => t("Canal izquierdo"),
        crate::mic::CH_RIGHT => t("Canal derecho"),
        _ => t("Ambos canales"),
    }
}

/// Players who would hear the same thing: the same input and an overlapping channel. Some(Some(a, b))
/// when it is exactly two players who could split a two-microphone adapter between them.
fn shared_input(v: &[Singer]) -> Option<Option<(usize, usize)>> {
    use crate::mic::CH_BOTH;
    let mut clash: Option<Option<(usize, usize)>> = None;
    for a in 0..v.len() {
        for b in a + 1..v.len() {
            let same_side = v[a].channel == CH_BOTH || v[b].channel == CH_BOTH || v[a].channel == v[b].channel;
            if v[a].device == v[b].device && same_side {
                let on_it = v.iter().filter(|s| s.device == v[a].device).count();
                let split = (on_it == 2).then_some((a, b));
                clash = Some(match clash {
                    None => split,
                    Some(_) => None,
                });
            }
        }
    }
    clash
}

/// Share of a note that goes by rhythm: `heard` readings with voice out of `expected`.
fn rhythm_share(heard: usize, expected: f64) -> f32 {
    (heard as f64 / (expected * game::RHYTHM_NEED as f64)).min(1.0) as f32
}

/// How much quieter (dB) than another microphone hearing the same note a reading must be to be
/// taken as that singer's voice leaking in (microphones close together, or a two-microphone adapter).
const BLEED_DB: f32 = 15.0;

/// Is this reading only another player's voice heard faintly by this microphone? Then it
/// doesn't count for this player. Different notes, or similar loudness (a duet), always count.
pub(super) fn is_bleed(db: f32, midi: Option<f32>, others: &[(f32, Option<f32>)]) -> bool {
    let Some(m) = midi else { return false };
    others.iter().any(|&(odb, om)| {
        odb - db >= BLEED_DB
            && om.is_some_and(|o| {
                let d = (m - o).rem_euclid(12.0);
                d.min(12.0 - d) <= 0.75
            })
    })
}

/// A new player with the first «Jugador N» name and the first colour nobody is using.
pub(super) fn next_singer(v: &[Singer], device: &str) -> Singer {
    let n = (0..MAX_SINGERS * 2).find(|n| !v.iter().any(|s| s.name.trim() == tf("Jugador {}", &[(n + 1).to_string()]))).unwrap_or(v.len());
    let mut s = Singer::new(n, device);
    s.part = (v.len() % 2) as u8;
    if let Some(c) = (0..SINGER_COLORS.len()).find(|c| !v.iter().any(|x| x.color == *c)) {
        s.color = c;
    }
    s
}

fn same_name(a: &str, b: &str) -> bool {
    a.trim().to_lowercase() == b.trim().to_lowercase()
}

/// Still called «Jugador N»: nobody wrote their name.
fn unnamed(s: &Singer) -> bool {
    s.name.trim().is_empty() || (0..MAX_SINGERS * 2).any(|n| same_name(&s.name, &tf("Jugador {}", &[(n + 1).to_string()])))
}

/// Keep a player who leaves, as they were (the last one to leave goes at the end).
fn remember(spare: &mut Vec<Singer>, mut s: Singer) {
    s.mic = None;
    s.sing.clear();
    s.open = false;
    spare.retain(|x| !same_name(&x.name, &s.name));
    spare.push(s);
    if spare.len() > MAX_SPARE {
        // those without a name of their own are the first to be forgotten
        let k = spare.iter().position(unnamed).unwrap_or(0);
        spare.remove(k);
    }
}

/// The last player who left and can come back: nobody playing has their name.
fn last_spare(spare: &[Singer], now: &[Singer]) -> Option<usize> {
    spare.iter().rposition(|b| !now.iter().any(|s| same_name(&s.name, &b.name)))
}

/// Somebody comes back: if another player has taken their colour or their microphone meanwhile,
/// they get a free one (`free`, when there is any).
fn settle(mut s: Singer, now: &[Singer], free: &str) -> Singer {
    if now.iter().any(|x| x.color == s.color) {
        if let Some(c) = (0..SINGER_COLORS.len()).find(|c| !now.iter().any(|x| x.color == *c)) {
            s.color = c;
        }
    }
    let both = crate::mic::CH_BOTH;
    let taken = now.iter().any(|x| x.device == s.device && (x.channel == both || s.channel == both || x.channel == s.channel));
    if taken && !free.is_empty() {
        s.device = free.to_string();
        s.channel = both;
    }
    s
}

/// A microphone nobody is using yet, for a new player ("" = the system's default one).
/// `system`: which input is the default one, so it isn't given to two players.
fn free_input(v: &[Singer], inputs: &[crate::mic::InputDevice], system: Option<&str>) -> String {
    let takes = |s: &Singer, id: &str| s.device == id || (s.device.is_empty() && system == Some(id));
    inputs.iter().find(|d| !v.iter().any(|s| takes(s, &d.id))).map(|d| d.id.clone()).unwrap_or_default()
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
        // «Pasa el micro»: one microphone, the first player's, goes from hand to hand
        let n = if self.pass_on() { 1 } else { self.players() };
        self.mic_test.clear();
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
        // the microphones being tried are turned off when they stop being on screen
        if !self.mic_test.is_empty() && !self.mics_on_screen() {
            self.mic_test.clear();
        }
        let now = std::time::Instant::now();
        let pos = self.player.position();
        let lat = self.mic_latency_ms as f64 / 1000.0;
        // a slowed song (Modo ensayo) moves less than the clock
        let rate = self.player.speed.max(0.05);
        // «Pasa el micro»: what the microphone hears goes to whoever's turn it is
        let turns = if self.pass_on() { self.game.modes.turns.clone() } else { vec![] };
        let mut handed: Vec<(usize, f64, f32)> = vec![];
        let song = &self.song;
        let listening = self.player.playing && self.audition.is_none();
        let got: Vec<Vec<crate::mic::Reading>> = self.singers.iter().map(|s| s.mic.as_ref().map(|m| m.rx.try_iter().collect()).unwrap_or_default()).collect();
        // what each microphone hears right now, to spot one singer's voice leaking into another's
        let latest: Vec<Option<(f32, Option<f32>)>> = got.iter().map(|g| g.last().map(|r| (r.db, r.midi))).collect();
        for (k, (s, got)) in self.singers.iter_mut().zip(got).enumerate() {
            let others: Vec<(f32, Option<f32>)> = latest.iter().enumerate().filter(|(j, _)| *j != k).filter_map(|(_, l)| *l).collect();
            for r in got {
                s.level = r.db;
                if !listening || is_bleed(r.db, r.midi, &others) {
                    continue;
                }
                let t = pos - (now.duration_since(r.at).as_secs_f64() + lat) * rate;
                if !turns.is_empty() {
                    if let (Some(midi), 0) = (r.midi, k) {
                        let b = song.sec_to_beat(t);
                        let i = turns.partition_point(|x| (x.0 as f64) <= b);
                        handed.push((i.checked_sub(1).map(|i| turns[i].2).unwrap_or(0), t, midi));
                    }
                    continue;
                }
                if let Some(&(last, _)) = s.sing.last() {
                    if t < last - 0.3 {
                        // sang over again from an earlier point: forget what came after
                        s.sing.retain(|&(x, _)| x < t);
                    }
                }
                if let Some(midi) = r.midi {
                    s.sing.push((t, midi));
                    crate::octave::undo_jump(&mut s.sing);
                }
            }
        }
        for (k, t, midi) in handed {
            let Some(s) = self.singers.get_mut(k) else { continue };
            if let Some(&(last, _)) = s.sing.last() {
                if t < last - 0.3 {
                    s.sing.retain(|&(x, _)| x < t);
                }
            }
            s.sing.push((t, midi));
            crate::octave::undo_jump(&mut s.sing);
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

    /// The «Estricto» difficulty: the octave counts too.
    pub(super) fn strict(&self) -> bool {
        self.in_game() && self.game.difficulty == game::Difficulty::Strict
    }

    /// Where note `n` really is (MIDI): in the game, in the octave of the song's voice.
    pub(super) fn note_midi(&self, n: &song::Note) -> i32 {
        n.pitch + 60 + if self.in_game() { 12 * self.game.octave } else { 0 }
    }

    /// Distance in semitones from note `n` to a sung pitch: whatever the octave, except in «Estricto».
    pub(super) fn off_by(&self, sung: f32, n: &song::Note) -> f32 {
        if self.strict() {
            sung - self.note_midi(n) as f32
        } else {
            Self::sung_diff(sung, self.note_midi(n))
        }
    }

    /// In «Estricto»: octaves too high (positive) or too low player `k` is singing at `pos` seconds,
    /// when the note itself is right (within 1.5 semitones).
    pub(super) fn octave_off(&self, k: usize, pos: f64) -> Option<i32> {
        if !self.strict() {
            return None;
        }
        let sing = &self.singers.get(k)?.sing;
        let heard = &sing[sing.partition_point(|x| x.0 < pos - 0.4)..sing.partition_point(|x| x.0 <= pos)];
        let (mut up, mut down) = (0, 0);
        for &(t, m) in heard {
            let b = self.song.sec_to_beat(t);
            let Some(n) = self.song.notes.iter().find(|n| (n.start as f64) <= b && b < n.end() as f64 && self.sings_note(k, n)) else { continue };
            if self.by_rhythm(n) || n.kind == NoteKind::Freestyle || Self::sung_diff(m, self.note_midi(n)).abs() > 1.5 {
                continue;
            }
            match (self.off_by(m, n) / 12.0).round() as i32 {
                0 => {}
                o if o > 0 => up += 1,
                _ => down += 1,
            }
        }
        // most of what was heard, not a moment
        let need = (heard.len() / 2).max(8);
        if up >= need {
            Some(1)
        } else if down >= need {
            Some(-1)
        } else {
            None
        }
    }

    /// Show a sung pitch in the octave closest to the note.
    pub(super) fn sung_display(sung: f32, note_midi: i32) -> f32 {
        note_midi as f32 + Self::sung_diff(sung, note_midi)
    }

    /// Does this note go by rhythm, whatever the pitch? Rap notes always; in the game's
    /// «Sandbox» difficulty, all of them.
    pub(super) fn by_rhythm(&self, n: &song::Note) -> bool {
        matches!(n.kind, NoteKind::Rap | NoteKind::RapGolden) || (self.in_game() && self.game.difficulty == game::Difficulty::Sandbox)
    }

    /// Is this sung pitch right for note `n`?
    pub(super) fn sung_ok(&self, sung: f32, n: &song::Note) -> bool {
        self.by_rhythm(n) || self.off_by(sung, n).abs() <= self.sing_tol()
    }

    /// Where to draw (MIDI, as the notes are written) a sung pitch over note `n`: on the note
    /// itself when it goes by rhythm.
    pub(super) fn sung_at(&self, sung: f32, n: &song::Note) -> f32 {
        if self.by_rhythm(n) {
            (n.pitch + 60) as f32
        } else {
            (n.pitch + 60) as f32 + self.off_by(sung, n)
        }
    }

    /// Does player `k` sing note `n`? (in a duet, only the notes of their part)
    pub(super) fn sings_note(&self, k: usize, n: &song::Note) -> bool {
        // «Pasa el micro»: only the phrases of their turn
        if self.pass_on() {
            return n.player == self.active_player && self.turn_at_beat(n.start) == Some(k);
        }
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
        if self.by_rhythm(n) {
            return Some(rhythm_share(b - a, expected));
        }
        if self.in_game() {
            // game mode: closer to the note gives more, and some of the note may be missed
            let (tol, need) = self.game.difficulty.rules();
            let got: f32 = sing[a..b].iter().map(|x| game::reading_credit(self.off_by(x.1, n), tol)).sum();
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
            if !self.sings_note(k, n) || !game::in_window(window, n.start) {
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
        // «Letra a ciegas»: extra points for the phrases sung from memory
        (total > 0.0).then(|| (10000.0 * got / total).round() as u32 + self.blind_bonus(k))
    }

    /// Colour for something player `k` sang: theirs when in tune; with one player, green / red.
    pub(super) fn sung_color(&self, k: usize, ok: bool) -> Color32 {
        let c = self.singers.get(k).map(Singer::col).unwrap_or(RAP);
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
        let b = egui::Button::new(RichText::new(label).color(if on { Color32::WHITE } else { self.th.text })).fill(if on { RAP.linear_multiply(0.7) } else { self.th.panel }).min_size(kit::fit(ui, [t("🎤 Cantando"), t("🎤 Cantar")]));
        if ui.add(b).on_hover_text(t("Canta con el micrófono mientras suena la canción: verás tu tono sobre las notas y una puntuación")).clicked() {
            self.toggle_mic();
        }
        let n = self.players();
        let (txt, tip) = if n > 1 { (format!("👥 {n}"), t("Jugadores y micrófonos")) } else { ("⏷".to_string(), t("Elegir el micrófono")) };
        if ui.button(txt).on_hover_text(tip).clicked() {
            self.singers_all = false;
            self.show_singers = true;
            win::raise("singers_window");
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
                    ui.label(RichText::new(txt).strong().color(if n > 1 { col } else { crate::theme::warn() })).on_hover_text(&self.singers[k].name);
                }
            }
        }
    }

    fn testing(&self, k: usize) -> bool {
        self.mic_test.iter().any(|m| m.k == k)
    }

    /// Start trying player `k`'s microphone (alongside any others being tried).
    fn start_test(&mut self, k: usize) {
        self.mic_test.retain(|m| m.k != k);
        let Some(s) = self.singers.get(k) else { return };
        match crate::mic::Mic::start(&s.device, s.mic_settings()) {
            Ok(mic) => self.mic_test.push(MicTest { k, mic, level: -90.0, midi: None, bleed: false }),
            Err(e) => self.status = tf("Error: {}", &[format!("{}: {e}", s.name)]),
        }
    }

    /// Try every player's microphone at once, or stop all the tests.
    pub(super) fn toggle_all_tests(&mut self, shown: usize) {
        if !self.mic_test.is_empty() {
            self.mic_test.clear();
            return;
        }
        for k in 0..shown.min(self.singers.len()) {
            self.start_test(k);
        }
    }

    /// Collect what the microphones being tried have heard.
    fn drain_tests(&mut self, ctx: &egui::Context) {
        for mt in &mut self.mic_test {
            for r in mt.mic.rx.try_iter() {
                mt.level = r.db;
                mt.midi = r.midi;
            }
        }
        // another microphone's voice heard faintly: shown, but marked as not counting
        let now: Vec<(f32, Option<f32>)> = self.mic_test.iter().map(|m| (m.level, m.midi)).collect();
        for (k, mt) in self.mic_test.iter_mut().enumerate() {
            let others: Vec<_> = now.iter().enumerate().filter(|(j, _)| *j != k).map(|(_, x)| *x).collect();
            mt.bleed = is_bleed(mt.level, mt.midi, &others);
        }
        if !self.mic_test.is_empty() {
            ctx.request_repaint();
        }
    }

    /// Player `k`'s live level, sensitivity and note: from the test, or from «Cantar» if it is on.
    /// The last value says whether it is only another player's voice leaking in.
    fn live_level(&self, k: usize) -> Option<(f32, f32, Option<f32>, bool)> {
        let s = self.singers.get(k)?;
        if let Some(mt) = self.mic_test.iter().find(|m| m.k == k) {
            return Some((mt.level, s.gate_db, mt.midi, mt.bleed));
        }
        s.mic.as_ref().map(|_| (s.level, s.gate_db, None, false))
    }

    /// Tools ▸ «Configurar micrófonos»: every player with their microphone, from any screen.
    pub(super) fn open_mics(&mut self) {
        if self.screen == Screen::Game {
            // the game has its own page for them
            if self.game.phase != game::Phase::Loading {
                self.game.phase = game::Phase::Setup;
                self.game.tab = game::GameTab::People;
            }
            return;
        }
        self.singers_all = true;
        self.show_singers = true;
        win::raise("singers_window");
    }

    /// The microphone to sing in the editor or, from the tools menu, those of every player.
    pub(super) fn singers_window(&mut self, ctx: &egui::Context) {
        let mut open = self.show_singers;
        let (title, hint) = if self.singers_all {
            (t("👥 Jugadores y micrófonos"), t("Elige el micrófono, el nombre y el color de cada jugador y pruébalos. Es lo mismo que en el Modo Juego y se guarda solo."))
        } else {
            (t("🎤 Micrófono"), t("Elige el micrófono con el que cantas para probar la canción. Para jugar con varios jugadores, usa el Modo Juego."))
        };
        Win::new(title).id(egui::Id::new("singers_window")).open(&mut open).default_size([760.0, 560.0]).show(ctx, |ui| {
            win::roomy_ui(ui);
            egui::ScrollArea::vertical().id_salt("singers_page").auto_shrink([false, false]).show(ui, |ui| {
                ui.set_max_width(ui.available_width() - 12.0);
                let th = self.th;
                kit::head(ui, &th, title, hint);
                if self.singers_all {
                    self.player_count_ui(ui);
                }
                self.singers_ui(ui);
            });
        });
        self.show_singers = open;
    }

    /// How many players there are.
    pub(super) fn player_count_ui(&mut self, ui: &mut egui::Ui) {
        kit::row(ui, |ui| {
            ui.label(t("Número de jugadores"));
            for n in 1..=MAX_SINGERS {
                if ui.selectable_label(self.singers.len() == n, format!(" {n} ")).clicked() {
                    self.set_players(n);
                }
            }
        });
    }

    /// The microphones are being shown somewhere (else, those being tried are turned off).
    fn mics_on_screen(&self) -> bool {
        if self.screen != Screen::Game {
            return self.show_singers;
        }
        self.game.phase == game::Phase::Setup
            && if self.game.kiosk { self.game.kv.menu == Some(kiosk::KMenu::Players) } else { self.game.tab == game::GameTab::People }
    }

    /// The inputs of this computer (looked up the first time they are needed).
    fn inputs(&mut self) -> Vec<crate::mic::InputDevice> {
        if !self.mic_inputs_read {
            self.mic_inputs_read = true;
            self.mic_inputs = crate::mic::list_inputs();
        }
        self.mic_inputs.clone()
    }

    /// Change how many players there are. A new one comes with a microphone nobody is using (if
    /// there is any); one who had been taken off comes back as they were.
    pub(super) fn set_players(&mut self, n: usize) {
        let n = n.clamp(1, MAX_SINGERS);
        if n == self.singers.len() {
            return;
        }
        if self.singing() {
            self.toggle_mic();
        }
        self.mic_test.clear();
        while self.singers.len() > n {
            if let Some(s) = self.singers.pop() {
                remember(&mut self.spare_singers, s);
            }
        }
        while self.singers.len() < n {
            let back = last_spare(&self.spare_singers, &self.singers).map(|i| self.spare_singers.remove(i));
            self.sit_down(back);
        }
        self.save_config();
    }

    /// One more player: `back`, somebody who had left, or a new one.
    fn sit_down(&mut self, back: Option<Singer>) {
        let inputs = self.inputs();
        let free = free_input(&self.singers, &inputs, crate::mic::default_input().as_deref());
        let s = match back {
            Some(s) => settle(s, &self.singers, &free),
            None => next_singer(&self.singers, &free),
        };
        self.singers.push(s);
    }

    /// What was clicked in the list of players, done once it is drawn.
    fn change_players(&mut self, what: PlayersChange) {
        if self.singing() {
            self.toggle_mic();
        }
        // (the tests go by the player's place, which changes)
        self.mic_test.clear();
        match what {
            PlayersChange::Remove(k) => {
                if self.singers.len() > 1 && k < self.singers.len() {
                    let s = self.singers.remove(k);
                    remember(&mut self.spare_singers, s);
                }
            }
            PlayersChange::New if self.singers.len() < MAX_SINGERS => self.sit_down(None),
            PlayersChange::Back(i) if self.singers.len() < MAX_SINGERS && i < self.spare_singers.len() => {
                let s = self.spare_singers.remove(i);
                self.sit_down(Some(s));
            }
            PlayersChange::Forget(i) if i < self.spare_singers.len() => {
                self.spare_singers.remove(i);
            }
            _ => {}
        }
        self.save_config();
    }

    /// Under the players: one more, and those who played before and left, to bring them back.
    fn more_players_ui(&self, ui: &mut egui::Ui) -> Option<PlayersChange> {
        let mut what = None;
        let room = self.singers.len() < MAX_SINGERS;
        if room && ui.button(t("+ Añadir jugador")).clicked() {
            what = Some(PlayersChange::New);
        }
        // the last one to leave, first
        let known: Vec<usize> = (0..self.spare_singers.len())
            .rev()
            .filter(|&i| !unnamed(&self.spare_singers[i]) && !self.singers.iter().any(|s| same_name(&s.name, &self.spare_singers[i].name)))
            .collect();
        if known.is_empty() {
            return what;
        }
        kit::row(ui, |ui| {
            ui.label(RichText::new(t("Jugaron antes:")).color(self.th.dim));
            for i in known {
                let s = &self.spare_singers[i];
                let name: String = if s.name.chars().count() > 22 { s.name.chars().take(21).chain(['…']).collect() } else { s.name.clone() };
                let b = egui::Button::new(RichText::new(format!("↩ {name}")).strong()).stroke(egui::Stroke::new(1.5_f32, s.col())).corner_radius(14.0);
                if ui.add_enabled(room, b).on_hover_text(t("Vuelve a jugar, con su color y su micrófono")).on_disabled_hover_text(t("Ya sois 6: quita a alguien primero")).clicked() {
                    what = Some(PlayersChange::Back(i));
                }
                if ui.add(egui::Button::new("✖").small().frame(false)).on_hover_text(t("Olvidar a este jugador")).clicked() {
                    what = Some(PlayersChange::Forget(i));
                }
                ui.add_space(4.0);
            }
        });
        what
    }

    /// Each player with their microphone: in the game and from the tools menu, right under how
    /// many there are; in the editor, the only one.
    pub(super) fn singers_ui(&mut self, ui: &mut egui::Ui) {
        let mut changed = false;
        let mut restart = false;
        let (th, dim) = (self.th, self.th.dim);
        let solo = self.screen != Screen::Game && !self.singers_all;
        if self.singers.is_empty() {
            self.singers.push(next_singer(&self.singers, ""));
        }
        let shown = if solo { 1 } else { self.singers.len() };
        self.drain_tests(&ui.ctx().clone());
        let levels: Vec<_> = (0..self.singers.len()).map(|k| self.live_level(k)).collect();
        let extreme = self.th.extreme;
        let mut retest = vec![];
        let used_colors: Vec<usize> = self.singers.iter().take(shown).map(|s| s.color % SINGER_COLORS.len()).collect();
        {
                let inputs = self.inputs();
                let input_name = |id: &str| -> String {
                    if id.is_empty() {
                        t("Predeterminada del sistema").to_string()
                    } else {
                        inputs.iter().find(|d| d.id == id).map(|d| d.name.clone()).unwrap_or_else(|| id.to_string())
                    }
                };
                let duet = if solo { self.song.duet } else { self.song.duet || self.game.playlist.iter().chain(&self.game.chosen).any(|e| e.duet) };
                let (p1, p2) = (
                    if self.song.p1_name.trim().is_empty() { t("Cantante 1").to_string() } else { self.song.p1_name.clone() },
                    if self.song.p2_name.trim().is_empty() { t("Cantante 2").to_string() } else { self.song.p2_name.clone() },
                );
                let mut what = None;
                let (mut recolored, mut renamed) = (false, false);
                let count = self.singers.len();
                let tests = &self.mic_test;
                let singing = self.singers.iter().any(|s| s.mic.is_some());
                let (mut tuned, mut try_one) = (false, None);
                // the input, its side and, in duets, which part they sing, filling `w` between them
                let mut mic_ui = |ui: &mut egui::Ui, k: usize, s: &mut Singer, w: f32| {
                    let gap = ui.spacing().item_spacing.x;
                    let ch_w = (w * 0.3).clamp(110.0, 190.0);
                    let part_w = if duet { (w * 0.26).clamp(100.0, 180.0) } else { 0.0 };
                    let others = ch_w + gap + if duet { part_w + gap } else { 0.0 };
                    let dev_w = (w - others - 2.0).max(140.0);
                    let before = s.device.clone();
                    let name = input_name(&s.device);
                    kit::combo(ui, ("singer_dev", k), dev_w, &name, |ui| {
                        ui.selectable_value(&mut s.device, String::new(), t("Predeterminada del sistema"));
                        for d in &inputs {
                            ui.selectable_value(&mut s.device, d.id.clone(), &d.name).on_hover_text(&d.id);
                        }
                    })
                    .on_hover_text(&name);
                    if s.device != before {
                        changed = true;
                        restart |= s.mic.is_some();
                        retest.push(k);
                    }
                    // which side of the input: for adapters with two microphones
                    let ch_before = s.channel;
                    kit::combo(ui, ("singer_ch", k), ch_w, channel_name(s.channel), |ui| {
                        for c in [crate::mic::CH_BOTH, crate::mic::CH_LEFT, crate::mic::CH_RIGHT] {
                            ui.selectable_value(&mut s.channel, c, channel_name(c));
                        }
                    })
                    .on_hover_text(t("Canal de la entrada. Los adaptadores de dos micrófonos (como el de SingStar) son una sola entrada estéreo: el micrófono azul va por el canal izquierdo y el rojo por el derecho."));
                    if s.channel != ch_before {
                        changed = true;
                        // heard at once, without restarting the microphone
                        if let Some(m) = &s.mic {
                            m.settings.set_channel(s.channel);
                        }
                        for mt in tests.iter().filter(|m| m.k == k) {
                            mt.mic.settings.set_channel(s.channel);
                        }
                    }
                    if duet {
                        let part = if s.part == 0 { p1.as_str() } else { p2.as_str() };
                        kit::combo(ui, ("singer_part", k), part_w, part, |ui| {
                            changed |= ui.selectable_value(&mut s.part, 0, p1.as_str()).changed();
                            changed |= ui.selectable_value(&mut s.part, 1, p2.as_str()).changed();
                        })
                        .on_hover_text(tf("Canto la parte de: {}", &[part.to_string()]));
                    }
                };
                // live level of this player's microphone, to see at a glance which one sounds
                let meter_ui = |ui: &mut egui::Ui, k: usize, s: &Singer, meter_w: f32| {
                    let (r, resp) = ui.allocate_exact_size(Vec2::new(meter_w, 20.0), egui::Sense::hover());
                    let p = ui.painter();
                    p.rect(r, 6.0, extreme, egui::Stroke::new(1.0_f32, dim.gamma_multiply(0.3)), egui::StrokeKind::Inside);
                    match levels.get(k).copied().flatten() {
                        Some((db, gate, midi, bleed)) => {
                            let f = |db: f32| ((db + 80.0) / 80.0).clamp(0.0, 1.0);
                            let heard = db >= gate && !bleed;
                            let fill = if db > -3.0 { OFF_KEY } else if heard { s.col() } else { dim };
                            p.rect_filled(Rect::from_min_size(r.min, Vec2::new(r.width() * f(db), r.height())), 4.0, fill);
                            let gx = r.min.x + r.width() * f(gate);
                            p.line_segment([egui::pos2(gx, r.min.y), egui::pos2(gx, r.max.y)], egui::Stroke::new(1.5_f32, Color32::WHITE));
                            let note = if bleed { Some(t("eco").to_string()) } else { midi.filter(|_| heard).map(|m| crate::song::midi_name(m.round() as i32)) };
                            if let Some(txt) = note {
                                p.text(r.right_center() - Vec2::new(4.0, 0.0), egui::Align2::RIGHT_CENTER, txt, egui::FontId::proportional(12.0), Color32::WHITE);
                            }
                            if bleed {
                                resp.on_hover_text(t("Solo se oye de lejos la voz de otro micrófono: no cuenta para este jugador"));
                            } else {
                                resp.on_hover_text(tf("{} dB", &[format!("{:.0}", db)]));
                            }
                        }
                        None => {
                            p.text(r.center(), egui::Align2::CENTER_CENTER, t("micrófono sin probar"), egui::FontId::proportional((egui::TextStyle::Button.resolve(ui.style()).size * 0.8).clamp(12.0, 16.0)), dim.gamma_multiply(0.8));
                            resp.on_hover_text(if solo { t("Pulsa «Probar el micrófono» para ver si se oye") } else { t("Pulsa «Probar todos a la vez» para ver si este micrófono se oye") });
                        }
                    }
                };
                if solo {
                    kit::frame(&th).show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        if let Some(s) = self.singers.first_mut() {
                            let w = ui.available_width();
                            kit::row(ui, |ui| mic_ui(ui, 0, s, w));
                            meter_ui(ui, 0, s, w);
                            ui.add_space(4.0);
                            tuned |= tuning_ui(ui, 0, s, tests, &th);
                        }
                    });
                } else {
                    // a box per player: who they are and how they are heard, and their microphone
                    let mut card = |ui: &mut egui::Ui, k: usize, s: &mut Singer| {
                        let edge = s.col().linear_multiply(0.55);
                        egui::Frame::new().fill(extreme.linear_multiply(0.5)).stroke(egui::Stroke::new(1.0_f32, edge)).corner_radius(10.0).inner_margin(egui::Margin::symmetric(14, 11)).show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            const AVATAR: f32 = 32.0;
                            ui.horizontal(|ui| {
                                // their number over their colour: click to pick another one from the palette
                                let (r, resp) = ui.allocate_exact_size(Vec2::splat(AVATAR), egui::Sense::click());
                                let c = s.col();
                                ui.painter().circle_filled(r.center(), if resp.hovered() { 16.0 } else { 15.0 }, c);
                                let light = f32::from(c.r()) * 0.3 + f32::from(c.g()) * 0.59 + f32::from(c.b()) * 0.11 > 140.0;
                                ui.painter().text(r.center(), egui::Align2::CENTER_CENTER, (k + 1).to_string(), egui::FontId::proportional(16.0), if light { Color32::BLACK } else { Color32::WHITE });
                                let pop = egui::Id::new(("singer_color", k));
                                let resp = resp.on_hover_text(t("Cambiar el color"));
                                if resp.clicked() {
                                    ui.memory_mut(|m| m.toggle_popup(pop));
                                }
                                egui::popup::popup_below_widget(ui, pop, &resp, egui::PopupCloseBehavior::CloseOnClickOutside, |ui| {
                                    ui.set_min_width(6.0 * 28.0);
                                    egui::Grid::new(("singer_palette", k)).spacing([4.0, 4.0]).show(ui, |ui| {
                                        for (c, col) in SINGER_COLORS.iter().enumerate() {
                                            let (r, resp) = ui.allocate_exact_size(Vec2::splat(24.0), egui::Sense::click());
                                            let p = ui.painter();
                                            p.circle_filled(r.center(), if resp.hovered() { 11.0 } else { 10.0 }, *col);
                                            if c == s.color {
                                                p.circle_stroke(r.center(), 11.5, egui::Stroke::new(2.0_f32, Color32::WHITE));
                                            } else if used_colors.contains(&c) {
                                                // another player has it: still allowed, but marked
                                                p.circle_filled(r.center(), 3.0, Color32::BLACK);
                                            }
                                            let resp = if used_colors.contains(&c) && c != s.color { resp.on_hover_text(t("Otro jugador ya tiene este color")) } else { resp };
                                            if resp.clicked() {
                                                s.color = c;
                                                recolored = true;
                                                ui.memory_mut(egui::Memory::close_popup);
                                            }
                                            if c % 6 == 5 {
                                                ui.end_row();
                                            }
                                        }
                                    });
                                });
                                let gap = ui.spacing().item_spacing.x;
                                let quit_w = 42.0 + gap + if count > 1 { 42.0 + gap } else { 0.0 };
                                let room = ui.available_width() - quit_w;
                                let name_w = (room * 0.45).clamp(90.0, 360.0);
                                let h = ui.spacing().interact_size.y.max(28.0);
                                renamed |= ui.add_sized([name_w, h], egui::TextEdit::singleline(&mut s.name).vertical_align(egui::Align::Center).margin(Vec2::new(8.0, 4.0)).hint_text(t("Nombre"))).changed();
                                meter_ui(ui, k, s, (room - name_w - gap).max(60.0));
                                let gear = egui::Button::new("⚙").min_size(Vec2::new(30.0, 26.0)).selected(s.open);
                                if ui.add(gear).on_hover_text(t("Ajustes de este micrófono: ganancia, sensibilidad y prueba")).clicked() {
                                    s.open = !s.open;
                                }
                                if count > 1 && ui.add(egui::Button::new("✖").small().frame(false).min_size(Vec2::splat(26.0))).on_hover_text(t("Quitar este jugador (se guarda para otra vez)")).clicked() {
                                    what = Some(PlayersChange::Remove(k));
                                }
                            });
                            let w = ui.available_width();
                            kit::row(ui, |ui| {
                                // (under the name)
                                let under = AVATAR + ui.spacing().item_spacing.x;
                                ui.add_space(under);
                                mic_ui(ui, k, s, w - under);
                            });
                            if s.open {
                                ui.separator();
                                kit::row(ui, |ui| {
                                    let on = tests.iter().any(|m| m.k == k);
                                    let label = if on { t("⏹ Parar la prueba") } else { t("🎤 Probar") };
                                    let size = kit::fit(ui, [t("⏹ Parar la prueba"), t("🎤 Probar")]);
                                    if ui.add_enabled(!singing, egui::Button::new(label).min_size(size)).on_disabled_hover_text(t("Apaga «Cantar» para probar")).clicked() {
                                        try_one = Some(k);
                                    }
                                });
                                tuned |= tuning_ui(ui, k, s, tests, &th);
                            }
                        });
                    };
                    // two beside each other when there is room
                    let side = if count > 1 && !self.game.kiosk && ui.available_width() >= 860.0 { 2 } else { 1 };
                    for (row, some) in self.singers.chunks_mut(side).enumerate() {
                        ui.columns(side, |cols| {
                            for (j, s) in some.iter_mut().enumerate() {
                                card(&mut cols[j], row * side + j, s);
                            }
                        });
                    }
                }
                changed |= recolored | renamed | tuned;
                if let Some(k) = try_one {
                    if self.testing(k) {
                        self.mic_test.retain(|m| m.k != k);
                    } else {
                        self.start_test(k);
                    }
                }
                if !solo {
                    what = what.or(self.more_players_ui(ui));
                }
                if let Some(w) = what {
                    // nothing below may be drawn with the players there were before
                    self.change_players(w);
                    ui.ctx().request_repaint();
                    return;
                }
                ui.horizontal_wrapped(|ui| {
                    let label = match (self.mic_test.is_empty(), solo) {
                        (false, _) => t("⏹ Parar las pruebas"),
                        (true, true) => t("🎤 Probar el micrófono"),
                        (true, false) => t("🎤 Probar todos a la vez"),
                    };
                    let size = kit::fit(ui, [t("⏹ Parar las pruebas"), if solo { t("🎤 Probar el micrófono") } else { t("🎤 Probar todos a la vez") }]);
                    if ui
                        .add_enabled(!self.singing(), egui::Button::new(label).min_size(size))
                        .on_hover_text(t("Enciende los micrófonos sin la canción: canta o habla por cada uno y mira qué barra se mueve"))
                        .on_disabled_hover_text(t("Apaga «Cantar» para probar"))
                        .clicked()
                    {
                        self.toggle_all_tests(shown);
                    }
                    if ui.button(t("↻ Buscar entradas otra vez")).on_hover_text(t("Por si acabas de conectar un micrófono")).clicked() {
                        self.mic_inputs = crate::mic::list_inputs();
                    }
                    if !self.game.kiosk && ui.button(t("🎓 Entrenar la voz…")).on_hover_text(t("Prueba cómo es tu voz, haz ejercicios, mira qué canciones te van y sigue tu progreso")).clicked() {
                        self.mic_test.clear();
                        self.open_voice();
                    }
                    if cfg!(windows) {
                        windows_recording_button(ui);
                    }
                    if solo && self.has_sung() && ui.button(t("Borrar lo cantado")).on_hover_text(t("Empieza las puntuaciones de cero")).clicked() {
                        for s in &mut self.singers {
                            s.sing.clear();
                        }
                    }
                });
                if inputs.is_empty() {
                    ui.label(RichText::new(t("No se pudo ver la lista: se usa la entrada predeterminada (cámbiala en los ajustes de sonido del sistema).")).small().color(dim));
                }
                if !solo {
                    if let Some(pair) = shared_input(&self.singers) {
                        kit::notice(ui, crate::theme::warn(), |ui| {
                            ui.label(t("Hay jugadores con la misma entrada y el mismo canal: se oirán igual y sacarán la misma puntuación."));
                            if let Some((a, b)) = pair {
                                if ui.button(t("🎤 Es un adaptador de dos micrófonos (SingStar): separar los canales")).clicked() {
                                    self.singers[a].channel = crate::mic::CH_LEFT;
                                    self.singers[b].channel = crate::mic::CH_RIGHT;
                                    for k in [a, b] {
                                        if let Some(m) = &self.singers[k].mic {
                                            m.settings.set_channel(self.singers[k].channel);
                                        }
                                    }
                                    changed = true;
                                }
                            }
                        });
                    }
                }
                // a player on one side of an input that comes in mono: it can't be split
                let mono = (0..shown).any(|k| {
                    let s = &self.singers[k];
                    s.channel != crate::mic::CH_BOTH && (s.mic.as_ref().is_some_and(|m| m.settings.is_mono()) || self.mic_test.iter().any(|m| m.k == k && m.mic.settings.is_mono()))
                });
                if mono {
                    kit::notice(ui, crate::theme::warn(), |ui| {
                    ui.label(RichText::new(t("⚠ Esta entrada llega en mono (el mismo sonido por los dos canales): así no se pueden separar los dos micrófonos.")).color(crate::theme::warn()));
                    let how = if cfg!(windows) {
                        t("En Windows: Configuración → Sistema → Sonido → Más opciones de sonido → pestaña Grabación → el micrófono → Propiedades → Opciones avanzadas, y elige un formato de «2 canales». Luego pulsa «Parar las pruebas» y vuelve a probar.")
                    } else {
                        t("En la configuración de sonido del sistema, elige para esta entrada el perfil «Estéreo» (Analog Stereo) en vez de «Mono». Luego pulsa «Parar las pruebas» y vuelve a probar.")
                    };
                    ui.label(RichText::new(how).color(dim));
                    if cfg!(windows) {
                        windows_recording_button(ui);
                    }
                    });
                }
                // a player on one side of a stereo input whose side stays in total silence
                let silent: Vec<String> = (0..shown)
                    .filter(|&k| {
                        let s = &self.singers[k];
                        let side = |m: &crate::mic::Mic| m.settings.silent_side() == Some(s.channel);
                        s.channel != crate::mic::CH_BOTH && (s.mic.as_ref().is_some_and(side) || self.mic_test.iter().any(|m| m.k == k && side(&m.mic)))
                    })
                    .map(|k| self.singers[k].name.clone())
                    .collect();
                if !silent.is_empty() && !mono {
                    kit::notice(ui, crate::theme::warn(), |ui| {
                    ui.label(RichText::new(t("⚠ Al canal de {} no llega nada de sonido, mientras que el otro canal de la misma entrada sí suena.").replacen("{}", &silent.join(", "), 1)).color(crate::theme::warn()));
                    let how = if cfg!(windows) {
                        t("Si también cantas por ese micrófono: en «Abrir la grabación de Windows» haz doble clic en el micrófono → pestaña Niveles → «Equilibrio» y sube los dos canales (I y D); en «Opciones avanzadas» quita «Habilitar las mejoras de audio» y pulsa Aceptar. Mira también que ese micrófono esté bien enchufado (y encendido si es inalámbrico). Luego pulsa «Parar las pruebas» y vuelve a probar.")
                    } else {
                        t("Si también cantas por ese micrófono: en la configuración de sonido del sistema mira que el balance de esta entrada no esté a un lado, y que ese micrófono esté bien enchufado (y encendido si es inalámbrico). Luego pulsa «Parar las pruebas» y vuelve a probar.")
                    };
                    ui.label(RichText::new(how).color(dim));
                    if cfg!(windows) {
                        windows_recording_button(ui);
                    }
                    });
                }
                if duet && !solo {
                    ui.label(RichText::new(t("Dueto: cada jugador solo puntúa las notas de su cantante.")).small().color(dim));
                }
        }
        for k in retest {
            if self.testing(k) {
                self.start_test(k);
            }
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

/// Windows: a button that opens the «Grabación» tab of the system's sound settings, where an
/// input is changed to 2 channels (Propiedades → Opciones avanzadas).
fn windows_recording_button(ui: &mut egui::Ui) {
    let b = ui
        .button(t("🔧 Abrir la grabación de Windows"))
        .on_hover_text(t("Abre la pestaña Grabación del sonido de Windows: haz doble clic en el micrófono, ve a «Opciones avanzadas» y elige un formato de «2 canales»"));
    if b.clicked() {
        let mut c = std::process::Command::new("control.exe");
        c.arg("mmsys.cpl,,1");
        let _ = c.spawn();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_player_gets_a_microphone_nobody_uses() {
        let input = |id: &str| crate::mic::InputDevice { id: id.into(), name: id.into() };
        let inputs = [input("webcam"), input("usb1"), input("usb2")];
        // the first one uses the system's default microphone, which is the webcam's
        let mut v = vec![Singer::new(0, "")];
        assert_eq!(free_input(&v, &inputs, Some("webcam")), "usb1");
        v.push(next_singer(&v, "usb1"));
        assert_eq!(free_input(&v, &inputs, Some("webcam")), "usb2");
        v.push(next_singer(&v, "usb2"));
        // none left: the default one
        assert_eq!(free_input(&v, &inputs, Some("webcam")), "");
        assert_eq!(free_input(&v, &[], None), "");
    }

    #[test]
    fn players_who_leave_are_remembered() {
        let named = |n: usize, name: &str, dev: &str| Singer { name: name.into(), ..Singer::new(n, dev) };
        let mut now = vec![named(0, "Ana", "usb1"), named(1, "Luis", "usb2"), Singer::new(2, "usb3")];
        let mut spare = vec![];
        // the one in the middle leaves, then the last one (who never wrote a name)
        remember(&mut spare, now.remove(1));
        remember(&mut spare, now.remove(1));
        assert!(unnamed(&spare[1]) && !unnamed(&spare[0]));
        // they are still there the next time the program starts
        let mut spare = read_singers(Some(&singers_to_config(&spare)), MAX_SPARE);
        assert_eq!(spare.len(), 2);
        assert!(read_singers(None, MAX_SPARE).is_empty());
        // the last one to leave is the first to come back, unless somebody has that name now
        assert_eq!(last_spare(&spare, &now), Some(1));
        now.push(Singer::new(2, ""));
        assert_eq!(last_spare(&spare, &now), Some(0));
        // Luis comes back to find his colour and his microphone taken
        now[1].color = 1;
        now[1].device = "usb2".into();
        let luis = settle(spare.remove(0), &now, "usb9");
        assert_eq!((luis.name.as_str(), luis.device.as_str()), ("Luis", "usb9"));
        assert!(!now.iter().any(|s| s.color == luis.color));
        // the same name is kept once, and the list has an end
        for n in 0..MAX_SPARE * 2 {
            remember(&mut spare, named(0, &format!("Eva {n}"), ""));
            remember(&mut spare, named(0, "ana ", ""));
        }
        assert_eq!(spare.len(), MAX_SPARE);
        assert_eq!(spare.iter().filter(|s| same_name(&s.name, "Ana")).count(), 1);
    }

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
        assert_eq!(back[0].channel, crate::mic::CH_BOTH);
        // nothing saved yet: one player with the old microphone setting
        let one = singers_from_config(None, "mic-viejo");
        assert_eq!(one.len(), 1);
        assert_eq!(one[0].device, "mic-viejo");
    }

    #[test]
    fn two_players_can_share_a_singstar_adapter() {
        use crate::mic::{CH_BOTH, CH_LEFT, CH_RIGHT};
        let mut v = vec![Singer::new(0, "usb-singstar"), Singer::new(1, "usb-singstar")];
        // both on the whole input: they clash, and the button can split them
        assert_eq!(shared_input(&v), Some(Some((0, 1))));
        v[0].channel = CH_LEFT;
        v[1].channel = CH_RIGHT;
        assert_eq!(shared_input(&v), None);
        // the channels are kept in the settings
        let back = singers_from_config(Some(&singers_to_config(&v)), "");
        assert_eq!((back[0].channel, back[1].channel), (CH_LEFT, CH_RIGHT));
        // a third one on the same adapter: a clash, but no simple split
        v.push(Singer::new(2, "usb-singstar"));
        assert_eq!(v[2].channel, CH_BOTH);
        assert_eq!(shared_input(&v), Some(None));
        // different inputs never clash
        let w = vec![Singer::new(0, "a"), Singer::new(1, "b")];
        assert_eq!(shared_input(&w), None);
    }

    #[test]
    fn a_voice_leaking_into_the_other_microphone_does_not_count() {
        // Ana sings A4 loudly; Luis's microphone hears the same note 20 dB quieter: leak
        assert!(is_bleed(-50.0, Some(69.1), &[(-30.0, Some(69.0))]));
        // an octave apart is still the same voice
        assert!(is_bleed(-50.0, Some(57.0), &[(-30.0, Some(69.0))]));
        // a duet: both loud, or different notes, both count
        assert!(!is_bleed(-36.0, Some(69.0), &[(-30.0, Some(69.0))]));
        assert!(!is_bleed(-50.0, Some(64.0), &[(-30.0, Some(69.0))]));
        // silence or no other microphone
        assert!(!is_bleed(-50.0, None, &[(-30.0, Some(69.0))]));
        assert!(!is_bleed(-50.0, Some(69.0), &[]));
    }

    #[test]
    fn there_is_a_red_and_every_colour_is_different() {
        assert!(SINGER_COLORS.iter().any(|c| c.r() > 200 && c.g() < 80 && c.b() < 80));
        for (i, a) in SINGER_COLORS.iter().enumerate() {
            assert!(!SINGER_COLORS[i + 1..].contains(a));
        }
        // more colours than players: everyone can have their own
        assert!(SINGER_COLORS.len() > MAX_SINGERS);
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
        // by rhythm: half the note with voice is enough, silence gives nothing
        assert_eq!(rhythm_share(0, 100.0), 0.0);
        assert_eq!(rhythm_share(25, 100.0), 0.5);
        assert_eq!(rhythm_share(60, 100.0), 1.0);
        // the saved number of each difficulty never changes
        assert!(game::Difficulty::from_index(1) == game::Difficulty::Normal);
        assert!(game::Difficulty::from_index(3) == game::Difficulty::Sandbox);
        assert!(game::Difficulty::from_index(4) == game::Difficulty::Strict);
        assert!(game::Difficulty::SHOWN.iter().all(|d| game::Difficulty::from_index(d.index()) == *d));
    }
}
