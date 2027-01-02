use crate::analysis::{self, AnalysisResult, AnalysisSettings, Progress};
use crate::audio::{self, AudioData};
use crate::player::Player;
use crate::song::{self, FormatVersion, Note, NoteKind, Song, SyllableLang};
use crate::tools::{self, Word};
use crate::i18n::{t, tf};
use crate::theme::{Theme, ThemeId};
use crate::config::Config;
use crate::files;
use egui::{Color32, Key, Pos2, Vec2};
use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver};
use std::sync::Arc;
use std::time::Instant;

mod editor;
mod assist;
mod extras;
mod timing;
mod history;
mod quality;
mod syllables;
mod safety;
mod fixes;
mod online;
mod library;
mod spelling;
mod lyricscheck;
mod pitchcheck;
mod cleanup;
mod transcribe;
mod convert;
mod prefs;
mod replace;
mod ghost;
mod singers;
mod game;
mod look;
mod kiosk;
mod stats;
mod medals;
mod gamemodes;
mod misses;
mod manager;
mod managerui;
mod batch;
mod undo;
mod collection;
mod phraselyrics;
mod tour;
mod finalcheck;
mod overview;
mod videosync;
mod scenes;
mod ytlinks;
mod romaji;
mod profile;
mod stems;
mod voicecoach;
mod setup;
mod notetools;
mod csvimport;
mod lyricsbox;
mod lyricfix;
mod insttracks;
mod installs;
mod toolswin;
mod aiabout;
mod notepanel;
mod kit;
mod manualwin;
mod foldpanels;
mod guide;
mod blockclone;
mod lyricsdraft;
#[cfg(test)]
mod apptests;
#[cfg(test)]
mod stress;
mod vinfo;
mod party;
mod randomrules;
pub(crate) use extras::MidiImport;
mod home;
mod listen;
pub(crate) use assist::AutoRun;
pub(crate) use listen::{Audition, Listen, Timbre};
mod ui;
mod win;
pub(crate) use win::Win;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Screen {
    Home,
    Editor,
    /// «Modo Juego»: just sing
    Game,
}

// ---------------------------------------------------------------- colours

const NOTE_BLUE: Color32 = Color32::from_rgb(64, 156, 255);
const NOTE_P2: Color32 = Color32::from_rgb(178, 110, 255);
const GOLD: Color32 = Color32::from_rgb(255, 200, 40);
const FREE: Color32 = Color32::from_rgb(140, 146, 160);
const RAP: Color32 = Color32::from_rgb(60, 200, 140);
const RAPG: Color32 = Color32::from_rgb(255, 150, 50);
const PITCH_CURVE: Color32 = Color32::from_rgb(255, 140, 60);

fn note_color(n: &Note) -> Color32 {
    match n.kind {
        NoteKind::Normal => {
            if n.player == 1 {
                NOTE_P2
            } else {
                NOTE_BLUE
            }
        }
        NoteKind::Golden => GOLD,
        NoteKind::Freestyle => FREE,
        NoteKind::Rap => RAP,
        NoteKind::RapGolden => RAPG,
    }
}

fn fmt_time(t: f64) -> String {
    let t = t.max(0.0);
    let m = (t / 60.0) as u32;
    let s = t - m as f64 * 60.0;
    format!("{:02}:{:05.2}", m, s)
}

/// How far the notes from `beat` on can really move by `d` beats: forward always; back only
/// until, for each singer, the first of them touches the end of the note before (or beat 0).
fn ripple_limit(notes: &[Note], beat: i32, d: i32) -> i32 {
    if d >= 0 {
        return if notes.iter().any(|n| n.start >= beat) { d } else { 0 };
    }
    let mut d = d;
    let mut any = false;
    for p in 0..=1u8 {
        let Some(first) = notes.iter().filter(|n| n.player == p && n.start >= beat).map(|n| n.start).min() else { continue };
        any = true;
        let before = notes.iter().filter(|n| n.player == p && n.start < beat).map(super::song::Note::end).max().unwrap_or(0);
        d = d.max((before - first).min(0));
    }
    if any { d } else { 0 }
}

#[cfg(test)]
mod ripple_tests {
    use super::*;

    fn note(start: i32, len: i32) -> Note {
        Note { start, len, pitch: 0, text: "la".into(), kind: NoteKind::Normal, line_break_after: false, player: 0 }
    }

    #[test]
    fn the_strip_stretches_and_cuts_without_overlapping() {
        let notes = vec![note(0, 4), note(10, 2), note(14, 2)];
        // stretch: always
        assert_eq!(ripple_limit(&notes, 10, 5), 5);
        // cut: only down to the end of the note before (4), so at most 6 back
        assert_eq!(ripple_limit(&notes, 10, -3), -3);
        assert_eq!(ripple_limit(&notes, 10, -20), -6);
        // already touching: it cannot go back
        let tight = vec![note(0, 10), note(10, 2)];
        assert_eq!(ripple_limit(&tight, 10, -1), 0);
        // nothing after that point
        assert_eq!(ripple_limit(&notes, 50, 2), 0);
        // from the first note: down to beat 0
        assert_eq!(ripple_limit(&notes, 0, -3), 0);
        assert_eq!(ripple_limit(&[note(5, 2)], 0, -9), -5);
    }
}

// ---------------------------------------------------------------- state

enum JobMsg {
    Audio(Result<AudioData, String>),
    Vocal(Result<AudioData, String>),
    Separated(Result<(AudioData, Option<AudioData>), String>),
    YtInstall(Result<(), String>),
    Lead(Result<(AudioData, Option<AudioData>), String>),
    KaraokeInstall(Result<(), String>),
    /// CREPE or WhisperX installed (or failed)
    ExtraInstall(Result<(), String>, &'static str),
    FfInstall(Result<(), String>),
    /// a model downloaded before it is needed
    ModelDone(Result<(), String>),
    YtDone(Result<(PathBuf, tools::YtInfo, tools::YtFiles), String>),
    NewProject(Result<(PathBuf, PathBuf, Option<PathBuf>, String, String), String>),
    Analysis(AnalysisResult),
    Whisper(Result<(Vec<String>, Vec<Word>), String>),
    GapTrack(analysis::PitchTrack),
    Transcript(Result<(Vec<String>, Vec<Word>), String>),
    Replaced(Result<(AudioData, Option<replace::SyncFound>), String>),
    VoicePitch(usize, analysis::PitchTrack, pitchcheck::PitchThen),
    InstGhosts(usize, Result<Vec<(String, analysis::PitchTrack, PathBuf)>, String>),
    Duet(Result<(Vec<Note>, Vec<Note>), String>),
    LibScan(Vec<quality::LibRow>),
    Lrc(Result<Vec<crate::net::LrcResult>, String>),
    Dict(Result<(String, Arc<crate::spell::Dictionary>), String>),
    /// profile exported or imported (true)
    Profile(Result<String, String>, bool),
    /// «Encajar las notas con la voz»
    Aligned(Option<replace::AlignFound>),
    VideoSync(Result<Option<replace::SyncFound>, String>),
    /// what was missing, downloaded from the links in the song's text
    YtFetched(ytlinks::YtFetched),
    /// «Pasar a letras latinas» finished
    Romanized(romaji::Romanized),
    /// «Separar instrumentos» finished
    Stems(stems::StemsResult),
}

struct Job {
    rx: Receiver<JobMsg>,
    progress: Arc<Progress>,
    label: &'static str,
    started: Instant,
    /// the song it works on (see `App::song_id`); None: a task that has nothing to do with it
    song: Option<u64>,
}

/// The task that loads a song's audio.
const LOADING: &str = "Cargando audio";

#[derive(Clone, Copy, PartialEq)]
struct View {
    scroll_beat: f64,
    px_per_beat: f32,
    /// MIDI at the top edge of the roll
    pitch_top: f32,
    px_per_semi: f32,
}

#[derive(Clone, Copy, PartialEq)]
enum DragMode {
    Move,
    ResizeL,
    ResizeR,
    Seek,
    Box,
    /// a syllable taken from its note to put it on another
    Lyric,
    /// Alt + drag on an empty place: every note from there on moves (a pause made longer or shorter)
    Ripple,
    /// Alt + Shift + drag: the whole song moves (its GAP changes)
    RippleAll,
}

struct Drag {
    mode: DragMode,
    origin: Pos2,
    origin_beat: f64,
    origin_midi: f32,
    orig: Vec<(usize, Note)>,
    /// for each note in `orig`: how far its start and its end can go without running over the
    /// notes of the same singer around it (when making it longer)
    limits: Vec<(i32, i32)>,
}

pub struct App {
    song: Song,
    audio: Option<Arc<AudioData>>,
    vocal: Option<Arc<AudioData>>,
    use_vocal: bool,
    listen_vocal: bool,
    analysis: Option<AnalysisResult>,
    settings: AnalysisSettings,
    tempo_override_on: bool,
    tempo_override_val: f64,
    auto_analyze: bool,
    skip_analyze_once: bool,
    auto_assign: bool,
    lyrics: String,
    syl_lang: SyllableLang,
    whisper_model: String,
    whisper_words: Vec<Word>,
    /// the words before «Ajustar las palabras a la voz», to undo it
    words_before_fit: Option<Vec<Word>>,
    has_whisper: bool,
    has_demucs: bool,
    instrumental: Option<Arc<AudioData>>,
    sep_ai: bool,
    sep_strength: f32,
    demucs_model: String,
    tool_log: tools::Log,
    show_tools: bool,
    /// the section of the tools window being shown
    tools_tab: toolswin::ToolsTab,
    show_about: bool,
    show_prefs: bool,
    /// the section of the preferences being shown
    prefs_tab: prefs::PrefsTab,
    /// «Reemplazar el audio»: what was found, waiting for the person to decide
    replace: Option<replace::ReplaceState>,
    /// another .txt drawn faintly over the map to compare with
    ghost: Option<ghost::Ghost>,
    /// height of the lyrics text box in step 3 (it scrolls inside)
    lyrics_box_h: f32,
    /// words glued after a «~» (note index, separate it?), see song::glued_after_hold
    glue_ticks: Vec<(usize, bool)>,
    /// size of the lyrics written over the notes in the map
    map_text_size: f32,
    show_log: bool,
    /// the log shows only the warnings and the errors
    log_trouble: bool,
    /// the section of the players and their microphones being shown
    players_tab: singers::PlayersTab,
    th: Theme,
    theme_id: ThemeId,
    screen: Screen,
    step: usize,
    library: PathBuf,
    library_list: Option<Vec<crate::project::SongEntry>>,
    library_filter: String,
    recents: Vec<PathBuf>,
    project_dir: Option<PathBuf>,
    yt_url: String,
    yt_video: bool,
    yt_cover: bool,
    yt_auth: tools::YtAuth,
    yt_adv: bool,
    has_ytdlp: bool,
    /// a song opened without its audio or video, but with YouTube links in its text
    yt_offer: Option<ytlinks::YtOffer>,
    has_ffmpeg: bool,
    /// Video formats the installed ffmpeg can't make.
    ff_missing: Vec<tools::VCodec>,
    /// Version and place of yt-dlp and ffmpeg for the Tools window (None until looked up).
    deps: std::sync::Arc<std::sync::Mutex<Option<[Option<tools::DepInfo>; 2]>>>,
    deps_asked: bool,
    /// The newest yt-dlp and ffmpeg published (looked up online once; None until then).
    deps_latest: std::sync::Arc<std::sync::Mutex<Option<[Option<String>; 2]>>>,
    deps_latest_asked: bool,
    /// What is being searched in the manual.
    manual_query: String,
    pub(crate) media: tools::MediaOpts,
    config: Config,
    selected: BTreeSet<usize>,
    history: history::History,
    checks: quality::CheckState,
    duet: quality::DuetSetup,
    libcheck: quality::LibCheck,
    player: Player,
    vol_audio: f32,
    vol_notes: f32,
    vol_click: f32,
    vol_voice: f32,
    vol_backing: f32,
    /// Backing vocals / choirs split from the voice.
    backing: Option<Arc<AudioData>>,
    /// The voice with choirs, kept to go back to it.
    voice_full: Option<Arc<AudioData>>,
    lead_ai: bool,
    lead_strength: f32,
    karaoke_model: String,
    has_karaoke: bool,
    has_crepe: bool,
    /// RMVPE installed (another AI to find the pitch)
    has_rmvpe: bool,
    has_whisperx: bool,
    /// how to find the pitch: "integrado" (built-in), "tiny" or "full" (CREPE models)
    pitch_engine: String,
    /// recognise lyrics with WhisperX instead of Whisper
    use_whisperx: bool,
    auto: Option<AutoRun>,
    auto_choirs: bool,
    auto_lyrics: bool,
    auto_on_create: bool,
    pending_auto: bool,
    show_manual: bool,
    /// «🐞 Informe para depurar»: the window, its text (made in the background) and how the
    /// window draws (only known here)
    show_debug: bool,
    debug_text: std::sync::Arc<std::sync::Mutex<Option<String>>>,
    debug_asked: bool,
    renderer_info: String,
    /// the last status line written to the debug log
    logged_status: String,
    midi_import: Option<MidiImport>,
    /// the players singing along (at least one), each with their own microphone
    singers: Vec<singers::Singer>,
    show_singers: bool,
    /// that window shows every player, not only the microphone of the editor
    singers_all: bool,
    /// downloads in the background, one after another
    installs: installs::Installs,
    /// «Modo Juego»: songs to sing, players' scores
    game: game::GameState,
    /// audio inputs last seen
    mic_inputs: Vec<crate::mic::InputDevice>,
    mic_inputs_read: bool,
    /// players taken off with the number of players: they come back as they were
    spare_singers: Vec<singers::Singer>,
    /// microphones being tried in the players window (several at once)
    mic_test: Vec<singers::MicTest>,
    /// simple interface: only the essential buttons
    simple: bool,
    /// notes marked «it's fine» so they're no longer flagged for review
    reviewed: std::collections::HashSet<fixes::ReviewKey>,
    mic_latency_ms: f32,
    sing_tolerance: f32,
    ultrastar_dir: Option<PathBuf>,
    preview: bool,
    preview_tex: Option<(PathBuf, egui::TextureHandle)>,
    tour: Option<usize>,
    guide: guide::Guide,
    anchors: std::collections::HashMap<&'static str, egui::Rect>,
    manual_chapter: usize,
    /// the section of that chapter to go to, when it has just been clicked
    manual_jump: Option<usize>,
    manual_size: f32,
    timbre: Timbre,
    tone_octave: i32,
    stereo_split: bool,
    pre_roll: f32,
    show_mixer: bool,
    /// the panels at the sides of the editor, hidden to leave room for the map
    left_folded: bool,
    right_folded: bool,
    lyric_shift_phrase: bool,
    /// the phrase's lyrics being written in the note panel: (which phrase, text)
    phrase_text: Option<((u8, i32, usize), String)>,
    /// mark in red the notes where the voice is silent
    mark_silent: bool,
    /// the «Revisión rápida» window
    tour_open: bool,
    final_check: finalcheck::FinalCheck,
    overview: overview::Overview,
    profile: profile::ProfileState,
    stems: stems::StemsState,
    /// «Entrenar la voz»
    voice: voicecoach::VoiceCoach,
    /// «Preparar el programa» (new installations)
    show_setup: bool,
    /// the notes copied with Ctrl+C (also in the system clipboard as text)
    note_clip: Vec<Note>,
    find: notetools::FindState,
    /// the phrase and syllable marked in step 3's lyrics box last time (to scroll to it when it changes)
    lyrics_here_last: Option<(usize, Option<usize>)>,
    /// the piece of text marked in step 3's lyrics box
    lyrics_sel: Option<String>,
    /// the lines of the box (counted as in lyric_spans) the marked text is on
    lyrics_sel_lines: Option<(usize, usize)>,
    clone_st: blockclone::CloneState,
    /// lines edited in the box go to their phrase at once
    lyrics_live: bool,
    /// the line being typed in (one undo step for it)
    lyrics_live_line: Option<usize>,
    /// the edge of the selected notes the ← → keys change (true: where it ends, false: where it
    /// starts), with the selection it was chosen for; None: the arrows move the notes
    arrow_edge: Option<(bool, Vec<usize>)>,
    /// the lyrics box is written again when the notes' syllables change
    lyrics_follow: bool,
    /// what the notes' syllables were last time (to notice a change)
    lyrics_sig: Option<u64>,
    /// the lyrics as the notes said them last time the box and the notes agreed (to know if the
    /// box has changes of its own that rewriting it from the notes would lose)
    lyrics_synced: Option<Vec<String>>,
    /// the singer the lyrics box belongs to (duets)
    lyrics_player: u8,
    /// the box as last kept on disk, and when
    draft_written: Option<String>,
    draft_at: Option<Instant>,
    /// the lyrics box had the keyboard last frame
    lyrics_focus: bool,
    /// the stretch pinned for listening (start beat, end beat, singer)
    listen_span: Option<(i32, i32, u8)>,
    safety: safety::Safety,
    brush: bool,
    show_words: bool,
    /// karaoke lyrics: the syllable being sung grows and shrinks back while it fills with colour
    lyric_zoom: bool,
    /// how the full-screen singing view looks
    look: look::Look,
    /// size of the whole interface (1.0 = normal); Ctrl + / Ctrl − / Ctrl 0 change it too
    ui_zoom: f32,
    /// tool windows open as windows of their own
    windows_apart: bool,
    ui_zoom_applied: bool,
    /// the kiosk or the singing screen is on, with a size of its own
    zoom_full: bool,
    /// the interface size was never chosen (first start): it may be made smaller to fit
    ui_zoom_auto: bool,
    /// frames left before checking that the window fits on the screen (0 = done)
    fit_check: u8,
    /// width of the buttons at the right end of the top bar (measured every frame)
    top_right_w: f32,
    /// re-analysing a song that already has notes keeps its #BPM and GAP
    keep_grid: bool,
    /// the grid the running analysis has to use (set when it starts)
    analysis_grid: Option<(f64, f64)>,
    phrase_review: fixes::PhraseReview,
    audition: Option<Audition>,
    audition_loop: bool,
    audition_on_change: bool,
    last_listen: Listen,
    /// how the map follows the playback cursor: 0 = it doesn't, 1 = page by page, 2 = continuous
    /// (the cursor stays at 20 % of the map and the notes scroll under it)
    follow: u8,
    /// the person scrolled the map while it played: stop following until play is pressed again
    follow_hold: bool,
    view: View,
    /// the map split in two views (top and bottom), each with its own place and zoom
    split_view: bool,
    /// the bottom view while the map is split
    view2: View,
    /// how much of the height the top view takes (0.2..0.8)
    split_frac: f32,
    /// «notas usadas / todo el mapa» asked in the bottom view
    vfit2: Option<bool>,
    /// views that stay where they are (don't follow the playback nor jump): [top, bottom]
    view_pins: [bool; 2],
    /// the top view as it was drawn (to know when something else moved it)
    last_view1: Option<View>,
    /// which view is being drawn (0 top, 1 bottom)
    drawing_pane: u8,
    /// the view last clicked (0 top, 1 bottom): a line of the lyrics box takes that one there
    last_pane: u8,
    /// clicking a line of the lyrics box takes the map (and the play line) to it
    lyrics_jump: bool,
    /// where the copied notes go with Ctrl+V: the beat clicked on an empty place of the map
    paste_mark: Option<i32>,
    /// the beat under the pointer, if it is over the map (either view)
    map_hover_beat: Option<f64>,
    fit_pending: bool,
    /// Vertical fit waiting for the editor's size: Some(true) = only the notes used, Some(false) = every note.
    vfit: Option<bool>,
    /// Height of the note map in pixels (last frame).
    roll_h: f32,
    drag: Option<Drag>,
    job: Option<Job>,
    /// changes each time another song takes the place of the one in the editor
    song_id: u64,
    /// the audio of the song just opened, to load when the task running ends
    audio_waiting: Option<PathBuf>,
    status: String,
    txt_path: Option<PathBuf>,
    cover_src: Option<PathBuf>,
    background_src: Option<PathBuf>,
    video_src: Option<PathBuf>,
    format: FormatVersion,
    tap_mode: bool,
    tap_start: Option<f64>,
    tap_index: usize,
    tempo_taps: Vec<Instant>,
    active_player: u8,
    ctx_note: Option<usize>,
    screenshot: Option<PathBuf>,
    frames: u32,
    shot_sent: bool,
    dirty: bool,
    /// the song and lyrics as last opened or saved (to know if there is anything new to save)
    saved_as: Option<(Song, String)>,
    show_help: bool,
    bpm_edit: f64,
    inspector_undo_for: Option<usize>,
    lrc: online::LrcState,
    update: online::UpdateState,
    pv: online::PreviewVideo,
    libview: library::LibraryView,
    spell: spelling::SpellState,
    lyrics_check: lyricscheck::LyricsCheckState,
    voice_pitch: Option<(usize, analysis::PitchTrack)>,
    inst_ghosts: Option<insttracks::InstGhosts>,
    pitch_colors: bool,
    score_state: pitchcheck::ScoreState,
    cleanup: cleanup::CleanupState,
    transcribe: transcribe::TranscribeState,
    converter: convert::ConverterState,
    manager: manager::ManagerState,
    /// karaoke: play the music without the voice (the instrumental from «Aislar voz»)
    karaoke: bool,
}

impl App {
    pub fn new(cc: &eframe::CreationContext, screenshot: Option<PathBuf>, open: Option<PathBuf>) -> App {
        let mut config = Config::load();
        // new defaults for downloads: MP3 audio, AVC (x264) video in MP4 (applied once over older choices)
        if config.get("formatos_v2") != Some("1") {
            config.set("formato_video", "h264");
            config.set("contenedor_video", "mp4");
            config.set("formato_audio", "mp3");
            config.set("formatos_v2", "1");
            config.save();
        }
        // the lyrics started at 200 %, too much: those who never changed it get the new size (once)
        if config.get("letra_v2") != Some("1") {
            if let Some(mut l) = config.get("aspecto_canto").map(|s| look::Look::from_config(Some(s))).filter(|l| l.lyrics == 2.0) {
                l.lyrics = look::Look::default().lyrics;
                config.set("aspecto_canto", l.to_config());
            }
            config.set("letra_v2", "1");
            config.save();
        }
        crate::i18n::set_lang(config.get("idioma").and_then(crate::i18n::lang_from_code).unwrap_or_else(crate::i18n::system_lang));
        crate::song::set_notation(config.get("notacion").and_then(|k| crate::song::NOTATION_KEYS.iter().position(|x| *x == k)).unwrap_or(crate::song::NOTATION_AUTO));
        tools::set_ai_device(tools::AiDevice::from_key(config.get("ia_dispositivo").unwrap_or("")));
        let theme_id = ThemeId::from_key(config.get("tema").unwrap_or(""));
        let th = crate::theme::theme(theme_id);
        crate::theme::apply(&cc.egui_ctx, &th);
        // the normal font has no arrows (← → ↑ ↓ showed as boxes): take them from the
        // monospace one that egui already brings
        let mut fonts = egui::FontDefinitions::default();
        if let Some(list) = fonts.families.get_mut(&egui::FontFamily::Proportional) {
            list.push("Hack".to_owned());
        }
        // Japanese, Korean and Chinese lyrics: borrow a font from the system (none is bundled,
        // they are very big), as the last choice for the letters the others don't have
        for (k, (data, index)) in crate::theme::cjk_fonts().into_iter().enumerate() {
            let name = format!("cjk{k}");
            let mut fd = egui::FontData::from_owned(data);
            fd.index = index;
            fonts.font_data.insert(name.clone(), std::sync::Arc::new(fd));
            for fam in [egui::FontFamily::Proportional, egui::FontFamily::Monospace] {
                if let Some(list) = fonts.families.get_mut(&fam) {
                    list.push(name.clone());
                }
            }
        }
        cc.egui_ctx.set_fonts(fonts);
        cc.egui_ctx.all_styles_mut(|s| {
            s.spacing.item_spacing = Vec2::new(8.0, 6.0);
            s.spacing.button_padding = Vec2::new(8.0, 4.0);
        });

        let mut app = App {
            song: Song::default(),
            audio: None,
            vocal: None,
            use_vocal: true,
            listen_vocal: false,
            analysis: None,
            settings: AnalysisSettings {
                strictness: config.get_f32("filtro_notas", 0.4),
                bpm_multiplier: match config.get_f32("resolucion", analysis::DEFAULT_BPM_MULTIPLIER as f32) as i32 {
                    m @ (1 | 2 | 4 | 8) => m as f64,
                    _ => analysis::DEFAULT_BPM_MULTIPLIER,
                },
                ..AnalysisSettings::default()
            },
            tempo_override_on: false,
            tempo_override_val: 120.0,
            auto_analyze: matches!(config.get("al_abrir"), Some("todo") | Some("notas")),
            skip_analyze_once: false,
            auto_assign: true,
            lyrics: String::new(),
            syl_lang: SyllableLang::Spanish,
            whisper_model: config.get("modelo_whisper").unwrap_or("small").to_string(),
            whisper_words: vec![],
            words_before_fit: None,
            has_whisper: tools::find_tool("whisper").is_some(),
            has_demucs: tools::find_tool("demucs").is_some(),
            instrumental: None,
            sep_ai: tools::find_tool("demucs").is_some(),
            sep_strength: config.get_f32("fuerza_aislado", 0.5),
            demucs_model: config.get("modelo_demucs").unwrap_or("htdemucs").to_string(),
            tool_log: Arc::new(std::sync::Mutex::new(vec![])),
            show_tools: false,
            tools_tab: Default::default(),
            show_about: false,
            show_prefs: false,
            prefs_tab: Default::default(),
            replace: None,
            ghost: None,
            lyrics_box_h: 220.0,
            glue_ticks: vec![],
            map_text_size: config.get_f32("tamano_letra_mapa", 12.0).clamp(8.0, 28.0),
            show_log: false,
            log_trouble: false,
            players_tab: Default::default(),
            th,
            theme_id,
            screen: Screen::Home,
            step: 0,
            library: config.get("biblioteca").map(PathBuf::from).unwrap_or_else(crate::project::default_library),
            library_list: None,
            library_filter: String::new(),
            recents: config
                .get("recientes")
                .map(|r| r.split('|').filter(|x| !x.is_empty()).map(PathBuf::from).filter(|p| p.exists()).collect())
                .unwrap_or_default(),
            project_dir: None,
            yt_url: String::new(),
            yt_video: true,
            yt_cover: true,
            yt_auth: tools::YtAuth {
                browser: config.get("yt_cookies_navegador").unwrap_or("").to_string(),
                cookies_file: config.get("yt_cookies_archivo").unwrap_or("").to_string(),
                po_token: config.get("yt_po_token").unwrap_or("").to_string(),
            },
            yt_adv: false,
            has_ytdlp: tools::find_ytdlp().is_some(),
            yt_offer: None,
            has_ffmpeg: tools::has_ffmpeg(),
            ff_missing: tools::missing_encoders(),
            deps: Default::default(),
            deps_asked: false,
            deps_latest: Default::default(),
            deps_latest_asked: false,
            manual_query: String::new(),
            media: tools::MediaOpts {
                vcodec: tools::VCodec::from_key(config.get("formato_video").unwrap_or("h264")),
                container: tools::Container::from_key(config.get("contenedor_video").unwrap_or("mp4")),
                acodec: tools::ACodec::from_key(config.get("formato_audio").unwrap_or("mp3")),
                max_height: config.get("altura_video").and_then(|h| h.parse().ok()).unwrap_or(1080),
                abitrate: config.get("bitrate_audio").and_then(|h| h.parse().ok()).unwrap_or(0),
                vbitrate: config.get("bitrate_video").and_then(|h| h.parse().ok()).unwrap_or(0),
            },
            selected: BTreeSet::new(),
            history: Default::default(),
            checks: Default::default(),
            duet: Default::default(),
            libcheck: Default::default(),
            player: Player::default(),
            vol_audio: config.get_f32("vol_cancion", 0.9),
            vol_notes: config.get_f32("vol_tonos", 0.35),
            vol_click: config.get_f32("vol_clic", 0.0),
            vol_voice: config.get_f32("vol_voz", 0.0),
            vol_backing: config.get_f32("vol_coros", 0.0),
            backing: None,
            voice_full: None,
            lead_ai: config.get("coros_ia") == Some("1"),
            lead_strength: config.get_f32("fuerza_coros", 0.5),
            karaoke_model: config.get("modelo_coros").unwrap_or(tools::KARAOKE_MODELS[0].0).to_string(),
            has_karaoke: tools::find_tool("audio-separator").is_some(),
            has_crepe: tools::has_crepe(),
            has_rmvpe: tools::has_rmvpe(),
            has_whisperx: tools::find_whisperx().is_some(),
            pitch_engine: config.get("deteccion_tono").unwrap_or("integrado").to_string(),
            use_whisperx: config.get("whisperx") == Some("1"),
            auto: None,
            auto_choirs: config.get("auto_coros") != Some("0"),
            auto_lyrics: config.get("auto_letra") != Some("0"),
            auto_on_create: config.get("al_abrir") == Some("todo"),
            pending_auto: false,
            show_manual: false,
            show_debug: false,
            debug_text: Default::default(),
            debug_asked: false,
            renderer_info: renderer_info(cc),
            logged_status: String::new(),
            midi_import: None,
            singers: singers::singers_from_config(config.get("jugadores"), config.get("microfono").unwrap_or("")),
            show_singers: false,
            singers_all: false,
            installs: Default::default(),
            game: game::GameState {
                difficulty: game::Difficulty::from_index(config.get_f32("dificultad_juego", 1.0) as usize),
                tones: config.get("tonos_juego") == Some("1"),
                from_start: config.get("juego_desde_inicio") != Some("0"),
                short: config.get("juego_cortas") == Some("1"),
                duel: config.get("juego_duelo") == Some("1"),
                volume: config.get_f32("volumen_juego", 0.8).clamp(0.0, 1.0),
                kiosk: config.get("juego_kiosko") == Some("1"),
                source: config.get("carpeta_juego").filter(|s| !s.is_empty()).map(PathBuf::from).filter(|p| p.is_dir()),
                kv: kiosk::KioskView::from_config(&config),
                stats: stats::Stats::load(),
                party: party::Party::from_config(&config),
                random: randomrules::RandomRules::from_config(&config, "azar"),
                modes: gamemodes::Modes::from_config(&config),
                pad: if screenshot.is_none() { kiosk::PadState::start(&cc.egui_ctx) } else { Default::default() },
                ..Default::default()
            },
            mic_inputs: vec![],
            mic_inputs_read: false,
            spare_singers: singers::read_singers(config.get("jugadores_guardados"), singers::MAX_SPARE),
            mic_test: Vec::new(),
            simple: config.get("modo_interfaz") == Some("sencillo"),
            reviewed: Default::default(),
            mic_latency_ms: config.get_f32("retardo_micro", 120.0),
            sing_tolerance: config.get_f32("tolerancia_canto", 1.0),
            ultrastar_dir: config.get("carpeta_ultrastar").filter(|s| !s.is_empty()).map(PathBuf::from),
            preview: false,
            preview_tex: None,
            tour: if config.get("recorrido_visto") == Some("1") || screenshot.is_some() { None } else { Some(0) },
            guide: Default::default(),
            anchors: Default::default(),
            manual_chapter: 0,
            manual_jump: None,
            manual_size: manualwin::saved_size(&config),
            timbre: Timbre::from_key(config.get("sonido_tonos").unwrap_or("organo")),
            tone_octave: config.get("octava_tonos").and_then(|v| v.parse().ok()).unwrap_or(0),
            stereo_split: config.get("estereo_separado") == Some("1"),
            pre_roll: config.get_f32("antes_de_nota", 0.5),
            show_mixer: config.get("mezcla_abierta") == Some("1"),
            left_folded: config.get("panel_izquierdo") == Some("0"),
            right_folded: config.get("panel_derecho") == Some("0"),
            lyric_shift_phrase: false,
            phrase_text: None,
            mark_silent: true,
            tour_open: false,
            final_check: Default::default(),
            overview: Default::default(),
            profile: Default::default(),
            stems: Default::default(),
            voice: Default::default(),
            show_setup: Self::setup_wanted(&config) && screenshot.is_none(),
            note_clip: vec![],
            find: Default::default(),
            lyrics_here_last: None,
            lyrics_sel: None,
            lyrics_sel_lines: None,
            clone_st: Default::default(),
            lyrics_live: true,
            lyrics_live_line: None,
            arrow_edge: None,
            lyrics_follow: true,
            lyrics_sig: None,
            lyrics_synced: None,
            lyrics_player: 0,
            draft_written: None,
            draft_at: None,
            lyrics_focus: false,
            listen_span: None,
            brush: false,
            show_words: config.get("palabras_en_onda") != Some("0"),
            lyric_zoom: config.get("letra_zoom") != Some("0"),
            look: look::Look::from_config(config.get("aspecto_canto")),
            ui_zoom: config.get_f32("tamano_interfaz", 1.0).clamp(0.6, 2.5),
            windows_apart: config.get("ventanas_aparte") != Some("0"),
            ui_zoom_applied: false,
            zoom_full: false,
            ui_zoom_auto: config.get("tamano_interfaz").is_none(),
            fit_check: 4,
            top_right_w: 420.0,
            keep_grid: config.get("mantener_bpm") != Some("0"),
            analysis_grid: None,
            phrase_review: Default::default(),
            safety: safety::Safety { recovery: if screenshot.is_none() { safety::find_recovery() } else { None }, ..Default::default() },
            audition: None,
            audition_loop: false,
            audition_on_change: true,
            last_listen: Listen::Both,
            follow: match config.get("seguir_cursor") {
                Some("0") => 0,
                Some("2") => 2,
                _ => 1,
            },
            follow_hold: false,
            view: View { scroll_beat: -8.0, px_per_beat: 14.0, pitch_top: 80.0, px_per_semi: 14.0 },
            split_view: false,
            view2: View { scroll_beat: -8.0, px_per_beat: 14.0, pitch_top: 80.0, px_per_semi: 14.0 },
            split_frac: 0.5,
            vfit2: None,
            view_pins: [false, true],
            last_view1: None,
            drawing_pane: 0,
            last_pane: 0,
            lyrics_jump: config.get("caja_salta_al_mapa") != Some("0"),
            paste_mark: None,
            map_hover_beat: None,
            fit_pending: true,
            vfit: None,
            roll_h: 400.0,
            drag: None,
            job: None,
            song_id: 0,
            audio_waiting: None,
            status: t("Listo").into(),
            txt_path: None,
            cover_src: None,
            background_src: None,
            video_src: None,
            format: FormatVersion::Classic,
            tap_mode: false,
            tap_start: None,
            tap_index: 0,
            tempo_taps: vec![],
            active_player: 0,
            ctx_note: None,
            screenshot,
            frames: 0,
            shot_sent: false,
            dirty: false,
            saved_as: None,
            show_help: false,
            bpm_edit: 300.0,
            inspector_undo_for: None,
            lrc: online::LrcState { align_to_voice: true, ..Default::default() },
            update: Default::default(),
            pv: Default::default(),
            libview: library::LibraryView {
                to_utf8: true,
                sort: kiosk::KSort::from_config(&config, "orden_biblioteca"),
                hidden: config.get("canciones_quitadas").unwrap_or("").split('|').filter(|s| !s.is_empty()).map(PathBuf::from).collect(),
                ..Default::default()
            },
            spell: Default::default(),
            lyrics_check: Default::default(),
            voice_pitch: None,
            inst_ghosts: None,
            pitch_colors: config.get("colores_afinacion") != Some("0"),
            score_state: pitchcheck::ScoreState { show: false, level: 1 },
            cleanup: Default::default(),
            transcribe: Default::default(),
            converter: Default::default(),
            manager: manager::ManagerState {
                pl_chosen: config.get("carpeta_listas").filter(|s| !s.is_empty()).map(PathBuf::from),
                col_w: manager::col_widths_from_text(config.get("anchos_gestor").unwrap_or_default()),
                ..Default::default()
            },
            karaoke: false,
            config,
        };
        tools::set_yt_auth(app.yt_auth.clone());
        app.start_update_check(false);
        match open {
            Some(p) if p.extension().map(|e| e.eq_ignore_ascii_case("txt")).unwrap_or(false) => app.open_txt_path(p),
            Some(p) if p.extension().map(|e| ["mid", "midi", "kar"].iter().any(|x| e.eq_ignore_ascii_case(x))).unwrap_or(false) => app.open_midi(p),
            Some(p) => app.start_load_audio(p),
            None => {}
        }
        app
    }

    // ------------------------------------------------------------ jobs

    fn busy(&self) -> bool {
        self.job.is_some() || self.installs.alone()
    }

    /// A task on the song in the editor: if another one is opened meanwhile, its result is dropped.
    fn spawn_job<F>(&mut self, label: &'static str, f: F)
    where
        F: FnOnce(&Progress) -> JobMsg + Send + 'static,
    {
        self.run_job(label, Some(self.song_id), f);
    }

    /// A task that has nothing to do with the song in the editor.
    fn spawn_free_job<F>(&mut self, label: &'static str, f: F)
    where
        F: FnOnce(&Progress) -> JobMsg + Send + 'static,
    {
        self.run_job(label, None, f);
    }

    fn run_job<F>(&mut self, label: &'static str, song: Option<u64>, f: F)
    where
        F: FnOnce(&Progress) -> JobMsg + Send + 'static,
    {
        let (tx, rx) = channel();
        let progress = Progress::new();
        let p2 = progress.clone();
        std::thread::spawn(move || {
            let msg = f(&p2);
            let _ = tx.send(msg);
        });
        crate::debug::log(format!("tarea: {label}"));
        self.job = Some(Job { rx, progress, label, started: Instant::now(), song });
        self.status = format!("{}…", t(label));
    }

    fn poll_job(&mut self) {
        let Some(j) = &self.job else { return };
        let msg = match j.rx.try_recv() {
            Ok(m) => {
                crate::debug::log(format!("tarea terminada: {} ({:.1} s)", j.label, j.started.elapsed().as_secs_f32()));
                Some(m)
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => return,
            Err(_) => {
                crate::debug::log(format!("tarea interrumpida: {} (mira «Último fallo» en el informe)", j.label));
                None
            }
        };
        let old = j.song.is_some_and(|s| s != self.song_id);
        self.job = None;
        match msg {
            Some(_) if old => {}
            Some(m) => self.job_done(m),
            None => {
                // it broke halfway: nothing that was waiting for it goes on
                (self.pending_auto, self.skip_analyze_once) = (false, false);
                self.analysis_grid = None;
                self.auto_failed();
                self.status = t("La tarea se interrumpió").into();
            }
        }
        // a song opened meanwhile was waiting to load its audio
        if self.job.is_none() {
            if let Some(a) = self.audio_waiting.take() {
                self.load_song_audio(a);
            }
        }
    }

    /// What a finished task (or a download) leaves ready.
    fn job_done(&mut self, msg: JobMsg) {
        match msg {
            JobMsg::ModelDone(_) => {}
            JobMsg::Audio(Ok(a)) => {
                let name = a.file_name();
                let from_txt = self.skip_analyze_once;
                if !from_txt {
                    self.song.audio_file = name.clone();
                    if self.song.title.is_empty() || self.song.title == "Asturias, patria querida" {
                        let stem = name.rsplit_once('.').map(|x| x.0).unwrap_or(&name).to_string();
                        if let Some((ar, ti)) = stem.split_once(" - ") {
                            self.song.artist = ar.trim().into();
                            self.song.title = ti.trim().into();
                        } else {
                            self.song.title = stem;
                            if self.song.artist == t("Tradicional") {
                                self.song.artist.clear();
                            }
                        }
                    }
                }
                self.status = tf("Audio cargado: {} ({}, {} Hz)", &[(name), (fmt_time(a.duration())), (a.sr).to_string()]);
                self.audio = Some(Arc::new(a));
                self.vocal = None;
                self.voice_full = None;
                self.backing = None;
                self.instrumental = None;
                self.analysis = None;
                self.player.stop();
                if self.pending_auto && !from_txt {
                    self.pending_auto = false;
                    self.start_auto();
                } else if self.auto_analyze && !from_txt {
                    self.start_analysis();
                } else if from_txt && self.pitch_colors && !self.song.notes.is_empty() && !self.in_game() {
                    // a finished song: listen to the voice so each note shows whether it matches
                    self.listen_voice(pitchcheck::PitchThen::Nothing, false);
                }
                self.pending_auto = false;
                self.skip_analyze_once = false;
            }
            JobMsg::Audio(Err(e)) | JobMsg::Vocal(Err(e)) => {
                self.skip_analyze_once = false;
                self.pending_auto = false;
                self.auto_failed();
                self.status = tf("Error: {}", std::slice::from_ref(&(e)));
            }
            JobMsg::Separated(Ok((v, inst))) => {
                self.status = t("Voz aislada. Se usará al analizar; pulsa «Analizar audio».").into();
                self.vocal = Some(Arc::new(v));
                self.instrumental = inst.map(Arc::new);
                self.voice_full = None;
                self.backing = None;
                self.use_vocal = true;
                if self.auto.is_some() {
                    self.auto_next();
                } else if self.auto_analyze {
                    self.start_analysis();
                }
            }
            JobMsg::Separated(Err(e)) => {
                self.status = tf("Error: {}", std::slice::from_ref(&(e)));
                self.show_log = true;
                self.auto_failed();
            }
            JobMsg::Lead(Ok((lead, backing))) => {
                self.lead_done(lead, backing);
                if self.auto.is_some() {
                    self.auto_next();
                } else if self.auto_analyze {
                    self.start_analysis();
                }
            }
            JobMsg::Lead(Err(e)) => {
                self.status = tf("Error: {}", std::slice::from_ref(&(e)));
                self.show_log = true;
                // the automatic mode can go on with the full voice
                if self.auto.is_some() {
                    self.auto_next();
                }
            }
            JobMsg::ExtraInstall(r, what) => {
                self.refresh_ai_tools();
                match r {
                    Ok(()) => {
                        if what == "demucs" {
                            self.sep_ai = true;
                            self.status = t("Demucs instalado: ya puedes aislar la voz").into();
                        } else if what == "whisper" {
                            self.status = t("Whisper instalado: ya puedes reconocer la letra").into();
                        } else if what == "crepe" {
                            if self.pitch_engine == "integrado" {
                                self.pitch_engine = "tiny".into();
                            }
                            self.status = t("CREPE instalado: el análisis detectará el tono con IA").into();
                        } else if what == "kakasi" {
                            self.status = t("Diccionario de kanji instalado: ya se pueden pasar los kanji a letras latinas").into();
                        } else if what == "rmvpe" {
                            self.pitch_engine = "rmvpe".into();
                            self.status = t("RMVPE instalado: el análisis detectará el tono con IA").into();
                        } else if what == "torch" {
                            self.status = t("Demucs, Whisper y CREPE ya pueden usar tu GPU (mira el registro para ver si la encuentran)").into();
                        } else {
                            self.use_whisperx = true;
                            self.status = t("WhisperX instalado: la letra se reconocerá con WhisperX").into();
                        }
                        self.save_config();
                    }
                    Err(e) => {
                        self.status = tf("Error: {}", std::slice::from_ref(&(e)));
                        self.show_log = true;
                    }
                }
            }
            JobMsg::KaraokeInstall(r) => {
                self.refresh_ai_tools();
                match r {
                    Ok(()) => {
                        self.lead_ai = true;
                        self.status = t("Separador de coros instalado").into();
                    }
                    Err(e) => {
                        self.status = tf("Error: {}", std::slice::from_ref(&(e)));
                        self.show_log = true;
                    }
                }
            }
            JobMsg::YtInstall(r) => {
                self.has_ytdlp = tools::find_ytdlp().is_some();
                self.deps_asked = false;
                match r {
                    Ok(()) => self.status = t("yt-dlp instalado: ya puedes crear proyectos desde YouTube").into(),
                    Err(e) => {
                        self.status = tf("Error: {}", &[e]);
                        self.show_log = true;
                    }
                }
            }
            JobMsg::FfInstall(r) => {
                self.has_ffmpeg = tools::has_ffmpeg();
                self.ff_missing = tools::missing_encoders();
                self.deps_asked = false;
                match r {
                    Ok(()) => self.status = t("ffmpeg instalado: ya se pueden convertir el vídeo y el audio a cualquier formato").into(),
                    Err(e) => {
                        self.status = tf("Error: {}", &[e]);
                        self.show_log = true;
                    }
                }
            }
            JobMsg::YtDone(Ok((dir, info, files))) => {
                let audio = files.audio.clone().unwrap();
                self.setup_new_project(dir, &info.artist, &info.title, audio, files.video.clone(), files.cover);
                self.song.year = info.year;
            }
            JobMsg::YtDone(Err(e)) | JobMsg::NewProject(Err(e)) => {
                self.status = tf("Error: {}", &[e]);
                self.show_log = true;
            }
            JobMsg::NewProject(Ok((dir, audio, video, artist, title))) => {
                self.setup_new_project(dir, &artist, &title, audio, video, None);
            }
            JobMsg::Vocal(Ok(v)) => {
                self.status = t("Voz separada. Pulsa «Analizar audio» para usarla.").into();
                self.voice_full = None;
                self.backing = None;
                self.vocal = Some(Arc::new(v));
                self.use_vocal = true;
            }
            JobMsg::Analysis(res) => {
                self.push_undo();
                let notes = if let Some((bpm, gap)) = self.analysis_grid.take() {
                    self.song.bpm = bpm;
                    self.song.gap = gap;
                    analysis::quantize(&analysis::segment_notes(&res.track, &self.settings), bpm, gap, &self.settings)
                } else {
                    self.song.bpm = (res.bpm * 100.0).round() / 100.0;
                    self.song.gap = res.gap_ms.round();
                    res.notes.clone()
                };
                self.bpm_edit = self.song.bpm;
                let p = self.active_player;
                self.song.notes.retain(|n| n.player != p);
                let count = notes.len();
                for mut n in notes {
                    n.player = p;
                    self.song.notes.push(n);
                }
                self.song.sort_notes();
                self.selected.clear();
                let msg = tf("Análisis listo: {} notas · tempo {} · #BPM {} · GAP {} ms · tonalidad {}", &[(count).to_string(), format!("{:.1}", res.tempo), format!("{:.2}", self.song.bpm), (self.song.gap).to_string(), (res.key_name).to_string()]);
                self.analysis = Some(res);
                if self.auto_assign && !self.lyrics.trim().is_empty() {
                    self.assign_lyrics(false);
                }
                self.status = msg;
                self.fit_pending = true;
                self.dirty = true;
                if self.auto.is_some() {
                    self.auto_next();
                }
            }
            JobMsg::Whisper(Ok((lines, words))) => {
                let text = lines.join("\n");
                self.lyrics = song::hyphenate_text(&text, self.syl_lang);
                self.status = tf("Letra transcrita: {} líneas, {} palabras con tiempo", &[(lines.len()).to_string(), (words.len()).to_string()]);
                self.whisper_words = words;
                self.words_before_fit = None;
                if let Some(p) = &self.txt_path {
                    fixes::save_words(p, &self.whisper_words);
                }
                if self.auto.is_some() {
                    self.auto_next();
                }
            }
            JobMsg::GapTrack(track) => self.gap_from_track(&track),
            JobMsg::Transcript(r) => self.transcript_done(r),
            JobMsg::Replaced(r) => self.replace_done(r),
            JobMsg::VoicePitch(k, track, then) => self.voice_pitch_done(k, track, then),
            JobMsg::InstGhosts(k, r) => self.inst_ghosts_done(k, r),
            JobMsg::Duet(r) => self.duet_done(r),
            JobMsg::LibScan(rows) => self.lib_scan_done(rows),
            JobMsg::Lrc(r) => self.lrc_done(r),
            JobMsg::Dict(r) => self.dict_done(r),
            JobMsg::Profile(r, imported) => self.profile_done(r, imported),
            JobMsg::Aligned(r) => self.align_done(r),
            JobMsg::VideoSync(r) => self.video_sync_done(r),
            JobMsg::YtFetched(r) => self.yt_fetched(r),
            JobMsg::Romanized(r) => self.romanize_done(r),
            JobMsg::Stems(r) => self.stems_done(r),
            JobMsg::Whisper(Err(e)) => {
                self.status = tf("Error: {}", std::slice::from_ref(&(e)));
                self.show_log = true;
                // keep going without lyrics
                if self.auto.is_some() {
                    self.auto_next();
                }
            }
        }
    }

    fn load_demo(&mut self) {
        let demo = audio::make_demo();
        self.reset_song();
        self.song.title = "Asturias, patria querida".into();
        self.song.artist = t("Tradicional").into();
        self.song.audio_file = "ejemplo.wav".into();
        self.song.genre = "Folk".into();
        self.song.language = "Spanish".into();
        self.lyrics = demo.lyrics;
        self.audio = Some(Arc::new(demo.audio));
        self.start_analysis();
    }

    fn start_load_audio(&mut self, path: PathBuf) {
        self.screen = Screen::Editor;
        self.spawn_job(LOADING, move |p| {
            p.set(0.3);
            JobMsg::Audio(audio::load_audio(&path))
        });
    }

    fn start_isolation(&mut self) {
        let Some(a) = self.audio.clone() else {
            self.status = t("Primero abre un audio").into();
            return;
        };
        if self.sep_ai {
            let Some(path) = a.path.clone().or_else(|| {
                let p = files::temp_file("mezcla.wav");
                audio::write_wav(&p, &a.mono, a.sr).ok().map(|_| p)
            }) else {
                return;
            };
            let model = self.demucs_model.clone();
            let log = self.tool_log.clone();
            let roformer = tools::is_roformer(&model);
            let label = if roformer { t("Aislando la voz con IA (RoFormer)") } else { t("Aislando la voz con IA (Demucs)") };
            self.spawn_job(label, move |p| {
                let sep = if roformer { tools::roformer(&path, &model, &log, p) } else { tools::demucs(&path, &model, &log, p) };
                let r = sep.and_then(|(v, i)| {
                    let va = audio::load_audio(&v)?;
                    let ia = i.and_then(|i| audio::load_audio(&i).ok());
                    Ok((va, ia))
                });
                JobMsg::Separated(r)
            });
        } else {
            let strength = self.sep_strength;
            self.spawn_job(t("Aislando la voz (rápido)"), move |p| {
                let (v, i) = crate::separate::isolate_vocals(&a.channels, a.sr, strength, p);
                let sr = crate::separate::SEP_SR;
                JobMsg::Separated(Ok((AudioData::from_channels(sr, vec![v], None), Some(AudioData::from_channels(sr, vec![i], None)))))
            });
        }
    }

    fn add_recent(&mut self, p: PathBuf) {
        self.recents.retain(|x| *x != p);
        self.recents.insert(0, p);
        self.recents.truncate(8);
        self.save_config();
    }

    /// In a project, the isolated vocals and instrumental are saved next to the .txt.
    fn write_project_tracks(&mut self) {
        let Some(dir) = self.project_dir.clone() else { return };
        let base = self.default_name();
        for (track, vocal) in [(self.vocal.clone(), true), (self.instrumental.clone(), false)] {
            let Some(tr) = track else { continue };
            let current = if vocal { &self.song.vocals_file } else { &self.song.instrumental_file };
            if !current.is_empty() && dir.join(current).exists() {
                continue;
            }
            let name = format!("{} {}.wav", base, if vocal { "[VOC]" } else { "[INSTR]" });
            if audio::write_wav(&dir.join(&name), &tr.mono, tr.sr).is_ok() {
                if vocal {
                    self.song.vocals_file = name;
                } else {
                    self.song.instrumental_file = name;
                }
            }
        }
    }

    fn file_name_of(p: &std::path::Path) -> String {
        p.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default()
    }

    fn setup_new_project(&mut self, dir: PathBuf, artist: &str, title: &str, audio_path: PathBuf, video: Option<PathBuf>, cover: Option<PathBuf>) {
        self.reset_song();
        self.song.artist = artist.to_string();
        self.song.title = title.to_string();
        self.song.audio_file = Self::file_name_of(&audio_path);
        if let Some(v) = &video {
            self.song.video = Self::file_name_of(v);
        }
        if let Some(c) = &cover {
            self.song.cover = Self::file_name_of(c);
        }
        self.video_src = video;
        self.cover_src = cover;
        self.project_dir = Some(dir.clone());
        let txt = dir.join(format!("{}.txt", self.default_name()));
        let _ = std::fs::write(&txt, self.song.to_txt(self.format));
        self.txt_path = Some(txt.clone());
        self.add_recent(txt);
        self.library_list = None;
        self.screen = Screen::Editor;
        self.step = 0;
        self.start_load_audio(audio_path);
        self.pending_auto = self.auto_on_create;
        self.status = tf("Proyecto creado en {}", &[dir.display().to_string()]);
    }

    fn new_project_from_file(&mut self) {
        let Some(src) = rfd::FileDialog::new()
            .set_title(t("Elige el audio o vídeo de la canción"))
            .add_filter(t("Audio y vídeo"), &["mp3", "ogg", "wav", "flac", "m4a", "aac", "opus", "mp4", "webm", "mkv", "mov", "avi"])
            .pick_file()
        else {
            return;
        };
        self.leave_song(safety::Leave::NewFrom(src));
    }

    fn new_project_from_path(&mut self, src: PathBuf) {
        let library = self.library.clone();
        let log = self.tool_log.clone();
        let opts = self.media;
        self.spawn_free_job(t("Creando el proyecto"), move |p| {
            let r = (|| -> Result<(PathBuf, PathBuf, Option<PathBuf>, String, String), String> {
                let stem = src.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
                let (artist, title) = match stem.split_once(" - ") {
                    Some((a, b)) => (a.trim().to_string(), b.trim().to_string()),
                    None => (String::new(), stem.trim().to_string()),
                };
                let base = crate::project::base_name(&artist, &title);
                let dir = crate::project::new_project_dir(&library, &base);
                std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
                let ext = src.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
                let is_video = ["mp4", "webm", "mkv", "mov", "avi"].contains(&ext.as_str());
                p.set(0.3);
                if is_video && tools::has_ffmpeg() {
                    let copy = dir.join(format!("{base} [VIDEO-src].{ext}"));
                    std::fs::copy(&src, &copy).map_err(|e| e.to_string())?;
                    let audio = tools::extract_audio(&copy, opts.acodec, opts.abitrate, &dir.join(&base), &log, Some((p, 0.3, 0.45)))?;
                    let video = match tools::convert_video(&copy, opts.vcodec, opts.container, opts.vbitrate, &dir, &base, &log, Some((p, 0.45, 0.98))) {
                        Ok(v) => v,
                        Err(e) => {
                            tools::push_log(&log, &tf("No se pudo convertir el vídeo: {}", &[e]));
                            tools::convert_video(&copy, tools::VCodec::Original, tools::Container::Auto, 0, &dir, &base, &log, None)?
                        }
                    };
                    Ok((dir, audio, Some(video), artist, title))
                } else {
                    let audio = dir.join(format!("{base}.{ext}"));
                    std::fs::copy(&src, &audio).map_err(|e| e.to_string())?;
                    Ok((dir, audio, None, artist, title))
                }
            })();
            JobMsg::NewProject(r)
        });
    }

    fn new_project_from_youtube(&mut self) {
        let url = self.yt_url.trim().to_string();
        let (video, cover) = (self.yt_video, self.yt_cover);
        let opts = self.media;
        let library = self.library.clone();
        let log = self.tool_log.clone();
        self.spawn_free_job(t("Descargando de YouTube"), move |p| {
            let r = (|| {
                p.set(0.01);
                let info = tools::yt_info(&url)?;
                let base = crate::project::base_name(&info.artist, &info.title);
                let dir = crate::project::new_project_dir(&library, &base);
                let files = tools::yt_download(&url, &dir, &base, (video, cover), opts, &log, p)?;
                Ok((dir, info, files))
            })();
            JobMsg::YtDone(r)
        });
    }

    fn go_home(&mut self) {
        self.player.pause();
        self.library_list = None;
        self.screen = Screen::Home;
    }

    /// Whisper or WhisperX is there to recognise the lyrics.
    fn can_transcribe(&self) -> bool {
        self.has_whisper || self.has_whisperx
    }

    fn start_whisper(&mut self) {
        // prefer the isolated voice: far better transcription
        let src = if self.use_vocal { self.vocal.clone() } else { None }.or_else(|| self.audio.clone());
        let Some(a) = src else { return };
        let path = match &a.path {
            Some(p) => p.clone(),
            None => {
                let p = files::temp_file("voz.wav");
                if audio::write_wav(&p, &a.mono, a.sr).is_err() {
                    return;
                }
                p
            }
        };
        let model = self.whisper_model.clone();
        let lang = self.song.language.clone();
        let log = self.tool_log.clone();
        let x = self.has_whisperx && (self.use_whisperx || !self.has_whisper);
        let label = if x { t("Transcribiendo la letra con WhisperX") } else { t("Transcribiendo la letra con Whisper") };
        self.spawn_job(label, move |pr| JobMsg::Whisper(tools::whisper(&path, &model, &lang, x, &log, pr)));
    }

    fn save_track(&mut self, vocal: bool) {
        let track = if vocal { self.vocal.clone() } else { self.instrumental.clone() };
        let Some(a) = track else { return };
        let base = self.default_name();
        let name = if vocal { format!("{base} [VOC].wav") } else { format!("{base} [INSTR].wav") };
        if let Some(p) = rfd::FileDialog::new().set_file_name(name).add_filter("WAV", &["wav"]).save_file() {
            match audio::write_wav(&p, &a.mono, a.sr) {
                Ok(_) => self.status = tf("Guardado: {}", &[p.display().to_string()]),
                Err(e) => self.status = tf("Error: {}", &[(e).to_string()]),
            }
        }
    }

    fn save_config(&mut self) {
        let lang = crate::i18n::LANGS[crate::i18n::lang()].0;
        self.config.set("idioma", lang);
        self.config.set("notacion", crate::song::NOTATION_KEYS[crate::song::notation()]);
        self.config.set("tema", self.theme_id.key());
        self.config.set("modelo_whisper", &self.whisper_model);
        self.config.set("deteccion_tono", &self.pitch_engine);
        self.config.set("ia_dispositivo", tools::ai_device().key());
        self.config.set("whisperx", if self.use_whisperx { "1" } else { "0" });
        self.config.set("modelo_demucs", &self.demucs_model);
        self.config.set("fuerza_aislado", self.sep_strength);
        self.config.set("biblioteca", self.library.display());
        self.config.set("vol_cancion", self.vol_audio);
        self.config.set("vol_tonos", self.vol_notes);
        self.config.set("vol_clic", self.vol_click);
        self.config.set("vol_voz", self.vol_voice);
        self.config.set("vol_coros", self.vol_backing);
        self.config.set("retardo_micro", self.mic_latency_ms);
        self.config.set("tolerancia_canto", self.sing_tolerance);
        self.config.set("carpeta_listas", self.manager.pl_chosen.as_ref().map(|p| p.display().to_string()).unwrap_or_default());
        self.config.set("carpeta_ultrastar", self.ultrastar_dir.as_ref().map(|p| p.display().to_string()).unwrap_or_default());
        self.config.set("coros_ia", if self.lead_ai { "1" } else { "0" });
        self.config.set("fuerza_coros", self.lead_strength);
        self.config.set("modelo_coros", &self.karaoke_model);
        self.config.set("auto_coros", if self.auto_choirs { "1" } else { "0" });
        self.config.set("auto_letra", if self.auto_lyrics { "1" } else { "0" });
        self.config.set("auto_al_crear", if self.auto_on_create { "1" } else { "0" });
        self.config.set("al_abrir", if self.auto_on_create { "todo" } else if self.auto_analyze { "notas" } else { "nada" });
        self.config.set("filtro_notas", self.settings.strictness);
        self.config.set("mezcla_abierta", if self.show_mixer { "1" } else { "0" });
        self.config.set("sonido_tonos", self.timbre.key());
        self.config.set("octava_tonos", self.tone_octave);
        self.config.set("estereo_separado", if self.stereo_split { "1" } else { "0" });
        self.config.set("antes_de_nota", self.pre_roll);
        self.config.set("formato_video", self.media.vcodec.key());
        self.config.set("contenedor_video", self.media.container.key());
        self.config.set("formato_audio", self.media.acodec.key());
        self.config.set("altura_video", self.media.max_height);
        self.config.set("bitrate_audio", self.media.abitrate);
        self.config.set("bitrate_video", self.media.vbitrate);
        self.config.set("palabras_en_onda", if self.show_words { "1" } else { "0" });
        self.config.set("letra_zoom", if self.lyric_zoom { "1" } else { "0" });
        self.config.set("tamano_letra_mapa", self.map_text_size);
        self.config.set("tamano_interfaz", format!("{:.2}", self.ui_zoom));
        self.config.set("ventanas_aparte", if self.windows_apart { "1" } else { "0" });
        self.config.set("mantener_bpm", if self.keep_grid { "1" } else { "0" });
        self.config.set("colores_afinacion", if self.pitch_colors { "1" } else { "0" });
        self.config.set("caja_salta_al_mapa", if self.lyrics_jump { "1" } else { "0" });
        self.config.set("yt_cookies_navegador", self.yt_auth.browser.as_str());
        self.config.set("yt_cookies_archivo", self.yt_auth.cookies_file.as_str());
        self.config.set("yt_po_token", self.yt_auth.po_token.as_str());
        self.config.set("microfono", self.singers.first().map(|s| s.device.as_str()).unwrap_or(""));
        // (in a party by turns only some of them are singing now: all are kept)
        let players = self.game.party.roster.clone().unwrap_or_else(|| singers::singers_to_config(&self.singers));
        self.config.set("jugadores", players);
        self.config.set("jugadores_guardados", singers::singers_to_config(&self.spare_singers));
        self.config.set("dificultad_juego", self.game.difficulty.index());
        self.config.set("aspecto_canto", self.look.to_config());
        self.config.set("tonos_juego", if self.game.tones { "1" } else { "0" });
        self.config.set("juego_desde_inicio", if self.game.from_start { "1" } else { "0" });
        self.config.set("juego_cortas", if self.game.short { "1" } else { "0" });
        self.config.set("juego_duelo", if self.game.duel { "1" } else { "0" });
        self.game.modes.to_config(&mut self.config);
        self.config.set("volumen_juego", format!("{:.2}", self.game.volume));
        self.config.set("juego_kiosko", if self.game.kiosk { "1" } else { "0" });
        self.config.set("anchos_gestor", manager::col_widths_to_text(&self.manager.col_w));
        self.config.set("carpeta_juego", self.game.source.as_ref().map(|p| p.display().to_string()).unwrap_or_default());
        self.game.kv.to_config(&mut self.config);
        self.game.party.to_config(&mut self.config);
        self.game.random.to_config(&mut self.config, "azar");
        self.config.set("seguir_cursor", self.follow);
        self.config.set("modo_interfaz", if self.simple { "sencillo" } else { "avanzado" });
        tools::set_yt_auth(self.yt_auth.clone());
        self.config.set("canciones_quitadas",self.libview.hidden.iter().map(|p| p.display().to_string()).collect::<Vec<_>>().join("|"));
        self.config.set("orden_biblioteca", self.libview.sort.index());
        self.config.set("recientes",self.recents.iter().map(|p| p.display().to_string()).collect::<Vec<_>>().join("|"));
        self.config.save();
    }

    fn set_theme(&mut self, ctx: &egui::Context, id: ThemeId) {
        self.theme_id = id;
        self.th = crate::theme::theme(id);
        crate::theme::apply(ctx, &self.th);
        self.save_config();
    }

    fn start_analysis(&mut self) {
        let Some(a) = self.audio.clone() else {
            self.status = t("Primero abre un audio").into();
            return;
        };
        let v = if self.use_vocal { self.vocal.clone() } else { None };
        // a song that already has notes keeps its own #BPM and GAP (and so its resolution)
        self.analysis_grid = if self.keep_grid && !self.song.notes.is_empty() && self.song.bpm > 1.0 { Some((self.song.bpm, self.song.gap)) } else { None };
        let mut s = self.settings.clone();
        s.tempo_override = if self.tempo_override_on { Some(self.tempo_override_val) } else { None };
        let crepe = self.pitch_ai_engine();
        let log = self.tool_log.clone();
        let label = match crepe.as_deref() {
            Some("rmvpe") => t("Analizando tonos (RMVPE) y ritmo"),
            Some(_) => t("Analizando tonos (CREPE) y ritmo"),
            None => t("Analizando tonos y ritmo"),
        };
        self.spawn_job(label, move |p| {
            // CREPE listens to the isolated voice if there is one
            let ext = crepe.and_then(|model| {
                let src = v.as_ref().unwrap_or(&a);
                match tools::pitch_ai(&src.mono, src.sr, &model, &log, p) {
                    Ok(e) => Some(e),
                    Err(e) => {
                        tools::push_log(&log, &tf("La IA de tono no funcionó, se usa la detección integrada: {}", &[e]));
                        None
                    }
                }
            });
            let res = analysis::analyze_with(&a.channels, a.sr, v.as_ref().map(|v| (&v.channels[..], v.sr)), &s, p, ext.as_ref());
            JobMsg::Analysis(res)
        });
    }

    /// Look again at which AI tools are installed.
    pub(crate) fn refresh_ai_tools(&mut self) {
        self.has_demucs = tools::find_tool("demucs").is_some();
        self.has_whisper = tools::find_tool("whisper").is_some();
        self.has_karaoke = tools::find_tool("audio-separator").is_some();
        self.has_crepe = tools::has_crepe();
        self.has_rmvpe = tools::has_rmvpe();
        self.has_whisperx = tools::find_whisperx().is_some();
        self.forget_models();
    }

    /// The AI pitch engine to use ("tiny"/"full" = CREPE, "rmvpe"), if it is installed.
    pub(crate) fn pitch_ai_engine(&self) -> Option<String> {
        let ready = match self.pitch_engine.as_str() {
            "rmvpe" => self.has_rmvpe,
            "tiny" | "full" => self.has_crepe,
            _ => false,
        };
        ready.then(|| self.pitch_engine.clone())
    }

    fn requantize(&mut self) {
        let Some(res) = &self.analysis else {
            self.status = t("Primero analiza el audio").into();
            return;
        };
        let segs = analysis::segment_notes(&res.track, &self.settings);
        let notes = analysis::quantize(&segs, self.song.bpm, self.song.gap, &self.settings);
        self.push_undo();
        let p = self.active_player;
        self.song.notes.retain(|n| n.player != p);
        let count = notes.len();
        for mut n in notes {
            n.player = p;
            self.song.notes.push(n);
        }
        self.song.sort_notes();
        self.selected.clear();
        if self.auto_assign && !self.lyrics.trim().is_empty() {
            self.assign_lyrics(false);
        }
        self.status = tf("Notas regeneradas con BPM {} y GAP {} ms: {} notas", &[format!("{:.2}", self.song.bpm), (self.song.gap).to_string(), (count).to_string()]);
        self.dirty = true;
    }

    // ------------------------------------------------------------ undo

    /// There are changes not saved yet: something was changed and the song or its lyrics are not
    /// what was last opened or saved (moving a note and putting it back is not a change).
    pub(super) fn unsaved(&self) -> bool {
        self.dirty && self.saved_as.as_ref().is_none_or(|(s, l)| *s != self.song || l.trim_end() != self.lyrics.trim_end())
    }

    /// Called just before an action changes the song: whatever changed before becomes its own
    /// undo step, so the action that follows can be undone separately (see history.rs).
    fn push_undo(&mut self) {
        self.history_commit();
        self.dirty = true;
    }

    // ------------------------------------------------------------ lyrics

    fn player_note_indices(&self) -> Vec<usize> {
        let mut v: Vec<usize> = (0..self.song.notes.len()).filter(|&i| self.song.notes[i].player == self.active_player).collect();
        v.sort_by_key(|&i| self.song.notes[i].start);
        v
    }

    /// Put the syllables of the lyrics onto the notes in order. Lines of the lyrics become phrases.
    fn assign_lyrics(&mut self, undo: bool) {
        if undo {
            self.push_undo();
        }
        self.song.sort_notes();
        let lines = song::syllables_from_hyphenated(&self.lyrics);
        let idx = self.player_note_indices();
        if idx.is_empty() {
            self.status = t("No hay notas: analiza el audio o usa el modo pulsación").into();
            return;
        }
        let flat = self.tap_syllables();
        let note_lines = self.lyric_phrases();
        let mut msg;
        let notes_have_lyrics = idx.iter().any(|&i| !self.song.notes[i].text.trim().is_empty() && !self.song.notes[i].is_hold());
        if notes_have_lyrics && self.lines_fit_phrases() {
            // one line per phrase, each fits: only the lines that differ change, the phrases stay
            let (a, _) = self.assign_box_aligned(false);
            msg = tf("Letra puesta en las notas: {} líneas cambiadas; el resto de la canción no se ha tocado", &[a.to_string()]);
        } else if self.assign_box_exact() || self.assign_keeping_holds() {
            // in order: one place per note, or the «~» notes keep holding their syllable
            msg = self.status.clone();
        } else if note_lines.len() == lines.len() && note_lines.iter().zip(&lines).all(|(a, b)| a.len() >= b.len()) {
            for (nl, sl) in note_lines.iter().zip(&lines) {
                for (k, &ni) in nl.iter().enumerate() {
                    self.song.notes[ni].text = sl.get(k).cloned().unwrap_or_else(|| "~".into());
                }
            }
            msg = tf("Letra asignada frase por frase ({} frases)", &[(lines.len()).to_string()]);
        } else {
            for (k, &ni) in idx.iter().enumerate() {
                let n = &mut self.song.notes[ni];
                if let Some((s, end)) = flat.get(k) {
                    n.text = s.clone();
                    n.line_break_after = *end;
                } else {
                    n.text = "~".into();
                    n.line_break_after = false;
                }
            }
            msg = tf("Letra asignada: {} sílabas en {} notas", &[(flat.len()).to_string(), (idx.len()).to_string()]);
            if flat.len() > idx.len() {
                let last = *idx.last().unwrap();
                let extra: String = flat[idx.len()..].iter().map(|x| x.0.as_str()).collect();
                self.song.notes[last].text.push_str(&extra);
                msg.push_str(&tf(" · sobran {} sílabas (añadidas a la última nota)", &[(flat.len() - idx.len()).to_string()]));
            } else if idx.len() > flat.len() {
                msg.push_str(&tf(" · {} notas quedan con «~»", &[(idx.len() - flat.len()).to_string()]));
            }
        }
        if let Some(&l) = idx.last() {
            self.song.notes[l].line_break_after = false;
        }
        self.status = msg;
        self.dirty = true;
    }

    /// Use Whisper word timings to place syllables on the notes sung at that time.
    fn assign_by_time(&mut self) {
        if self.whisper_words.is_empty() {
            self.status = t("Primero transcribe la letra con Whisper").into();
            return;
        }
        self.push_undo();
        let idx = self.player_note_indices();
        let mut used = vec![false; self.song.notes.len()];
        for &i in &idx {
            self.song.notes[i].text = "~".into();
            self.song.notes[i].line_break_after = false;
        }
        let words = self.whisper_words.clone();
        let mut created = 0;
        for w in &words {
            let syl = song::split_word(&w.text, self.syl_lang);
            let mut hits: Vec<usize> = idx
                .iter()
                .cloned()
                .filter(|&i| {
                    let n = &self.song.notes[i];
                    let c = self.song.beat_to_sec(n.start as f64 + n.len as f64 / 2.0);
                    !used[i] && c >= w.start - 0.12 && c <= w.end + 0.12
                })
                .collect();
            hits.sort_by_key(|&i| self.song.notes[i].start);
            if hits.is_empty() {
                let b0 = self.song.sec_to_beat(w.start).round() as i32;
                let b1 = (self.song.sec_to_beat(w.end).round() as i32).max(b0 + 1);
                let pitch = self
                    .analysis
                    .as_ref()
                    .and_then(|a| analysis::pitch_between(&a.track, w.start, w.end))
                    .map(|m| m.round() as i32 - 60)
                    .unwrap_or(0);
                let mut n = Note::new(b0, b1 - b0, pitch, &format!("{} ", syl.concat()));
                n.player = self.active_player;
                n.line_break_after = w.line_end;
                self.song.notes.push(n);
                used.push(true);
                created += 1;
                continue;
            }
            let ns = hits.len();
            for (k, &ni) in hits.iter().enumerate() {
                let text = if k < syl.len() {
                    let mut t = syl[k].clone();
                    if k + 1 == ns && syl.len() > ns {
                        t = syl[k..].concat();
                    }
                    if k + 1 == syl.len().min(ns) {
                        t.push(' ');
                    }
                    t
                } else {
                    "~".into()
                };
                self.song.notes[ni].text = text;
                used[ni] = true;
            }
            if w.line_end {
                self.song.notes[*hits.last().unwrap()].line_break_after = true;
            }
        }
        self.song.sort_notes();
        if created > 0 {
            // a word without a note gets one, maybe on top of a longer note: share it out
            crate::check::fix(&mut self.song, &[crate::check::Kind::Overlap]);
            self.song.sort_notes();
        }
        self.selected.clear();
        self.status = tf("Letra colocada por tiempos ({} palabras, {} notas nuevas)", &[(words.len()).to_string(), (created).to_string()]);
    }

    fn tap_syllables(&self) -> Vec<(String, bool)> {
        let mut flat = vec![];
        for l in song::syllables_from_hyphenated(&self.lyrics) {
            let n = l.len();
            for (k, s) in l.into_iter().enumerate() {
                flat.push((s, k + 1 == n));
            }
        }
        flat
    }

    // ------------------------------------------------------------ playback

    fn duration(&self) -> f64 {
        self.audio.as_ref().map(|a| a.duration()).unwrap_or_else(|| {
            self.song.notes.iter().map(|n| self.song.beat_to_sec(n.end() as f64)).fold(0.0, f64::max) + 2.0
        })
    }

    fn toggle_play(&mut self) {
        if let Some(a) = self.audition.take() {
            // stop the comparison and go back to where we were
            self.player.pause();
            self.player.seek_paused(a.return_to);
            return;
        }
        if self.player.playing {
            self.player.pause();
            self.tap_start = None;
        } else {
            let pos = self.player.position();
            let pos = if pos >= self.duration() { 0.0 } else { pos };
            // pressing play again: the view follows the cursor again
            self.follow_hold = false;
            self.play_song(pos);
        }
    }

    fn seek(&mut self, t: f64) {
        if self.audition.take().is_some() {
            self.player.pause();
        }
        let was = self.player.playing;
        self.player.pause();
        self.player.seek_paused(t.clamp(0.0, self.duration()));
        if was {
            self.toggle_play();
        }
    }

    // ------------------------------------------------------------ files

    fn open_audio_dialog(&mut self) {
        if self.busy() {
            return;
        }
        if let Some(p) = rfd::FileDialog::new()
            .set_title(t("Abrir audio o vídeo"))
            .add_filter(t("Audio y vídeo"), &["mp3", "ogg", "wav", "flac", "m4a", "aac", "opus", "mp4", "webm", "mkv", "mov", "avi", "aiff", "aif"])
            .add_filter(t("Todos los archivos"), &["*"])
            .pick_file()
        {
            self.start_load_audio(p);
        }
    }

    fn open_txt_dialog(&mut self) {
        if let Some(p) = rfd::FileDialog::new().set_title(t("Abrir canción UltraStar")).add_filter("UltraStar", &["txt"]).pick_file() {
            self.leave_song(safety::Leave::Open(p));
        }
    }

    /// Open a song in place of the one in the editor, without asking (see `leave_song`).
    fn open_txt_path(&mut self, p: PathBuf) {
        let bytes = match std::fs::read(&p) {
            Ok(b) => b,
            Err(e) => {
                self.status = tf("No se pudo leer: {}", &[(e).to_string()]);
                return;
            }
        };
        let (text, enc) = crate::textenc::decode(&bytes);
        let song = match Song::from_txt(&text) {
            Ok(s) => s,
            Err(e) => {
                self.status = tf("Error: {}", &[e]);
                return;
            }
        };
        let in_game = self.in_game();
        self.put_song(song, Some(p.clone()), None);
        self.saved_as = Some((self.song.clone(), self.lyrics.clone()));
        if !in_game {
            self.add_recent(p.clone());
        }
        let notes = self.song.notes.len().to_string();
        self.status = match enc {
            crate::textenc::Encoding::Utf8 => tf("Canción abierta: {} notas", &[notes]),
            crate::textenc::Encoding::Repaired => tf("Canción abierta: {} notas · se han arreglado acentos estropeados (Ã³ → ó)", &[notes]),
            _ => tf("Canción abierta: {} notas · estaba en {}, se guardará en UTF-8", &[notes, enc.name().to_string()]),
        };
        self.offer_yt_download(&p);
        // the lyrics being written in the box last time come back
        if self.load_draft_into_box() {
            self.status = format!("{} · {}", self.status, t("la caja trae la letra que estabas escribiendo (las líneas que aún no casan con sus notas)"));
        }
    }

    fn default_name(&self) -> String {
        crate::project::base_name(&self.song.artist, &self.song.title)
    }

    fn save_txt(&mut self, save_as: bool) {
        // what is written in the lyrics box and not yet on the notes goes on them first
        self.put_box_into_notes();
        if !self.check_before_save(save_as) {
            return;
        }
        if !save_as && self.txt_path.is_none() {
            if let Some(dir) = self.project_dir.clone() {
                self.txt_path = Some(dir.join(format!("{}.txt", self.default_name())));
            }
        }
        self.write_project_tracks();
        let path = if save_as || self.txt_path.is_none() {
            match rfd::FileDialog::new()
                .set_title(t("Guardar canción UltraStar"))
                .set_file_name(format!("{}.txt", self.default_name()))
                .add_filter("UltraStar", &["txt"])
                .save_file()
            {
                Some(p) => p,
                None => return,
            }
        } else {
            self.txt_path.clone().unwrap()
        };
        match files::write_song(&path, self.song.to_txt(self.format)) {
            Ok(_) => {
                self.clear_recovery();
                self.status = tf("Guardado: {}", &[(path.display()).to_string()]);
                fixes::save_words(&path, &self.whisper_words);
                fixes::save_reviewed(&path, &self.reviewed);
                fixes::save_stanzas(&path, self.active_player, &song::stanza_breaks(&self.lyrics));
                self.add_recent(path.clone());
                self.txt_path = Some(path);
                self.dirty = false;
                self.saved_as = Some((self.song.clone(), self.lyrics.clone()));
                self.library_list = None;
                // the box is kept too: its lines that don't match their notes yet are not lost
                self.flush_draft();
                let waiting: usize = self.pending_lyrics().iter().map(|p| p.lines.len()).sum();
                if waiting > 0 {
                    self.status = format!("{} · {}", self.status, tf("{} líneas de la caja aún no casan con sus notas: se quedan guardadas en la caja para terminarlas", &[waiting.to_string()]));
                }
            }
            Err(e) => self.status = tf("No se pudo guardar: {}", &[(e).to_string()]),
        }
    }

    fn export_folder(&mut self) {
        let Some(base) = rfd::FileDialog::new().set_title(t("Elegir carpeta de canciones")).pick_folder() else { return };
        self.export_to(&base, true);
    }

    fn pick_media(&mut self, which: u8) {
        let (title, exts): (&str, &[&str]) = match which {
            0 | 1 => (t("Elegir imagen"), &["jpg", "jpeg", "png", "webp"]),
            _ => (t("Elegir vídeo"), &["mp4", "avi", "mkv", "webm", "mov", "mpg"]),
        };
        if let Some(p) = rfd::FileDialog::new().set_title(title).add_filter(title, exts).pick_file() {
            let name = p.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
            match which {
                0 => {
                    self.song.cover = name;
                    self.cover_src = Some(p);
                }
                1 => {
                    self.song.background = name;
                    self.background_src = Some(p);
                }
                _ => {
                    self.song.video = name;
                    self.video_src = Some(p);
                }
            }
            self.dirty = true;
        }
    }

    // ------------------------------------------------------------ note operations

    fn sel_vec(&self) -> Vec<usize> {
        self.selected.iter().cloned().filter(|&i| i < self.song.notes.len()).collect()
    }

    fn delete_selected(&mut self) {
        if self.selected.is_empty() {
            return;
        }
        self.push_undo();
        let sel = self.selected.clone();
        let mut k = 0;
        self.song.notes.retain(|_| {
            let keep = !sel.contains(&k);
            k += 1;
            keep
        });
        self.selected.clear();
    }

    fn set_kind(&mut self, kind: NoteKind) {
        if self.selected.is_empty() {
            return;
        }
        self.push_undo();
        for i in self.sel_vec() {
            self.song.notes[i].kind = kind;
        }
    }

    fn toggle_break(&mut self) {
        if self.selected.is_empty() {
            return;
        }
        self.push_undo();
        for i in self.sel_vec() {
            self.song.notes[i].line_break_after = !self.song.notes[i].line_break_after;
        }
    }

    fn shift_selected(&mut self, db: i32, dp: i32) {
        if self.selected.is_empty() {
            return;
        }
        self.push_undo();
        for i in self.sel_vec() {
            self.song.notes[i].start += db;
            self.song.notes[i].pitch += dp;
        }
        self.resort_keep_selection();
        if dp != 0 {
            self.after_pitch_change();
        }
    }

    /// Like cutting or stretching a film strip: every note from `beat` on (of every singer) moves
    /// `d` beats, so a pause is made longer or shorter. Going back stops at the note before, so
    /// nothing runs over it. Returns how far it really moved.
    pub(super) fn ripple_from(&mut self, beat: i32, d: i32) -> i32 {
        let d = ripple_limit(&self.song.notes, beat, d);
        if d == 0 {
            self.status = t("No se puede mover: no hay notas detrás o ya tocan con la de antes").into();
            return 0;
        }
        self.push_undo();
        let mut moved = 0;
        for n in &mut self.song.notes {
            if n.start >= beat {
                n.start += d;
                moved += 1;
            }
        }
        // the medley part keeps pointing at the same notes
        for m in [&mut self.song.medley_start, &mut self.song.medley_end].into_iter().flatten() {
            if *m >= beat {
                *m += d;
            }
        }
        self.resort_keep_selection();
        self.dirty = true;
        self.status = tf("{} notas movidas {} pulsos (desde aquí hasta el final)", &[moved.to_string(), format!("{d:+}")]);
        d
    }

    /// Where the notes from the first selected one (or from the play position) on start.
    pub(super) fn ripple_point(&self) -> i32 {
        match self.selected.iter().map(|&i| self.song.notes[i].start).min() {
            Some(b) => b,
            None => self.song.sec_to_beat(self.player.position()).floor() as i32,
        }
    }

    fn resize_selected(&mut self, d: i32) {
        if self.selected.is_empty() {
            return;
        }
        if self.move_border(d) {
            return;
        }
        self.push_undo();
        let mut stopped = false;
        for i in self.sel_vec() {
            let (_, hi) = self.room_for(i);
            let n = &mut self.song.notes[i];
            let len = (n.len + d).max(1);
            n.len = len.min(hi.saturating_sub(n.start)).max(n.len.min(len));
            stopped |= n.len != len;
        }
        if stopped {
            self.status = t("No se alarga más: tocaría la nota siguiente (selecciona las dos para mover el borde entre ellas)").into();
        }
    }

    /// Where note `i` can start and end at most without running over the notes of its singer
    /// before and after it that are not selected (if it already does, it can stay as it is).
    pub(super) fn room_for(&self, i: usize) -> (i32, i32) {
        let n = &self.song.notes[i];
        let mut lo = i32::MIN;
        let mut hi = i32::MAX;
        for (k, m) in self.song.notes.iter().enumerate() {
            if k == i || m.player != n.player || self.selected.contains(&k) {
                continue;
            }
            if m.start < n.start || (m.start == n.start && k < i) {
                lo = lo.max(m.end());
            } else {
                hi = hi.min(m.start);
            }
        }
        (lo.min(n.start), hi.max(n.end()))
    }

    /// Move where the selected notes start, keeping where they end (← makes them longer).
    fn resize_start(&mut self, d: i32) {
        if self.selected.is_empty() {
            return;
        }
        let edge = self.arrow_edge_now();
        if self.move_border(d) {
            return;
        }
        self.push_undo();
        let mut stopped = false;
        for i in self.sel_vec() {
            let (lo, _) = self.room_for(i);
            let n = &mut self.song.notes[i];
            let end = n.end();
            let want = (n.start + d).min(end - 1);
            let ns = if want < n.start { want.max(lo) } else { want };
            stopped |= ns != want;
            n.start = ns;
            n.len = end - n.start;
        }
        if stopped {
            self.status = t("No se alarga más: tocaría la nota anterior (selecciona las dos para mover el borde entre ellas)").into();
        }
        self.resort_keep_selection();
        // the selection may have other numbers after sorting: keep the edge on it
        if let Some(side) = edge {
            self.set_arrow_edge(Some(side));
        }
    }

    /// With two notes together selected, the ← → keys that change their length move the edge
    /// between them instead: one grows and the other shrinks (and if they were on top of each
    /// other, they end up just touching). Returns whether it did.
    fn move_border(&mut self, d: i32) -> bool {
        let sel = self.sel_vec();
        let [i, j] = sel[..] else { return false };
        let Some(((a, na), (b, nb))) = editor::note_pair((i, &self.song.notes[i]), (j, &self.song.notes[j])) else { return false };
        let border = na.end().min(nb.start.max(na.start + 1)) + d;
        if border <= na.start || border >= nb.end() {
            return true;
        }
        let (a_start, b_end) = (na.start, nb.end());
        self.push_undo();
        self.song.notes[a].len = border - a_start;
        self.song.notes[b].start = border;
        self.song.notes[b].len = b_end - border;
        let (ta, tb) = (self.song.notes[a].text.trim().to_string(), self.song.notes[b].text.trim().to_string());
        self.status = if d > 0 {
            tf("«{}» crece y «{}» mengua", &[ta, tb])
        } else {
            tf("«{}» crece y «{}» mengua", &[tb, ta])
        };
        true
    }

    /// Notes of the singer being edited that sound at the same time as the one before them.
    pub(super) fn overlapping_pairs(&self) -> Vec<(usize, usize)> {
        let mut out = vec![];
        let mut longest: Option<usize> = None;
        for i in self.player_note_indices() {
            if let Some(a) = longest {
                if self.song.notes[i].start < self.song.notes[a].end() {
                    out.push((a, i));
                }
                if self.song.notes[i].end() > self.song.notes[a].end() {
                    longest = Some(i);
                }
            } else {
                longest = Some(i);
            }
        }
        out
    }

    /// Select the next notes on top of each other (after what is on screen) and show them.
    pub(super) fn go_to_next_overlap(&mut self, pairs: &[(usize, usize)]) {
        let from = self.view.scroll_beat + 13.0;
        let Some(&(a, b)) = pairs.iter().find(|p| self.song.notes[p.1].start as f64 > from).or(pairs.first()) else { return };
        self.selected = [a, b].into_iter().collect();
        self.view.scroll_beat = self.song.notes[b].start as f64 - 12.0;
        self.status = t("Notas montadas: arrastra el borde entre ellas (o usa ← → con el borde marcado) para repartir el tiempo").into();
    }

    /// Which edge the ← → keys change for the selected notes (None: they move them).
    pub(super) fn arrow_edge_now(&self) -> Option<bool> {
        match &self.arrow_edge {
            Some((side, sel)) if !self.selected.is_empty() && *sel == self.sel_vec() => Some(*side),
            _ => None,
        }
    }

    pub(super) fn set_arrow_edge(&mut self, side: Option<bool>) {
        self.arrow_edge = side.map(|s| (s, self.sel_vec()));
        if let Some(s) = side {
            self.status = if s {
                t("Borde final marcado: ← → cambian dónde acaba la nota. Haz clic en el centro de la nota para volver a moverla con las flechas.").into()
            } else {
                t("Borde inicial marcado: ← → cambian dónde empieza la nota (lo que acaba no se mueve). Haz clic en el centro de la nota para volver a moverla con las flechas.").into()
            };
        }
    }

    fn resort_keep_selection(&mut self) {
        let mut tagged: Vec<(Note, bool)> =
            self.song.notes.iter().enumerate().map(|(i, n)| (n.clone(), self.selected.contains(&i))).collect();
        tagged.sort_by(|a, b| a.0.player.cmp(&b.0.player).then(a.0.start.cmp(&b.0.start)));
        self.selected = tagged.iter().enumerate().filter(|(_, t)| t.1).map(|(i, _)| i).collect();
        self.song.notes = tagged.into_iter().map(|t| t.0).collect();
    }

    fn split_selected(&mut self) {
        if self.selected.is_empty() {
            return;
        }
        self.push_undo();
        let mut add = vec![];
        for i in self.sel_vec() {
            let n = &mut self.song.notes[i];
            if n.len >= 2 {
                let half = n.len / 2;
                let mut m = n.clone();
                m.start = n.start + half;
                m.len = n.len - half;
                m.text = "~".into();
                m.line_break_after = n.line_break_after;
                n.len = half;
                n.line_break_after = false;
                if n.text.ends_with(' ') {
                    n.text = n.text.trim_end().into();
                    m.text = "~ ".into();
                }
                add.push(m);
            }
        }
        self.song.notes.extend(add);
        self.song.sort_notes();
        self.selected.clear();
    }

    /// Split the selected note where the playback line is.
    fn cut_at_playhead(&mut self) {
        let sel = self.sel_vec();
        if sel.len() != 1 {
            return;
        }
        let beat = self.song.sec_to_beat(self.player.position()).round() as i32;
        let i = sel[0];
        let n = self.song.notes[i].clone();
        if beat <= n.start || beat >= n.end() {
            self.status = t("Pon la línea de reproducción dentro de la nota para cortarla ahí").into();
            return;
        }
        self.push_undo();
        let mut m = n.clone();
        m.start = beat;
        m.len = n.end() - beat;
        m.text = if n.text.ends_with(' ') { "~ ".into() } else { "~".into() };
        m.line_break_after = n.line_break_after;
        {
            let a = &mut self.song.notes[i];
            a.len = beat - n.start;
            a.line_break_after = false;
            if a.text.ends_with(' ') {
                a.text = a.text.trim_end().into();
            }
        }
        self.song.notes.push(m.clone());
        self.song.sort_notes();
        self.selected = self.song.notes.iter().position(|x| *x == m).into_iter().collect();
    }

    fn merge_selected(&mut self) {
        let mut sel = self.sel_vec();
        if sel.len() == 1 {
            // one note: join it with the next one of the same singer
            let order = self.player_note_indices();
            if let Some(p) = order.iter().position(|&i| i == sel[0]) {
                if let Some(&next) = order.get(p + 1) {
                    sel.push(next);
                }
            }
        }
        // only notes of one singer can be one
        if let Some(&first) = sel.first() {
            let p = self.song.notes[first].player;
            sel.retain(|&i| self.song.notes[i].player == p);
        }
        if sel.len() < 2 {
            return;
        }
        self.push_undo();
        let first = sel[0];
        let last = *sel.last().unwrap();
        let end = sel.iter().map(|&i| self.song.notes[i].end()).max().unwrap_or(0);
        let text: String = sel.iter().map(|&i| self.song.notes[i].text.clone()).filter(|t| t.trim() != "~").collect();
        let brk = self.song.notes[last].line_break_after;
        {
            let n = &mut self.song.notes[first];
            n.len = (end - n.start).max(1);
            n.text = if text.is_empty() { "~".into() } else { text };
            n.line_break_after = brk;
        }
        let rm: BTreeSet<usize> = sel[1..].iter().cloned().collect();
        let mut k = 0;
        self.song.notes.retain(|_| {
            let keep = !rm.contains(&k);
            k += 1;
            keep
        });
        self.selected = [first].into_iter().collect();
    }

    fn add_note_at(&mut self, beat: i32, midi: i32) {
        self.push_undo();
        let mut n = Note::new(beat, 2, midi - 60, "~");
        n.player = self.active_player;
        self.song.notes.push(n.clone());
        self.song.sort_notes();
        self.selected = self.song.notes.iter().position(|x| *x == n).into_iter().collect();
    }

    fn fix_overlaps(&mut self) {
        self.push_undo();
        // the same fix as the checks before saving (a short note on top of a long one takes
        // the rest of it)
        let fixed = crate::check::fix(&mut self.song, &[crate::check::Kind::Overlap]);
        self.song.sort_notes();
        self.status = tf("Solapes corregidos: {}", &[(fixed).to_string()]);
    }

    fn rescale_bpm(&mut self, new_bpm: f64) {
        if new_bpm <= 1.0 {
            return;
        }
        self.push_undo();
        let f = new_bpm / self.song.bpm;
        for n in self.song.notes.iter_mut() {
            let s = (n.start as f64 * f).round() as i32;
            let e = (n.end() as f64 * f).round() as i32;
            n.start = s;
            n.len = (e - s).max(1);
        }
        if let Some(m) = self.song.medley_start.as_mut() {
            *m = (*m as f64 * f).round() as i32;
        }
        if let Some(m) = self.song.medley_end.as_mut() {
            *m = (*m as f64 * f).round() as i32;
        }
        self.song.bpm = new_bpm;
        self.bpm_edit = new_bpm;
        self.status = tf("BPM cambiado a {} manteniendo los tiempos de las notas", &[format!("{:.2}", new_bpm)]);
    }

    fn normalize_start(&mut self) {
        let min = self.song.notes.iter().map(|n| n.start).min().unwrap_or(0);
        if min == 0 {
            return;
        }
        self.push_undo();
        self.song.gap += min as f64 * self.song.beat_secs() * 1000.0;
        for n in self.song.notes.iter_mut() {
            n.start -= min;
        }
        for m in [&mut self.song.medley_start, &mut self.song.medley_end].into_iter().flatten() {
            *m -= min;
        }
        self.status = t("La primera nota ahora empieza en el pulso 0 (GAP ajustado)").into();
    }

    // ------------------------------------------------------------ keyboard

    fn handle_keys(&mut self, ctx: &egui::Context) {
        let events = ctx.input(|i| i.events.clone());
        let typing = ctx.wants_keyboard_input();
        if self.preview {
            if !typing {
                self.preview_keys(ctx);
            }
            return;
        }
        if !self.show_setup && self.tour_keys(ctx) {
            return;
        }
        for e in &events {
            if let egui::Event::Key { key: Key::T, pressed, repeat: false, .. } = e {
                if self.tap_mode && self.player.playing && !typing {
                    let pos = self.player.position();
                    if *pressed {
                        self.tap_start = Some(pos);
                    } else if let Some(t0) = self.tap_start.take() {
                        self.tap_note(t0, pos.max(t0 + 0.05));
                    }
                }
            }
        }
        // (these don't write anything, so they work while typing the lyrics too)
        if self.screen == Screen::Editor && !ctx.input(|i| i.pointer.any_down()) {
            for (k, side) in [(Key::F7, foldpanels::Side::Left), (Key::F8, foldpanels::Side::Right)] {
                if ctx.input(|i| i.key_pressed(k)) {
                    self.fold_panel(side, !self.panel_folded(side));
                }
            }
        }
        if typing {
            return;
        }
        let (cmd, shift) = ctx.input(|i| (i.modifiers.command, i.modifiers.shift));
        let pressed = |k: Key| ctx.input(|i| i.key_pressed(k));
        let editing = self.screen == Screen::Editor;
        // these work anywhere (Space only to stop what sounds: there is no player to see)
        if pressed(Key::Space) && (editing || self.player.playing) {
            self.toggle_play();
        }
        if pressed(Key::F1) {
            self.open_manual();
        }
        if cmd && pressed(Key::Comma) {
            self.open_prefs();
        }
        if cmd && self.screen != Screen::Game {
            if pressed(Key::S) {
                self.save_txt(false);
            }
            if pressed(Key::O) {
                self.open_audio_dialog();
            }
        }
        // the rest change or move around the song, which has to be in sight; and not while some of
        // its notes are being dragged (the ones taken would be others)
        let dragging = self.drag.is_some() && ctx.input(|i| i.pointer.any_down());
        if !editing || dragging {
            return;
        }
        // Ctrl+C / Ctrl+X / Ctrl+V (Ctrl+Mayús+V: only the melody) arrive as their own events
        for e in &events {
            match e {
                egui::Event::Copy => self.copy_notes(ctx, false),
                egui::Event::Cut => self.copy_notes(ctx, true),
                egui::Event::Paste(text) => {
                    if shift {
                        self.paste_melody(Some(text));
                    } else {
                        self.paste_notes(Some(text));
                    }
                }
                _ => {}
            }
        }
        if cmd {
            if pressed(Key::Z) {
                if shift {
                    self.do_redo();
                } else {
                    self.do_undo();
                }
            }
            if pressed(Key::Y) {
                self.do_redo();
            }
            if pressed(Key::F) {
                self.find.show = true;
                win::raise("find_window");
            }
            if pressed(Key::A) {
                self.selected = self.player_note_indices().into_iter().collect();
            }
            // Ctrl + ← / →: this note and all the ones after it (a pause shorter / longer)
            for (k, d) in [(Key::ArrowLeft, -1), (Key::ArrowRight, 1)] {
                if pressed(k) {
                    let from = self.ripple_point();
                    self.ripple_from(from, if shift { d * 4 } else { d });
                }
            }
            return;
        }
        if pressed(Key::Delete) || pressed(Key::Backspace) {
            if ctx.input(|i| i.modifiers.shift) {
                self.delete_selected_keep_lyrics();
            } else {
                self.delete_selected();
            }
        }
        let alt = ctx.input(|i| i.modifiers.alt);
        if alt && pressed(Key::ArrowLeft) {
            self.shift_lyrics(-1);
        } else if alt && pressed(Key::ArrowRight) {
            self.shift_lyrics(1);
        } else {
            // ← →: move the notes, or change the edge that was clicked (Mayús: always the end)
            for (k, d) in [(Key::ArrowLeft, -1), (Key::ArrowRight, 1)] {
                if pressed(k) {
                    match (shift, self.arrow_edge_now()) {
                        (true, _) | (false, Some(true)) => self.resize_selected(d),
                        (false, Some(false)) => self.resize_start(d),
                        (false, None) => self.shift_selected(d, 0),
                    }
                }
            }
        }
        if pressed(Key::ArrowUp) {
            self.shift_selected(0, if shift { 12 } else { 1 });
        }
        if pressed(Key::ArrowDown) {
            self.shift_selected(0, if shift { -12 } else { -1 });
        }
        if pressed(Key::Tab) {
            let idx = self.player_note_indices();
            if !idx.is_empty() {
                let cur = self.selected.iter().next().cloned();
                let pos = cur.and_then(|c| idx.iter().position(|&i| i == c));
                let next = match pos {
                    Some(p) if shift => idx[(p + idx.len() - 1) % idx.len()],
                    Some(p) => idx[(p + 1) % idx.len()],
                    None => idx[0],
                };
                self.selected = [next].into_iter().collect();
                let n = &self.song.notes[next];
                let w = 40.0;
                if (n.start as f64) < self.view.scroll_beat || (n.start as f64) > self.view.scroll_beat + w * 2.0 {
                    self.view.scroll_beat = n.start as f64 - 16.0;
                }
                if !self.player.playing {
                    self.player.seek_paused(self.song.beat_to_sec(n.start as f64).max(0.0));
                }
            }
        }
        if !self.tap_mode {
            if pressed(Key::G) {
                self.set_kind(NoteKind::Golden);
            }
            if pressed(Key::F) {
                self.set_kind(NoteKind::Freestyle);
            }
            if pressed(Key::R) {
                self.set_kind(NoteKind::Rap);
            }
            if pressed(Key::N) {
                self.set_kind(NoteKind::Normal);
            }
            if pressed(Key::L) {
                self.toggle_break();
            }
            if pressed(Key::S) {
                self.split_selected();
            }
            if pressed(Key::O) {
                self.toggle_loop();
            }
            if pressed(Key::A) {
                self.fit_selected_to_voice();
            }
            if pressed(Key::X) {
                self.brush = !self.brush;
            }
            if pressed(Key::K) {
                self.cut_at_playhead();
            }
            if pressed(Key::M) {
                self.merge_selected();
            }
            if pressed(Key::P) {
                self.repitch(true);
            }
            if pressed(Key::E) {
                self.audition_selected(Listen::Both);
            }
            if pressed(Key::B) {
                self.audition_selected(Listen::Alternate);
            }
            // quick review: next / previous suspicious spot, fix it, it's fine
            if pressed(Key::J) {
                self.tour_go(if shift { -1 } else { 1 });
            }
            if pressed(Key::H) {
                self.tour_fix();
            }
            if pressed(Key::U) {
                self.tour_ok();
            }
        }
        // Ctrl + / Ctrl − change the size of the whole interface instead
        if pressed(Key::Plus) || pressed(Key::Equals) {
            self.view.px_per_beat = (self.view.px_per_beat * 1.25).min(120.0);
        }
        if pressed(Key::Minus) {
            self.view.px_per_beat = (self.view.px_per_beat / 1.25).max(editor::MIN_PX_PER_BEAT);
        }
        if pressed(Key::Home) {
            self.go_to_start();
        }
    }

    fn tap_note(&mut self, t0: f64, t1: f64) {
        let b0 = self.song.sec_to_beat(t0).round() as i32;
        let b1 = (self.song.sec_to_beat(t1).round() as i32).max(b0 + 1);
        let pitch = self
            .analysis
            .as_ref()
            .and_then(|a| analysis::pitch_between(&a.track, t0, t1))
            .map(|m| m.round() as i32 - 60)
            .or_else(|| self.song.notes.iter().rfind(|n| n.player == self.active_player && n.start < b0).map(|n| n.pitch))
            .unwrap_or(0);
        let syl = self.tap_syllables();
        let (text, end) = syl.get(self.tap_index).cloned().unwrap_or(("~".into(), false));
        self.push_undo();
        let p = self.active_player;
        self.song.notes.retain(|n| !(n.player == p && n.start < b1 && n.end() > b0));
        let mut n = Note::new(b0, b1 - b0, pitch, &text);
        n.player = p;
        n.line_break_after = end;
        self.song.notes.push(n);
        self.song.sort_notes();
        self.selected.clear();
        self.tap_index += 1;
        self.status = tf("Nota marcada: «{}» ({} de {})", &[(text.trim()).to_string(), (self.tap_index).to_string(), (syl.len()).to_string()]);
    }
}

impl eframe::App for App {
    /// Game controllers act as keys.
    fn raw_input_hook(&mut self, ctx: &egui::Context, raw_input: &mut egui::RawInput) {
        self.pad_input(ctx, raw_input);
    }

    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.ui_zoom_tick(ctx);
        // in the full-screen kiosk (and for the screenshots) the windows stay inside
        win::set_apart(self.windows_apart && self.screenshot.is_none() && !(self.screen == Screen::Game && self.game.kiosk));
        self.poll_job();
        self.installs_tick(ctx);
        // the debug log follows what the status line says (tasks, errors, saves…)
        if crate::debug::enabled() && self.status != self.logged_status {
            self.logged_status = self.status.clone();
            crate::debug::log(format!("estado: {}", self.status));
        }
        self.anchors.clear();
        self.mic_tick();
        self.voice_tick(ctx);
        self.timing_tick();
        if self.singing() {
            ctx.request_repaint();
        }
        let was_playing = self.player.playing;
        self.player.poll(self.duration());
        self.audition_tick(was_playing);
        self.handle_keys(ctx);
        self.sync_lyrics_from_notes();
        self.keep_draft();
        if self.player.playing || self.job.is_some() || self.screenshot.is_some() {
            ctx.request_repaint();
        }
        self.handle_drops(ctx);
        self.game_tick(ctx);
        if self.preview {
            self.preview_ui(ctx);
            self.screenshot_step(ctx);
            return;
        }
        // the kiosk is the whole screen: no menu bar
        if !(self.screen == Screen::Game && self.game.kiosk) {
            self.top_bar(ctx);
            self.installs_strip(ctx);
        }
        if self.screen == Screen::Home {
            self.home(ctx);
        } else if self.screen == Screen::Game {
            self.game_screen(ctx);
        } else {
            self.steps_bar(ctx);
            self.bottom_bar(ctx);
            self.left_panel(ctx);
            self.right_panel(ctx);
            egui::CentralPanel::default().frame(egui::Frame::new().fill(self.th.bg)).show(ctx, |ui| {
                self.karaoke_strip(ui);
                self.overview_strip(ui);
                let r = ui.available_rect_before_wrap();
                self.anchor("editor", r);
                self.editor_panes(ui);
            });
        }
        if self.show_help {
            self.help_window(ctx);
        }
        if self.show_tools {
            self.tools_window(ctx);
        }
        if self.show_about {
            self.about_window(ctx);
        }
        if self.show_prefs {
            self.prefs_window(ctx);
        }
        if self.screen == Screen::Editor {
            self.yt_offer_window(ctx);
        }
        if self.replace.is_some() {
            self.replace_window(ctx);
        }
        // (in the game, the players and their microphones are in its own screen)
        if self.show_singers && self.screen != Screen::Game {
            self.singers_window(ctx);
        }
        if self.ghost.as_ref().is_some_and(|g| g.show_window) {
            self.ghost_window(ctx);
        }
        if self.show_log {
            self.log_window(ctx);
        }
        if self.show_manual {
            self.manual_window(ctx);
        }
        if self.show_debug {
            self.debug_window(ctx);
        }
        if self.midi_import.is_some() {
            self.midi_window(ctx);
        }
        if self.show_setup {
            self.setup_window(ctx);
        } else if self.tour.is_some() {
            self.tour_overlay(ctx);
        }
        if self.checks.show {
            self.checks_window(ctx);
        }
        if self.history.show {
            self.history_window(ctx);
        }
        if self.duet.show {
            self.duet_window(ctx);
        }
        if self.libcheck.show {
            self.library_window(ctx);
        }
        if self.lrc.show {
            self.lrc_window(ctx);
        }
        if self.libview.show_tags {
            self.tags_window(ctx);
        }
        if self.libview.ask_remove.is_some() {
            self.remove_window(ctx);
        }
        if self.lyrics_check.show {
            self.lyrics_check_window(ctx);
        }
        if self.score_state.show {
            self.score_window(ctx);
        }
        if self.transcribe.show {
            self.transcribe_window(ctx);
        }
        if self.converter.show || self.converter.running.is_some() {
            self.converter_window(ctx);
        }
        if self.manager.show || self.manager.pending.is_some() {
            self.manager_window(ctx);
        }
        if self.cleanup.show {
            self.cleanup_window(ctx);
        }
        self.tour_window(ctx);
        if self.final_check.show {
            self.final_check_window(ctx);
        }
        if self.profile.show {
            self.profile_window(ctx);
        }
        if self.stems.show {
            self.stems_window(ctx);
        }
        if self.voice.show && !self.in_game() {
            self.voice_window(ctx);
        }
        if self.screen == Screen::Editor {
            self.find_window(ctx);
            self.clone_window(ctx);
        }
        if self.spell.show {
            self.spelling_window(ctx);
        } else {
            self.spell_tick();
        }
        self.close_guard(ctx);
        self.leave_song_modal(ctx);
        self.history_tick(ctx);
        self.autosave_tick();
        self.loop_tick();
        win::tidy(ctx);
        self.screenshot_step(ctx);
    }
}

impl App {
    // the person asks for one of these windows: if it was already open, it comes to the front

    fn open_prefs(&mut self) {
        self.show_prefs = true;
        win::raise(t("⚙ Preferencias"));
    }

    fn open_manual(&mut self) {
        self.show_manual = true;
        win::raise(t("📖 Manual de uso"));
    }

    fn open_log(&mut self) {
        self.show_log = true;
        win::raise(t("Registro de tareas"));
    }

    fn screenshot_step(&mut self, ctx: &egui::Context) {
        let Some(path) = self.screenshot.clone() else { return };
        if self.job.is_none() || self.frames > 0 {
            self.frames += 1;
        }
        if self.frames >= 120 && !self.shot_sent {
            self.shot_sent = true;
            ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(egui::UserData::default()));
        }
        let shot = ctx.input(|i| {
            i.raw.events.iter().find_map(|e| if let egui::Event::Screenshot { image, .. } = e { Some(image.clone()) } else { None })
        });
        if let Some(img) = shot {
            let [w, h] = img.size;
            let raw: Vec<u8> = img.pixels.iter().flat_map(egui::Color32::to_array).collect();
            if let Some(dir) = path.parent() {
                if !dir.as_os_str().is_empty() {
                    let _ = std::fs::create_dir_all(dir);
                }
            }
            if let Some(buf) = image::RgbaImage::from_raw(w as u32, h as u32, raw) {
                if let Err(e) = buf.save(&path) {
                    eprintln!("no se pudo guardar la captura: {e}");
                }
            }
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }
}

/// How the window draws (graphics card, way of drawing), for the debug report.
fn renderer_info(cc: &eframe::CreationContext<'_>) -> String {
    let info = if let Some(rs) = &cc.wgpu_render_state {
        let i = rs.adapter.get_info();
        format!("wgpu · {} · {:?} · {:?} · {}", i.name, i.backend, i.device_type, i.driver_info)
    } else if cc.gl.is_some() {
        "OpenGL (glow)".to_string()
    } else {
        "?".to_string()
    };
    crate::debug::log(format!("dibujo: {info}"));
    info
}
