//! «🎓 Entrenar la voz»: a guided test that tells how a voice is (range, breath, steadiness,
//! vibrato, tuning), exercises to train it that adapt to that range, the songs of the library that
//! suit it, a tuner with a piano, and the progress. What is measured is in voice.rs.

use super::*;
use crate::i18n::{t, tf};
use crate::theme::{good, warn, Theme};
use crate::voice::{self, Exercise, Fit, NoteResult, Point, Target, VoiceType};
use egui::{Align2, FontId, Pos2, Rect, RichText, Sense, Stroke};
use serde_json::{json, Value};
use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver};
use std::time::Instant;

/// Seconds the tuner remembers.
const TRAIL_S: f32 = 8.0;
const SR: u32 = 44100;
/// The count before singing: three clicks, and in.
const CLICK_S: f32 = 0.6;
const LEAD_S: f32 = 3.0 * CLICK_S;
/// How long a note must be held to count for the range.
const HOLD_MIN: f32 = 0.45;

#[derive(Clone, Copy, PartialEq, Default)]
pub(super) enum VoiceTab {
    #[default]
    Test,
    Train,
    Songs,
    Tuner,
    Progress,
    Tips,
}

impl VoiceTab {
    const ALL: [VoiceTab; 6] = [VoiceTab::Test, VoiceTab::Train, VoiceTab::Songs, VoiceTab::Tuner, VoiceTab::Progress, VoiceTab::Tips];

    fn title(self) -> &'static str {
        match self {
            VoiceTab::Test => t("👤 Cómo es mi voz"),
            VoiceTab::Train => t("🎯 Ejercicios"),
            VoiceTab::Songs => t("🎵 Canciones para mi voz"),
            VoiceTab::Tuner => t("🎹 Afinador y piano"),
            VoiceTab::Progress => t("📊 Mi progreso"),
            VoiceTab::Tips => t("💡 Consejos"),
        }
    }

    fn hint(self) -> &'static str {
        match self {
            VoiceTab::Test => t("Una prueba de un par de minutos: hasta dónde llega tu voz, cuánto aire tienes, lo firme que es y cómo afinas."),
            VoiceTab::Train => t("Escucha y repite. Las notas se adaptan a tu voz si has hecho la prueba."),
            VoiceTab::Songs => t("Las canciones de tu biblioteca, de la más cómoda a la más difícil para ti. Vale cantarlas en otra octava, como en el juego (menos en la dificultad Estricto)."),
            VoiceTab::Tuner => t("Canta lo que quieras y mira qué nota das. Pulsa una tecla para oírla."),
            VoiceTab::Progress => t("Lo que has practicado y cómo vas mejorando."),
            VoiceTab::Tips => t("Lo básico para cantar mejor sin hacerte daño."),
        }
    }
}

// ------------------------------------------------------------------ what is remembered

/// The result of a test.
#[derive(Clone, Debug, PartialEq, Default)]
struct Profile {
    name: String,
    at: u64,
    lo: f32,
    hi: f32,
    /// seconds holding a note, how much it wandered and sank (cents) and its vibrato
    hold: f32,
    wander: f32,
    drift: f32,
    vibrato: Option<(f32, f32)>,
    /// points (0–100) repeating single notes, and how far from them as a rule (cents, signed)
    tune: u32,
    off: f32,
}

/// An exercise done.
#[derive(Clone, Debug, PartialEq)]
struct Done {
    name: String,
    at: u64,
    ex: Exercise,
    points: u32,
    /// only in «Control del aire»: how long the air lasted
    secs: f32,
}

#[derive(Default)]
struct VoiceLog {
    tests: Vec<Profile>,
    done: Vec<Done>,
    /// None: not saved (tests)
    path: Option<PathBuf>,
}

pub(super) const LOG_FILE: &str = "voz_progreso.json";

fn now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

impl VoiceLog {
    fn load() -> VoiceLog {
        let path = crate::config::data_dir().join(LOG_FILE);
        VoiceLog { path: Some(path.clone()), ..VoiceLog::from_json(&std::fs::read_to_string(path).unwrap_or_default()) }
    }

    fn from_json(text: &str) -> VoiceLog {
        let v: Value = serde_json::from_str(text).unwrap_or_default();
        let list = |k: &str| v.get(k).and_then(Value::as_array).cloned().unwrap_or_default();
        let st = |v: &Value, k: &str| v.get(k).and_then(Value::as_str).unwrap_or("").to_string();
        let num = |v: &Value, k: &str| v.get(k).and_then(Value::as_f64).unwrap_or(0.0) as f32;
        let when = |v: &Value| v.get("fecha").and_then(Value::as_u64).unwrap_or(0);
        let tests = list("pruebas")
            .iter()
            .map(|v| Profile {
                name: st(v, "nombre"),
                at: when(v),
                lo: num(v, "grave"),
                hi: num(v, "agudo"),
                hold: num(v, "aguante"),
                wander: num(v, "temblor"),
                drift: num(v, "caida"),
                vibrato: v.get("vibrato").and_then(Value::as_array).filter(|a| a.len() == 2).map(|a| (a[0].as_f64().unwrap_or(0.0) as f32, a[1].as_f64().unwrap_or(0.0) as f32)),
                tune: num(v, "afinacion") as u32,
                off: num(v, "desvio"),
            })
            .collect();
        let done = list("ejercicios")
            .iter()
            .filter_map(|v| Some(Done { name: st(v, "nombre"), at: when(v), ex: Exercise::from_key(&st(v, "ejercicio"))?, points: num(v, "puntos") as u32, secs: num(v, "segundos") }))
            .collect();
        VoiceLog { tests, done, path: None }
    }

    fn to_json(&self) -> String {
        // (two decimals are plenty, and the file stays readable)
        let r = |x: f32| (f64::from(x) * 100.0).round() / 100.0;
        let tests: Vec<Value> = self
            .tests
            .iter()
            .map(|p| {
                json!({"nombre": p.name, "fecha": p.at, "grave": r(p.lo), "agudo": r(p.hi), "aguante": r(p.hold), "temblor": r(p.wander), "caida": r(p.drift),
                    "vibrato": p.vibrato.map(|(a, b)| vec![r(a), r(b)]), "afinacion": p.tune, "desvio": r(p.off)})
            })
            .collect();
        let done: Vec<Value> = self.done.iter().map(|d| json!({"nombre": d.name, "fecha": d.at, "ejercicio": d.ex.key(), "puntos": d.points, "segundos": r(d.secs)})).collect();
        serde_json::to_string_pretty(&json!({"pruebas": tests, "ejercicios": done})).unwrap_or_default()
    }

    fn save(&mut self) {
        // years of practice fit; the oldest go first
        let extra = self.done.len().saturating_sub(5000);
        self.done.drain(..extra);
        if let Some(p) = &self.path {
            let _ = crate::files::write_whole(p, self.to_json());
        }
    }

    fn last_test(&self, name: &str) -> Option<&Profile> {
        self.tests.iter().rev().find(|p| p.name == name)
    }
}

/// Days in a row practising, up to today (or yesterday: today isn't over yet).
fn streak(mut days: Vec<u64>, today: u64) -> u32 {
    days.sort_unstable();
    days.dedup();
    let mut want = today;
    let mut n = 0;
    for d in days.into_iter().rev() {
        if d == want || (n == 0 && d + 1 == today) {
            n += 1;
            want = d.wrapping_sub(1);
        } else if d < want {
            break;
        }
    }
    n
}

// ------------------------------------------------------------------ what is going on

/// Notes being heard or sung.
#[derive(Clone, Copy, PartialEq)]
enum Stage {
    Listen,
    Sing,
    Finished,
}

/// An exercise (or the tuning part of the test) in progress.
struct Run {
    /// None: the tuning part of the test
    ex: Option<Exercise>,
    root: i32,
    stage: Stage,
    since: Instant,
    targets: Vec<Target>,
    /// seconds before the first note of `targets` while singing
    lead: f32,
    pts: Vec<Point>,
    results: Vec<NoteResult>,
    score: u32,
    /// «Control del aire»: how long it lasted
    secs: f32,
}

impl Run {
    fn length(&self) -> f32 {
        self.targets.last().map_or(0.0, |g| g.t1)
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Step {
    Low,
    High,
    Hold,
    Tune,
}

impl Step {
    const ALL: [Step; 4] = [Step::Low, Step::High, Step::Hold, Step::Tune];

    fn title(self) -> &'static str {
        match self {
            Step::Low => t("Tu nota más grave"),
            Step::High => t("Tu nota más aguda"),
            Step::Hold => t("Cuánto aguantas"),
            Step::Tune => t("Cómo afinas"),
        }
    }

    fn what(self) -> &'static str {
        match self {
            Step::Low => t("Canta «aaa» en una nota cómoda y ve bajando poco a poco. Quédate un segundo en cada nota, hasta la última que te salga sin forzar."),
            Step::High => t("Ahora hacia arriba: «aaa» en una nota cómoda y ve subiendo, un segundo en cada una. Vale la voz de cabeza. Para en cuanto notes esfuerzo."),
            Step::Hold => t("Coge aire y canta «aaa» en una nota cómoda, sin moverte de ella, todo lo que puedas. Se para solo cuando calles."),
            Step::Tune => t("Sonarán cinco notas sueltas. Escucha cada una y repítela en cuanto calle, con «aaa»."),
        }
    }
}

/// The test in progress.
struct Test {
    step: Step,
    pts: Vec<Point>,
    result: Profile,
    /// the note held, once it is over
    held: bool,
}

/// A song of the library and the notes it goes through.
type SongSpan = (crate::project::SongEntry, (i32, i32));

pub(super) struct VoiceCoach {
    pub show: bool,
    pub tab: VoiceTab,
    /// which player's voice (and microphone)
    who: usize,
    mic: Option<crate::mic::Mic>,
    error: Option<String>,
    /// what the times of the readings count from
    zero: Instant,
    trail: VecDeque<Point>,
    player: crate::player::Player,
    test: Option<Test>,
    run: Option<Run>,
    /// what is left of today's routine
    routine: Vec<Exercise>,
    ex: Exercise,
    /// how many semitones higher or lower than what suits the voice
    shift: i32,
    /// 0 slow, 1 normal, 2 fast
    speed: usize,
    /// 0 easy, 1 normal, 2 strict
    strict: usize,
    /// the notes sound while singing too
    guide: bool,
    log: VoiceLog,
    songs: Option<Vec<SongSpan>>,
    songs_rx: Option<Receiver<Vec<SongSpan>>>,
    songs_of: PathBuf,
    songs_shown: usize,
    /// which ones are shown (None: all)
    only: Option<Fit>,
    confirm_wipe: bool,
    seed: u64,
}

impl Default for VoiceCoach {
    fn default() -> Self {
        VoiceCoach {
            show: false,
            tab: VoiceTab::Test,
            who: 0,
            mic: None,
            error: None,
            zero: Instant::now(),
            trail: VecDeque::new(),
            player: Default::default(),
            test: None,
            run: None,
            routine: vec![],
            ex: Exercise::Five,
            shift: 0,
            speed: 1,
            strict: 1,
            guide: false,
            log: VoiceLog::default(),
            songs: None,
            songs_rx: None,
            songs_of: PathBuf::new(),
            songs_shown: SONGS_PAGE,
            only: None,
            confirm_wipe: false,
            seed: game::clock_seed(),
        }
    }
}

const SONGS_PAGE: usize = 60;
/// Seconds per beat and cents of margin for each choice.
const BEATS: [f32; 3] = [1.0, 0.7, 0.45];
const TOLERANCES: [f32; 3] = [70.0, 45.0, 25.0];

/// The sound of some notes (from, to, MIDI pitch) and clicks.
fn sound_of(notes: &[(f32, f32, i32)], clicks: &[f32]) -> Vec<f32> {
    let end = notes.iter().map(|n| n.1).chain(clicks.iter().map(|c| c + 0.05)).fold(0.0, f32::max) + 0.15;
    let sr = f64::from(SR);
    let mut out = vec![0.0f32; (f64::from(end) * sr) as usize];
    for &(a, b, midi) in notes {
        let f = crate::audio::midi_to_hz(f64::from(midi));
        let s0 = (f64::from(a) * sr) as usize;
        let len = (f64::from(b - a) * sr) as usize;
        for k in 0..len {
            let tt = k as f64 / sr;
            let env = (tt / 0.01).min(1.0) * (((len - k) as f64 / sr) / 0.06).min(1.0);
            if let Some(o) = out.get_mut(s0 + k) {
                *o += (listen::Timbre::Piano.sample(std::f64::consts::TAU * f * tt, tt * 0.5, f) * env * 0.45) as f32;
            }
        }
    }
    for c in clicks {
        let s0 = (f64::from(*c) * sr) as usize;
        for k in 0..(0.04 * sr) as usize {
            let tt = k as f64 / sr;
            if let Some(o) = out.get_mut(s0 + k) {
                *o += ((std::f64::consts::TAU * 1100.0 * tt).sin() * (-tt * 120.0).exp() * 0.35) as f32;
            }
        }
    }
    out
}

impl VoiceCoach {
    fn stop_sound(&mut self) {
        self.player.stop();
    }

    /// Nothing listening and nothing sounding.
    fn stop_all(&mut self) {
        self.mic = None;
        self.test = None;
        self.run = None;
        self.routine.clear();
        self.trail.clear();
        self.stop_sound();
    }

    fn play(&mut self, sound: Vec<f32>) {
        self.player.play_live(sound, SR);
        if let Some(e) = self.player.last_error.take() {
            self.error = Some(e);
        }
    }

    fn seconds(&self) -> f32 {
        self.zero.elapsed().as_secs_f32()
    }

    /// Start hearing and singing `targets`.
    fn start_run(&mut self, ex: Option<Exercise>, root: i32, targets: Vec<Target>) {
        let listen = ex.is_some_and(|e| e != Exercise::Breath);
        self.run = Some(Run { ex, root, stage: if listen { Stage::Listen } else { Stage::Sing }, since: Instant::now(), targets, lead: if ex.is_none() { 0.3 } else { LEAD_S }, pts: vec![], results: vec![], score: 0, secs: 0.0 });
        if listen {
            let notes: Vec<_> = self.run.iter().flat_map(|r| r.targets.iter().map(|g| (g.t0, g.t1, g.midi))).collect();
            self.play(sound_of(&notes, &[]));
        } else if ex.is_none() {
            // the note sounds just before each turn to sing
            let notes: Vec<_> = self.run.iter().flat_map(|r| r.targets.iter().map(|g| (g.t0 + r.lead - ECHO_NOTE_S - 0.1, g.t0 + r.lead - 0.1, g.midi))).collect();
            self.play(sound_of(&notes, &[]));
        } else {
            self.stop_sound();
        }
    }

    /// The notes have been heard: the count, and to sing.
    fn start_singing(&mut self) {
        let guide = self.guide;
        let Some(r) = &mut self.run else { return };
        r.stage = Stage::Sing;
        r.pts.clear();
        let clicks = [0.0, CLICK_S, 2.0 * CLICK_S];
        // the first note sounds during the count, not to lose it
        let mut notes: Vec<(f32, f32, i32)> = r.targets.first().map(|g| (0.05, 1.5 * CLICK_S, g.midi)).into_iter().collect();
        if guide {
            notes.extend(r.targets.iter().map(|g| (g.t0 + r.lead, g.t1 + r.lead, g.midi)));
        }
        let sound = sound_of(&notes, &clicks);
        r.since = Instant::now();
        self.play(sound);
    }
}

/// In the test: how long each note to repeat sounds, and how long there is to sing it.
const ECHO_NOTE_S: f32 = 1.0;
const ECHO_SING_S: f32 = 1.6;

/// The five notes of the test: spread over the comfortable part of the range, in no order.
fn echo_notes(range: (f32, f32)) -> Vec<Target> {
    let (lo, hi) = voice::comfortable(range);
    let (lo, hi) = (lo.max(voice::LOWEST as f32), hi.min(voice::HIGHEST as f32));
    [0.5, 0.2, 0.8, 0.35, 0.65]
        .iter()
        .enumerate()
        .map(|(i, k)| {
            let t0 = ECHO_NOTE_S + 0.1 + i as f32 * (ECHO_NOTE_S + 0.1 + ECHO_SING_S + 0.3);
            Target { t0, t1: t0 + ECHO_SING_S, midi: (lo + (hi - lo).max(0.0) * k).round() as i32 }
        })
        .collect()
}

/// The usual distance to the notes sung (cents, signed).
fn usual_off(v: &[NoteResult]) -> Option<f32> {
    let mut off: Vec<f32> = v.iter().filter_map(|n| n.off).collect();
    off.sort_by(f32::total_cmp);
    off.get(off.len() / 2).copied()
}

fn note(midi: f32) -> String {
    crate::song::midi_name(midi.round() as i32)
}

fn one_decimal(x: f32) -> String {
    let s = format!("{x:.1}");
    if crate::i18n::lang() == 1 { s } else { s.replace('.', ",") }
}

// ------------------------------------------------------------------ the window

impl App {
    pub(super) fn open_voice(&mut self) {
        self.voice.show = true;
        win::raise("voice_window");
        if self.voice.log.path.is_none() {
            self.voice.log = VoiceLog::load();
        }
    }

    fn voice_name(&self) -> String {
        self.singers.get(self.voice.who).or(self.singers.first()).map(|s| s.name.trim().to_string()).unwrap_or_default()
    }

    fn voice_range(&self) -> Option<(f32, f32)> {
        self.voice.log.last_test(&self.voice_name()).map(|p| (p.lo, p.hi))
    }

    /// Turn the microphone on, if it isn't. False when it can't be.
    fn voice_listen(&mut self) -> bool {
        // the song of the editor or the listen of the game would get in the way
        if self.player.playing {
            self.player.pause();
        }
        self.game.clip.stop();
        if self.voice.mic.is_some() {
            return true;
        }
        let Some(s) = self.singers.get(self.voice.who).or(self.singers.first()) else { return false };
        match crate::mic::Mic::start(&s.device, s.mic_settings()) {
            Ok(m) => {
                self.voice.mic = Some(m);
                self.voice.error = None;
                self.voice.zero = Instant::now();
                self.voice.trail.clear();
                true
            }
            Err(e) => {
                self.voice.error = Some(e);
                false
            }
        }
    }

    /// What the microphone has heard goes where it is needed; what is going on moves forward.
    pub(super) fn voice_tick(&mut self, ctx: &egui::Context) {
        if !self.voice.show || self.preview || self.in_game() {
            if self.voice.mic.is_some() || self.voice.player.playing {
                self.voice.stop_all();
            }
            return;
        }
        let lat = self.mic_latency_ms / 1000.0;
        let name = self.voice_name();
        let v = &mut self.voice;
        v.player.poll(600.0);
        let got: Vec<Point> = v.mic.as_ref().map(|m| m.rx.try_iter().map(|r| Point { t: r.at.saturating_duration_since(v.zero).as_secs_f32(), midi: r.midi, db: r.db }).collect()).unwrap_or_default();
        if v.mic.is_some() || v.player.playing {
            ctx.request_repaint();
        }
        v.take(&got, lat, &name);
    }

    pub(super) fn voice_window(&mut self, ctx: &egui::Context) {
        let mut open = true;
        Win::new(t("🎓 Entrenar la voz")).id(egui::Id::new("voice_window")).open(&mut open).default_size([1000.0, 680.0]).show(ctx, |ui| {
            win::roomy_ui(ui);
            let tab = self.voice.tab as u8;
            self.in_two_columns(ui, ("voice_page", tab), Self::voice_sections, Self::voice_page);
        });
        if !open {
            self.voice.show = false;
            self.voice.stop_all();
        }
    }
}

impl VoiceCoach {
    /// New readings (`lat`: seconds they arrive late).
    fn take(&mut self, got: &[Point], lat: f32, name: &str) {
        self.trail.extend(got.iter().copied());
        let last = self.seconds();
        while self.trail.front().is_some_and(|p| last - p.t > TRAIL_S) {
            self.trail.pop_front();
        }
        if let Some(te) = &mut self.test {
            if te.step != Step::Tune && !te.held {
                te.pts.extend(got.iter().copied());
                if te.step == Step::Hold {
                    te.hold_over(last);
                }
            }
        }
        let gate = self.mic.as_ref().map_or(crate::mic::DEFAULT_GATE_DB, |m| m.settings.gate_db());
        let Some(r) = &mut self.run else { return };
        let el = r.since.elapsed().as_secs_f32();
        match r.stage {
            Stage::Finished => {}
            Stage::Listen => {
                if el > r.length() + 0.35 {
                    self.start_singing();
                }
            }
            Stage::Sing => {
                // times of the readings, from the first note
                let start = last - el + r.lead + lat;
                r.pts.extend(got.iter().map(|p| Point { t: p.t - start, ..*p }));
                if r.ex == Some(Exercise::Breath) {
                    let now = last - start;
                    if let Some((a, b)) = voice::longest(&r.pts, 0.35, |p| p.db >= gate) {
                        r.secs = b - a;
                        if r.secs > 1.0 && now - b > 0.6 {
                            r.stage = Stage::Finished;
                            // 20 seconds is as good as it gets
                            r.score = (r.secs / 20.0 * 100.0).min(100.0).round() as u32;
                        }
                    }
                } else if el > r.lead + r.length() + lat + 0.35 {
                    r.results = voice::judge(&r.targets, &r.pts, if r.ex.is_none() { TOLERANCES[1] } else { TOLERANCES[self.strict] });
                    r.score = voice::score(&r.results);
                    r.stage = Stage::Finished;
                }
                if r.stage == Stage::Finished {
                    let (ex, points, secs, results) = (r.ex, r.score, r.secs, r.results.clone());
                    self.finished(ex, points, secs, &results, name);
                }
            }
        }
    }

    /// An exercise (or the last part of the test) is over: remember it.
    fn finished(&mut self, ex: Option<Exercise>, points: u32, secs: f32, results: &[NoteResult], name: &str) {
        match ex {
            Some(ex) => {
                // (if nothing was heard, it wasn't done)
                if secs > 0.0 || results.iter().any(|n| n.off.is_some()) {
                    self.log.done.push(Done { name: name.to_string(), at: now(), ex, points, secs });
                    self.log.save();
                }
            }
            None => {
                if let Some(te) = self.test.take() {
                    self.log.tests.push(Profile { name: name.to_string(), at: now(), tune: points, off: usual_off(results).unwrap_or(0.0), ..te.result });
                    self.log.save();
                    self.songs_shown = SONGS_PAGE;
                }
                self.run = None;
            }
        }
    }

    fn start_step(&mut self, step: Step) {
        let Some(te) = &mut self.test else { return };
        te.step = step;
        te.held = false;
        te.pts.clear();
        if step == Step::Tune {
            let range = (te.result.lo, te.result.hi);
            self.start_run(None, 0, echo_notes(range));
        }
    }
}

impl Test {
    /// The lowest or highest note held so far, in the steps for the range.
    fn extreme(&self) -> Option<f32> {
        let held = voice::held_notes(&self.pts, HOLD_MIN);
        let all = held.iter().map(|h| h.midi);
        if self.step == Step::Low { all.reduce(f32::min) } else { all.reduce(f32::max) }
    }

    /// The stretch being held: how long it is.
    fn holding(&self) -> Option<(f32, f32)> {
        voice::longest(&self.pts, 0.3, |p| p.midi.is_some())
    }

    /// Silence after a good while holding the note: that is it.
    fn hold_over(&mut self, now: f32) {
        let Some((a, b)) = self.holding() else { return };
        if b - a >= 1.5 && now - b > 0.7 {
            let pts: Vec<Point> = self.pts.iter().copied().filter(|p| p.t >= a && p.t <= b).collect();
            let s = voice::steadiness(&pts).unwrap_or_default();
            (self.result.hold, self.result.wander, self.result.drift, self.result.vibrato) = (b - a, s.wander, s.drift, s.vibrato);
            self.held = true;
        }
    }
}

// ------------------------------------------------------------------ the page

impl App {
    fn voice_sections(&mut self, ui: &mut egui::Ui) {
        let th = self.th;
        let before = self.voice.tab;
        for s in VoiceTab::ALL {
            kit::tab(ui, &mut self.voice.tab, s, s.title());
        }
        if self.voice.tab != before {
            // what was going on in the other page stops
            self.voice.test = None;
            self.voice.run = None;
            self.voice.routine.clear();
            self.voice.stop_sound();
            self.voice.confirm_wipe = false;
            if self.voice.tab == VoiceTab::Tuner {
                self.voice_listen();
            }
        }
        kit::tabs_end(ui);
        match self.voice.tab {
            VoiceTab::Test => {
                let again = self.voice_range().is_some();
                if kit::go(ui, &th, self.voice.test.is_none(), if again { t("▶ Repetir la prueba") } else { t("▶ Empezar la prueba") }) {
                    self.voice_start_test();
                }
            }
            VoiceTab::Train => {
                if kit::go(ui, &th, self.voice.run.as_ref().is_none_or(|r| r.stage == Stage::Finished), t("▶ Sesión completa")) {
                    self.voice.routine = Exercise::ROUTINE.to_vec();
                    self.voice_next_in_routine();
                }
                kit::note(ui, t("Cinco ejercicios seguidos, de más suave a más difícil: unos 5 minutos."), th.dim);
            }
            _ => {}
        }
        // whose voice it is, and the microphone
        if self.singers.len() > 1 {
            ui.add_space(4.0);
            let mut who = self.voice.who.min(self.singers.len() - 1);
            let names: Vec<String> = self.singers.iter().map(|s| s.name.clone()).collect();
            kit::combo(ui, "voice_who", 200.0, format!("👤 {}", names[who]), |ui| {
                for (k, n) in names.iter().enumerate() {
                    ui.selectable_value(&mut who, k, n);
                }
            })
            .on_hover_text(t("De quién es la voz: cada jugador tiene su micrófono y su progreso"));
            if who != self.voice.who {
                self.voice.stop_all();
                self.voice.who = who;
            }
        }
        let on = self.voice.mic.is_some();
        if ui.button(if on { t("🔴 Apagar el micrófono") } else { t("🎤 Encender el micrófono") }).clicked() {
            if on {
                self.voice.stop_all();
            } else {
                self.voice_listen();
            }
        }
        if on {
            let db = self.voice.trail.back().map_or(-90.0, |p| p.db);
            let heard = self.voice.trail.back().is_some_and(|p| p.midi.is_some());
            ui.horizontal(|ui| {
                let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width().min(200.0), 8.0), Sense::hover());
                ui.painter().rect_filled(r, 4.0, th.extreme);
                let w = r.width() * ((db + 80.0) / 80.0).clamp(0.0, 1.0);
                ui.painter().rect_filled(Rect::from_min_size(r.min, Vec2::new(w, r.height())), 4.0, if db > -3.0 { crate::theme::warn() } else if heard { good() } else { th.dim });
            });
        }
        if let Some(e) = self.voice.error.clone() {
            kit::note(ui, &e, warn());
        } else {
            kit::note(ui, t("Mejor en un sitio tranquilo y, si puedes, con auriculares. El micrófono se elige en Modo Juego → Jugadores."), th.dim);
        }
    }

    fn voice_page(&mut self, ui: &mut egui::Ui) {
        let (th, tab) = (self.th, self.voice.tab);
        kit::head(ui, &th, tab.title(), tab.hint());
        match tab {
            VoiceTab::Test if self.voice.test.is_some() => self.voice_test_ui(ui),
            VoiceTab::Test => self.voice_profile_ui(ui),
            VoiceTab::Train => self.voice_train_ui(ui),
            VoiceTab::Songs => self.voice_songs_ui(ui),
            VoiceTab::Tuner => self.voice_tuner_ui(ui),
            VoiceTab::Progress => self.voice_progress_ui(ui),
            VoiceTab::Tips => voice_tips_ui(ui, &th),
        }
    }

    fn voice_start_test(&mut self) {
        if self.voice_listen() {
            self.voice.test = Some(Test { step: Step::Low, pts: vec![], result: Profile::default(), held: false });
            self.voice.run = None;
        }
    }

    /// The steps of the test, one at a time.
    fn voice_test_ui(&mut self, ui: &mut egui::Ui) {
        let th = self.th;
        let v = &mut self.voice;
        let Some(te) = &mut v.test else { return };
        let step = te.step;
        let k = Step::ALL.iter().position(|s| *s == step).unwrap_or(0);
        // where we are
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            let w = ((ui.available_width() - 18.0) / 4.0).clamp(20.0, 200.0);
            for i in 0..Step::ALL.len() {
                let (r, _) = ui.allocate_exact_size(Vec2::new(w, 6.0), Sense::hover());
                ui.painter().rect_filled(r, 3.0, if i <= k { th.accent } else { th.dim.gamma_multiply(0.3) });
            }
        });
        ui.add_space(4.0);
        let now_midi = v.trail.iter().rev().take(6).find_map(|p| p.midi);
        let (mut next, mut again) = (false, false);
        let mut ready = false;
        kit::block(ui, &th, &format!("{}. {}", k + 1, step.title()), step.what(), |ui| {
            ui.add_space(6.0);
            match step {
                Step::Low | Step::High => {
                    let found = te.extreme();
                    ui.horizontal(|ui| {
                        big_note(ui, &th, t("Ahora"), now_midi.map(note), th.text);
                        ui.add_space(30.0);
                        big_note(ui, &th, if step == Step::Low { t("La más grave") } else { t("La más aguda") }, found.map(note), th.accent);
                    });
                    piano(ui, &th, None, now_midi, found);
                    // it can't be lower than the lowest
                    let wrong = step == Step::High && found.is_some_and(|f| f < te.result.lo + 1.0);
                    ready = found.is_some() && !wrong;
                    if let Some(f) = found {
                        if step == Step::Low { te.result.lo = f } else { te.result.hi = f }
                    }
                }
                Step::Hold => {
                    let secs = if te.held { te.result.hold } else { te.holding().map_or(0.0, |(a, b)| b - a) };
                    ui.horizontal(|ui| {
                        big_note(ui, &th, t("Nota"), now_midi.map(note), th.text);
                        ui.add_space(30.0);
                        big_note(ui, &th, t("Segundos"), (secs > 0.3).then(|| one_decimal(secs)), th.accent);
                    });
                    ui.add(egui::ProgressBar::new((secs / 20.0).min(1.0)).desired_height(10.0).fill(th.accent));
                    if te.held {
                        ui.label(RichText::new(t("✔ Medido. Puedes repetirlo si crees que aguantas más.")).color(good()));
                    }
                    ready = te.held;
                }
                Step::Tune => {}
            }
        });
        if step == Step::Tune {
            if let Some(r) = &v.run {
                lane(ui, &th, r, TOLERANCES[1], false);
                let el = r.since.elapsed().as_secs_f32() - r.lead;
                let i = r.targets.partition_point(|g| g.t1 < el);
                if let Some(g) = r.targets.get(i) {
                    let turn = el >= g.t0 - 0.1;
                    ui.label(RichText::new(if turn { t("🎤 ¡Tú!") } else { t("🎵 Escucha…") }).size(24.0).strong().color(if turn { th.accent } else { th.dim }));
                }
            }
        }
        kit::row(ui, |ui| {
            if step != Step::Tune {
                let b = egui::Button::new(RichText::new(t("Siguiente ▶")).strong()).fill(th.accent.linear_multiply(0.45));
                next = ui.add_enabled(ready, b).clicked();
                again = ui.button(t("↻ Otra vez")).clicked();
            }
            if ui.button(t("✖ Dejar la prueba")).clicked() {
                v.test = None;
                v.run = None;
                v.stop_sound();
            }
        });
        if next {
            self.voice.start_step(Step::ALL[(k + 1).min(3)]);
        } else if again {
            self.voice.start_step(step);
        }
    }

    /// The result of the last test.
    fn voice_profile_ui(&mut self, ui: &mut egui::Ui) {
        let th = self.th;
        let name = self.voice_name();
        let Some(p) = self.voice.log.last_test(&name).cloned() else {
            kit::block(ui, &th, t("Todavía no has hecho la prueba"), t("Son cuatro pasos. No hace falta saber música ni cantar bien: solo decir «aaa»."), |ui| {
                ui.add_space(4.0);
                for (i, s) in Step::ALL.iter().enumerate() {
                    ui.label(RichText::new(format!("{}. {}", i + 1, s.title())).strong());
                    ui.label(RichText::new(s.what()).color(th.dim));
                }
                ui.add_space(6.0);
                if ui.add(egui::Button::new(RichText::new(t("▶ Empezar la prueba")).size(16.0).strong()).fill(th.accent.linear_multiply(0.45))).clicked() {
                    self.voice_start_test();
                }
            });
            return;
        };
        // --- the range, over the piano
        let kind = VoiceType::of(p.lo, p.hi);
        let (clo, chi) = voice::comfortable((p.lo, p.hi));
        kit::block(ui, &th, &tf("Tu voz va de {} a {}", &[note(p.lo), note(p.hi)]), "", |ui| {
            let semis = (p.hi - p.lo).round() as i32;
            ui.label(RichText::new(tf("Son {} semitonos (una octava son 12). Donde mejor suena sin esfuerzo es entre {} y {}.", &[semis.to_string(), note(clo), note(chi)])).color(th.dim));
            if let Some(midi) = piano(ui, &th, Some((p.lo, p.hi)), None, None) {
                self.voice.play(sound_of(&[(0.0, 1.2, midi)], &[]));
            }
            if let Some(k) = kind {
                ui.horizontal_wrapped(|ui| {
                    ui.label(t("Se parece más a una voz de:"));
                    kit::pill(ui, k.label(), th.accent);
                });
                kit::note(ui, t("Es solo una orientación: lo que importa es qué notas te resultan cómodas, y el registro crece con la práctica."), th.dim);
            }
        });
        // --- the qualities
        let cards = qualities(&p);
        let w = ui.available_width();
        let per = if w > 560.0 { 2 } else { 1 };
        for pair in cards.chunks(per) {
            ui.columns(per, |c| {
                for (ui, q) in c.iter_mut().zip(pair) {
                    kit::frame(&th).show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.set_min_height(92.0);
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(q.title).color(th.dim));
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| kit::pill(ui, q.verdict, if q.good { good() } else { warn() }));
                        });
                        ui.label(RichText::new(&q.value).size(24.0).strong().color(th.text));
                        kit::note(ui, q.hint, th.dim);
                    });
                }
            });
            ui.add_space(4.0);
        }
        // --- what to work on
        let todo = advice(&p);
        let mut go = None;
        kit::block(ui, &th, t("Qué te conviene practicar"), "", |ui| {
            for (why, ex) in todo {
                kit::row(ui, |ui| {
                    if ui.button(format!("▶ {}", ex.title())).clicked() {
                        go = Some(ex);
                    }
                    ui.label(why);
                });
            }
            kit::row(ui, |ui| {
                if ui.button(t("🎵 Ver las canciones que te van")).clicked() {
                    self.voice.tab = VoiceTab::Songs;
                }
            });
        });
        ui.label(RichText::new(tf("Prueba del {}. Repítela cada pocas semanas para ver cómo cambias.", &[stats::day_of(p.at)])).small().color(th.dim));
        if let Some(ex) = go {
            self.voice.tab = VoiceTab::Train;
            self.voice.ex = ex;
            self.voice.shift = 0;
        }
    }

    // -------------------------------------------------------------- exercises

    fn voice_start_ex(&mut self, ex: Exercise) {
        if !self.voice_listen() {
            return;
        }
        let range = self.voice_range();
        let v = &mut self.voice;
        v.ex = ex;
        v.seed = v.seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        let root = (ex.root_for(range) + v.shift).clamp(voice::LOWEST, voice::HIGHEST - ex.span());
        let targets = ex.targets(root, BEATS[v.speed], v.seed >> 20);
        v.start_run(Some(ex), root, targets);
    }

    fn voice_next_in_routine(&mut self) {
        if !self.voice.routine.is_empty() {
            let ex = self.voice.routine.remove(0);
            self.voice.shift = 0;
            self.voice_start_ex(ex);
        }
    }

    fn voice_train_ui(&mut self, ui: &mut egui::Ui) {
        let th = self.th;
        let name = self.voice_name();
        if self.voice_range().is_none() {
            kit::notice(ui, th.accent, |ui| {
                kit::row(ui, |ui| {
                    ui.label(t("Haz antes la prueba y las notas se pondrán a tu altura."));
                    if ui.button(t("👤 Ir a la prueba")).clicked() {
                        self.voice.tab = VoiceTab::Test;
                    }
                });
            });
            ui.add_space(6.0);
        }
        // --- which one
        let busy = self.voice.run.as_ref().is_some_and(|r| r.stage != Stage::Finished);
        let mut pick = None;
        kit::row(ui, |ui| {
            for e in Exercise::ALL {
                let best = self.voice.log.done.iter().filter(|d| d.ex == e && d.name == name).map(|d| d.points).max();
                let text = match best {
                    Some(b) => format!("{}  ★{b}", e.title()),
                    None => e.title().to_string(),
                };
                if ui.add_enabled(!busy, egui::SelectableLabel::new(self.voice.ex == e, text)).clicked() && self.voice.ex != e {
                    pick = Some(e);
                }
            }
        });
        if let Some(e) = pick {
            self.voice.ex = e;
            self.voice.run = None;
            self.voice.routine.clear();
            self.voice.shift = 0;
        }
        let ex = self.voice.ex;
        let breath = ex == Exercise::Breath;
        let (mut start, mut stop, mut next) = (false, false, false);
        kit::block(ui, &th, ex.title(), ex.hint(), |ui| {
            ui.add_space(4.0);
            let v = &mut self.voice;
            match &v.run {
                Some(r) if breath => {
                    let secs = r.secs;
                    ui.horizontal(|ui| big_note(ui, &th, t("Segundos"), Some(one_decimal(secs)), th.accent));
                    ui.add(egui::ProgressBar::new((secs / 20.0).min(1.0)).desired_height(12.0).fill(th.accent));
                    if r.stage == Stage::Sing && secs < 0.3 {
                        ui.label(RichText::new(t("Coge aire… y suéltalo: «sssss»")).size(18.0).strong());
                    }
                }
                Some(r) => {
                    lane(ui, &th, r, TOLERANCES[v.strict], ex == Exercise::Echo && r.stage != Stage::Finished);
                    let el = r.since.elapsed().as_secs_f32();
                    match r.stage {
                        Stage::Listen => {
                            ui.label(RichText::new(t("🎵 Escucha…")).size(20.0).strong().color(th.dim));
                        }
                        Stage::Sing if el < r.lead => {
                            ui.label(RichText::new(tf("🎤 Prepárate… {}", &[(3 - (el / CLICK_S) as i32).max(1).to_string()])).size(20.0).strong().color(th.accent));
                        }
                        Stage::Sing => {
                            ui.label(RichText::new(t("🎤 ¡Canta!")).size(20.0).strong().color(th.accent));
                        }
                        Stage::Finished => {}
                    }
                }
                None => {
                    if !breath {
                        kit::note(ui, t("Primero suena la melodía; luego, tres golpes y te toca. Cántala con «la» o «aaa», en la octava que te sea cómoda."), th.dim);
                    }
                }
            }
            if let Some(r) = v.run.as_ref().filter(|r| r.stage == Stage::Finished) {
                run_result_ui(ui, r);
            }
            ui.add_space(4.0);
            kit::row(ui, |ui| {
                if busy {
                    stop = ui.add(egui::Button::new(t("⏹ Parar")).min_size(kit::fit(ui, [t("↻ Otra vez"), t("▶ Empezar"), t("⏹ Parar")]))).clicked();
                    return;
                }
                let done = v.run.is_some();
                if done && !v.routine.is_empty() {
                    let b = egui::Button::new(RichText::new(tf("Siguiente: {} ▶", &[v.routine[0].title().to_string()])).strong()).fill(th.accent.linear_multiply(0.45));
                    next = ui.add(b).clicked();
                }
                let b = egui::Button::new(RichText::new(if done { t("↻ Otra vez") } else { t("▶ Empezar") }).strong()).min_size(kit::fit(ui, [t("↻ Otra vez"), t("▶ Empezar"), t("⏹ Parar")]));
                start = ui.add(if done && !v.routine.is_empty() { b } else { b.fill(th.accent.linear_multiply(0.45)) }).clicked();
                if !breath && done {
                    if ui.button(t("⬆ Medio tono más agudo")).clicked() {
                        v.shift += 1;
                        start = true;
                    }
                    if ui.button(t("⬇ Medio tono más grave")).clicked() {
                        v.shift -= 1;
                        start = true;
                    }
                }
            });
        });
        // --- how
        if !breath {
            let range = self.voice_range();
            kit::block(ui, &th, t("Ajustes del ejercicio"), "", |ui| {
                ui.add_enabled_ui(!busy, |ui| {
                    let v = &mut self.voice;
                    kit::grid("voice_opts").show(ui, |ui| {
                        ui.label(t("Velocidad"));
                        ui.horizontal(|ui| {
                            for (i, n) in [t("Lenta"), t("Normal"), t("Rápida")].into_iter().enumerate() {
                                ui.selectable_value(&mut v.speed, i, n);
                            }
                        });
                        ui.end_row();
                        ui.label(t("Exigencia"));
                        ui.horizontal(|ui| {
                            for (i, n) in [t("Suave"), t("Normal"), t("Estricta")].into_iter().enumerate() {
                                ui.selectable_value(&mut v.strict, i, n).on_hover_text(tf("Da por buena una nota a menos de {} centésimas de semitono", &[format!("{:.0}", TOLERANCES[i])]));
                            }
                        });
                        ui.end_row();
                        ui.label(t("Empieza en"));
                        ui.horizontal(|ui| {
                            let root = ex.root_for(range) + v.shift;
                            if ui.add_enabled(root > voice::LOWEST, egui::Button::new("−")).clicked() {
                                v.shift -= 1;
                            }
                            ui.label(RichText::new(note(root as f32)).strong());
                            if ui.add_enabled(root + ex.span() < voice::HIGHEST, egui::Button::new("+")).clicked() {
                                v.shift += 1;
                            }
                        });
                        ui.end_row();
                    });
                    ui.checkbox(&mut v.guide, t("Oír la melodía también mientras canto (solo con auriculares)"));
                });
            });
        }
        if stop {
            self.voice.run = None;
            self.voice.routine.clear();
            self.voice.stop_sound();
        } else if next {
            self.voice_next_in_routine();
        } else if start {
            self.voice_start_ex(ex);
        }
    }

    // -------------------------------------------------------------- songs

    /// Read which notes the songs of the library go through, on their own thread.
    fn voice_scan_songs(&mut self) {
        let (tx, rx) = channel();
        let lib = self.library.clone();
        let list = self.library_list.clone();
        self.voice.songs_of = lib.clone();
        self.voice.songs = None;
        self.voice.songs_rx = Some(rx);
        std::thread::spawn(move || {
            let list = list.unwrap_or_else(|| crate::project::scan_library(&lib));
            let out: Vec<SongSpan> = list
                .into_iter()
                .filter(|e| e.has_audio)
                .filter_map(|e| {
                    let (text, _) = crate::textenc::read(&e.txt).ok()?;
                    let span = voice::span_of(&crate::song::Song::from_txt(&text).ok()?)?;
                    Some((e, span))
                })
                .collect();
            let _ = tx.send(out);
        });
    }

    fn voice_songs_ui(&mut self, ui: &mut egui::Ui) {
        let th = self.th;
        let Some(range) = self.voice_range() else {
            kit::notice(ui, th.accent, |ui| {
                kit::row(ui, |ui| {
                    ui.label(t("Primero hay que saber hasta dónde llega tu voz."));
                    if ui.button(t("👤 Ir a la prueba")).clicked() {
                        self.voice.tab = VoiceTab::Test;
                    }
                });
            });
            return;
        };
        if self.voice.songs_rx.is_none() && (self.voice.songs.is_none() || self.voice.songs_of != self.library) {
            self.voice_scan_songs();
        }
        if let Some(rx) = &self.voice.songs_rx {
            match rx.try_recv() {
                Ok(v) => {
                    self.voice.songs = Some(v);
                    self.voice.songs_rx = None;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {
                    ui.horizontal(|ui| {
                        ui.add(egui::Spinner::new());
                        ui.label(t("Mirando las notas de tus canciones…"));
                    });
                    ui.ctx().request_repaint_after(std::time::Duration::from_millis(150));
                    return;
                }
                Err(_) => {
                    self.voice.songs = Some(vec![]);
                    self.voice.songs_rx = None;
                }
            }
        }
        let list = self.voice.songs.take().unwrap_or_default();
        let mut rows: Vec<(&SongSpan, Fit, f32)> = list.iter().map(|s| (s, voice::fit(s.1, range))).map(|(s, (f, room))| (s, f, room)).collect();
        rows.sort_by(|a, b| a.1.cmp(&b.1).then(b.2.total_cmp(&a.2)).then_with(|| a.0 .0.artist.to_lowercase().cmp(&b.0 .0.artist.to_lowercase())));
        kit::row(ui, |ui| {
            let n = |f: Fit| rows.iter().filter(|r| r.1 == f).count();
            let mut only = self.voice.only;
            ui.selectable_value(&mut only, None, tf("Todas ({})", &[rows.len().to_string()]));
            for f in [Fit::Easy, Fit::Good, Fit::Hard, Fit::Out] {
                ui.selectable_value(&mut only, Some(f), format!("{} ({})", f.label(), n(f)));
            }
            if only != self.voice.only {
                self.voice.only = only;
                self.voice.songs_shown = SONGS_PAGE;
            }
            if ui.button("↻").on_hover_text(t("Volver a mirar la biblioteca")).clicked() {
                self.voice.songs_of = PathBuf::new();
            }
        });
        if let Some(f) = self.voice.only {
            rows.retain(|r| r.1 == f);
        }
        if rows.is_empty() {
            ui.label(RichText::new(t("No hay canciones aquí.")).color(th.dim));
        }
        let (mut sing, can) = (None, !self.busy() && !self.dirty);
        for ((e, span), f, _) in rows.iter().take(self.voice.songs_shown) {
            let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 38.0), Sense::hover());
            ui.painter().rect_filled(r, 8.0, th.panel);
            let mut row = ui.new_child(egui::UiBuilder::new().max_rect(r.shrink2(Vec2::new(10.0, 4.0))).layout(egui::Layout::right_to_left(egui::Align::Center)));
            if row.add_enabled(can, egui::Button::new(t("▶ Cantar"))).on_disabled_hover_text(t("Guarda o descarta antes los cambios de la canción del editor")).clicked() {
                sing = Some(e.clone());
            }
            let col = match f {
                Fit::Easy | Fit::Good => good(),
                Fit::Hard => warn(),
                Fit::Out => th.dim,
            };
            kit::pill(&mut row, f.label(), col);
            row.label(RichText::new(format!("{} – {}", note(span.0 as f32), note(span.1 as f32))).size(12.0).color(th.dim)).on_hover_text(t("De qué nota a qué nota va, tal como está escrita"));
            row.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| ui.add(egui::Label::new(format!("{} — {}", e.artist, e.title)).truncate()));
        }
        if rows.len() > self.voice.songs_shown && ui.button(tf("Ver más ({})", &[(rows.len() - self.voice.songs_shown).to_string()])).clicked() {
            self.voice.songs_shown += SONGS_PAGE;
        }
        if self.voice.songs_of == self.library {
            self.voice.songs = Some(list);
        }
        if let Some(e) = sing {
            self.voice.show = false;
            self.voice.stop_all();
            self.open_game();
            self.game.chosen = Some(e.clone());
            self.game_only(&e, false);
        }
    }

    // -------------------------------------------------------------- tuner

    fn voice_tuner_ui(&mut self, ui: &mut egui::Ui) {
        let th = self.th;
        let range = self.voice_range();
        // the last readings, so the name doesn't dance
        let mut near: Vec<f32> = self.voice.trail.iter().rev().take(8).filter_map(|p| p.midi).collect();
        near.sort_by(f32::total_cmp);
        let now = (near.len() >= 3).then(|| near[near.len() / 2]);
        kit::block(ui, &th, "", "", |ui| {
            if self.voice.mic.is_none() {
                ui.label(RichText::new(t("Enciende el micrófono para ver tu nota.")).color(th.dim));
            }
            ui.horizontal(|ui| {
                big_note(ui, &th, t("Cantas"), now.map(note), th.accent);
                ui.add_space(20.0);
                ui.vertical(|ui| {
                    ui.add_space(14.0);
                    let off = now.map(|m| (m - m.round()) * 100.0);
                    needle(ui, &th, off);
                    let (text, col) = match off {
                        None => (t("Canta una nota y mantenla"), th.dim),
                        Some(o) if o.abs() <= 12.0 => (t("✔ Afinada"), good()),
                        Some(o) if o < 0.0 => (t("Un poco baja: sube"), warn()),
                        Some(_) => (t("Un poco alta: baja"), warn()),
                    };
                    ui.label(RichText::new(text).strong().color(col));
                });
            });
            trail(ui, &th, &self.voice.trail, self.voice.seconds());
        });
        let mut play = None;
        kit::block(ui, &th, t("Piano"), t("Pulsa una tecla, escucha la nota y cántala."), |ui| {
            play = piano(ui, &th, range, now, None);
            if range.is_some() {
                kit::note(ui, t("La franja de color es hasta donde llega tu voz."), th.dim);
            }
        });
        if let Some(m) = play {
            self.voice.play(sound_of(&[(0.0, 1.6, m)], &[]));
        }
    }

    // -------------------------------------------------------------- progress

    fn voice_progress_ui(&mut self, ui: &mut egui::Ui) {
        let th = self.th;
        let name = self.voice_name();
        let log = &self.voice.log;
        let done: Vec<&Done> = log.done.iter().filter(|d| d.name == name).collect();
        let tests: Vec<&Profile> = log.tests.iter().filter(|p| p.name == name).collect();
        if done.is_empty() && tests.is_empty() {
            ui.label(RichText::new(t("Aún no hay nada apuntado. Haz la prueba o algún ejercicio y aquí verás cómo avanzas.")).color(th.dim));
            return;
        }
        let day = |at: u64| at / 86400;
        let today = day(now());
        let row = streak(done.iter().map(|d| day(d.at)).collect(), today);
        let week = done.iter().filter(|d| day(d.at) + 7 > today).count();
        let boxes = [(t("Días seguidos"), row.to_string()), (t("Ejercicios esta semana"), week.to_string()), (t("En total"), done.len().to_string())];
        ui.columns(boxes.len(), |c| {
            for (ui, (title, n)) in c.iter_mut().zip(boxes) {
                kit::frame(&th).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(RichText::new(n).size(26.0).strong().color(th.accent));
                    ui.label(RichText::new(title).color(th.dim));
                });
            }
        });
        ui.add_space(4.0);
        // --- the average of each day
        let mut days: Vec<(u64, f32, u32)> = vec![];
        for d in done.iter().filter(|d| d.ex != Exercise::Breath) {
            match days.iter_mut().find(|x| x.0 == day(d.at)) {
                Some(x) => {
                    x.1 += d.points as f32;
                    x.2 += 1;
                }
                None => days.push((day(d.at), d.points as f32, 1)),
            }
        }
        days.sort_unstable_by_key(|x| x.0);
        let pts: Vec<(String, f32)> = days.iter().rev().take(30).rev().map(|x| (stats::day_of(x.0 * 86400), x.1 / x.2 as f32)).collect();
        if !pts.is_empty() {
            kit::block(ui, &th, t("Afinación por día"), t("La media de tus ejercicios, de 0 a 100."), |ui| chart(ui, &th, &pts));
        }
        // --- each exercise
        if !done.is_empty() {
            kit::block(ui, &th, t("Por ejercicio"), "", |ui| {
                egui::Grid::new("voice_by_ex").num_columns(4).spacing([26.0, 8.0]).show(ui, |ui| {
                    for h in ["", t("Veces"), t("Mejor"), t("Últimas 5")] {
                        ui.label(RichText::new(h).small().color(th.dim));
                    }
                    ui.end_row();
                    for e in Exercise::ALL {
                        let v: Vec<&&Done> = done.iter().filter(|d| d.ex == e).collect();
                        if v.is_empty() {
                            continue;
                        }
                        let show = |x: f32| if e == Exercise::Breath { format!("{} s", one_decimal(x)) } else { format!("{x:.0}") };
                        let val = |d: &Done| if e == Exercise::Breath { d.secs } else { d.points as f32 };
                        let last: Vec<f32> = v.iter().rev().take(5).map(|d| val(d)).collect();
                        ui.label(e.title());
                        ui.label(v.len().to_string());
                        ui.label(RichText::new(show(v.iter().map(|d| val(d)).fold(0.0, f32::max))).strong().color(th.accent));
                        ui.label(show(last.iter().sum::<f32>() / last.len() as f32));
                        ui.end_row();
                    }
                });
            });
        }
        // --- the tests
        if !tests.is_empty() {
            kit::block(ui, &th, t("Tus pruebas"), "", |ui| {
                egui::Grid::new("voice_tests").num_columns(5).spacing([26.0, 8.0]).show(ui, |ui| {
                    for h in [t("Día"), t("Registro"), t("Aguante"), t("Firmeza"), t("Afinación")] {
                        ui.label(RichText::new(h).small().color(th.dim));
                    }
                    ui.end_row();
                    for p in tests.iter().rev().take(12) {
                        ui.label(stats::day_of(p.at));
                        ui.label(format!("{} – {}  ({})", note(p.lo), note(p.hi), (p.hi - p.lo).round()));
                        ui.label(format!("{} s", one_decimal(p.hold)));
                        ui.label(format!("±{:.0}", p.wander)).on_hover_text(t("Centésimas de semitono que se mueve la nota: cuanto menos, más firme"));
                        ui.label(format!("{} %", p.tune));
                        ui.end_row();
                    }
                });
            });
        }
        let label = if self.voice.confirm_wipe { t("🗑 ¿Seguro? Pulsa otra vez para borrarlo") } else { t("🗑 Borrar este progreso") };
        if ui.button(label).clicked() {
            if self.voice.confirm_wipe {
                self.voice.log.done.retain(|d| d.name != name);
                self.voice.log.tests.retain(|p| p.name != name);
                self.voice.log.save();
            }
            self.voice.confirm_wipe = !self.voice.confirm_wipe;
        }
    }
}

// ------------------------------------------------------------------ pieces

/// Something measured, and what it means.
struct Quality {
    title: &'static str,
    value: String,
    verdict: &'static str,
    good: bool,
    hint: &'static str,
}

fn qualities(p: &Profile) -> Vec<Quality> {
    let (breath, b_ok) = match p.hold {
        h if h >= 15.0 => (t("Muy bueno"), true),
        h if h >= 8.0 => (t("Normal"), true),
        _ => (t("A mejorar"), false),
    };
    let (firm, f_ok) = match p.wander {
        w if w <= 12.0 => (t("Muy firme"), true),
        w if w <= 25.0 => (t("Normal"), true),
        _ => (t("A mejorar"), false),
    };
    let (tune, t_ok) = match p.tune {
        80.. => (t("Muy buena"), true),
        55.. => (t("Normal"), true),
        _ => (t("A mejorar"), false),
    };
    let firm_hint = if p.drift <= -30.0 {
        t("Al final de la nota te vas hacia abajo: suele ser falta de aire.")
    } else if p.drift >= 30.0 {
        t("Al final de la nota te vas hacia arriba: suele ser tensión. Suelta los hombros y la mandíbula.")
    } else {
        t("Cuánto se mueve la nota mientras la aguantas. Cuanto menos, mejor.")
    };
    let tune_hint = if p.off <= -20.0 {
        t("Sueles quedarte un poco bajo: piensa la nota desde arriba y canta con más aire.")
    } else if p.off >= 20.0 {
        t("Sueles pasarte un poco: canta más flojo y sin empujar.")
    } else {
        t("Notas sueltas que has repetido bien, de oído.")
    };
    vec![
        Quality { title: t("Aire"), value: format!("{} s", one_decimal(p.hold)), verdict: breath, good: b_ok, hint: t("Lo que aguantas una nota. Para la mayoría de las canciones sobra con 8 segundos.") },
        Quality { title: t("Firmeza"), value: tf("±{} centésimas", &[format!("{:.0}", p.wander)]), verdict: firm, good: f_ok, hint: firm_hint },
        Quality { title: t("Afinación"), value: format!("{} %", p.tune), verdict: tune, good: t_ok, hint: tune_hint },
        match p.vibrato {
            Some((rate, depth)) => Quality { title: t("Vibrato"), value: tf("{} por segundo", &[one_decimal(rate)]), verdict: if depth <= 110.0 { t("Lo tienes") } else { t("Muy ancho") }, good: depth <= 110.0, hint: t("Una ondulación suave de la nota. Lo natural es entre 5 y 7 por segundo.") },
            None => Quality { title: t("Vibrato"), value: "—".into(), verdict: t("No hace falta"), good: true, hint: t("No se ha oído. Sale solo con el tiempo, cuando la voz está suelta; no lo fuerces.") },
        },
    ]
}

/// What to practise first, and why.
fn advice(p: &Profile) -> Vec<(&'static str, Exercise)> {
    let mut v = vec![];
    if p.hold < 8.0 || p.drift <= -30.0 {
        v.push((t("Para llegar con aire al final de las frases."), Exercise::Breath));
    }
    if p.wander > 25.0 {
        v.push((t("Para que las notas largas no tiemblen."), Exercise::Long));
    }
    if p.tune < 55 {
        v.push((t("Para reconocer la nota antes de cantarla."), Exercise::Echo));
    } else if p.tune < 80 {
        v.push((t("Para acertar los saltos a la primera."), Exercise::Leaps));
    }
    if p.hi - p.lo < 19.0 {
        v.push((t("Para ganar notas por arriba y por abajo, sin prisa."), Exercise::Arpeggio));
    }
    if v.is_empty() {
        v.push((t("Vas muy bien: toca ganar soltura."), Exercise::Agility));
        v.push((t("Y mantener lo que tienes."), Exercise::Scale));
    }
    v.truncate(3);
    v
}

/// A small title with something big under it.
fn big_note(ui: &mut egui::Ui, th: &Theme, title: &str, value: Option<String>, col: Color32) {
    ui.vertical(|ui| {
        ui.set_min_width(130.0);
        ui.label(RichText::new(title).color(th.dim));
        let empty = value.is_none();
        ui.label(RichText::new(value.unwrap_or_else(|| "—".into())).size(44.0).strong().color(if empty { th.dim } else { col }));
    });
}

/// How far from the note: −50 to +50 cents.
fn needle(ui: &mut egui::Ui, th: &Theme, off: Option<f32>) {
    let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width().clamp(120.0, 420.0), 22.0), Sense::hover());
    let p = ui.painter();
    let x = |c: f32| r.min.x + r.width() * (c + 50.0) / 100.0;
    p.rect_filled(r.shrink2(Vec2::new(0.0, 6.0)), 5.0, th.extreme);
    p.rect_filled(Rect::from_x_y_ranges(x(-12.0)..=x(12.0), r.min.y + 6.0..=r.max.y - 6.0), 3.0, good().gamma_multiply(0.45));
    if let Some(o) = off {
        let c = if o.abs() <= 12.0 { good() } else { warn() };
        p.circle_filled(Pos2::new(x(o.clamp(-50.0, 50.0)), r.center().y), 9.0, c);
    }
}

/// From Do2 to Do6, the keys a voice goes through.
const KEYS: std::ops::RangeInclusive<i32> = 36..=84;

/// A piano: the strip over it is the person's range, the key lit what is being sung, and the one
/// framed the note found. Returns the key clicked.
fn piano(ui: &mut egui::Ui, th: &Theme, range: Option<(f32, f32)>, now: Option<f32>, mark: Option<f32>) -> Option<i32> {
    let black = |m: i32| matches!(m.rem_euclid(12), 1 | 3 | 6 | 8 | 10);
    let whites = KEYS.filter(|m| !black(*m)).count() as f32;
    let (r, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width().min(900.0), 92.0), Sense::click());
    let w = r.width() / whites;
    let top = r.min.y + 10.0;
    let p = ui.painter();
    // where each key is
    let mut rects = vec![];
    let mut x = r.min.x;
    for m in KEYS {
        if black(m) {
            rects.push((m, Rect::from_min_size(Pos2::new(x - w * 0.3, top), Vec2::new(w * 0.6, 48.0))));
        } else {
            rects.push((m, Rect::from_min_size(Pos2::new(x, top), Vec2::new(w, r.max.y - top))));
            x += w;
        }
    }
    let is = |v: Option<f32>, m: i32| v.is_some_and(|v| v.round() as i32 == m);
    for pass in [false, true] {
        for (m, k) in rects.iter().filter(|(m, _)| black(*m) == pass) {
            let base = if pass { th.key_black } else { th.key_white };
            let fill = if is(now, *m) { th.accent } else { base };
            p.rect(k.shrink(0.5), 2.0, fill, Stroke::new(1.0_f32, Color32::from_gray(90)), egui::StrokeKind::Inside);
            if is(mark, *m) {
                p.rect_stroke(k.shrink(1.0), 2.0, Stroke::new(3.0_f32, th.accent), egui::StrokeKind::Inside);
            }
            if !pass && m.rem_euclid(12) == 0 {
                p.text(Pos2::new(k.center().x, k.max.y - 3.0), Align2::CENTER_BOTTOM, crate::song::midi_name(*m), FontId::proportional((w * 0.52).clamp(7.0, 11.0)), Color32::from_gray(70));
            }
        }
    }
    if let Some((lo, hi)) = range {
        let at = |v: f32| rects.iter().find(|k| k.0 == (v.round() as i32).clamp(*KEYS.start(), *KEYS.end())).map_or(r.min, |k| k.1.center());
        p.rect_filled(Rect::from_x_y_ranges(at(lo).x - w * 0.3..=at(hi).x + w * 0.3, r.min.y..=r.min.y + 7.0), 3.0, th.accent);
    }
    let at = resp.clicked().then(|| resp.interact_pointer_pos()).flatten()?;
    rects.iter().filter(|k| k.1.contains(at)).max_by_key(|k| black(k.0)).map(|k| k.0)
}

/// The last seconds of what has been sung, over the lines of the notes.
fn trail(ui: &mut egui::Ui, th: &Theme, pts: &VecDeque<Point>, now: f32) {
    let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 190.0), Sense::hover());
    let p = ui.painter_at(r);
    p.rect_filled(r, 8.0, th.extreme);
    let mut v: Vec<f32> = pts.iter().filter_map(|p| p.midi).collect();
    v.sort_by(f32::total_cmp);
    let mid = v.get(v.len() / 2).copied().unwrap_or(60.0).round();
    // an octave around what is being sung
    let (lo, hi) = (mid - 7.0, mid + 7.0);
    let y = |m: f32| r.max.y - 8.0 - (m - lo) / (hi - lo) * (r.height() - 16.0);
    for m in lo as i32..=hi as i32 {
        p.line_segment([Pos2::new(r.min.x + 44.0, y(m as f32)), Pos2::new(r.max.x, y(m as f32))], Stroke::new(1.0_f32, th.dim.gamma_multiply(0.18)));
        if (m - lo as i32) % 2 == 1 {
            p.text(Pos2::new(r.min.x + 8.0, y(m as f32)), Align2::LEFT_CENTER, crate::song::midi_name(m), FontId::proportional(11.0), th.dim);
        }
    }
    let x = |t: f32| r.max.x - 10.0 - (now - t) / TRAIL_S * (r.width() - 56.0);
    for q in pts {
        if let Some(m) = q.midi.filter(|m| *m > lo - 0.5 && *m < hi + 0.5) {
            let near = (m - m.round()).abs() <= 0.25;
            p.circle_filled(Pos2::new(x(q.t), y(m)), 2.2, if near { good() } else { warn() });
        }
    }
}

/// The notes to sing as bars, and over them what is being sung. `hidden`: by ear, without bars.
fn lane(ui: &mut egui::Ui, th: &Theme, run: &Run, tol: f32, hidden: bool) {
    let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 210.0), Sense::hover());
    let p = ui.painter_at(r);
    p.rect_filled(r, 8.0, th.extreme);
    let (Some(lo), Some(hi)) = (run.targets.iter().map(|g| g.midi).min(), run.targets.iter().map(|g| g.midi).max()) else { return };
    let pad = ((12 - (hi - lo)) / 2).max(3);
    let (lo, hi) = ((lo - pad) as f32, (hi + pad) as f32);
    let y = |m: f32| r.max.y - 10.0 - (m - lo) / (hi - lo) * (r.height() - 20.0);
    let h = ((r.height() - 20.0) / (hi - lo)).clamp(7.0, 18.0);
    let end = run.length().max(0.1);
    let x = |t: f32| r.min.x + 16.0 + t / end * (r.width() - 32.0);
    let el = run.since.elapsed().as_secs_f32();
    let head = match run.stage {
        Stage::Listen => Some(el),
        Stage::Sing => Some(el - run.lead),
        Stage::Finished => None,
    };
    for (i, g) in run.targets.iter().enumerate() {
        let b = Rect::from_x_y_ranges(x(g.t0) + 1.0..=x(g.t1) - 1.0, y(g.midi as f32) - h / 2.0..=y(g.midi as f32) + h / 2.0);
        if hidden {
            // only how many there are and when
            let b = Rect::from_x_y_ranges(b.x_range(), r.max.y - 14.0..=r.max.y - 8.0);
            p.rect_filled(b, 3.0, th.dim.gamma_multiply(0.35));
            continue;
        }
        let live = head.is_some_and(|t| t >= g.t0 && t < g.t1);
        let col = match run.results.get(i) {
            Some(n) if n.credit >= 0.6 => good(),
            Some(n) if n.credit >= 0.25 => warn(),
            Some(_) => th.dim,
            None if live && run.stage == Stage::Listen => th.accent,
            None => th.accent.gamma_multiply(0.45),
        };
        p.rect_filled(b, h / 2.0, col.gamma_multiply(if run.results.is_empty() { 1.0 } else { 0.55 }));
        if b.width() > 26.0 {
            p.text(Pos2::new(b.min.x + 6.0, b.min.y - 2.0), Align2::LEFT_BOTTOM, crate::song::midi_name(g.midi), FontId::proportional(11.0), th.dim);
        }
    }
    // what has been sung, in the octave of the notes
    if run.stage != Stage::Listen {
        for q in run.pts.iter().filter(|q| q.t >= -0.1 && q.t <= end + 0.3) {
            let (Some(m), Some(g)) = (q.midi, run.targets.iter().min_by(|a, b| far(a, q.t).total_cmp(&far(b, q.t)))) else { continue };
            // (in the test, while the note to repeat sounds, nothing counts)
            if far(g, q.t) > 0.3 {
                continue;
            }
            let off = voice::off_note(m, g.midi);
            let at = if hidden { (lo + hi) / 2.0 + voice::off_note(m, run.root) } else { g.midi as f32 + off };
            let col = if hidden { th.text } else if off.abs() * 100.0 <= tol { good() } else { warn() };
            p.circle_filled(Pos2::new(x(q.t), y(at)), 2.4, col);
        }
    }
    if let Some(t) = head.filter(|t| *t >= 0.0 && *t <= end) {
        p.line_segment([Pos2::new(x(t), r.min.y + 4.0), Pos2::new(x(t), r.max.y - 4.0)], Stroke::new(2.0_f32, th.text));
    }
}

/// How far in time a moment is from a note (0: inside it).
fn far(g: &Target, t: f32) -> f32 {
    (g.t0 - t).max(t - g.t1).max(0.0)
}

/// How the exercise went, in words.
fn run_result_ui(ui: &mut egui::Ui, r: &Run) {
    if r.ex == Some(Exercise::Breath) {
        let text = match r.secs {
            s if s >= 20.0 => t("¡Qué fuelle! Ahora prueba a que salga igual de flojo de principio a fin."),
            s if s >= 12.0 => t("Muy bien. Coge el aire abajo, hinchando la barriga y no el pecho, y ganarás algún segundo más."),
            _ => t("Suéltalo más despacio, como un neumático que pierde aire. Con unos días de práctica se nota mucho."),
        };
        ui.label(RichText::new(text).strong());
        return;
    }
    if r.results.iter().all(|n| n.off.is_none()) {
        ui.label(RichText::new(t("No se te ha oído. Acércate al micrófono o súbele la ganancia en Modo Juego → Jugadores.")).strong().color(warn()));
        return;
    }
    let (text, col) = match r.score {
        90.. => (t("¡Clavado!"), good()),
        70.. => (t("¡Muy bien!"), good()),
        45.. => (t("Vas por buen camino"), warn()),
        _ => (t("Con calma: escúchalo otra vez y canta más flojo"), warn()),
    };
    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new(r.score.to_string()).size(34.0).strong().color(col));
        ui.label(RichText::new(text).size(20.0).strong());
    });
    let off = usual_off(&r.results).unwrap_or(0.0);
    if off.abs() >= 20.0 {
        let c = [format!("{:.0}", off.abs())];
        ui.label(if off < 0.0 { tf("En general te quedas bajo unas {} centésimas: piensa la nota un poco más arriba.", &c) } else { tf("En general te pasas unas {} centésimas: canta más relajado.", &c) });
    }
    let worst = r.results.iter().zip(&r.targets).min_by(|a, b| a.0.credit.total_cmp(&b.0.credit));
    if let Some((n, g)) = worst.filter(|(n, _)| n.credit < 0.5) {
        let name = crate::song::midi_name(g.midi);
        ui.label(match n.off {
            None => tf("La que más se te ha resistido: {} (no se ha oído).", &[name]),
            Some(_) => tf("La que más se te ha resistido: {}.", &[name]),
        });
    }
}

/// A line with the average of each day.
fn chart(ui: &mut egui::Ui, th: &Theme, pts: &[(String, f32)]) {
    let (r, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 150.0), Sense::hover());
    let p = ui.painter_at(r);
    p.rect_filled(r, 8.0, th.extreme);
    let y = |v: f32| r.max.y - 12.0 - v / 100.0 * (r.height() - 24.0);
    for v in [0.0, 50.0, 100.0] {
        p.line_segment([Pos2::new(r.min.x + 36.0, y(v)), Pos2::new(r.max.x - 8.0, y(v))], Stroke::new(1.0_f32, th.dim.gamma_multiply(0.25)));
        p.text(Pos2::new(r.min.x + 28.0, y(v)), Align2::RIGHT_CENTER, format!("{v:.0}"), FontId::proportional(11.0), th.dim);
    }
    let step = (r.width() - 70.0) / (pts.len().max(2) - 1) as f32;
    let at: Vec<Pos2> = pts.iter().enumerate().map(|(i, (_, v))| Pos2::new(r.min.x + 48.0 + i as f32 * step, y(*v))).collect();
    p.add(egui::Shape::line(at.clone(), Stroke::new(2.0_f32, th.accent)));
    for a in &at {
        p.circle_filled(*a, 4.0, th.accent);
    }
    if let Some(m) = resp.hover_pos() {
        if let Some((i, _)) = at.iter().enumerate().min_by(|a, b| (a.1.x - m.x).abs().total_cmp(&(b.1.x - m.x).abs())) {
            resp.on_hover_text(format!("{}: {:.0}", pts[i].0, pts[i].1));
        }
    }
}

fn voice_tips_ui(ui: &mut egui::Ui, th: &Theme) {
    let mut list = |title: &str, items: &[&str]| {
        kit::block(ui, th, title, "", |ui| {
            for i in items {
                ui.horizontal_top(|ui| {
                    ui.label(RichText::new("•").color(th.accent));
                    ui.add(egui::Label::new(*i).wrap());
                });
            }
        });
    };
    list(
        t("Antes de cantar"),
        &[
            t("Calienta cinco minutos: tararea con la boca cerrada, haz «brrr» con los labios y sube y baja como una sirena, siempre flojo."),
            t("Bebe agua a sorbos, del tiempo, desde un rato antes."),
            t("De pie o sentado, pero con la espalda recta, los hombros sueltos y los pies en el suelo."),
        ],
    );
    list(
        t("Mientras cantas"),
        &[
            t("El aire se coge abajo: al respirar se hincha la barriga, no suben los hombros."),
            t("Abre bien la boca y suelta la mandíbula. Casi todo lo que cuesta arriba es tensión."),
            t("Para las notas agudas, menos fuerza y no más. Si tienes que gritar, baja una octava: en el juego puntúa igual (menos en la dificultad Estricto)."),
            t("Escucha primero y canta después. Afinar es, sobre todo, oír la nota antes de darla."),
        ],
    );
    list(
        t("Con el micrófono"),
        &[
            t("A unos dos dedos de la boca y siempre a la misma distancia. Sepáralo un poco en las notas fuertes."),
            t("Si el juego no reconoce tu voz, prueba en «Afinador y piano»: si ahí se ve la nota, el micrófono está bien."),
        ],
    );
    list(
        t("Cuida la voz"),
        &[
            t("Mejor diez minutos al día que dos horas el sábado."),
            t("Si duele, pica o te quedas ronco, para y descansa. Cantar no tiene que doler nunca."),
            t("Si la ronquera dura más de dos o tres semanas, ve al médico."),
        ],
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    fn profile() -> Profile {
        Profile { name: "Ana".into(), at: 1_797_552_000, lo: 50.25, hi: 74.5, hold: 9.5, wander: 14.0, drift: -5.0, vibrato: Some((5.5, 40.0)), tune: 72, off: -12.0 }
    }

    /// A voice singing `f(t)` from now on, as the microphone would give it, while the coach runs
    /// with its clock moved: the exercise goes by without waiting for it.
    fn sing(v: &mut VoiceCoach, from: f32, secs: f32, f: impl Fn(f32) -> Option<f32>) {
        let pts: Vec<Point> = (0..(secs * 100.0) as usize).map(|i| from + i as f32 * 0.01).map(|t| Point { t, midi: f(t), db: if f(t).is_some() { -20.0 } else { -80.0 } }).collect();
        v.take(&pts, 0.0, "Ana");
    }

    #[test]
    fn what_is_saved_comes_back() {
        let d = Done { name: "Ana".into(), at: 1_797_552_000, ex: Exercise::Echo, points: 81, secs: 0.0 };
        let log = VoiceLog { tests: vec![profile(), Profile { vibrato: None, ..profile() }], done: vec![d], path: None };
        let back = VoiceLog::from_json(&log.to_json());
        assert_eq!((&back.tests, &back.done), (&log.tests, &log.done));
        assert!(back.last_test("Ana").is_some() && back.last_test("Luis").is_none());
        // a broken or empty file is just an empty log
        assert!(VoiceLog::from_json("{oops").tests.is_empty() && VoiceLog::from_json("").done.is_empty());
    }

    #[test]
    fn days_in_a_row() {
        assert_eq!(streak(vec![], 100), 0);
        assert_eq!(streak(vec![100, 99, 99, 98, 95], 100), 3);
        // today hasn't been practised yet: the streak still stands
        assert_eq!(streak(vec![99, 98], 100), 2);
        assert_eq!(streak(vec![97, 96], 100), 0);
    }

    #[test]
    fn the_whole_test_gives_a_profile() {
        let mut v = VoiceCoach { test: Some(Test { step: Step::Low, pts: vec![], result: Profile::default(), held: false }), ..Default::default() };
        sing(&mut v, 0.0, 2.0, |t| Some(if t < 1.0 { 52.0 } else { 47.0 }));
        assert_eq!(v.test.as_ref().unwrap().extreme().map(f32::round), Some(47.0));
        v.test.as_mut().unwrap().result.lo = 47.0;
        v.start_step(Step::High);
        sing(&mut v, 3.0, 2.0, |t| Some(if t < 4.0 { 60.0 } else { 69.0 }));
        assert_eq!(v.test.as_ref().unwrap().extreme().map(f32::round), Some(69.0));
        v.test.as_mut().unwrap().result.hi = 69.0;
        v.start_step(Step::Hold);
        // nine seconds holding a note, and then silence
        v.zero = Instant::now().checked_sub(std::time::Duration::from_secs(40)).unwrap();
        sing(&mut v, 10.0, 9.0, |_| Some(57.0));
        let te = v.test.as_ref().unwrap();
        assert!(te.held && (te.result.hold - 9.0).abs() < 0.1 && te.result.wander < 2.0);
        // the last part, done by hand: five notes within reach
        let g = echo_notes((47.0, 69.0));
        assert!(g.len() == 5 && g.iter().all(|n| (47..=69).contains(&n.midi)));
        let r = [NoteResult { credit: 1.0, off: Some(-5.0) }; 5];
        v.finished(None, 100, 0.0, &r, "Ana");
        let p = v.log.last_test("Ana").unwrap();
        assert!(v.test.is_none() && p.lo == 47.0 && p.hi == 69.0 && p.tune == 100 && p.off == -5.0);
    }

    #[test]
    fn an_exercise_sung_well_is_written_down() {
        let mut v = VoiceCoach::default();
        let targets = Exercise::Five.targets(55, 0.5, 1);
        v.run = Some(Run { ex: Some(Exercise::Five), root: 55, stage: Stage::Sing, since: Instant::now(), targets: targets.clone(), lead: LEAD_S, pts: vec![], results: vec![], score: 0, secs: 0.0 });
        // it started ten seconds ago, and everything arrives now
        let ten = std::time::Duration::from_secs(10);
        v.zero = Instant::now().checked_sub(ten).unwrap();
        v.run.as_mut().unwrap().since = v.zero;
        sing(&mut v, 0.0, 9.5, |t| targets.iter().find(|g| t - LEAD_S >= g.t0 && t - LEAD_S < g.t1).map(|g| g.midi as f32 + 0.1));
        let r = v.run.as_ref().unwrap();
        assert!(r.stage == Stage::Finished && r.score >= 95, "{}", r.score);
        assert!(v.log.done.len() == 1 && v.log.done[0].points == r.score && v.log.done[0].name == "Ana");
        // in silence nothing is written down
        v.run.as_mut().unwrap().stage = Stage::Sing;
        v.run.as_mut().unwrap().pts.clear();
        sing(&mut v, 0.0, 9.5, |_| None);
        assert!(v.run.as_ref().unwrap().score == 0 && v.log.done.len() == 1);
    }

    #[test]
    fn the_notes_that_sound_are_the_right_ones() {
        let s = sound_of(&[(0.5, 1.5, 69)], &[0.0]);
        assert!(s.iter().all(|x| x.abs() <= 1.0));
        // heard by the same ear that listens to the singer (16 kHz)
        let low: Vec<f32> = (0..1024).map(|i| s[(0.8 * 44100.0) as usize + i * 441 / 160]).collect();
        let (m, _) = crate::mic::yin(&low);
        assert!((m.unwrap() - 69.0).abs() < 0.3, "{m:?}");
    }

    #[test]
    fn there_is_always_something_to_practise() {
        let weak = Profile { hold: 4.0, wander: 40.0, tune: 20, lo: 50.0, hi: 60.0, ..profile() };
        assert_eq!(advice(&weak).iter().map(|x| x.1).collect::<Vec<_>>(), [Exercise::Breath, Exercise::Long, Exercise::Echo]);
        let strong = Profile { hold: 20.0, wander: 5.0, tune: 95, ..profile() };
        assert!(!advice(&strong).is_empty());
        assert_eq!(qualities(&weak).iter().filter(|q| !q.good).count(), 3);
    }
}
