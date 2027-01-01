//! «Modo kiosko» of the game: full screen, the songs in a grid of covers. The chosen song plays
//! a piece of its music (and its video, when it has one) in a big preview on the right, and the
//! game's options (players, difficulty, look, list, folder, order, records, party) open from a
//! menu bar at the top. Everything works with the keyboard, the mouse or a game controller.
//! «Sorpréndeme» picks a song at random, and when nobody touches anything for a while a
//! screen saver goes through the songs with their covers and videos.

use crate::i18n::{t, tf};

use super::*;
use crate::pad::{Btn, PadMsg};
use crate::project::SongEntry;
use egui::{Align2, FontId, Pos2, Rect, RichText, Sense, Stroke, StrokeKind};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::time::{Duration, Instant};

/// The menus of the top bar.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(super) enum KMenu {
    Songs,
    List,
    Players,
    Rules,
    Look,
    Order,
    Grid,
    Records,
    Party,
    /// what the songs picked at random have to be like
    Random,
}

/// The menus in the order of the top bar.
const MENUS: [KMenu; 10] = [KMenu::Songs, KMenu::List, KMenu::Players, KMenu::Rules, KMenu::Look, KMenu::Order, KMenu::Grid, KMenu::Records, KMenu::Party, KMenu::Random];
/// Place in the top bar of «Sorpréndeme» and «Salir» (after the menus).
const BAR_SURPRISE: usize = MENUS.len();

/// How the grid is ordered (and grouped).
#[derive(Clone, Copy, PartialEq, Default, Debug)]
pub(super) enum KSort {
    #[default]
    Artist,
    Title,
    Year,
    Genre,
    Language,
    Edition,
    MostSung,
    /// the last ones sung
    Recent,
    /// the last ones added to the folder
    Added,
}

impl KSort {
    /// In the order they are saved (new ones go at the end).
    const ALL: [KSort; 9] = [KSort::Artist, KSort::Title, KSort::Year, KSort::Genre, KSort::Language, KSort::Edition, KSort::MostSung, KSort::Recent, KSort::Added];
    /// In the order they are shown.
    pub const SHOWN: [KSort; 9] = [KSort::Artist, KSort::Title, KSort::Added, KSort::Year, KSort::Genre, KSort::Language, KSort::Edition, KSort::MostSung, KSort::Recent];

    /// The one saved in the settings with this name.
    pub fn from_config(c: &crate::config::Config, key: &str) -> KSort {
        *KSort::ALL.get(c.get_f32(key, 0.0) as usize).unwrap_or(&KSort::Artist)
    }

    pub fn label(self) -> &'static str {
        match self {
            KSort::Artist => t("Artista"),
            KSort::Title => t("Título"),
            KSort::Year => t("Año"),
            KSort::Genre => t("Género"),
            KSort::Language => t("Idioma"),
            KSort::Edition => t("Edición"),
            KSort::MostSung => t("Más cantadas"),
            KSort::Recent => t("Cantadas hace poco"),
            KSort::Added => t("Últimas añadidas"),
        }
    }

    pub fn index(self) -> usize {
        Self::ALL.iter().position(|s| *s == self).unwrap_or(0)
    }
}

enum Cover {
    Loading,
    Ready(egui::TextureHandle),
    Missing,
}

/// A loaded cover: the song's .txt and the picture (None when it has none).
type CoverMsg = (PathBuf, Option<egui::ColorImage>);

/// Covers decoded at once, at most.
const COVER_JOBS: usize = 6;
/// Sizes of the covers in the grid (width) and the one it starts with.
const TILE_SIZES: [f32; 5] = [120.0, 160.0, 210.0, 280.0, 380.0];
const TILE_NORMAL: usize = 2;
/// Room between the covers: close together, normal, apart.
const TILE_GAPS: [f32; 3] = [5.0, 16.0, 30.0];
/// Covers per row that can be asked for, and the narrowest a cover gets.
const MIN_COLS: usize = 2;
const MAX_COLS: usize = 16;
const MIN_TILE: f32 = 84.0;

/// How many covers go in a row of `width`, and how wide each one is. `want`: the number asked for
/// (0: as many as fit at about `size`). Never so many that they can't be seen, nor so few that a
/// cover is taller than `view_h`, what is seen of the grid.
fn grid_layout(width: f32, view_h: f32, want: usize, size: f32, gap: f32) -> (usize, f32) {
    let wide = |cols: usize| (width + gap) / cols as f32 - gap;
    if want == 0 {
        let cols = ((width + gap) / (size + gap)).floor().max(1.0) as usize;
        // the covers grow a little to fill the whole width
        return (cols, wide(cols).clamp(size * 0.7, (size * 1.6).max(160.0)));
    }
    let most = (((width + gap) / (MIN_TILE + gap)).floor() as usize).max(1);
    let mut cols = want.clamp(1, most);
    while cols < most && wide(cols) > view_h.max(200.0) {
        cols += 1;
    }
    (cols, wide(cols).max(MIN_TILE.min(width)))
}
/// Height of a group's title in the grid.
const HEAD_H: f32 = 54.0;
/// Seconds on a song before its music starts.
const PREVIEW_DELAY: f32 = 0.45;
/// How long «Sorpréndeme» spins before stopping on a song.
const SPIN_S: f32 = 2.8;
/// Seconds each song stays on the screen saver.
const SAVER_SONG_S: u64 = 12;

/// One row of covers in the grid: songs start..end, its top and height, and the height of
/// the group title just above it (0 when there is none).
#[derive(Clone, Copy)]
struct KRow {
    start: usize,
    end: usize,
    y: f32,
    head: f32,
}

/// «Sorpréndeme» running: it jumps from song to song, slower and slower, and stops.
struct Spin {
    start: Instant,
    next: Instant,
    done: Option<Instant>,
}

/// The screen saver on: the song shown since `since`, the next one at `next`.
struct Saver {
    since: Instant,
    next: Instant,
}

/// How big the title under a cover is, for the width of its tile.
fn text_scale(tile_w: f32) -> f32 {
    (tile_w / 210.0).clamp(0.75, 1.3)
}

pub(super) struct KioskView {
    /// the chosen song (index in the list as shown)
    pub sel: usize,
    pub menu: Option<KMenu>,
    pub sel_at: Instant,
    pub last_sel: Option<PathBuf>,
    covers: HashMap<PathBuf, Cover>,
    tx: Sender<CoverMsg>,
    rx: Receiver<CoverMsg>,
    in_flight: usize,
    video: Option<crate::video::VideoStream>,
    video_tex: Option<(PathBuf, egui::TextureHandle)>,
    cols: usize,
    /// the grid's rows as last drawn (to move up and down with the keys)
    rows: Vec<KRow>,
    /// a song to bring into view
    scroll_to: Option<usize>,
    offset: f32,
    view_h: f32,
    /// details of the chosen song
    info: Option<(PathBuf, Option<SongInfo>)>,
    pub sort: KSort,
    /// a title for each artist, year, genre…
    pub group: bool,
    /// only the songs like this
    pub only: super::randomrules::RandomRules,
    /// the grid: size of the covers (index in TILE_SIZES), title and artist under them, the
    /// little signs over them, and the panel of the chosen song (0 normal, 1 narrow, 2 hidden)
    pub tile: usize,
    /// covers per row (0: those that fit with the size chosen) and the room between them
    pub per_row: usize,
    pub gap: usize,
    /// how far Ctrl + wheel has gone towards one cover more or less
    wheel: f32,
    pub tile_text: bool,
    pub tile_icons: bool,
    pub panel: u8,
    /// size of everything in the kiosk and while singing, over the automatic one (1 = as it is)
    pub scale: f32,
    spin: Option<Spin>,
    seed: u64,
    /// minutes without touching anything before the screen saver (0: never)
    pub saver_min: u32,
    /// the screen saver plays the songs' music and video
    pub saver_music: bool,
    saver: Option<Saver>,
    last_input: Instant,
    /// a song to find in the grid (from the records), by stats::key
    goto: Option<String>,
    /// «Borrar las estadísticas» was pressed once
    confirm_clear: bool,
    /// «leave the kiosk?» is on screen
    confirm_exit: bool,
    /// a song sung or listened to straight away («Cantar ya», «Solo escuchar»): it goes first
    /// in the list only while it plays, and leaves it on coming back
    one_off: Option<PathBuf>,
    /// buttons of a game controller that aren't keys (Y, Select, Start)
    pad_actions: Vec<Btn>,
    search_id: Option<egui::Id>,
    /// the «¿Quién la pide?» box
    name_id: Option<egui::Id>,
    /// the buttons of the top bar (menus, «Sorpréndeme», «Salir»), to move along them with the keys
    bar_ids: Vec<egui::Id>,
    /// the last one of them that had the focus
    bar_last: usize,
    /// give the focus to this button of the top bar
    focus_bar: Option<usize>,
}

impl Default for KioskView {
    fn default() -> Self {
        let (tx, rx) = channel();
        let seed = game::clock_seed();
        KioskView {
            sel: 0,
            menu: None,
            sel_at: Instant::now(),
            last_sel: None,
            covers: HashMap::new(),
            tx,
            rx,
            in_flight: 0,
            video: None,
            video_tex: None,
            cols: 1,
            rows: vec![],
            scroll_to: None,
            offset: 0.0,
            view_h: 400.0,
            info: None,
            sort: KSort::Artist,
            group: false,
            only: Default::default(),
            tile: TILE_NORMAL,
            per_row: 0,
            gap: 1,
            wheel: 0.0,
            tile_text: true,
            tile_icons: true,
            panel: 0,
            scale: 1.0,
            spin: None,
            seed,
            saver_min: 2,
            saver_music: true,
            saver: None,
            last_input: Instant::now(),
            goto: None,
            confirm_clear: false,
            confirm_exit: false,
            one_off: None,
            pad_actions: vec![],
            search_id: None,
            name_id: None,
            bar_ids: vec![],
            bar_last: 0,
            focus_bar: None,
        }
    }
}

impl KioskView {
    pub fn from_config(c: &crate::config::Config) -> KioskView {
        KioskView {
            sort: KSort::from_config(c, "kiosko_orden"),
            tile: (c.get_f32("kiosko_portadas", TILE_NORMAL as f32) as usize).min(TILE_SIZES.len() - 1),
            per_row: Some(c.get_f32("kiosko_por_fila", 0.0) as usize).filter(|n| *n >= MIN_COLS).map_or(0, |n| n.min(MAX_COLS)),
            gap: (c.get_f32("kiosko_separacion", 1.0) as usize).min(TILE_GAPS.len() - 1),
            tile_text: c.get("kiosko_textos") != Some("0"),
            tile_icons: c.get("kiosko_iconos") != Some("0"),
            panel: (c.get_f32("kiosko_panel", 0.0) as u8).min(2),
            scale: c.get_f32("kiosko_tamano", 1.0).clamp(0.6, 1.6),
            group: c.get("kiosko_agrupar") == Some("1"),
            only: super::randomrules::RandomRules::from_config(c, "kiosko"),
            saver_min: c.get_f32("salvapantallas_min", 2.0) as u32,
            saver_music: c.get("salvapantallas_musica") != Some("0"),
            ..Default::default()
        }
    }

    pub fn to_config(&self, c: &mut crate::config::Config) {
        c.set("kiosko_orden", self.sort.index());
        c.set("kiosko_agrupar", if self.group { "1" } else { "0" });
        self.only.to_config(c, "kiosko");
        c.set("kiosko_portadas", self.tile);
        c.set("kiosko_por_fila", self.per_row);
        c.set("kiosko_separacion", self.gap);
        c.set("kiosko_textos", if self.tile_text { "1" } else { "0" });
        c.set("kiosko_iconos", if self.tile_icons { "1" } else { "0" });
        c.set("kiosko_panel", self.panel);
        c.set("kiosko_tamano", format!("{:.1}", self.scale));
        c.set("salvapantallas_min", self.saver_min);
        c.set("salvapantallas_musica", if self.saver_music { "1" } else { "0" });
    }

    /// Where the last button of the bar («Salir») was drawn.
    #[cfg(test)]
    pub fn bar_place(&self, ctx: &egui::Context) -> Option<Rect> {
        self.bar_ids.last().and_then(|id| ctx.read_response(*id)).map(|r| r.rect)
    }

    fn rand(&mut self) -> u64 {
        self.seed ^= self.seed << 13;
        self.seed ^= self.seed >> 7;
        self.seed ^= self.seed << 17;
        self.seed
    }

    /// Take the covers that finished loading.
    fn poll(&mut self, ctx: &egui::Context) {
        while let Ok((txt, img)) = self.rx.try_recv() {
            self.in_flight = self.in_flight.saturating_sub(1);
            let c = match img {
                Some(img) => Cover::Ready(ctx.load_texture(format!("cover:{}", txt.display()), img, egui::TextureOptions::LINEAR)),
                None => Cover::Missing,
            };
            self.covers.insert(txt, c);
        }
        if self.in_flight > 0 {
            ctx.request_repaint_after(Duration::from_millis(60));
        }
    }

    /// The cover of a song, starting to load it if it isn't yet.
    fn cover(&mut self, txt: &Path) -> Option<egui::TextureHandle> {
        match self.covers.get(txt) {
            Some(Cover::Ready(t)) => return Some(t.clone()),
            Some(_) => return None,
            None => {}
        }
        if self.in_flight >= COVER_JOBS {
            return None;
        }
        // a very long scroll: forget the covers loaded so far rather than keep thousands
        if self.covers.len() > 600 {
            self.covers.retain(|_, c| matches!(c, Cover::Loading));
        }
        self.covers.insert(txt.to_path_buf(), Cover::Loading);
        self.in_flight += 1;
        let tx = self.tx.clone();
        let txt = txt.to_path_buf();
        std::thread::spawn(move || {
            let img = cover_image(&txt);
            let _ = tx.send((txt, img));
        });
        None
    }
}

/// Game controllers: the buttons coming from the pad thread, and the directions held down
/// (they repeat, like a key held down).
#[derive(Default)]
pub(super) struct PadState {
    rx: Option<Receiver<PadMsg>>,
    held: Vec<(Btn, Instant)>,
    /// a controller has been used (its help is shown)
    pub used: bool,
}

impl PadState {
    pub fn start(ctx: &egui::Context) -> PadState {
        PadState { rx: Some(crate::pad::start(ctx.clone())), ..Default::default() }
    }
}

/// Put the songs (or references to them) in order.
/// `played`: how many times a song was sung and when it was last (seconds since 1970).
pub(super) fn sort_songs<E: std::borrow::Borrow<SongEntry>>(v: &mut [E], sort: KSort, played: &dyn Fn(&SongEntry) -> (u32, u64)) {
    use std::cmp::Reverse;
    let low = |s: &str| s.trim().to_lowercase();
    let at = |e: &SongEntry| (low(&e.artist), low(&e.title));
    let named = |s: &str| (s.trim().is_empty(), low(s));
    // (each song's key is worked out once: there can be thousands)
    match sort {
        KSort::Artist => v.sort_by_cached_key(|e| at(e.borrow())),
        KSort::Title => v.sort_by_cached_key(|e| (low(&e.borrow().title), low(&e.borrow().artist))),
        KSort::Year => v.sort_by_cached_key(|e| (year_of(e.borrow()).is_none(), year_of(e.borrow()), at(e.borrow()))),
        KSort::Genre => v.sort_by_cached_key(|e| (named(&e.borrow().genre), at(e.borrow()))),
        KSort::Language => v.sort_by_cached_key(|e| (named(&e.borrow().language), at(e.borrow()))),
        KSort::Edition => v.sort_by_cached_key(|e| (named(&e.borrow().edition), at(e.borrow()))),
        KSort::MostSung => v.sort_by_cached_key(|e| (Reverse(played(e.borrow()).0), at(e.borrow()))),
        KSort::Recent => v.sort_by_cached_key(|e| (Reverse(played(e.borrow()).1), at(e.borrow()))),
        KSort::Added => v.sort_by_cached_key(|e| (Reverse(e.borrow().added), at(e.borrow()))),
    }
}

/// A drop-down list to choose the order of the songs. True when it changes.
pub(super) fn sort_combo(ui: &mut egui::Ui, id: &str, sort: &mut KSort) -> bool {
    let before = *sort;
    kit::choice(ui, id, 120.0, format!("↕ {}", sort.label()), KSort::SHOWN.map(|s| format!("↕ {}", s.label())), |ui| {
            for s in KSort::SHOWN {
                ui.selectable_value(sort, s, s.label());
            }
        })
        .on_hover_text(t("Ordenar por"));
    *sort != before
}

fn year_of(e: &SongEntry) -> Option<i32> {
    e.year.trim().chars().take(4).collect::<String>().parse::<i32>().ok()
}

/// Which songs, in which order, and where each group starts: (index, group title).
/// `played`: how many times a song was sung and when it was last (seconds since 1970).
pub(super) fn order_songs(mut v: Vec<SongEntry>, sort: KSort, group: bool, played: &dyn Fn(&SongEntry) -> (u32, u64)) -> (Vec<SongEntry>, Vec<(usize, String)>) {
    let plays = |e: &SongEntry| played(e).0;
    let last = |e: &SongEntry| played(e).1;
    let low = |s: &str| s.trim().to_lowercase();
    sort_songs(&mut v, sort, played);
    let mut groups = vec![];
    if group {
        let title_of = |e: &SongEntry| -> String {
            let or = |s: &str, none: &str| if s.trim().is_empty() { none.to_string() } else { s.trim().to_string() };
            match sort {
                KSort::Artist => or(&e.artist, t("Sin artista")),
                KSort::Title => e.title.trim().chars().next().filter(|c| c.is_alphabetic()).map(|c| c.to_uppercase().to_string()).unwrap_or_else(|| "#".into()),
                KSort::Year => match year_of(e) {
                    Some(y) => format!("{}–{}", y / 10 * 10, y / 10 * 10 + 9),
                    None => t("Sin año").to_string(),
                },
                KSort::Genre => or(&e.genre, t("Sin género")),
                KSort::Language => or(&e.language, t("Sin idioma")),
                KSort::Edition => or(&e.edition, t("Sin edición")),
                KSort::MostSung => match plays(e) {
                    0 => t("Sin cantar todavía").to_string(),
                    1 => t("Cantada una vez").to_string(),
                    n => tf("Cantada {} veces", &[n.to_string()]),
                },
                KSort::Recent => match last(e) {
                    0 => t("Sin cantar todavía").to_string(),
                    s => tf("Cantada el {}", &[super::stats::day_of(s)]),
                },
                KSort::Added => match e.added {
                    0 => t("Sin fecha").to_string(),
                    s => tf("Añadidas el {}", &[super::stats::day_of(s)]),
                },
            }
        };
        let mut last: Option<String> = None;
        for (i, e) in v.iter().enumerate() {
            let g = title_of(e);
            if last.as_deref().map(low) != Some(low(&g)) {
                groups.push((i, g.clone()));
                last = Some(g);
            }
        }
    }
    (v, groups)
}

/// The song's cover, small: its #COVER, else a picture in its folder that looks like one.
pub(super) fn cover_image(txt: &Path) -> Option<egui::ColorImage> {
    let dir = txt.parent()?;
    let (text, _) = crate::textenc::read(txt).ok()?;
    let tagged = text.lines().take(60).find_map(|l| {
        let (k, v) = l.strip_prefix('#')?.split_once(':')?;
        (k.trim().eq_ignore_ascii_case("COVER") && !v.trim().is_empty()).then(|| dir.join(v.trim()))
    });
    let path = tagged.filter(|p| p.is_file()).or_else(|| {
        let is_img = |p: &Path| p.extension().map(|e| matches!(e.to_string_lossy().to_lowercase().as_str(), "jpg" | "jpeg" | "png" | "webp")).unwrap_or(false);
        let imgs: Vec<PathBuf> = std::fs::read_dir(dir).ok()?.flatten().map(|e| e.path()).filter(|p| is_img(p)).collect();
        let name = |p: &PathBuf| p.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
        imgs.iter().find(|p| name(p).contains("[co]") || name(p).contains("cov")).or_else(|| imgs.iter().find(|p| !name(p).contains("[bg]") && !name(p).contains("back"))).cloned()
    })?;
    let img = image::open(&path).ok()?.thumbnail(320, 320).to_rgba8();
    let (w, h) = img.dimensions();
    Some(egui::ColorImage::from_rgba_unmultiplied([w as usize, h as usize], img.as_raw()))
}

/// One line of text cut with «…» to fit `width`.
fn one_line(ui: &egui::Ui, text: &str, size: f32, color: Color32, width: f32) -> std::sync::Arc<egui::Galley> {
    let mut job = egui::text::LayoutJob::single_section(text.to_string(), egui::TextFormat::simple(FontId::proportional(size), color));
    job.wrap = egui::text::TextWrapping::truncate_at_width(width);
    ui.fonts(|f| f.layout_job(job))
}

/// Draw `tex` filling `r` (cut to keep its shape).
fn paint_cover(p: &egui::Painter, tex: &egui::TextureHandle, r: Rect, tint: Color32) {
    let sz = tex.size_vec2();
    let (ra, ta) = (r.width() / r.height(), sz.x / sz.y.max(1.0));
    let uv = if ta > ra {
        let w = ra / ta;
        Rect::from_min_max(Pos2::new((1.0 - w) / 2.0, 0.0), Pos2::new((1.0 + w) / 2.0, 1.0))
    } else {
        let h = ta / ra;
        Rect::from_min_max(Pos2::new(0.0, (1.0 - h) / 2.0), Pos2::new(1.0, (1.0 + h) / 2.0))
    };
    p.image(tex.id(), r, uv, tint);
}

/// A colour of its own for a song without a cover.
fn song_color(e: &SongEntry) -> Color32 {
    let h = e.artist.bytes().chain(e.title.bytes()).fold(7u32, |a, b| a.wrapping_mul(31).wrapping_add(b as u32));
    let hue = (h % 360) as f32 / 360.0;
    egui::ecolor::HsvaGamma { h: hue, s: 0.55, v: 0.42, a: 1.0 }.into()
}

impl App {
    /// Turn the kiosk on or off (it is full screen).
    pub(super) fn set_kiosk(&mut self, ctx: &egui::Context, on: bool) {
        self.game.kiosk = on;
        self.game.kv.menu = None;
        self.game.kv.spin = None;
        self.game.kv.saver = None;
        // the song being listened to stops when going in or out of the kiosk
        self.game.clip.stop();
        ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(on));
        if !on {
            self.game.kv.video = None;
        }
        self.save_config();
    }

    /// Coming back from a song (or from another window) the kiosk goes full screen again.
    pub(super) fn kiosk_keep_fullscreen(&self, ctx: &egui::Context) {
        if ctx.input(|i| i.viewport().fullscreen) == Some(false) {
            ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(true));
        }
    }

    /// Sing `e` now; the rest of the list follows it.
    fn kiosk_sing_now(&mut self, e: &SongEntry) {
        self.kiosk_drop_one_off();
        // already in the list: it just moves to the front; if not, it is only there while it plays
        let listed = self.game.playlist.iter().any(|x| x.txt == e.txt);
        self.game.kv.one_off = (!listed).then(|| e.txt.clone());
        self.game.playlist.retain(|x| x.txt != e.txt);
        self.game.playlist.insert(0, e.clone());
        self.game.kv.video = None;
        self.game.kv.spin = None;
        self.game_start();
    }

    /// Back from a song sung straight away: it leaves the list (it was never added to it).
    pub(super) fn kiosk_drop_one_off(&mut self) {
        if let Some(p) = self.game.kv.one_off.take() {
            self.game.playlist.retain(|x| x.txt != p);
        }
    }

    fn kiosk_toggle_in_list(&mut self, e: &SongEntry) {
        if let Some(i) = self.game.playlist.iter().position(|x| x.txt == e.txt) {
            self.game.playlist.remove(i);
            self.game.requests.remove(&e.txt);
        } else {
            self.game.playlist.push(e.clone());
            // who asked for it, to say «Le toca a…» when its turn comes
            let who = self.game.requester.trim().to_string();
            if !who.is_empty() {
                self.game.requests.insert(e.txt.clone(), who);
            }
        }
    }

    fn kiosk_select(&mut self, i: usize) {
        self.game.kv.sel = i;
        self.game.kv.scroll_to = Some(i);
    }

    /// The order or the filters changed: back to the first song, and remember them.
    fn kiosk_reordered(&mut self) {
        self.kiosk_select(0);
        self.save_config();
    }

    /// «Sorpréndeme»: start spinning over the `n` songs shown.
    fn kiosk_surprise(&mut self, shown: &[SongEntry]) {
        if shown.is_empty() {
            return;
        }
        if self.random_pool(shown).is_empty() {
            // no song is like that: to the criteria, where it says so
            self.game.kv.spin = None;
            self.game.kv.menu = Some(KMenu::Random);
            return;
        }
        let now = Instant::now();
        self.game.kv.menu = None;
        self.game.kv.spin = Some(Spin { start: now, next: now, done: None });
        self.game.clip.stop();
    }

    /// Game controller buttons become keys (only on the game's screens): the cross and the
    /// stick are the arrows, A is Enter, B is Esc, X is Space, the shoulder buttons turn pages.
    /// Y, Select and Start do things of their own in the kiosk.
    pub(super) fn pad_input(&mut self, ctx: &egui::Context, raw: &mut egui::RawInput) {
        let Some(rx) = &self.game.pad.rx else { return };
        let msgs: Vec<PadMsg> = rx.try_iter().collect();
        let now = Instant::now();
        let in_game = self.screen == Screen::Game;
        let kiosk_setup = in_game && self.game.kiosk && self.game.phase == game::Phase::Setup;
        let key_of = |b: Btn| -> Option<(egui::Key, egui::Modifiers)> {
            use egui::{Key, Modifiers};
            Some(match b {
                Btn::Up => (Key::ArrowUp, Modifiers::NONE),
                Btn::Down => (Key::ArrowDown, Modifiers::NONE),
                Btn::Left => (Key::ArrowLeft, Modifiers::NONE),
                Btn::Right => (Key::ArrowRight, Modifiers::NONE),
                Btn::A => (Key::Enter, Modifiers::NONE),
                Btn::B => (Key::Escape, Modifiers::NONE),
                Btn::X => (Key::Space, Modifiers::NONE),
                Btn::Lb => (Key::PageUp, Modifiers::NONE),
                Btn::Rb => (Key::PageDown, Modifiers::NONE),
                Btn::Start if !kiosk_setup => (Key::Space, Modifiers::NONE),
                _ => return None,
            })
        };
        let send = |raw: &mut egui::RawInput, k: egui::Key, m: egui::Modifiers| {
            for pressed in [true, false] {
                raw.events.push(egui::Event::Key { key: k, physical_key: None, pressed, repeat: false, modifiers: m });
            }
        };
        for (b, down) in msgs {
            self.game.pad.held.retain(|h| h.0 != b);
            if !down || !in_game {
                continue;
            }
            self.game.pad.used = true;
            self.game.kv.last_input = now;
            // the screen saver only goes away
            if kiosk_setup && self.game.kv.saver.take().is_some() {
                continue;
            }
            match key_of(b) {
                Some((k, m)) => {
                    send(raw, k, m);
                    if matches!(b, Btn::Up | Btn::Down | Btn::Left | Btn::Right | Btn::Lb | Btn::Rb) {
                        self.game.pad.held.push((b, now + Duration::from_millis(420)));
                    }
                }
                None if kiosk_setup => self.game.kv.pad_actions.push(b),
                None => {}
            }
        }
        // held directions repeat
        for h in &mut self.game.pad.held {
            if now >= h.1 {
                h.1 = now + Duration::from_millis(110);
                if let Some((k, m)) = key_of(h.0) {
                    send(raw, k, m);
                }
            }
        }
        if !self.game.pad.held.is_empty() {
            ctx.request_repaint_after(Duration::from_millis(30));
        }
    }

    /// Keyboard (and controller): arrows to move, Enter to sing, Space to add to the list,
    /// typing to search.
    fn kiosk_keys(&mut self, ctx: &egui::Context, shown: &[SongEntry]) {
        let pressed = |k: egui::Key| ctx.input(|i| i.key_pressed(k));
        let actions = std::mem::take(&mut self.game.kv.pad_actions);
        // «Sorpréndeme» spinning: only Esc (stop now, on the song it is at)
        if let Some(sp) = &self.game.kv.spin {
            if sp.done.is_none() {
                if pressed(egui::Key::Escape) {
                    self.game.kv.spin = None;
                }
                return;
            }
            if pressed(egui::Key::Escape) {
                self.game.kv.spin = None;
                return;
            }
        }
        // «leave the kiosk?»: Enter (A) leaves, Esc (B) stays
        if self.game.kv.confirm_exit {
            if pressed(egui::Key::Enter) {
                self.game.kv.confirm_exit = false;
                self.set_kiosk(ctx, false);
            } else if pressed(egui::Key::Escape) {
                self.game.kv.confirm_exit = false;
            }
            return;
        }
        let focused = ctx.memory(egui::Memory::focused);
        let on_bar = focused.and_then(|id| self.game.kv.bar_ids.iter().position(|b| *b == id));
        if let Some(i) = on_bar {
            self.game.kv.bar_last = i;
        }
        let surrender = |ctx: &egui::Context| {
            ctx.memory_mut(|m| {
                if let Some(id) = m.focused() {
                    m.surrender_focus(id);
                }
            });
        };
        // Select on the controller: to the menu bar and back
        if actions.contains(&Btn::Select) {
            if on_bar.is_some() || self.game.kv.menu.is_some() {
                self.game.kv.menu = None;
                surrender(ctx);
            } else {
                self.game.kv.focus_bar = Some(self.game.kv.bar_last);
            }
            return;
        }
        if pressed(egui::Key::Escape) {
            if let Some(m) = self.game.kv.menu {
                // back to its button in the bar
                self.game.kv.menu = None;
                self.game.kv.focus_bar = MENUS.iter().position(|x| *x == m);
            } else if !self.game.filter.is_empty() && on_bar.is_none() {
                self.game.filter.clear();
                self.kiosk_select(0);
            } else {
                self.kiosk_ask_exit(ctx);
            }
            return;
        }
        let arrow = [egui::Key::ArrowUp, egui::Key::ArrowDown, egui::Key::ArrowLeft, egui::Key::ArrowRight].into_iter().any(pressed);
        if let Some(m) = self.game.kv.menu {
            // in a menu the arrows move from one option to the next (egui does it), and the
            // page keys (LB / RB) go to the menu before or after
            let k = MENUS.iter().position(|x| *x == m).unwrap_or(0);
            let to = if pressed(egui::Key::PageDown) {
                Some((k + 1) % MENUS.len())
            } else if pressed(egui::Key::PageUp) {
                Some((k + MENUS.len() - 1) % MENUS.len())
            } else {
                None
            };
            if let Some(to) = to {
                self.game.kv.menu = Some(MENUS[to]);
                self.game.kv.focus_bar = Some(to);
            } else if focused.is_none() && arrow {
                // nothing chosen yet: start from the menu's button
                self.game.kv.focus_bar = Some(k);
            }
            return;
        }
        if shown.is_empty() {
            if arrow && on_bar.is_none() {
                self.game.kv.focus_bar = Some(self.game.kv.bar_last);
            }
            return;
        }
        // moving along the top bar: left and right (egui), down goes back to the songs
        if on_bar.is_some() {
            if pressed(egui::Key::ArrowDown) {
                surrender(ctx);
            }
            return;
        }
        // typing in the search box: the keys are for it (down goes back to the songs)
        if let Some(id) = focused {
            if Some(id) == self.game.kv.search_id {
                if pressed(egui::Key::ArrowDown) {
                    surrender(ctx);
                }
                return;
            }
            // typing who asks for the song: Enter adds it to the list
            if Some(id) == self.game.kv.name_id {
                if pressed(egui::Key::Enter) {
                    if let Some(e) = shown.get(self.game.kv.sel.min(shown.len().saturating_sub(1))).cloned() {
                        if !self.game.playlist.iter().any(|x| x.txt == e.txt) {
                            self.kiosk_toggle_in_list(&e);
                        }
                    }
                    surrender(ctx);
                } else if pressed(egui::Key::ArrowDown) || pressed(egui::Key::Escape) {
                    surrender(ctx);
                }
                return;
            }
            // a button left with the focus (a song, the side panel…): let it go
            ctx.memory_mut(|m| m.surrender_focus(id));
        }
        let n = shown.len();
        let before = self.game.kv.sel.min(n - 1);
        let mut sel = before;
        let rows = self.game.kv.rows.clone();
        let row_of = |i: usize| rows.iter().position(|r| i >= r.start && i < r.end);
        // up and down keep the column, also across group titles
        let vertical = |sel: usize, d: i64| -> usize {
            match row_of(sel) {
                Some(ri) => {
                    let col = sel - rows[ri].start;
                    let to = (ri as i64 + d).clamp(0, rows.len() as i64 - 1) as usize;
                    (rows[to].start + col).min(rows[to].end - 1)
                }
                None => (sel as i64 + d * self.game.kv.cols.max(1) as i64).clamp(0, n as i64 - 1) as usize,
            }
        };
        if pressed(egui::Key::ArrowRight) {
            sel = (sel + 1).min(n - 1);
        }
        if pressed(egui::Key::ArrowLeft) {
            sel = sel.saturating_sub(1);
        }
        // up from the first row: to the menu bar
        if pressed(egui::Key::ArrowUp) && row_of(before).map(|r| r == 0).unwrap_or(before < self.game.kv.cols.max(1)) {
            self.game.kv.focus_bar = Some(self.game.kv.bar_last);
            return;
        }
        for (k, d) in [(egui::Key::ArrowDown, 1), (egui::Key::ArrowUp, -1), (egui::Key::PageDown, 3), (egui::Key::PageUp, -3)] {
            if pressed(k) {
                sel = vertical(sel, d);
            }
        }
        if pressed(egui::Key::Home) {
            sel = 0;
        }
        if pressed(egui::Key::End) {
            sel = n - 1;
        }
        if sel != before {
            self.game.kv.spin = None;
            self.kiosk_select(sel);
        }
        let e = shown[sel].clone();
        if pressed(egui::Key::Enter) && self.game_can_sing() {
            self.kiosk_sing_now(&e);
            return;
        }
        if pressed(egui::Key::Space) {
            self.kiosk_toggle_in_list(&e);
        }
        for b in actions {
            match b {
                Btn::Y => self.kiosk_surprise(shown),
                Btn::Start => {
                    if self.game_can_start() {
                        self.game.kv.video = None;
                        self.game_start();
                        return;
                    } else if self.game_can_sing() {
                        self.kiosk_sing_now(&e);
                        return;
                    }
                }
                _ => {}
            }
        }
        // typing searches
        let typed: String = ctx.input(|i| {
            i.events
                .iter()
                .filter_map(|ev| match ev {
                    egui::Event::Text(s) if !s.trim().is_empty() => Some(s.clone()),
                    _ => None,
                })
                .collect()
        });
        if !typed.is_empty() {
            self.game.filter.push_str(&typed);
            self.kiosk_select(0);
        } else if pressed(egui::Key::Backspace) && !self.game.filter.is_empty() {
            self.game.filter.pop();
            self.kiosk_select(0);
        }
    }

    /// A song can start now (nothing busy, no unsaved changes in the editor).
    fn game_can_sing(&self) -> bool {
        !self.busy() && !self.dirty
    }

    /// The kiosk is always dark, like a karaoke machine, whatever the app's theme.
    pub(super) fn kiosk_screen(&mut self, ctx: &egui::Context) {
        let old = ctx.style();
        self.kiosk_style(ctx);
        self.kiosk_draw(ctx);
        ctx.set_style(old);
    }

    /// The kiosk's look: dark and with everything bigger. Also used for the windows it opens.
    pub(super) fn kiosk_style(&self, ctx: &egui::Context) {
        let mut style = (*ctx.style()).clone();
        let mut v = egui::Visuals::dark();
        crate::theme::strong_selection(&mut v, self.th.accent);
        v.hyperlink_color = self.th.accent;
        // brighter text than egui's default grey: it is read from far away on a dark background
        v.widgets.noninteractive.fg_stroke.color = Color32::from_rgb(228, 228, 236);
        v.widgets.inactive.fg_stroke.color = Color32::from_rgb(238, 238, 244);
        v.widgets.hovered.fg_stroke.color = Color32::WHITE;
        v.widgets.active.fg_stroke.color = Color32::WHITE;
        v.widgets.open.fg_stroke.color = Color32::WHITE;
        style.visuals = v;
        // everything bigger: it is used from the sofa, often with a mouse far away
        use egui::TextStyle as S;
        for (k, size) in [(S::Body, 19.0), (S::Button, 19.0), (S::Small, 15.0), (S::Heading, 26.0), (S::Monospace, 17.0)] {
            if let Some(f) = style.text_styles.get_mut(&k) {
                f.size = size;
            }
        }
        style.spacing.button_padding = Vec2::new(14.0, 9.0);
        style.spacing.interact_size = Vec2::new(48.0, 38.0);
        style.spacing.item_spacing = Vec2::new(12.0, 10.0);
        style.spacing.icon_width = 22.0;
        style.spacing.icon_width_inner = 14.0;
        style.spacing.slider_width = 260.0;
        ctx.set_style(style);
    }

    /// The songs to show, in order, with their groups.
    fn kiosk_songs(&self) -> (Vec<SongEntry>, Vec<(usize, String)>) {
        let list = self.game_songs();
        let kv = &self.game.kv;
        let stats = &self.game.stats;
        let found = self.game_filtered(&list);
        let v: Vec<SongEntry> = self.songs_like(&kv.only, &found).into_iter().map(|i| found[i].clone()).collect();
        order_songs(v, kv.sort, kv.group, &|e: &SongEntry| stats.get(e).map(|s| (s.plays, s.last)).unwrap_or((0, 0)))
    }

    /// «Sorpréndeme» and the screen saver, every frame.
    fn kiosk_tick(&mut self, ctx: &egui::Context, shown: &[SongEntry]) -> bool {
        let n = shown.len();
        let now = Instant::now();
        // --- the spin
        if let Some(mut sp) = self.game.kv.spin.take() {
            let el = sp.start.elapsed().as_secs_f32();
            let keep = match sp.done {
                None if now >= sp.next || el >= SPIN_S => {
                    // it only goes through the songs that meet the criteria
                    let pool = self.random_pool(shown);
                    if pool.is_empty() {
                        false
                    } else {
                        let mut k = (self.game.kv.rand() % pool.len() as u64) as usize;
                        if el >= SPIN_S {
                            sp.done = Some(now);
                        } else if pool[k] == self.game.kv.sel {
                            k = (k + 1) % pool.len();
                        }
                        self.kiosk_select(pool[k]);
                        let slow = (el / SPIN_S).powi(2);
                        sp.next = now + Duration::from_secs_f32(0.06 + slow * 0.36);
                        ctx.request_repaint_after(Duration::from_millis(16));
                        true
                    }
                }
                None => {
                    ctx.request_repaint_after(Duration::from_millis(16));
                    true
                }
                Some(d) => d.elapsed().as_secs_f32() < 8.0,
            };
            if keep {
                self.game.kv.spin = Some(sp);
                ctx.request_repaint_after(Duration::from_millis(100));
            }
        }
        // --- the screen saver: any key, button, click or mouse move wakes it up
        let input = ctx.input(|i| {
            i.events.iter().any(|e| {
                matches!(e, egui::Event::Key { .. } | egui::Event::Text(_) | egui::Event::PointerButton { .. } | egui::Event::MouseWheel { .. })
                    || matches!(e, egui::Event::PointerMoved(_)) && i.pointer.velocity().length() > 30.0
            })
        });
        let mut woke = false;
        if input {
            self.game.kv.last_input = now;
            woke = self.game.kv.saver.take().is_some();
        }
        let kv = &self.game.kv;
        let can = kv.saver_min > 0 && kv.menu.is_none() && kv.spin.is_none() && n > 0;
        if !can {
            self.game.kv.saver = None;
        } else {
            if self.game.kv.saver.is_none() && kv.last_input.elapsed().as_secs() >= kv.saver_min as u64 * 60 {
                self.game.kv.saver = Some(Saver { since: now, next: now });
            }
            // to notice when it is time for it
            ctx.request_repaint_after(Duration::from_secs(1));
        }
        if let Some(sv) = &self.game.kv.saver {
            if now >= sv.next {
                let i = (self.game.kv.rand() % n as u64) as usize;
                self.kiosk_select(i);
                self.game.kv.saver = Some(Saver { since: now, next: now + Duration::from_secs(SAVER_SONG_S) });
            }
            ctx.request_repaint_after(Duration::from_millis(33));
        }
        woke
    }

    /// The bar on top: the search, the menus, «Sorpréndeme» and the way out. Always in one line:
    /// when there is no room, the buttons are left with their icon only, the less used first.
    fn kiosk_bar(&mut self, ui: &mut egui::Ui, shown: &[SongEntry]) {
        let accent = self.th.accent;
        let star = |on: bool| if on { " *" } else { "" };
        let (filtered, random) = (self.game.kv.only.on(), self.game.random.on());
        let n_list = self.game.playlist.len();
        // what it opens, its whole text, the short one, the texts it can have (so it doesn't change
        // width) and what it is for
        let first = |s: &str| s.split(' ').next().unwrap_or(s).to_string();
        let same = |s: &str| vec![s.to_string()];
        let order_all = KSort::SHOWN.iter().map(|s| format!("↕ {} *", s.label())).collect();
        let rules_all = super::game::Difficulty::SHOWN.iter().map(|d| format!("🎯 {}", d.label())).collect();
        let players = format!("👥 {}", self.singers.len());
        let azar = |on: bool| format!("⚙ {}{}", t("Azar"), star(on));
        type Item = (Option<KMenu>, String, String, Vec<String>, &'static str);
        let items: Vec<Item> = vec![
            (Some(KMenu::Songs), t("📂 Canciones").into(), first(t("📂 Canciones")), same(t("📂 Canciones")), t("De qué carpeta salen las canciones")),
            (Some(KMenu::List), tf("🎤 Lista ({})", &[n_list.to_string()]), format!("🎤 {n_list}"), vec![tf("🎤 Lista ({})", &["00".to_string()])], t("Las canciones elegidas para cantar seguidas")),
            (Some(KMenu::Players), players.clone(), players.clone(), vec![players], t("Jugadores, sus nombres y micrófonos")),
            (Some(KMenu::Rules), format!("🎯 {}", self.game.difficulty.label()), "🎯".into(), rules_all, t("Dificultad, sonido y salvapantallas")),
            (Some(KMenu::Look), "🎨".into(), "🎨".into(), same("🎨"), t("Aspecto de la pantalla de canto")),
            (Some(KMenu::Order), format!("↕ {}{}", self.game.kv.sort.label(), star(filtered)), format!("↕{}", star(filtered)), order_all, t("Ordenar, agrupar y filtrar las canciones")),
            (Some(KMenu::Grid), t("🔲 Cuadrícula").into(), first(t("🔲 Cuadrícula")), same(t("🔲 Cuadrícula")), t("Cuántas portadas por fila, su tamaño y qué se ve en ellas")),
            (Some(KMenu::Records), t("🏆 Récords").into(), first(t("🏆 Récords")), same(t("🏆 Récords")), t("Las más cantadas y las mejores puntuaciones")),
            (Some(KMenu::Party), t("🎈 Fiesta").into(), first(t("🎈 Fiesta")), same(t("🎈 Fiesta")), t("Rondas por equipos")),
            (Some(KMenu::Random), azar(random), format!("⚙{}", star(random)), vec![azar(true)], t("Cómo tienen que ser las canciones al azar: idioma, año, género…")),
            (None, t("🎲 Sorpréndeme").into(), first(t("🎲 Sorpréndeme")), same(t("🎲 Sorpréndeme")), t("Elige una canción al azar (Y en el mando)")),
            (None, t("✖ Salir del kiosko").into(), first(t("✖ Salir del kiosko")), same(t("✖ Salir del kiosko")), t("Vuelve a la pantalla normal del Modo Juego")),
        ];
        debug_assert_eq!(items.len(), BAR_SURPRISE + 2);
        // the widths, and which ones have to be short (the last of `GIVE_WAY` is the last to lose its name)
        const GIVE_WAY: [usize; 10] = [6, 7, 9, 8, 0, 5, 3, 1, 11, 10];
        const SEARCH_W: f32 = 250.0;
        let pad = 2.0 * ui.spacing().button_padding.x;
        let gap = ui.spacing().item_spacing.x;
        let measure = |s: &str, size: f32| ui.fonts(|f| f.layout_no_wrap(s.to_string(), FontId::proportional(size), Color32::WHITE).size().x);
        let long: Vec<f32> = items.iter().map(|i| i.3.iter().map(|s| measure(s, 21.0)).fold(0.0, f32::max) + pad).collect();
        let brief: Vec<f32> = items
            .iter()
            .map(|i| match i.0 {
                Some(KMenu::Order | KMenu::Random) => measure("↕ *", 21.0) + pad,
                _ => measure(&i.2, 21.0) + pad,
            })
            .collect();
        let (title, title_short) = ("🎮 UltraStarT", "🎮");
        let fixed = SEARCH_W + 20.0 + 16.0 + gap * (items.len() + 3) as f32 + 4.0;
        let avail = ui.available_width() - fixed;
        let mut short = vec![false; items.len()];
        let mut small_title = false;
        let total = |short: &[bool], small: bool| measure(if small { title_short } else { title }, 28.0) + (0..short.len()).map(|i| if short[i] { brief[i] } else { long[i] }).sum::<f32>();
        if total(&short, small_title) > avail {
            small_title = true;
        }
        for i in GIVE_WAY {
            if total(&short, small_title) <= avail {
                break;
            }
            short[i] = true;
        }
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new(if small_title { title_short } else { title }).size(28.0).strong().color(accent));
            ui.add_space(10.0);
            let search = ui.add(egui::TextEdit::singleline(&mut self.game.filter).hint_text(t("🔍 Buscar por artista o título")).desired_width(SEARCH_W).font(FontId::proportional(20.0)).margin(egui::Margin::symmetric(10, 11)));
            self.game.kv.search_id = Some(search.id);
            if search.changed() {
                self.kiosk_select(0);
            }
            ui.add_space(6.0);
            let mut ids = vec![];
            for (i, (menu, text, tiny, _, tip)) in items.iter().enumerate() {
                let on = menu.is_some() && self.game.kv.menu == *menu;
                let surprise = i == BAR_SURPRISE;
                let fill = if on {
                    accent.linear_multiply(0.7)
                } else if surprise {
                    accent.linear_multiply(0.55)
                } else {
                    Color32::from_rgb(34, 30, 50)
                };
                let col = if on || surprise { Color32::WHITE } else { Color32::from_gray(225) };
                let (label, least) = if short[i] { (tiny, brief[i]) } else { (text, long[i]) };
                let b = egui::Button::new(RichText::new(label).size(21.0).color(col)).fill(fill).corner_radius(10.0).min_size(Vec2::new(least, 48.0));
                let mut tip = tip.to_string();
                if short[i] {
                    // its name isn't there to be read: it is said here
                    tip = format!("{text}\n{tip}");
                }
                if surprise && random {
                    tip = format!("{tip}\n{}", self.game.random.summary());
                }
                let r = ui.add_enabled(!surprise || !shown.is_empty(), b);
                // it takes the focus when asked (the keys and the controller move along the bar)
                if self.game.kv.focus_bar == Some(i) {
                    r.request_focus();
                    self.game.kv.focus_bar = None;
                }
                ids.push(r.id);
                if short[i] && r.has_focus() && self.game.kv.menu.is_none() {
                    r.show_tooltip_text(&tip);
                }
                if r.on_hover_text(tip).clicked() {
                    match menu {
                        Some(_) => {
                            self.game.kv.menu = if on { None } else { *menu };
                            self.game.kv.confirm_clear = false;
                        }
                        None if surprise => self.kiosk_surprise(shown),
                        None => self.kiosk_ask_exit(ui.ctx()),
                    }
                }
            }
            self.game.kv.bar_ids = ids;
        });
    }

    /// The strip at the bottom: how many songs, what the keys do, the size of the covers and the
    /// volume. Always as high: a long text is cut instead of taking the room of the songs.
    fn kiosk_foot(&mut self, ui: &mut egui::Ui, n: usize, sel: Option<&SongEntry>) {
        let accent = self.th.accent;
        let pad_used = self.game.pad.used;
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            // the volume, always at hand: big − and + on the right
            let big = |txt: &str| egui::Button::new(RichText::new(txt).size(24.0).strong().color(Color32::WHITE)).fill(Color32::from_rgb(34, 30, 50)).corner_radius(10.0).min_size(Vec2::new(54.0, 46.0));
            let mut vol = self.game.volume;
            if ui.add(big("+")).on_hover_text(t("Más alto")).clicked() {
                vol = (vol + 0.1).min(1.0);
            }
            ui.label(RichText::new(format!("{:.0} %", vol * 100.0)).size(20.0).strong().color(Color32::WHITE));
            if ui.add(big("−")).on_hover_text(t("Más bajo")).clicked() {
                vol = (vol - 0.1).max(0.0);
            }
            ui.label(RichText::new(if vol <= 0.0 { "🔈" } else if vol < 0.5 { "🔉" } else { "🔊" }).size(24.0).color(Color32::from_gray(200))).on_hover_text(t("Volumen de las canciones"));
            if vol != self.game.volume {
                self.game.volume = (vol * 20.0).round() / 20.0;
                self.save_config();
            }
            ui.add_space(14.0);
            // and the size of the covers
            if ui.add(big("+")).on_hover_text(t("Portadas más grandes (Ctrl + rueda del ratón)")).clicked() {
                self.kiosk_per_row(-1);
            }
            if ui.add(big("−")).on_hover_text(t("Portadas más pequeñas: caben más (Ctrl + rueda del ratón)")).clicked() {
                self.kiosk_per_row(1);
            }
            ui.label(RichText::new("🔲").size(24.0).color(Color32::from_gray(200))).on_hover_text(t("Tamaño de las portadas"));
            ui.add_space(12.0);
            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                let mut job = egui::text::LayoutJob::default();
                let mut add = |s: &str, col: Color32| job.append(s, if job.is_empty() { 0.0 } else { 12.0 }, egui::TextFormat { font_id: FontId::proportional(16.0), color: col, ..Default::default() });
                // without the panel on the right, the chosen song is named here
                if let Some(e) = sel.filter(|_| self.game.kv.panel == 2) {
                    add(&format!("🎵 {} — {}", e.artist, e.title), Color32::WHITE);
                }
                add(&tf("{} canciones", &[n.to_string()]), Color32::from_gray(215));
                if self.game.kv.only.on() {
                    add(&format!("({})", self.game.kv.only.summary()), accent);
                }
                let keys = if pad_used {
                    t("🎮 Mando: A cantar o elegir · X añadir a la lista · Y sorpréndeme · Start cantar la lista · Select o ⏶: menús · B atrás · LB/RB pasar página o cambiar de menú")
                } else {
                    t("Flechas: elegir · ⏶ desde la primera fila: menús · Enter: cantar ya o abrir · Espacio: añadir a la lista o quitarla · Escribe para buscar · Esc: cerrar el menú, borrar la búsqueda o salir")
                };
                add(keys, Color32::from_gray(160));
                job.wrap.max_rows = 2;
                ui.add(egui::Label::new(job).wrap()).on_hover_text(keys);
            });
        });
    }

    fn kiosk_draw(&mut self, ctx: &egui::Context) {
        self.game.kv.poll(ctx);
        let has_songs = !self.game_songs().is_empty();
        let (shown, groups) = self.kiosk_songs();
        // a song asked for from the records
        if let Some(k) = self.game.kv.goto.clone() {
            match shown.iter().position(|e| super::stats::key(&e.artist, &e.title) == k) {
                Some(i) => {
                    self.game.kv.goto = None;
                    self.kiosk_select(i);
                }
                None if !self.game.filter.is_empty() || self.game.kv.only.on() => {
                    // hidden by the search or the filters: show everything and look again
                    self.game.filter.clear();
                    self.game.kv.only = Default::default();
                    ctx.request_repaint();
                }
                None => self.game.kv.goto = None,
            }
        }
        if self.game.kv.sel >= shown.len() {
            self.game.kv.sel = shown.len().saturating_sub(1);
        }
        let woke = self.kiosk_tick(ctx, &shown);
        if !woke {
            self.kiosk_keys(ctx, &shown);
        }
        let spinning = self.game.kv.spin.as_ref().is_some_and(|s| s.done.is_none());
        let quiet_saver = self.game.kv.saver.is_some() && !self.game.kv.saver_music;
        let sel_e = shown.get(self.game.kv.sel).cloned();
        // the chosen song: after a moment on it, its music starts
        match &sel_e {
            Some(e) if self.game.kv.last_sel.as_ref() != Some(&e.txt) => {
                self.game.kv.last_sel = Some(e.txt.clone());
                self.game.kv.sel_at = Instant::now();
                self.game.kv.video = None;
            }
            Some(e) if !spinning && !quiet_saver && self.game.kv.sel_at.elapsed().as_secs_f32() > PREVIEW_DELAY && self.game.clip.current() != Some(e.txt.as_path()) && !self.game.clip.playing(&e.txt) => {
                // (once its piece has ended it stays quiet until another song is chosen)
                if self.game.kv.sel_at.elapsed().as_secs_f32() < PREVIEW_DELAY + 0.3 {
                    self.game.clip.play(&e.txt);
                }
            }
            _ => {}
        }
        if sel_e.is_some() && self.game.kv.sel_at.elapsed().as_secs_f32() < PREVIEW_DELAY + 0.3 {
            ctx.request_repaint_after(Duration::from_millis(100));
        }

        let accent = self.th.accent;
        let dark = Color32::from_rgb(13, 11, 22);
        let menu_open = self.game.kv.menu.is_some() || self.game.kv.confirm_exit;
        // --- the menu bar
        egui::TopBottomPanel::top("kiosk_top").frame(egui::Frame::new().fill(dark).inner_margin(egui::Margin::symmetric(20, 12))).show(ctx, |ui| self.kiosk_bar(ui, &shown));
        // --- the keys
        egui::TopBottomPanel::bottom("kiosk_keys").exact_height(66.0).frame(egui::Frame::new().fill(dark).inner_margin(egui::Margin::symmetric(20, 10))).show(ctx, |ui| self.kiosk_foot(ui, shown.len(), sel_e.as_ref()));
        // --- the preview of the chosen song
        let side_w = if self.game.kv.panel == 1 { (ctx.screen_rect().width() * 0.22).clamp(280.0, 400.0) } else { (ctx.screen_rect().width() * 0.34).clamp(320.0, 620.0) };
        if self.game.kv.panel == 2 {
            self.game.kv.name_id = None;
        }
        egui::SidePanel::right("kiosk_preview")
            .exact_width(side_w)
            .resizable(false)
            .frame(egui::Frame::new().fill(Color32::from_rgb(20, 17, 32)).inner_margin(18.0))
            .show_animated(ctx, self.game.kv.panel != 2, |ui| {
                ui.add_enabled_ui(!menu_open, |ui| {
                    egui::ScrollArea::vertical().id_salt("kiosk_side").auto_shrink([false, false]).show(ui, |ui| self.kiosk_preview(ui, sel_e.as_ref()));
                });
            });
        // --- the grid
        egui::CentralPanel::default().frame(egui::Frame::new().fill(Color32::from_rgb(9, 8, 16)).inner_margin(egui::Margin::symmetric(18, 14))).show(ctx, |ui| {
            if shown.is_empty() {
                ui.add_space(40.0);
                let msg = if !has_songs { t("No hay canciones con audio en esta carpeta. Elige otra arriba o añade .txt sueltos.") } else { t("Ninguna canción coincide con la búsqueda o los filtros.") };
                ui.label(RichText::new(msg).size(20.0).color(Color32::from_gray(170)));
                if has_songs && ui.add_enabled(!menu_open, egui::Button::new(t("Quitar filtros"))).clicked() {
                    self.game.filter.clear();
                    self.game.kv.only = Default::default();
                    self.kiosk_reordered();
                }
                return;
            }
            let seen = !menu_open || (self.game.kv.menu == Some(KMenu::Grid) && !self.game.kv.confirm_exit);
            ui.add_enabled_ui(seen, |ui| self.kiosk_grid(ui, &shown, &groups));
        });
        // --- the open menu
        if let Some(m) = self.game.kv.menu {
            let title = match m {
                KMenu::Songs => t("📂 Canciones de…"),
                KMenu::List => t("🎤 Lista para cantar"),
                KMenu::Players => t("👥 Jugadores y micrófonos"),
                KMenu::Rules => t("🎯 Dificultad y sonido"),
                KMenu::Look => t("🎨 Aspecto de la pantalla"),
                KMenu::Order => t("↕ Orden y filtros"),
                KMenu::Grid => t("🔲 Cuadrícula"),
                KMenu::Records => t("🏆 Récords"),
                KMenu::Party => t("🎈 Modo fiesta"),
                KMenu::Random => t("🎲 Canciones al azar"),
            };
            let mut open = true;
            let max_h = (ctx.screen_rect().height() - 300.0).max(180.0);
            // wide and in the kiosk's own colours, with room between the options
            let menu_w = (ctx.screen_rect().width() * 0.66).clamp(860.0, 1280.0).min(ctx.screen_rect().width() - 40.0);
            // the grid's goes to one side: each change is seen on the covers at once
            let aside = m == KMenu::Grid;
            let (menu_w, place) = if aside { (menu_w.min(640.0), Align2::RIGHT_TOP) } else { (menu_w, Align2::CENTER_TOP) };
            let frame = egui::Frame::window(&ctx.style())
                .fill(Color32::from_rgb(22, 19, 36))
                .stroke(Stroke::new(1.5_f32, accent.linear_multiply(0.6)))
                .corner_radius(20.0)
                .inner_margin(30.0);
            egui::Area::new(egui::Id::new(("kiosk_menu", m)))
                // fixed in place and only hovered, never clicked: the box itself never takes the
                // keyboard's (or controller's) focus, only what is inside it
                .sense(egui::Sense::hover())
                .order(egui::Order::Foreground)
                .anchor(place, Vec2::new(if aside { -16.0 } else { 0.0 }, 90.0))
                .show(ctx, |ui| frame.show(ui, |ui| {
                    ui.set_width(menu_w - 60.0);
                    // its own title and a big close button (the window's own one is tiny)
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(title).size(30.0).strong().color(Color32::WHITE));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let close = egui::Button::new(RichText::new("✖").size(24.0)).corner_radius(10.0).min_size(Vec2::new(52.0, 46.0));
                            if ui.add(close).on_hover_text(t("Cerrar (Esc)")).clicked() {
                                open = false;
                            }
                        });
                    });
                    ui.label(RichText::new(t("Flechas: moverse · Enter: elegir · RePág / AvPág (LB / RB): otro menú · Esc (B): cerrar")).size(15.0).color(Color32::from_gray(140)));
                    ui.separator();
                    // (taking all the height it needs when it is tall, or the window wouldn't grow)
                    ui.add_space(6.0);
                    egui::ScrollArea::vertical().max_height(max_h).min_scrolled_height(max_h).drag_to_scroll(false).show(ui, |ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(18.0, 14.0);
                    // a little room on the right, so nothing runs under the scroll bar
                    ui.set_max_width(ui.available_width() - 14.0);
                    match m {
                        KMenu::Songs => {
                            self.game_source_ui(ui);
                            ui.horizontal(|ui| {
                                if ui.button(t("📂 Añadir .txt sueltos…")).on_hover_text(t("Canciones que no están en la biblioteca")).clicked() {
                                    self.game_add_files();
                                }
                                self.random3_button(ui, &shown);
                            });
                        }
                        KMenu::List => {
                            self.game_playlist_ui(ui, 360.0);
                            self.game_dirty_ui(ui);
                            ui.add_space(6.0);
                            if ui.add_enabled(self.game_can_start(), egui::Button::new(RichText::new(t("▶ ¡A cantar!")).size(24.0).strong()).fill(accent.linear_multiply(0.7)).min_size(Vec2::new(260.0, 54.0))).clicked() {
                                self.game.kv.menu = None;
                                self.game.kv.video = None;
                                self.game_start();
                            }
                        }
                        KMenu::Players => self.game_players_ui(ui),
                        KMenu::Rules => {
                            self.game_rules_ui(ui);
                            self.kiosk_saver_ui(ui);
                        }
                        KMenu::Look => self.look_ui(ui),
                        KMenu::Order => self.kiosk_order_ui(ui),
                        KMenu::Grid => self.kiosk_grid_ui(ui),
                        KMenu::Records => self.kiosk_records_ui(ui),
                        KMenu::Party => self.party_ui(ui, &shown),
                        KMenu::Random => {
                            self.random_rules_ui(ui, &shown);
                            if self.game.kv.only.on() || !self.game.filter.is_empty() {
                                ui.label(RichText::new(tf("La cuadrícula está filtrada: solo se sortea entre las {} canciones que se ven ahora.", &[shown.len().to_string()])).color(crate::theme::warn()));
                            }
                            ui.label(RichText::new(t("Valen para «🎲 Sorpréndeme», «🎲 3 al azar» y las rondas al azar de la fiesta.")).small().color(Color32::from_gray(160)));
                            ui.horizontal_wrapped(|ui| {
                                let b = egui::Button::new(RichText::new(t("🎲 Sorpréndeme")).size(24.0).strong().color(Color32::WHITE)).fill(accent.linear_multiply(0.7)).min_size(Vec2::new(260.0, 54.0));
                                if ui.add_enabled(!self.random_pool(&shown).is_empty(), b).clicked() {
                                    self.kiosk_surprise(&shown);
                                }
                                self.random3_button(ui, &shown);
                            });
                        }
                    }
                    // the arrows (or the controller) moved to another option: scroll so it is seen
                    let key = egui::Id::new("kiosk_menu_focus");
                    let now = ui.memory(egui::Memory::focused);
                    if now != ui.data(|d| d.get_temp::<Option<egui::Id>>(key)).flatten() {
                        ui.data_mut(|d| d.insert_temp(key, now));
                        if let Some(r) = now.and_then(|id| ui.ctx().read_response(id)) {
                            if !ui.clip_rect().contains_rect(r.rect) {
                                ui.scroll_to_rect(r.rect.expand(24.0), None);
                            }
                        }
                    }
                    });
                }));
            if !open {
                self.game.kv.menu = None;
            }
        }
        // --- a white ring around whatever has the keyboard's (or controller's) focus
        if let Some(r) = ctx.memory(egui::Memory::focused).and_then(|id| ctx.read_response(id)) {
            if r.id != self.game.kv.search_id.unwrap_or(egui::Id::NULL) {
                let p = ctx.layer_painter(egui::LayerId::new(egui::Order::Tooltip, egui::Id::new("kiosk_focus")));
                p.rect_stroke(r.rect.expand(4.0), 10.0, Stroke::new(3.0_f32, Color32::WHITE), StrokeKind::Outside);
            }
        }
        // --- on top of everything: the spin's card and the screen saver
        if self.game.kv.spin.is_some() {
            self.kiosk_spin_card(ctx, sel_e.as_ref(), &shown);
        }
        if self.game.kv.confirm_exit {
            self.kiosk_exit_card(ctx);
        }
        if let (Some(since), Some(e)) = (self.game.kv.saver.as_ref().map(|s| s.since), sel_e.as_ref()) {
            self.kiosk_saver_draw(ctx, e, since);
        }
    }

    /// Ask before leaving the kiosk (Esc or the «Salir» button), so a party does not end by accident.
    fn kiosk_ask_exit(&mut self, ctx: &egui::Context) {
        self.game.kv.menu = None;
        self.game.kv.spin = None;
        self.game.kv.confirm_exit = true;
        ctx.memory_mut(|m| {
            if let Some(id) = m.focused() {
                m.surrender_focus(id);
            }
        });
    }

    fn kiosk_exit_card(&mut self, ctx: &egui::Context) {
        let accent = self.th.accent;
        // the rest of the screen goes dark
        let screen = ctx.screen_rect();
        ctx.layer_painter(egui::LayerId::new(egui::Order::Middle, egui::Id::new("kiosk_exit_shade"))).rect_filled(screen, 0.0, Color32::from_black_alpha(160));
        egui::Area::new(egui::Id::new("kiosk_exit")).order(egui::Order::Foreground).anchor(Align2::CENTER_CENTER, Vec2::ZERO).show(ctx, |ui| {
            egui::Frame::new().fill(Color32::from_rgba_unmultiplied(16, 13, 28, 250)).corner_radius(22.0).stroke(Stroke::new(3.0_f32, accent)).inner_margin(32.0).show(ui, |ui| {
                ui.vertical_centered(|ui| {
                    ui.label(RichText::new(t("¿Salir del modo kiosko?")).size(34.0).strong().color(Color32::WHITE));
                    ui.add_space(6.0);
                    ui.label(RichText::new(t("Volverás a la pantalla normal del Modo Juego.")).size(19.0).color(Color32::from_gray(190)));
                    ui.add_space(18.0);
                    ui.horizontal(|ui| {
                        if ui.add(egui::Button::new(RichText::new(t("✔ Sí, salir")).size(24.0).strong().color(Color32::WHITE)).fill(accent.linear_multiply(0.8)).corner_radius(12.0).min_size(Vec2::new(200.0, 60.0))).clicked() {
                            self.game.kv.confirm_exit = false;
                            self.set_kiosk(ctx, false);
                        }
                        ui.add_space(12.0);
                        if ui.add(egui::Button::new(RichText::new(t("✖ No, seguir aquí")).size(24.0)).corner_radius(12.0).min_size(Vec2::new(200.0, 60.0))).clicked() {
                            self.game.kv.confirm_exit = false;
                        }
                    });
                    ui.add_space(8.0);
                    let help = if self.game.pad.used { t("Enter o A: salir · Esc o B: seguir") } else { t("Enter: salir · Esc: seguir") };
                    ui.label(RichText::new(help).size(16.0).color(Color32::from_gray(150)));
                });
            });
        });
    }

    fn kiosk_grid(&mut self, ui: &mut egui::Ui, shown: &[SongEntry], groups: &[(usize, String)]) {
        let width = ui.available_width() - 14.0;
        // Ctrl + wheel over the covers: bigger or smaller
        let zoom = ui.input(egui::InputState::zoom_delta);
        if zoom != 1.0 && ui.rect_contains_pointer(ui.max_rect()) {
            self.game.kv.wheel += zoom.ln();
            if self.game.kv.wheel.abs() > 0.2 {
                self.kiosk_per_row(if self.game.kv.wheel > 0.0 { -1 } else { 1 });
                self.game.kv.wheel = 0.0;
            }
        }
        let kv = &self.game.kv;
        let gap = TILE_GAPS[kv.gap.min(TILE_GAPS.len() - 1)];
        let (cols, tile_w) = grid_layout(width, kv.view_h, kv.per_row, TILE_SIZES[kv.tile.min(TILE_SIZES.len() - 1)], gap);
        self.game.kv.cols = cols;
        let tile_h = tile_w + if self.game.kv.tile_text { 58.0 * text_scale(tile_w) } else { 0.0 };
        let row_h = tile_h + gap;
        // lay out the group titles and the rows
        let starts: Vec<(usize, Option<&String>)> = if groups.is_empty() { vec![(0, None)] } else { groups.iter().map(|(i, g)| (*i, Some(g))).collect() };
        let mut rows = vec![];
        let mut heads: Vec<(f32, &String, usize)> = vec![];
        let mut y = 0.0;
        for (gi, (start, label)) in starts.iter().enumerate() {
            let end = starts.get(gi + 1).map(|s| s.0).unwrap_or(shown.len());
            let mut head = 0.0;
            if let Some(l) = label {
                heads.push((y, l, end - start));
                y += HEAD_H;
                head = HEAD_H;
            }
            let mut s = *start;
            while s < end {
                let e = (s + cols).min(end);
                rows.push(KRow { start: s, end: e, y, head });
                head = 0.0;
                y += row_h;
                s = e;
            }
        }
        let total = y;
        // keep the chosen song in view when moving with the keyboard
        let mut area = egui::ScrollArea::vertical().id_salt("kiosk_grid").auto_shrink([false, false]);
        if let Some(i) = self.game.kv.scroll_to.take() {
            if let Some(r) = rows.iter().find(|r| i >= r.start && i < r.end) {
                let (top, bottom) = (r.y - r.head, r.y + row_h);
                let kv = &mut self.game.kv;
                if top < kv.offset {
                    kv.offset = top;
                } else if bottom > kv.offset + kv.view_h {
                    kv.offset = bottom - kv.view_h;
                }
                area = area.vertical_scroll_offset(kv.offset);
            }
        }
        self.game.kv.rows = rows.clone();
        let accent = self.th.accent;
        let out = area.show_viewport(ui, |ui, vp| {
            let origin = ui.max_rect().min;
            ui.set_height(total);
            ui.set_width(width);
            for (hy, label, count) in &heads {
                if hy + HEAD_H < vp.min.y || *hy > vp.max.y {
                    continue;
                }
                let r = Rect::from_min_size(origin + Vec2::new(0.0, *hy), Vec2::new(width, HEAD_H));
                let p = ui.painter();
                let g = p.layout_no_wrap(label.to_string(), FontId::proportional(28.0), Color32::WHITE);
                let gw = g.size().x;
                p.galley(Pos2::new(r.min.x + 4.0, r.center().y - g.size().y / 2.0), g, Color32::WHITE);
                p.text(Pos2::new(r.min.x + gw + 18.0, r.center().y + 3.0), Align2::LEFT_CENTER, count.to_string(), FontId::proportional(18.0), Color32::from_gray(140));
                p.line_segment([Pos2::new(r.min.x, r.max.y - 8.0), Pos2::new(r.max.x, r.max.y - 8.0)], Stroke::new(1.5_f32, accent.linear_multiply(0.5)));
            }
            for r in &rows {
                if r.y + row_h < vp.min.y || r.y > vp.max.y {
                    continue;
                }
                let rect = Rect::from_min_size(origin + Vec2::new(0.0, r.y), Vec2::new(width, tile_h));
                let mut row = ui.new_child(egui::UiBuilder::new().max_rect(rect).layout(egui::Layout::left_to_right(egui::Align::Min)));
                row.spacing_mut().item_spacing = Vec2::splat(gap);
                for (i, e) in shown.iter().enumerate().take(r.end).skip(r.start) {
                    self.kiosk_tile(&mut row, e, i, Vec2::new(tile_w, tile_h));
                }
            }
        });
        self.game.kv.offset = out.state.offset.y;
        self.game.kv.view_h = out.inner_rect.height();
    }

    /// One song of the grid: its cover and, if wanted, its title and little signs.
    fn kiosk_tile(&mut self, ui: &mut egui::Ui, e: &SongEntry, i: usize, size: Vec2) {
        // clickable but never focused: the keys move the chosen song themselves
        let (rect, resp) = ui.allocate_exact_size(size, Sense::CLICK);
        if !ui.is_rect_visible(rect) {
            return;
        }
        let sel = self.game.kv.sel == i;
        let accent = self.th.accent;
        let p = ui.painter();
        let bg = if sel {
            accent.linear_multiply(0.32)
        } else if resp.hovered() {
            Color32::from_rgb(40, 36, 58)
        } else {
            Color32::from_rgb(25, 22, 38)
        };
        p.rect_filled(rect, 12.0, bg);
        let k = text_scale(size.x);
        let (text, icons) = (self.game.kv.tile_text, self.game.kv.tile_icons);
        let img_r = Rect::from_min_size(rect.min + Vec2::splat(8.0), Vec2::splat(size.x - 16.0));
        match self.game.kv.cover(&e.txt) {
            Some(tex) => paint_cover(p, &tex, img_r, Color32::WHITE),
            None => {
                p.rect_filled(img_r, 8.0, song_color(e));
                if text {
                    p.text(img_r.center(), Align2::CENTER_CENTER, "🎵", FontId::proportional(54.0 * k), Color32::from_white_alpha(90));
                } else {
                    // no cover and no text under it: its title, or nobody would know what it is
                    let g = p.layout(format!("{}\n{}", e.title, e.artist), FontId::proportional(18.0 * k), Color32::WHITE, img_r.width() - 16.0);
                    p.with_clip_rect(img_r.intersect(p.clip_rect())).galley(Pos2::new(img_r.min.x + 8.0, (img_r.center().y - g.size().y / 2.0).max(img_r.min.y + 6.0)), g, Color32::WHITE);
                }
            }
        }
        // in the list: its place; with video: a small film; a duet: two people
        if let Some(k) = self.game.playlist.iter().position(|x| x.txt == e.txt) {
            let c = Pos2::new(img_r.max.x - 18.0, img_r.min.y + 18.0);
            p.circle_filled(c, 14.0, accent);
            p.text(c, Align2::CENTER_CENTER, (k + 1).to_string(), FontId::proportional(15.0), Color32::WHITE);
        }
        // a favourite: a golden star
        if icons && self.game.stats.is_fav(e) {
            let c = Pos2::new(img_r.min.x + 18.0, img_r.min.y + 18.0);
            p.circle_filled(c, 15.0, Color32::from_black_alpha(170));
            p.text(c, Align2::CENTER_CENTER, "★", FontId::proportional(20.0), GOLD);
        }
        let mut bx = img_r.max.x - 16.0;
        for (on, icon) in [(e.has_video, "🎬"), (e.duet, "👥")] {
            if on && icons {
                let c = Pos2::new(bx, img_r.max.y - 14.0);
                p.circle_filled(c, 12.0, Color32::from_black_alpha(170));
                p.text(c, Align2::CENTER_CENTER, icon, FontId::proportional(13.0), Color32::WHITE);
                bx -= 28.0;
            }
        }
        if sel && self.game.clip.playing(&e.txt) {
            p.rect_filled(Rect::from_min_size(Pos2::new(img_r.min.x, img_r.max.y - 5.0), Vec2::new(img_r.width(), 5.0)), 2.0, accent);
        }
        if text {
            let w = size.x - 18.0;
            let title = one_line(ui, &e.title, 18.0 * k, Color32::WHITE, w);
            let artist = one_line(ui, &e.artist, 15.0 * k, Color32::from_gray(175), w);
            let p = ui.painter();
            p.galley(Pos2::new(rect.min.x + 9.0, img_r.max.y + 7.0 * k), title, Color32::WHITE);
            p.galley(Pos2::new(rect.min.x + 9.0, img_r.max.y + 31.0 * k), artist, Color32::from_gray(175));
        }
        let p = ui.painter();
        if sel {
            p.rect_stroke(rect, 12.0, Stroke::new(3.0_f32, accent), StrokeKind::Inside);
        }
        if resp.clicked() {
            self.game.kv.sel = i;
            self.game.kv.spin = None;
        }
        if resp.double_clicked() && self.game_can_sing() {
            self.kiosk_sing_now(e);
        }
    }

    /// Bring the video frame of the piece sounding up to date (when it is the song `e`'s).
    fn kiosk_video_tick(&mut self, ctx: &egui::Context, e: &SongEntry) {
        if self.game.clip.current() != Some(e.txt.as_path()) {
            return;
        }
        let (Some((vp, gap)), Some(t)) = (self.game.clip.video.clone(), self.game.clip.song_time()) else { return };
        let Some(ff) = tools::find_ffmpeg() else { return };
        let kv = &mut self.game.kv;
        if kv.video.as_ref().map(|v| v.path() != vp.as_path()).unwrap_or(true) {
            kv.video = Some(crate::video::VideoStream::new(&vp));
        }
        if let Some(f) = kv.video.as_mut().and_then(|v| v.frame_at(&ff, t + gap)) {
            let img = egui::ColorImage::from_rgba_unmultiplied([crate::video::W, crate::video::H], &f.rgba);
            match &mut kv.video_tex {
                Some((p, tex)) if *p == e.txt => tex.set(img, egui::TextureOptions::LINEAR),
                _ => kv.video_tex = Some((e.txt.clone(), ctx.load_texture("kiosk_video", img, egui::TextureOptions::LINEAR))),
            }
        }
        ctx.request_repaint_after(Duration::from_millis(40));
    }

    /// The video of `e` playing now, if there is one.
    fn kiosk_video_of(&self, e: &SongEntry) -> Option<egui::TextureHandle> {
        match &self.game.kv.video_tex {
            Some((p, tex)) if *p == e.txt && self.game.clip.playing(&e.txt) => Some(tex.clone()),
            _ => None,
        }
    }

    /// The big preview of the chosen song: its video (or cover), its data and the buttons.
    fn kiosk_preview(&mut self, ui: &mut egui::Ui, e: Option<&SongEntry>) {
        let Some(e) = e else { return };
        let accent = self.th.accent;
        let w = ui.available_width();
        let (r, _) = ui.allocate_exact_size(Vec2::new(w, w * 9.0 / 16.0), Sense::hover());
        // the video, in time with the piece of music that sounds
        self.kiosk_video_tick(ui.ctx(), e);
        if let Some(tex) = self.kiosk_video_of(e) {
            paint_cover(ui.painter(), &tex, r, Color32::WHITE);
        } else {
            ui.painter().rect_filled(r, 10.0, Color32::from_rgb(12, 10, 20));
            let sq = Rect::from_center_size(r.center(), Vec2::splat(r.height() - 16.0));
            match self.game.kv.cover(&e.txt) {
                Some(tex) => paint_cover(ui.painter(), &tex, sq, Color32::WHITE),
                None => {
                    ui.painter().rect_filled(sq, 8.0, song_color(e));
                    ui.painter().text(sq.center(), Align2::CENTER_CENTER, "🎵", FontId::proportional(80.0), Color32::from_white_alpha(90));
                }
            }
        }
        if self.game.clip.loading(&e.txt) {
            let c = Pos2::new(r.max.x - 26.0, r.min.y + 26.0);
            ui.painter().circle_filled(c, 18.0, Color32::from_black_alpha(160));
            egui::Spinner::new().size(22.0).paint_at(ui, Rect::from_center_size(c, Vec2::splat(22.0)));
        }
        if e.has_video {
            ui.add_space(6.0);
            self.ffmpeg_missing_ui(ui, 18.0);
        }
        ui.add_space(14.0);
        ui.label(RichText::new(&e.title).size(30.0).strong().color(Color32::WHITE));
        ui.label(RichText::new(&e.artist).size(23.0).color(accent));
        ui.add_space(10.0);
        let can = self.game_can_sing();
        if ui.add_enabled(can, egui::Button::new(RichText::new(t("▶ Cantar ya")).size(26.0).strong().color(Color32::WHITE)).fill(accent.linear_multiply(0.8)).corner_radius(12.0).min_size(Vec2::new(w, 60.0))).clicked() {
            self.kiosk_sing_now(e);
        }
        ui.add_space(6.0);
        if ui
            .add_enabled(can, egui::Button::new(RichText::new(t("🎵 Solo escuchar")).size(21.0)).fill(Color32::from_rgb(40, 35, 60)).corner_radius(12.0).min_size(Vec2::new(w, 50.0)))
            .on_hover_text(t("Suena con su letra y su vídeo, sin micrófonos ni puntos; luego sigue la lista"))
            .clicked()
        {
            self.kiosk_sing_now(e);
            self.game.listen = true;
        }
        ui.add_space(8.0);
        // a queue of requests: whoever asks writes their name, and the screen calls them
        ui.horizontal(|ui| {
            ui.label(RichText::new(t("¿Quién la pide?")).size(18.0).color(Color32::from_gray(200)));
            let r = ui.add(egui::TextEdit::singleline(&mut self.game.requester).hint_text(t("Tu nombre")).font(FontId::proportional(19.0)).desired_width(ui.available_width()));
            self.game.kv.name_id = Some(r.id);
            r.on_hover_text(t("Escribe tu nombre y añade la canción a la lista: cuando le toque, la pantalla avisará «¡Le toca a…!». Enter la añade."));
        });
        ui.add_space(4.0);
        let in_list = self.game.playlist.iter().any(|x| x.txt == e.txt);
        let label = if in_list { t("✔ En la lista (quitarla)") } else { t("+ Añadir a la lista") };
        if ui.add(egui::Button::new(RichText::new(label).size(21.0)).fill(Color32::from_rgb(40, 35, 60)).corner_radius(12.0).min_size(Vec2::new(w, 50.0))).clicked() {
            self.kiosk_toggle_in_list(e);
        }
        ui.add_space(6.0);
        let fav = self.game.stats.is_fav(e);
        let (label, col) = if fav { (t("★ Favorita (quitar)"), GOLD) } else { (t("☆ Marcar como favorita"), Color32::from_gray(220)) };
        if ui.add(egui::Button::new(RichText::new(label).size(19.0).color(col)).fill(Color32::from_rgb(40, 35, 60)).corner_radius(12.0).min_size(Vec2::new(w, 44.0))).on_hover_text(t("Las favoritas llevan una estrella y se pueden ver solas en «Ordenar»")).clicked() {
            self.game.stats.toggle_fav(e);
        }
        if !self.game.playlist.is_empty() {
            ui.add_space(6.0);
            let txt = tf("▶ Cantar la lista ({})", &[self.game.playlist.len().to_string()]);
            if ui.add_enabled(self.game_can_start(), egui::Button::new(RichText::new(txt).size(21.0)).fill(Color32::from_rgb(40, 35, 60)).corner_radius(12.0).min_size(Vec2::new(w, 50.0))).clicked() {
                self.game.kv.video = None;
                self.game_start();
            }
            let txt = tf("🎵 Escuchar la lista ({})", &[self.game.playlist.len().to_string()]);
            if ui.add_enabled(self.game_can_start(), egui::Button::new(RichText::new(txt).size(19.0)).fill(Color32::from_rgb(40, 35, 60)).corner_radius(12.0).min_size(Vec2::new(w, 44.0))).clicked() {
                self.game.kv.video = None;
                self.game_listen();
            }
        }
        self.game_dirty_ui(ui);
        // the song's details
        ui.add_space(14.0);
        self.kiosk_details(ui, e);
    }

    /// Year, language, length, tempo, notes, range, times sung, record… of the chosen song.
    fn kiosk_details(&mut self, ui: &mut egui::Ui, e: &SongEntry) {
        if self.game.kv.info.as_ref().map(|(p, _)| p != &e.txt).unwrap_or(true) {
            let info = SongInfo::read(&e.txt);
            self.game.kv.info = Some((e.txt.clone(), info));
        }
        let Some((_, Some(info))) = &self.game.kv.info else { return };
        let mut rows: Vec<(&str, String, Color32)> = vec![];
        let normal = Color32::from_gray(235);
        let mut put = |k: &'static str, v: &str, c: Color32| {
            if !v.trim().is_empty() {
                rows.push((t(k), v.trim().to_string(), c));
            }
        };
        if let Some(s) = self.game.stats.get(e) {
            if s.best > 0 {
                let diff = game::Difficulty::from_index(s.best_diff).label();
                put("Récord", &format!("{} · {} · {} · {}", s.best, s.best_name, s.best_day, diff), GOLD);
            }
            match s.plays {
                0 => {}
                1 => put("Cantada", t("1 vez"), normal),
                n => put("Cantada", &tf("{} veces", &[n.to_string()]), normal),
            }
        }
        put("Año", &e.year, normal);
        put("Idioma", &e.language, normal);
        put("Género", &e.genre, normal);
        put("Edición", &e.edition, normal);
        put("Duración", &format!("{}:{:02}", (info.length / 60.0) as u32, (info.length % 60.0) as u32), normal);
        put("BPM", &format!("{:.0}", info.bpm), normal);
        let golden = if info.golden > 0 { tf(" ({} doradas)", &[info.golden.to_string()]) } else { String::new() };
        put("Notas", &format!("{}{golden}", info.notes), normal);
        put("Frases", &info.lines.to_string(), normal);
        put("Registro", &tf("{} semitonos", &[info.range.to_string()]), normal);
        put("Velocidad", &tf("{} sílabas por segundo", &[format!("{:.1}", info.rate)]), normal);
        if let Some(d) = &info.duet {
            put("Dueto", d, normal);
        }
        put("Vídeo", if e.has_video { t("sí") } else { t("no") }, normal);
        put("Autor del .txt", &e.creator, normal);
        egui::Grid::new("kiosk_details").num_columns(2).spacing([18.0, 6.0]).show(ui, |ui| {
            for (k, v, c) in rows {
                ui.label(RichText::new(k).size(17.0).color(Color32::from_gray(150)));
                ui.label(RichText::new(v).size(17.0).color(c));
                ui.end_row();
            }
        });
    }

    /// The card of «Sorpréndeme»: the song it is on, and once stopped, what to do with it.
    fn kiosk_spin_card(&mut self, ctx: &egui::Context, e: Option<&SongEntry>, shown: &[SongEntry]) {
        let Some(e) = e else { return };
        let Some(done) = self.game.kv.spin.as_ref().map(|s| s.done) else { return };
        let accent = self.th.accent;
        let side = (ctx.screen_rect().height() * 0.42).clamp(220.0, 420.0);
        egui::Area::new(egui::Id::new("kiosk_spin")).order(egui::Order::Foreground).anchor(Align2::CENTER_CENTER, Vec2::ZERO).show(ctx, |ui| {
            egui::Frame::new().fill(Color32::from_rgba_unmultiplied(16, 13, 28, 248)).corner_radius(22.0).stroke(Stroke::new(3.0_f32, accent)).inner_margin(26.0).show(ui, |ui| {
                ui.set_width(side + 40.0);
                ui.vertical_centered(|ui| {
                    let (head, col) = if done.is_some() { (t("¡Esta!"), GOLD) } else { (t("🎲 Eligiendo…"), Color32::WHITE) };
                    ui.label(RichText::new(head).size(34.0).strong().color(col));
                    if self.game.random.on() {
                        ui.label(RichText::new(self.game.random.summary()).size(17.0).color(Color32::from_gray(190)));
                    }
                    ui.add_space(6.0);
                    // once chosen, the cover grows a little
                    let grow = done.map(|d| 1.0 + 0.05 * (1.0 - (d.elapsed().as_secs_f32() * 3.0).min(1.0))).unwrap_or(1.0);
                    let (r, _) = ui.allocate_exact_size(Vec2::splat(side), Sense::hover());
                    let r = Rect::from_center_size(r.center(), r.size() * grow);
                    match self.game.kv.cover(&e.txt) {
                        Some(tex) => paint_cover(ui.painter(), &tex, r, Color32::WHITE),
                        None => {
                            ui.painter().rect_filled(r, 10.0, song_color(e));
                            ui.painter().text(r.center(), Align2::CENTER_CENTER, "🎵", FontId::proportional(90.0), Color32::from_white_alpha(90));
                        }
                    }
                    if done.is_some() {
                        ui.painter().rect_stroke(r, 6.0, Stroke::new(4.0_f32, GOLD), StrokeKind::Outside);
                    }
                    ui.add_space(10.0);
                    ui.label(RichText::new(&e.title).size(30.0).strong().color(Color32::WHITE));
                    ui.label(RichText::new(&e.artist).size(22.0).color(accent));
                    if done.is_some() {
                        ui.add_space(12.0);
                        ui.horizontal(|ui| {
                            if ui.add_enabled(self.game_can_sing(), egui::Button::new(RichText::new(t("▶ Cantar ya")).size(22.0).strong().color(Color32::WHITE)).fill(accent.linear_multiply(0.8)).corner_radius(12.0).min_size(Vec2::new(0.0, 52.0))).clicked() {
                                self.kiosk_sing_now(e);
                            }
                            if ui.add(egui::Button::new(RichText::new(t("🎲 Otra")).size(22.0)).corner_radius(12.0).min_size(Vec2::new(0.0, 52.0))).clicked() {
                                self.kiosk_surprise(shown);
                            }
                            if ui.add(egui::Button::new(RichText::new(t("✖ Cerrar")).size(22.0)).corner_radius(12.0).min_size(Vec2::new(0.0, 52.0))).clicked() {
                                self.game.kv.spin = None;
                            }
                        });
                        ui.label(RichText::new(t("Enter: cantar · Esc: cerrar")).size(15.0).color(Color32::from_gray(150)));
                    }
                });
            });
        });
    }

    /// The screen saver: the song full screen, with its video or its cover slowly growing.
    fn kiosk_saver_draw(&mut self, ctx: &egui::Context, e: &SongEntry, since: Instant) {
        let screen = ctx.screen_rect();
        let accent = self.th.accent;
        let el = since.elapsed().as_secs_f32();
        let fade = (el / 0.9).min(1.0);
        let gray = |v: f32| Color32::from_gray((v * fade).clamp(0.0, 255.0) as u8);
        self.kiosk_video_tick(ctx, e);
        let video = self.kiosk_video_of(e);
        let cover = self.game.kv.cover(&e.txt);
        egui::Area::new(egui::Id::new("kiosk_saver")).order(egui::Order::Foreground).fixed_pos(screen.min).show(ctx, |ui| {
            let (r, _) = ui.allocate_exact_size(screen.size(), Sense::click());
            let p = ui.painter();
            p.rect_filled(r, 0.0, Color32::BLACK);
            match (&video, &cover) {
                (Some(tex), _) => paint_cover(p, tex, r, gray(255.0)),
                (None, Some(tex)) => {
                    // the cover blown up and dark behind, and itself in the middle, slowly growing
                    paint_cover(p, tex, r, gray(55.0));
                    let side = (r.height() * 0.6).min(r.width() * 0.45) * (1.0 + 0.07 * el / SAVER_SONG_S as f32);
                    let c = r.center() - Vec2::new(0.0, r.height() * 0.06);
                    paint_cover(p, tex, Rect::from_center_size(c, Vec2::splat(side)), gray(255.0));
                }
                (None, None) => {
                    let side = r.height() * 0.5;
                    let sq = Rect::from_center_size(r.center() - Vec2::new(0.0, r.height() * 0.06), Vec2::splat(side));
                    p.rect_filled(sq, 14.0, song_color(e).gamma_multiply(fade));
                    p.text(sq.center(), Align2::CENTER_CENTER, "🎵", FontId::proportional(140.0), Color32::from_white_alpha((90.0 * fade) as u8));
                }
            }
            // a dark band at the bottom with the song's name
            let band = Rect::from_min_max(Pos2::new(r.min.x, r.max.y - 230.0), r.max);
            let mut mesh = egui::Mesh::default();
            let (top, bottom) = (Color32::TRANSPARENT, Color32::from_black_alpha(210));
            mesh.colored_vertex(band.left_top(), top);
            mesh.colored_vertex(band.right_top(), top);
            mesh.colored_vertex(band.right_bottom(), bottom);
            mesh.colored_vertex(band.left_bottom(), bottom);
            mesh.add_triangle(0, 1, 2);
            mesh.add_triangle(0, 2, 3);
            p.add(egui::Shape::mesh(mesh));
            let a = |c: Color32| c.gamma_multiply(fade);
            let x = r.min.x + 60.0;
            p.text(Pos2::new(x, r.max.y - 150.0), Align2::LEFT_BOTTOM, &e.title, FontId::proportional(60.0), a(Color32::WHITE));
            p.text(Pos2::new(x, r.max.y - 98.0), Align2::LEFT_BOTTOM, &e.artist, FontId::proportional(36.0), a(accent));
            let extra: Vec<&str> = [e.year.as_str(), e.genre.as_str(), e.language.as_str()].into_iter().filter(|s| !s.trim().is_empty()).collect();
            if !extra.is_empty() {
                p.text(Pos2::new(x, r.max.y - 64.0), Align2::LEFT_BOTTOM, extra.join(" · "), FontId::proportional(22.0), a(Color32::from_gray(190)));
            }
            p.text(Pos2::new(r.min.x + 40.0, r.min.y + 36.0), Align2::LEFT_CENTER, "🎮 UltraStarT", FontId::proportional(28.0), accent.gamma_multiply(0.85));
            // the hint breathes
            let breathe = 0.55 + 0.45 * (ctx.input(|i| i.time) as f32 * 2.0).sin().abs();
            p.text(
                Pos2::new(r.center().x, r.max.y - 26.0),
                Align2::CENTER_CENTER,
                t("Pulsa cualquier tecla, un botón del mando o el ratón para elegir canción"),
                FontId::proportional(20.0),
                Color32::from_gray(200).gamma_multiply(breathe),
            );
        });
    }

    /// Order, groups and filters of the grid.
    fn kiosk_order_ui(&mut self, ui: &mut egui::Ui) {
        let mut changed = false;
        ui.label(RichText::new(t("Ordenar por")).strong());
        ui.horizontal_wrapped(|ui| {
            for s in KSort::SHOWN {
                changed |= ui.selectable_value(&mut self.game.kv.sort, s, RichText::new(s.label()).size(20.0)).changed();
            }
        });
        changed |= ui.checkbox(&mut self.game.kv.group, t("Agrupar: un título para cada artista, década, género, idioma…")).changed();
        ui.add_space(8.0);
        ui.label(RichText::new(t("Mostrar solo")).strong());
        let list = self.game_songs();
        changed |= self.grid_rules_ui(ui, &list);
        if changed {
            self.kiosk_reordered();
        }
    }

    /// One cover more (`d` = 1: smaller) or less (-1: bigger) in each row than now.
    fn kiosk_per_row(&mut self, d: i32) {
        let kv = &mut self.game.kv;
        kv.per_row = (kv.cols as i32 + d).clamp(MIN_COLS as i32, MAX_COLS as i32) as usize;
        self.kiosk_regrid();
    }

    /// The grid looks different: keep the chosen song in sight, and remember it.
    fn kiosk_regrid(&mut self) {
        self.game.kv.scroll_to = Some(self.game.kv.sel);
        self.save_config();
    }

    /// How the grid looks.
    fn kiosk_grid_ui(&mut self, ui: &mut egui::Ui) {
        let dim = Color32::from_gray(160);
        let mut look = false;
        ui.label(RichText::new(t("Tamaño de los textos y los menús")).strong());
        ui.horizontal_wrapped(|ui| {
            let now = self.game.kv.scale;
            if ui.add_enabled(now > 0.6, egui::Button::new("−")).clicked() {
                self.full_screen_scale(-1);
            }
            ui.label(RichText::new(format!("{:.0} %", now * 100.0)).strong());
            if ui.add_enabled(now < 1.6, egui::Button::new("+")).clicked() {
                self.full_screen_scale(1);
            }
            if ui.add_enabled(now != 1.0, egui::Button::new(t("Automático"))).clicked() {
                self.full_screen_scale(0);
            }
        });
        ui.label(RichText::new(t("Se adapta solo a la pantalla y a su escala. También con Ctrl + y Ctrl −, aquí y al cantar.")).small().color(dim));
        ui.add_space(8.0);
        let kv = &mut self.game.kv;
        ui.label(RichText::new(t("Portadas por fila")).strong());
        let mut auto = kv.per_row == 0;
        if ui.checkbox(&mut auto, t("Automático: las que quepan con el tamaño elegido")).changed() {
            kv.per_row = if auto { 0 } else { kv.cols.clamp(MIN_COLS, MAX_COLS) };
            look = true;
        }
        if auto {
            ui.horizontal_wrapped(|ui| {
                for (i, name) in [t("Muy pequeñas"), t("Pequeñas"), t("Medianas"), t("Grandes"), t("Muy grandes")].into_iter().enumerate() {
                    look |= ui.selectable_value(&mut kv.tile, i, name).changed();
                }
            });
        } else {
            look |= ui.add(egui::Slider::new(&mut kv.per_row, MIN_COLS..=MAX_COLS)).changed();
            if kv.cols != kv.per_row {
                ui.label(RichText::new(tf("En esta pantalla se ven {}", &[kv.cols.to_string()])).small().color(dim));
            }
        }
        ui.add_space(8.0);
        ui.label(RichText::new(t("Espacio entre portadas")).strong());
        ui.horizontal_wrapped(|ui| {
            for (i, name) in [t("Juntas"), t("Normal"), t("Separadas")].into_iter().enumerate() {
                look |= ui.selectable_value(&mut kv.gap, i, name).changed();
            }
        });
        ui.add_space(8.0);
        ui.label(RichText::new(t("En cada portada")).strong());
        ui.horizontal_wrapped(|ui| {
            look |= ui.checkbox(&mut kv.tile_text, t("Título y artista")).changed();
            look |= ui.checkbox(&mut kv.tile_icons, t("Señales de vídeo, dueto y favorita")).changed();
        });
        ui.add_space(8.0);
        ui.label(RichText::new(t("Panel de la canción elegida")).strong());
        ui.horizontal_wrapped(|ui| {
            for (v, name) in [(0u8, t("Normal")), (1, t("Estrecho")), (2, t("Oculto (más portadas)"))] {
                look |= ui.selectable_value(&mut kv.panel, v, name).changed();
            }
        });
        ui.add_space(10.0);
        ui.label(RichText::new(t("También con los botones 🔲 − + de abajo, o con Ctrl y la rueda del ratón.")).small().color(dim));
        if ui.button(t("Restablecer")).clicked() {
            let d = KioskView::default();
            (kv.tile, kv.per_row, kv.gap, kv.tile_text, kv.tile_icons, kv.panel) = (d.tile, d.per_row, d.gap, d.tile_text, d.tile_icons, d.panel);
            look = true;
        }
        if look {
            self.kiosk_regrid();
        }
    }

    /// The screen saver's options (in the «Dificultad y sonido» menu).
    fn kiosk_saver_ui(&mut self, ui: &mut egui::Ui) {
        self.menu_section(ui, t("Salvapantallas"));
        ui.label(RichText::new(t("Si nadie toca nada, va enseñando canciones con su portada y su vídeo. Cualquier tecla, botón o el ratón lo quita y deja elegida la canción que se ve.")).small().color(Color32::from_gray(160)));
        let mut changed = false;
        ui.horizontal_wrapped(|ui| {
            ui.label(t("Empieza tras"));
            for m in [0u32, 1, 2, 5, 10] {
                let label = if m == 0 { t("Nunca").to_string() } else { format!("{m} min") };
                changed |= ui.selectable_value(&mut self.game.kv.saver_min, m, label).changed();
            }
        });
        changed |= ui.add_enabled(self.game.kv.saver_min > 0, egui::Checkbox::new(&mut self.game.kv.saver_music, t("Con música y vídeo"))).changed();
        if changed {
            self.game.kv.last_input = Instant::now();
            self.save_config();
        }
    }

    /// The most sung songs and the best scores; a click takes you to the song.
    fn kiosk_records_ui(&mut self, ui: &mut egui::Ui) {
        let dim = Color32::from_gray(160);
        let most: Vec<super::stats::SongStat> = self.game.stats.most_sung(15).into_iter().cloned().collect();
        let best: Vec<super::stats::SongStat> = self.game.stats.best_scores(15).into_iter().cloned().collect();
        ui.label(RichText::new(t("🏅 Medallas")).size(22.0).strong());
        self.medals_ui(ui);
        ui.separator();
        if most.is_empty() {
            ui.label(RichText::new(t("Todavía no se ha cantado ninguna canción. Aquí irán apareciendo las más cantadas y los récords de cada una.")).color(dim));
            return;
        }
        let mut goto = None;
        ui.columns(2, |c| {
            c[0].label(RichText::new(t("Las más cantadas")).size(22.0).strong());
            for s in &most {
                let txt = RichText::new(format!("{}×  {} — {}", s.plays, s.artist, s.title)).size(18.0);
                if c[0].add(egui::Button::new(txt).frame(false)).on_hover_text(t("Ir a la canción")).clicked() {
                    goto = Some(super::stats::key(&s.artist, &s.title));
                }
            }
            c[1].label(RichText::new(t("Mejores puntuaciones")).size(22.0).strong());
            for s in &best {
                let txt = RichText::new(format!("{}  {} · {} — {}", s.best, s.best_name, s.artist, s.title)).size(18.0);
                let diff = game::Difficulty::from_index(s.best_diff).label();
                if c[1].add(egui::Button::new(txt).frame(false)).on_hover_text(format!("{} · {}", s.best_day, diff)).clicked() {
                    goto = Some(super::stats::key(&s.artist, &s.title));
                }
            }
        });
        if let Some(k) = goto {
            self.game.kv.goto = Some(k);
            self.game.kv.menu = None;
        }
        ui.add_space(10.0);
        let label = if self.game.kv.confirm_clear { t("🗑 ¿Seguro? Pulsa otra vez para borrarlas") } else { t("🗑 Borrar las estadísticas") };
        if ui.button(label).clicked() {
            if self.game.kv.confirm_clear {
                self.game.stats.clear();
                self.game.kv.confirm_clear = false;
            } else {
                self.game.kv.confirm_clear = true;
            }
        }
    }
}

/// What the kiosk shows about a song beyond its title.
pub(super) struct SongInfo {
    length: f64,
    bpm: f64,
    notes: usize,
    golden: usize,
    lines: usize,
    /// highest minus lowest note, in semitones
    range: i32,
    /// syllables per second while singing
    rate: f64,
    /// the two singers' names, in a duet
    duet: Option<String>,
}

impl SongInfo {
    fn read(txt: &Path) -> Option<SongInfo> {
        let (text, _) = crate::textenc::read(txt).ok()?;
        let song = crate::song::Song::from_txt(&text).ok()?;
        let sung: Vec<&crate::song::Note> = song.notes.iter().filter(|n| n.kind != crate::song::NoteKind::Freestyle).collect();
        let last = song.notes.iter().map(super::super::song::Note::end).max().unwrap_or(0);
        let length = song.beat_to_sec(last as f64);
        // time actually singing: the phrases, from their first note to their last
        let mut singing = 0.0;
        for l in song.lines(0).iter().chain(song.lines(1).iter()) {
            if let (Some(&a), Some(&b)) = (l.first(), l.last()) {
                singing += song.beat_to_sec(song.notes[b].end() as f64) - song.beat_to_sec(song.notes[a].start as f64);
            }
        }
        let syllables = song.notes.iter().filter(|n| !n.is_hold() && !n.text.trim().is_empty()).count();
        let (lo, hi) = (sung.iter().map(|n| n.pitch).min().unwrap_or(0), sung.iter().map(|n| n.pitch).max().unwrap_or(0));
        let name = |s: &str, k: u32| if s.trim().is_empty() { tf("Cantante {}", &[k.to_string()]) } else { s.trim().to_string() };
        Some(SongInfo {
            length,
            bpm: song.bpm,
            notes: song.notes.len(),
            golden: song.notes.iter().filter(|n| matches!(n.kind, crate::song::NoteKind::Golden | crate::song::NoteKind::RapGolden)).count(),
            lines: song.lines(0).len() + if song.duet { song.lines(1).len() } else { 0 },
            range: hi - lo,
            rate: if singing > 0.0 { syllables as f64 / singing } else { 0.0 },
            duet: song.duet.then(|| format!("{} / {}", name(&song.p1_name, 1), name(&song.p2_name, 2))),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn covers_are_found_by_tag_or_by_name() {
        let dir = std::env::temp_dir().join(format!("ust_cover_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let img = image::RgbImage::from_pixel(64, 40, image::Rgb([200, 30, 30]));
        img.save(dir.join("Artista - Tema [CO].jpg")).unwrap();
        let txt = dir.join("s.txt");
        // no #COVER: found by its name, and made small keeping its shape
        std::fs::write(&txt, "#TITLE:T\n#ARTIST:A\n#MP3:a.mp3\n#BPM:120\n: 0 4 0 la\nE\n").unwrap();
        let c = cover_image(&txt).unwrap();
        assert_eq!(c.size, [320, 200]);
        // #COVER wins
        image::RgbaImage::from_pixel(500, 500, image::Rgba([0, 0, 200, 255])).save(dir.join("otra.png")).unwrap();
        std::fs::write(&txt, "#TITLE:T\n#ARTIST:A\n#MP3:a.mp3\n#COVER:otra.png\n#BPM:120\n: 0 4 0 la\nE\n").unwrap();
        let c = cover_image(&txt).unwrap();
        assert_eq!(c.size, [320, 320]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_grid_has_the_covers_asked_for() {
        // automatic: those that fit, filling the width
        let (cols, w) = grid_layout(1000.0, 700.0, 0, 210.0, 16.0);
        assert_eq!(cols, 4);
        assert!((w * 4.0 + 16.0 * 3.0 - 1000.0).abs() < 0.1);
        // a number of them, whatever the size chosen
        for want in 2..=8 {
            let (cols, w) = grid_layout(1000.0, 700.0, want, 210.0, 16.0);
            assert_eq!(cols, want);
            assert!((w * cols as f32 + 16.0 * (cols - 1) as f32 - 1000.0).abs() < 0.1);
        }
        // too many for a small window, or so few that one wouldn't fit in height
        let (cols, w) = grid_layout(500.0, 700.0, 16, 210.0, 16.0);
        assert!(cols < 16 && w >= MIN_TILE);
        let (cols, w) = grid_layout(1800.0, 500.0, 2, 210.0, 5.0);
        assert!(cols == 4 && w <= 500.0, "{cols} {w}");
    }

    #[test]
    fn songs_are_ordered_and_grouped() {
        let song = |a: &str, t: &str, y: &str, g: &str| SongEntry {
            txt: PathBuf::from(format!("{a}-{t}.txt")),
            artist: a.into(),
            title: t.into(),
            has_audio: true,
            has_video: false,
            notes: 10,
            genre: g.into(),
            language: String::new(),
            edition: String::new(),
            year: y.into(),
            creator: String::new(),
            missing: vec![],
            old_encoding: false,
            duet: false,
            ..Default::default()
        };
        let v = vec![song("Bruma", "Tren", "2020", "Indie"), song("abba", "Waterloo", "1974", "Pop"), song("ABBA", "Mamma Mia", "1975", ""), song("Kiko", "Radio", "", "Rock")];
        let none = |_: &SongEntry| (0, 0);
        let (o, g) = order_songs(v.clone(), KSort::Artist, true, &none);
        assert_eq!(o.iter().map(|e| e.title.as_str()).collect::<Vec<_>>(), ["Mamma Mia", "Waterloo", "Tren", "Radio"]);
        // «abba» and «ABBA» are the same group
        assert_eq!(g.iter().map(|x| x.0).collect::<Vec<_>>(), [0, 2, 3]);
        let (o, g) = order_songs(v.clone(), KSort::Year, true, &none);
        assert_eq!(o[0].title, "Waterloo");
        assert_eq!(o[3].title, "Radio");
        assert_eq!(g.iter().map(|x| x.1.as_str()).collect::<Vec<_>>(), ["1970–1979", "2020–2029", t("Sin año")]);
        let (o, _) = order_songs(v.clone(), KSort::Genre, false, &none);
        assert_eq!(o.last().unwrap().title, "Mamma Mia");
        let plays = |e: &SongEntry| if e.title == "Radio" { (5, 100) } else if e.title == "Waterloo" { (1, 900) } else { (0, 0) };
        let (o, g) = order_songs(v.clone(), KSort::MostSung, false, &plays);
        assert_eq!(o[0].title, "Radio");
        assert!(g.is_empty());
        // the last sung first
        // the last added first
        let mut w = v.clone();
        for (i, e) in w.iter_mut().enumerate() {
            e.added = [500, 90_000, 0, 800][i];
        }
        let (o, g) = order_songs(w, KSort::Added, true, &none);
        assert_eq!(o.iter().map(|e| e.title.as_str()).collect::<Vec<_>>(), ["Waterloo", "Radio", "Tren", "Mamma Mia"]);
        assert_eq!(g.iter().map(|x| x.0).collect::<Vec<_>>(), [0, 1, 3]);
        // what is saved as a number keeps its meaning
        assert!(KSort::ALL[7] == KSort::Recent && KSort::SHOWN.iter().all(|s| KSort::ALL[s.index()] == *s));
        let (o, g) = order_songs(v, KSort::Recent, true, &plays);
        assert_eq!((o[0].title.as_str(), o[1].title.as_str()), ("Waterloo", "Radio"));
        assert_eq!(g.last().unwrap().1, t("Sin cantar todavía"));
    }
}
