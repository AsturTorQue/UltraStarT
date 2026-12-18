//! «Modo kiosko» of the game: full screen, the songs in a grid of covers. The chosen song plays
//! a piece of its music (and its video, when it has one) in a big preview on the right, and the
//! game's options (players, difficulty, look, list, folder) open from a menu bar at the top.
//! Everything works with the keyboard as well as the mouse.

use crate::i18n::{t, tf};

use super::*;
use crate::project::SongEntry;
use egui::{Align2, FontId, Pos2, Rect, RichText, Sense, Stroke, StrokeKind};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::time::{Duration, Instant};

/// The menus of the top bar.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum KMenu {
    Songs,
    List,
    Players,
    Rules,
    Look,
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
/// Size of the covers in the grid.
const TILE_W: f32 = 210.0;
const TILE_GAP: f32 = 16.0;
/// Seconds on a song before its music starts.
const PREVIEW_DELAY: f32 = 0.45;

pub(super) struct KioskView {
    /// the chosen song (index in the filtered list)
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
    /// a row to bring into view
    scroll_to: Option<usize>,
    offset: f32,
    view_h: f32,
    /// details of the chosen song
    info: Option<(PathBuf, Option<SongInfo>)>,
}

impl Default for KioskView {
    fn default() -> Self {
        let (tx, rx) = channel();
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
            scroll_to: None,
            offset: 0.0,
            view_h: 400.0,
            info: None,
        }
    }
}

impl KioskView {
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

/// The song's cover, small: its #COVER, else a picture in its folder that looks like one.
fn cover_image(txt: &Path) -> Option<egui::ColorImage> {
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
        self.game.show_look = false;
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
        self.game.playlist.retain(|x| x.txt != e.txt);
        self.game.playlist.insert(0, e.clone());
        self.game.kv.video = None;
        self.game_start();
    }

    fn kiosk_toggle_in_list(&mut self, e: &SongEntry) {
        if let Some(i) = self.game.playlist.iter().position(|x| x.txt == e.txt) {
            self.game.playlist.remove(i);
        } else {
            self.game.playlist.push(e.clone());
        }
    }

    fn kiosk_select(&mut self, i: usize) {
        self.game.kv.sel = i;
        let cols = self.game.kv.cols.max(1);
        self.game.kv.scroll_to = Some(i / cols);
    }

    /// Keyboard: arrows to move, Enter to sing, Space to add to the list, typing to search.
    fn kiosk_keys(&mut self, ctx: &egui::Context, shown: &[SongEntry]) {
        if ctx.memory(|m| m.focused().is_some()) || self.show_singers {
            return;
        }
        let pressed = |k: egui::Key| ctx.input(|i| i.key_pressed(k));
        if pressed(egui::Key::Escape) {
            if self.game.kv.menu.is_some() {
                self.game.kv.menu = None;
            } else if !self.game.filter.is_empty() {
                self.game.filter.clear();
                self.kiosk_select(0);
            }
            return;
        }
        if self.game.kv.menu.is_some() || shown.is_empty() {
            return;
        }
        let n = shown.len() as i64;
        let cols = self.game.kv.cols.max(1) as i64;
        let mut sel = self.game.kv.sel as i64;
        let before = sel;
        for (k, d) in [(egui::Key::ArrowRight, 1), (egui::Key::ArrowLeft, -1), (egui::Key::ArrowDown, cols), (egui::Key::ArrowUp, -cols), (egui::Key::PageDown, cols * 3), (egui::Key::PageUp, -cols * 3)] {
            if pressed(k) {
                sel += d;
            }
        }
        if pressed(egui::Key::Home) {
            sel = 0;
        }
        if pressed(egui::Key::End) {
            sel = n - 1;
        }
        let sel = sel.clamp(0, n - 1);
        if sel != before {
            self.kiosk_select(sel as usize);
        }
        let e = shown[sel as usize].clone();
        if pressed(egui::Key::Enter) && self.game_can_sing() {
            self.kiosk_sing_now(&e);
            return;
        }
        if pressed(egui::Key::Space) {
            self.kiosk_toggle_in_list(&e);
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
        v.selection.bg_fill = self.th.accent.linear_multiply(0.8);
        v.hyperlink_color = self.th.accent;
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

    fn kiosk_draw(&mut self, ctx: &egui::Context) {
        self.game.kv.poll(ctx);
        let list = self.game_songs();
        let shown: Vec<SongEntry> = self.game_filtered(&list).into_iter().cloned().collect();
        if self.game.kv.sel >= shown.len() {
            self.game.kv.sel = shown.len().saturating_sub(1);
        }
        self.kiosk_keys(ctx, &shown);
        let sel_e = shown.get(self.game.kv.sel).cloned();
        // the chosen song: after a moment on it, its music starts
        match &sel_e {
            Some(e) if self.game.kv.last_sel.as_ref() != Some(&e.txt) => {
                self.game.kv.last_sel = Some(e.txt.clone());
                self.game.kv.sel_at = Instant::now();
                self.game.kv.video = None;
            }
            Some(e) if self.game.kv.sel_at.elapsed().as_secs_f32() > PREVIEW_DELAY && self.game.clip.current() != Some(e.txt.as_path()) && !self.game.clip.playing(&e.txt) => {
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
        // --- the menu bar
        egui::TopBottomPanel::top("kiosk_top").frame(egui::Frame::new().fill(dark).inner_margin(egui::Margin::symmetric(20, 14))).show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new("🎮 UltraStarT").size(28.0).strong().color(accent));
                ui.add_space(14.0);
                let search = ui.add(egui::TextEdit::singleline(&mut self.game.filter).hint_text(t("🔍 Buscar por artista o título")).desired_width(280.0).font(egui::TextStyle::Heading).margin(egui::Margin::symmetric(10, 8)));
                if search.changed() {
                    self.kiosk_select(0);
                }
                ui.label(RichText::new(tf("{} canciones", &[shown.len().to_string()])).size(17.0).color(Color32::from_gray(160)));
                ui.add_space(14.0);
                let menus = [
                    (KMenu::Songs, t("📂 Canciones de…").to_string()),
                    (KMenu::List, tf("🎤 Lista ({})", &[self.game.playlist.len().to_string()])),
                    (KMenu::Players, tf("👥 Jugadores ({})", &[self.singers.len().to_string()])),
                    (KMenu::Rules, format!("🎯 {}", self.game.difficulty.label())),
                    (KMenu::Look, t("🎨 Aspecto").to_string()),
                ];
                for (m, label) in menus {
                    let on = self.game.kv.menu == Some(m);
                    let b = egui::Button::new(RichText::new(label).size(21.0).color(if on { Color32::WHITE } else { Color32::from_gray(225) }))
                        .fill(if on { accent.linear_multiply(0.7) } else { Color32::from_rgb(34, 30, 50) })
                        .corner_radius(10.0)
                        .min_size(Vec2::new(0.0, 48.0));
                    if ui.add(b).clicked() {
                        self.game.kv.menu = if on { None } else { Some(m) };
                    }
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.add(egui::Button::new(RichText::new(t("✖ Salir del kiosko")).size(19.0)).fill(Color32::from_rgb(34, 30, 50)).corner_radius(10.0).min_size(Vec2::new(0.0, 48.0))).on_hover_text(t("Vuelve a la pantalla normal del Modo Juego")).clicked() {
                        self.set_kiosk(ctx, false);
                    }
                });
            });
        });
        // --- the keys
        egui::TopBottomPanel::bottom("kiosk_keys").frame(egui::Frame::new().fill(dark).inner_margin(egui::Margin::symmetric(20, 10))).show(ctx, |ui| {
            ui.label(RichText::new(t("Flechas: elegir · Enter: cantar ya · Espacio: añadir a la lista o quitarla · Escribe para buscar · Esc: cerrar el menú o borrar la búsqueda")).size(17.0).color(Color32::from_gray(160)));
        });
        // --- the preview of the chosen song
        let side_w = (ctx.screen_rect().width() * 0.34).clamp(320.0, 620.0);
        egui::SidePanel::right("kiosk_preview")
            .exact_width(side_w)
            .resizable(false)
            .frame(egui::Frame::new().fill(Color32::from_rgb(20, 17, 32)).inner_margin(18.0))
            .show(ctx, |ui| self.kiosk_preview(ui, sel_e.as_ref()));
        // --- the grid
        egui::CentralPanel::default().frame(egui::Frame::new().fill(Color32::from_rgb(9, 8, 16)).inner_margin(egui::Margin::symmetric(18, 14))).show(ctx, |ui| {
            if shown.is_empty() {
                ui.add_space(40.0);
                let msg = if list.is_empty() { t("No hay canciones con audio en esta carpeta. Elige otra arriba o añade .txt sueltos.") } else { t("Ninguna canción coincide con la búsqueda.") };
                ui.label(RichText::new(msg).size(20.0).color(Color32::from_gray(170)));
                return;
            }
            self.kiosk_grid(ui, &shown);
        });
        // --- the open menu
        if let Some(m) = self.game.kv.menu {
            let title = match m {
                KMenu::Songs => t("📂 Canciones de…"),
                KMenu::List => t("🎤 Lista para cantar"),
                KMenu::Players => t("👥 Jugadores"),
                KMenu::Rules => t("🎯 Dificultad y sonido"),
                KMenu::Look => t("🎨 Aspecto de la pantalla"),
            };
            let mut open = true;
            let max_h = ctx.screen_rect().height() - 220.0;
            egui::Window::new(RichText::new(title).size(24.0).strong())
                .id(egui::Id::new("kiosk_menu"))
                .open(&mut open)
                .collapsible(false)
                .resizable(false)
                .anchor(Align2::CENTER_TOP, Vec2::new(0.0, 80.0))
                .default_width(760.0)
                .frame(egui::Frame::window(&ctx.style()).inner_margin(20.0))
                .show(ctx, |ui| {
                    egui::ScrollArea::vertical().max_height(max_h).show(ui, |ui| match m {
                        KMenu::Songs => {
                            self.game_source_ui(ui);
                            ui.horizontal(|ui| {
                                if ui.button(t("📂 Añadir .txt sueltos…")).on_hover_text(t("Canciones que no están en la biblioteca")).clicked() {
                                    self.game_add_files();
                                }
                                if ui.button(t("🎲 3 al azar")).on_hover_text(t("Añade tres canciones de la biblioteca al azar")).clicked() {
                                    self.game_random3(&list);
                                }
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
                        KMenu::Rules => self.game_rules_ui(ui),
                        KMenu::Look => self.look_ui(ui),
                    });
                });
            if !open {
                self.game.kv.menu = None;
            }
        }
    }

    fn kiosk_grid(&mut self, ui: &mut egui::Ui, shown: &[SongEntry]) {
        let cols = ((ui.available_width() + TILE_GAP) / (TILE_W + TILE_GAP)).floor().max(1.0) as usize;
        self.game.kv.cols = cols;
        // the tiles grow a little to fill the whole width
        let tile_w = ((ui.available_width() - 14.0 + TILE_GAP) / cols as f32 - TILE_GAP).max(TILE_W * 0.7);
        let tile_h = tile_w + 58.0;
        let rows = shown.len().div_ceil(cols);
        let row_h = tile_h + TILE_GAP;
        // keep the chosen song in view when moving with the keyboard
        let mut area = egui::ScrollArea::vertical().id_salt("kiosk_grid").auto_shrink([false, false]);
        if let Some(r) = self.game.kv.scroll_to.take() {
            let (top, bottom) = (r as f32 * row_h, (r + 1) as f32 * row_h);
            let kv = &mut self.game.kv;
            if top < kv.offset {
                kv.offset = top;
            } else if bottom > kv.offset + kv.view_h {
                kv.offset = bottom - kv.view_h;
            }
            area = area.vertical_scroll_offset(kv.offset);
        }
        ui.spacing_mut().item_spacing = Vec2::splat(TILE_GAP);
        let out = area.show_rows(ui, tile_h, rows, |ui, range| {
            for r in range {
                ui.horizontal(|ui| {
                    for c in 0..cols {
                        let i = r * cols + c;
                        if let Some(e) = shown.get(i) {
                            self.kiosk_tile(ui, e, i, Vec2::new(tile_w, tile_h));
                        }
                    }
                });
            }
        });
        self.game.kv.offset = out.state.offset.y;
        self.game.kv.view_h = out.inner_rect.height();
    }

    fn kiosk_tile(&mut self, ui: &mut egui::Ui, e: &SongEntry, i: usize, size: Vec2) {
        let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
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
        let img_r = Rect::from_min_size(rect.min + Vec2::splat(8.0), Vec2::splat(size.x - 16.0));
        match self.game.kv.cover(&e.txt) {
            Some(tex) => paint_cover(p, &tex, img_r, Color32::WHITE),
            None => {
                p.rect_filled(img_r, 8.0, song_color(e));
                p.text(img_r.center(), Align2::CENTER_CENTER, "🎵", FontId::proportional(54.0), Color32::from_white_alpha(90));
            }
        }
        // in the list: a tick; with video: a small film
        if let Some(k) = self.game.playlist.iter().position(|x| x.txt == e.txt) {
            let c = Pos2::new(img_r.max.x - 18.0, img_r.min.y + 18.0);
            p.circle_filled(c, 14.0, accent);
            p.text(c, Align2::CENTER_CENTER, (k + 1).to_string(), FontId::proportional(15.0), Color32::WHITE);
        }
        if e.has_video {
            let c = Pos2::new(img_r.max.x - 16.0, img_r.max.y - 14.0);
            p.circle_filled(c, 12.0, Color32::from_black_alpha(170));
            p.text(c, Align2::CENTER_CENTER, "🎬", FontId::proportional(13.0), Color32::WHITE);
        }
        if sel && self.game.clip.playing(&e.txt) {
            p.rect_filled(Rect::from_min_size(Pos2::new(img_r.min.x, img_r.max.y - 5.0), Vec2::new(img_r.width(), 5.0)), 2.0, accent);
        }
        let w = size.x - 18.0;
        let title = one_line(ui, &e.title, 18.0, Color32::WHITE, w);
        let artist = one_line(ui, &e.artist, 15.0, Color32::from_gray(175), w);
        let p = ui.painter();
        p.galley(Pos2::new(rect.min.x + 9.0, img_r.max.y + 7.0), title, Color32::WHITE);
        p.galley(Pos2::new(rect.min.x + 9.0, img_r.max.y + 31.0), artist, Color32::from_gray(175));
        if sel {
            p.rect_stroke(rect, 12.0, Stroke::new(3.0_f32, accent), StrokeKind::Inside);
        }
        if resp.clicked() {
            self.game.kv.sel = i;
        }
        if resp.double_clicked() && self.game_can_sing() {
            self.kiosk_sing_now(e);
        }
    }

    /// The big preview of the chosen song: its video (or cover), its data and the buttons.
    fn kiosk_preview(&mut self, ui: &mut egui::Ui, e: Option<&SongEntry>) {
        let Some(e) = e else { return };
        let accent = self.th.accent;
        let w = ui.available_width();
        let (r, _) = ui.allocate_exact_size(Vec2::new(w, w * 9.0 / 16.0), Sense::hover());
        // the video, in time with the piece of music that sounds
        let mut showed_video = false;
        if self.game.clip.current() == Some(e.txt.as_path()) {
            if let (Some((vp, gap)), Some(t)) = (self.game.clip.video.clone(), self.game.clip.song_time()) {
                if let Some(ff) = tools::find_ffmpeg() {
                    let kv = &mut self.game.kv;
                    if kv.video.as_ref().map(|v| v.path() != vp.as_path()).unwrap_or(true) {
                        kv.video = Some(crate::video::VideoStream::new(&vp));
                    }
                    if let Some(f) = kv.video.as_mut().and_then(|v| v.frame_at(&ff, t + gap)) {
                        let img = egui::ColorImage::from_rgba_unmultiplied([crate::video::W, crate::video::H], &f.rgba);
                        match &mut kv.video_tex {
                            Some((p, tex)) if *p == e.txt => tex.set(img, egui::TextureOptions::LINEAR),
                            _ => kv.video_tex = Some((e.txt.clone(), ui.ctx().load_texture("kiosk_video", img, egui::TextureOptions::LINEAR))),
                        }
                    }
                    ui.ctx().request_repaint_after(Duration::from_millis(40));
                }
            }
        }
        if let Some((p, tex)) = &self.game.kv.video_tex {
            if *p == e.txt && self.game.clip.playing(&e.txt) {
                paint_cover(ui.painter(), tex, r, Color32::WHITE);
                showed_video = true;
            }
        }
        if !showed_video {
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
        ui.add_space(14.0);
        ui.label(RichText::new(&e.title).size(30.0).strong().color(Color32::WHITE));
        ui.label(RichText::new(&e.artist).size(23.0).color(accent));
        ui.add_space(10.0);
        let can = self.game_can_sing();
        if ui.add_enabled(can, egui::Button::new(RichText::new(t("▶ Cantar ya")).size(26.0).strong().color(Color32::WHITE)).fill(accent.linear_multiply(0.8)).corner_radius(12.0).min_size(Vec2::new(w, 60.0))).clicked() {
            self.kiosk_sing_now(e);
        }
        ui.add_space(8.0);
        let in_list = self.game.playlist.iter().any(|x| x.txt == e.txt);
        let label = if in_list { t("✔ En la lista (quitarla)") } else { t("+ Añadir a la lista") };
        if ui.add(egui::Button::new(RichText::new(label).size(21.0)).fill(Color32::from_rgb(40, 35, 60)).corner_radius(12.0).min_size(Vec2::new(w, 50.0))).clicked() {
            self.kiosk_toggle_in_list(e);
        }
        if !self.game.playlist.is_empty() {
            ui.add_space(6.0);
            let txt = tf("▶ Cantar la lista ({})", &[self.game.playlist.len().to_string()]);
            if ui.add_enabled(self.game_can_start(), egui::Button::new(RichText::new(txt).size(21.0)).fill(Color32::from_rgb(40, 35, 60)).corner_radius(12.0).min_size(Vec2::new(w, 50.0))).clicked() {
                self.game.kv.video = None;
                self.game_start();
            }
        }
        self.game_dirty_ui(ui);
        // the song's details
        ui.add_space(14.0);
        self.kiosk_details(ui, e);
    }

    /// Year, language, length, tempo, notes, range… of the chosen song, read once per song.
    fn kiosk_details(&mut self, ui: &mut egui::Ui, e: &SongEntry) {
        if self.game.kv.info.as_ref().map(|(p, _)| p != &e.txt).unwrap_or(true) {
            let info = SongInfo::read(&e.txt);
            self.game.kv.info = Some((e.txt.clone(), info));
        }
        let Some((_, Some(info))) = &self.game.kv.info else { return };
        let mut rows: Vec<(&str, String)> = vec![];
        let mut put = |k: &'static str, v: &str| {
            if !v.trim().is_empty() {
                rows.push((t(k), v.trim().to_string()));
            }
        };
        put("Año", &e.year);
        put("Idioma", &e.language);
        put("Género", &e.genre);
        put("Edición", &e.edition);
        put("Duración", &format!("{}:{:02}", (info.length / 60.0) as u32, (info.length % 60.0) as u32));
        put("BPM", &format!("{:.0}", info.bpm));
        let golden = if info.golden > 0 { tf(" ({} doradas)", &[info.golden.to_string()]) } else { String::new() };
        put("Notas", &format!("{}{golden}", info.notes));
        put("Frases", &info.lines.to_string());
        put("Registro", &tf("{} semitonos", &[info.range.to_string()]));
        put("Velocidad", &tf("{} sílabas por segundo", &[format!("{:.1}", info.rate)]));
        if let Some(d) = &info.duet {
            put("Dueto", d);
        }
        put("Vídeo", if e.has_video { t("sí") } else { t("no") });
        put("Autor del .txt", &e.creator);
        egui::Grid::new("kiosk_details").num_columns(2).spacing([18.0, 6.0]).show(ui, |ui| {
            for (k, v) in rows {
                ui.label(RichText::new(k).size(17.0).color(Color32::from_gray(150)));
                ui.label(RichText::new(v).size(17.0).color(Color32::from_gray(235)));
                ui.end_row();
            }
        });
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
        let last = song.notes.iter().map(|n| n.end()).max().unwrap_or(0);
        let length = song.beat_to_sec(last as f64);
        // time actually singing: the phrases, from their first note to their last
        let mut singing = 0.0;
        for l in song.lines(0).iter().chain(song.lines(1).iter()) {
            if let (Some(&a), Some(&b)) = (l.first(), l.last()) {
                singing += song.beat_to_sec(song.notes[b].end() as f64) - song.beat_to_sec(song.notes[a].start as f64);
            }
        }
        let syllables = song.notes.iter().filter(|n| n.text.trim() != "~" && !n.text.trim().is_empty()).count();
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
}
