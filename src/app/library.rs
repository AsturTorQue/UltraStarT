//! The song library on the start screen: search, filters (genre, language, edition, year,
//! missing files, old text encoding), picking several songs, changing their data at once
//! and exporting a songbook in PDF.

use super::*;
use crate::project::SongEntry;
use egui::RichText;
use std::collections::BTreeSet;
use std::path::Path;

#[derive(Default)]
pub(crate) struct LibraryView {
    pub genre: String,
    pub language: String,
    pub edition: String,
    pub year: String,
    pub only_missing: bool,
    pub only_old_encoding: bool,
    pub sort: kiosk::KSort,
    /// the filters are unfolded
    pub show_filters: bool,
    /// «Elegir varias»: a box to tick next to each song
    pub picking: bool,
    /// every recent project is shown, not just two rows
    pub all_recents: bool,
    pub picked: BTreeSet<PathBuf>,
    pub show_tags: bool,
    pub tag_genre: String,
    pub tag_language: String,
    pub tag_edition: String,
    pub tag_year: String,
    pub tag_creator: String,
    pub to_utf8: bool,
    /// songs taken off the list (their files stay where they are)
    pub hidden: BTreeSet<PathBuf>,
    /// waiting for the person to choose: take off the list, or delete the files too
    pub ask_remove: Option<RemoveAsk>,
}

/// What was asked for in the list of songs.
enum LibAct {
    None,
    Open(PathBuf),
    /// choose another folder
    Folder,
}

pub(crate) struct RemoveAsk {
    pub txts: Vec<PathBuf>,
    /// from the library (else from the recent projects)
    pub from_library: bool,
}

/// What deleting a song sends to the trash: its whole folder when the folder holds only this
/// song (and isn't the library itself or above it), else just its .txt (and the .txt.bak).
pub(crate) fn files_to_delete(txt: &Path, library: &Path) -> Vec<PathBuf> {
    let Some(dir) = txt.parent() else { return vec![txt.to_path_buf()] };
    let other_songs = std::fs::read_dir(dir)
        .map(|rd| {
            rd.flatten()
                .map(|e| e.path())
                .filter(|p| p != txt && p.extension().map(|x| x.eq_ignore_ascii_case("txt")).unwrap_or(false))
                .count()
        })
        .unwrap_or(1);
    let is_library_or_above = library.starts_with(dir);
    let is_top = dir.parent().is_none() || dir.parent().map(|p| p.parent().is_none()).unwrap_or(true);
    let is_home = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")).map(|h| Path::new(&h) == dir).unwrap_or(false);
    if other_songs == 0 && !is_library_or_above && !is_top && !is_home {
        vec![dir.to_path_buf()]
    } else {
        let mut v = vec![txt.to_path_buf()];
        for extra in fixes::sidecars(txt) {
            if extra.exists() {
                v.push(extra);
            }
        }
        v
    }
}

/// Set (or add) header tags in a .txt, keeping everything else as it is. The file is saved in
/// UTF-8 and a copy of the original is kept next to it (.txt.bak) the first time.
pub(crate) fn set_tags(path: &Path, tags: &[(&str, &str)]) -> Result<(), String> {
    let (text, _) = crate::textenc::read(path).map_err(|e| e.to_string())?;
    let mut lines: Vec<String> = text.lines().map(|l| l.trim_end_matches('\r').to_string()).collect();
    for (tag, value) in tags {
        let key = format!("#{}:", tag.to_uppercase());
        let line = format!("{key}{value}");
        if let Some(i) = lines.iter().position(|l| l.to_uppercase().starts_with(&key)) {
            lines[i] = line;
        } else {
            // after the last header line
            let at = lines.iter().position(|l| !l.starts_with('#') && !l.trim().is_empty()).unwrap_or(lines.len());
            let at = lines[..at].iter().rposition(|l| l.starts_with('#')).map(|i| i + 1).unwrap_or(at);
            lines.insert(at, line);
        }
    }
    let bak = path.with_extension("txt.bak");
    if !bak.exists() {
        std::fs::copy(path, &bak).map_err(|e| e.to_string())?;
    }
    let mut out = lines.join("\n");
    out.push('\n');
    files::write_song(path, out).map_err(|e| e.to_string())
}

fn distinct(list: &[SongEntry], f: impl Fn(&SongEntry) -> &str) -> Vec<String> {
    let mut v: Vec<String> = list.iter().map(|e| f(e).trim().to_string()).filter(|s| !s.is_empty()).collect();
    v.sort_by_key(|s| s.to_lowercase());
    v.dedup_by(|a, b| a.eq_ignore_ascii_case(b));
    v
}

impl App {
    fn library_matches(&self, e: &SongEntry) -> bool {
        let lv = &self.libview;
        if lv.hidden.contains(&e.txt) {
            return false;
        }
        let f = self.library_filter.to_lowercase();
        let eq = |want: &str, have: &str| want.is_empty() || (want == "—" && have.trim().is_empty()) || want.eq_ignore_ascii_case(have.trim());
        (f.is_empty() || e.artist.to_lowercase().contains(&f) || e.title.to_lowercase().contains(&f) || e.creator.to_lowercase().contains(&f))
            && eq(&lv.genre, &e.genre)
            && eq(&lv.language, &e.language)
            && eq(&lv.edition, &e.edition)
            && eq(&lv.year, &e.year)
            && (!lv.only_missing || !e.missing.is_empty())
            && (!lv.only_old_encoding || e.old_encoding)
    }

    fn filter_combo(ui: &mut egui::Ui, id: &str, label: &str, value: &mut String, options: &[String]) {
        let shown = if value.is_empty() { t("Todos").to_string() } else if value == "—" { t("(sin indicar)").to_string() } else { value.clone() };
        let all: Vec<String> = [t("Todos"), t("(sin indicar)")].into_iter().chain(options.iter().map(String::as_str)).map(|o| format!("{label}: {o}")).collect();
        kit::choice(ui, id, 150.0, format!("{label}: {shown}"), all, |ui| {
            ui.selectable_value(value, String::new(), t("Todos"));
            ui.selectable_value(value, "—".to_string(), t("(sin indicar)"));
            for o in options {
                ui.selectable_value(value, o.clone(), o);
            }
        });
    }

    /// The songs that match the search and the filters, in the chosen order.
    fn library_shown<'a>(&self, list: &'a [SongEntry]) -> Vec<&'a SongEntry> {
        let mut v: Vec<&SongEntry> = list.iter().filter(|e| self.library_matches(e)).collect();
        // (they already come by artist)
        if self.libview.sort != kiosk::KSort::Artist {
            kiosk::sort_songs(&mut v, self.libview.sort, &|e| self.game.stats.get(e).map(|s| (s.plays, s.last)).unwrap_or((0, 0)));
        }
        v
    }

    /// How many filters are on.
    fn filters_on(&self) -> usize {
        let lv = &self.libview;
        [&lv.genre, &lv.language, &lv.edition, &lv.year].iter().filter(|s| !s.is_empty()).count() + usize::from(lv.only_missing) + usize::from(lv.only_old_encoding)
    }

    /// Search, filters, list and the actions on the picked songs.
    pub(super) fn library_browser(&mut self, ui: &mut egui::Ui, busy: bool) {
        // (taken out for a moment instead of copied: it can have thousands of songs)
        let list = self.library_list.take().unwrap_or_default();
        let act = self.library_body(ui, &list, busy);
        self.library_list = Some(list);
        match act {
            LibAct::Open(p) => self.leave_song(safety::Leave::Open(p)),
            LibAct::Folder => self.change_library(),
            LibAct::None => {}
        }
    }

    fn library_body(&mut self, ui: &mut egui::Ui, list: &[SongEntry], busy: bool) -> LibAct {
        let dim = self.th.dim;
        let mut act = LibAct::None;
        if list.is_empty() {
            ui.label(RichText::new(t("Todavía no hay canciones aquí. Crea un proyecto nuevo o elige otra carpeta.")).color(dim));
            if ui.button(t("Cambiar carpeta…")).clicked() {
                act = LibAct::Folder;
            }
            return act;
        }
        // --- one row: search, order, and two buttons that unfold the rest
        kit::row(ui, |ui| {
            let h = ui.spacing().interact_size.y;
            ui.add_sized([280.0, h], egui::TextEdit::singleline(&mut self.library_filter).vertical_align(egui::Align::Center).hint_text(t("🔍 Buscar por artista o título")));
            if kiosk::sort_combo(ui, "library_sort", &mut self.libview.sort) {
                self.save_config();
            }
            let on = self.filters_on();
            let label = if on > 0 { tf("Filtros ({})", &[on.to_string()]) } else { t("Filtros").to_string() };
            // (as wide as with a number)
            let size = Vec2::new(kit::fit(ui, [tf("Filtros ({})", &["0".to_string()])]).x, ui.spacing().interact_size.y);
            if ui.add_sized(size, egui::SelectableLabel::new(self.libview.show_filters || on > 0, label)).on_hover_text(t("Por género, idioma, edición, año o lo que les falta")).clicked() {
                self.libview.show_filters = !self.libview.show_filters;
            }
            if ui.selectable_label(self.libview.picking, t("Elegir varias")).on_hover_text(t("Marca varias canciones para cambiar sus datos o quitarlas a la vez")).clicked() {
                self.libview.picking = !self.libview.picking;
                self.libview.picked.clear();
            }
        });
        if self.libview.show_filters {
            kit::row(ui, |ui| {
                let (genres, langs, eds, years) = (distinct(list, |e| &e.genre), distinct(list, |e| &e.language), distinct(list, |e| &e.edition), distinct(list, |e| &e.year));
                Self::filter_combo(ui, "f_genre", t("Género"), &mut self.libview.genre, &genres);
                Self::filter_combo(ui, "f_lang", t("Idioma"), &mut self.libview.language, &langs);
                Self::filter_combo(ui, "f_ed", t("Edición"), &mut self.libview.edition, &eds);
                Self::filter_combo(ui, "f_year", t("Año"), &mut self.libview.year, &years);
                ui.checkbox(&mut self.libview.only_missing, t("Les faltan archivos"));
                ui.checkbox(&mut self.libview.only_old_encoding, t("Codificación antigua"))
                    .on_hover_text(t("Canciones guardadas en Windows-1252/Latin-1 o con acentos estropeados"));
                if self.filters_on() > 0 && ui.small_button(t("Quitar filtros")).clicked() {
                    let lv = &mut self.libview;
                    for f in [&mut lv.genre, &mut lv.language, &mut lv.edition, &mut lv.year] {
                        f.clear();
                    }
                    (lv.only_missing, lv.only_old_encoding) = (false, false);
                }
            });
        }
        let shown = self.library_shown(list);
        if self.libview.picking {
            // keep only picks that are still visible
            let visible: BTreeSet<&PathBuf> = shown.iter().map(|e| &e.txt).collect();
            self.libview.picked.retain(|p| visible.contains(p));
            ui.horizontal_wrapped(|ui| {
                if ui.button(t("Elegir todas")).clicked() {
                    self.libview.picked = visible.iter().map(|p| (*p).clone()).collect();
                }
                let n = self.libview.picked.len();
                if ui.add_enabled(n > 0, egui::Button::new(t("Ninguna"))).clicked() {
                    self.libview.picked.clear();
                }
                if ui
                    .add_enabled(n > 0 && !busy, egui::Button::new(tf("🏷 Cambiar datos de {} canciones…", &[n.to_string()])))
                    .on_hover_text(t("Cambia el género, idioma, edición, año o autor de todas las canciones elegidas a la vez"))
                    .clicked()
                {
                    self.libview.show_tags = true;
                    win::raise(t("🏷 Cambiar datos de varias canciones"));
                }
                if ui
                    .add_enabled(n > 0 && !busy, egui::Button::new(tf("✖ Quitar {} canciones…", &[n.to_string()])))
                    .on_hover_text(t("Quítalas de la lista o bórralas (a la papelera)"))
                    .clicked()
                {
                    self.libview.ask_remove = Some(RemoveAsk { txts: self.libview.picked.iter().cloned().collect(), from_library: true });
                }
            });
        }
        if !self.library_filter.trim().is_empty() || self.filters_on() > 0 {
            ui.label(RichText::new(tf("{} canciones", &[shown.len().to_string()])).small().color(dim));
        }
        ui.add_space(2.0);
        // --- the songs: one line each; only those on screen are drawn, however many there are
        const ROW: f32 = 28.0;
        let max_h = (ui.ctx().screen_rect().height() * 0.55).clamp(240.0, 620.0);
        ui.scope(|ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            egui::ScrollArea::vertical().id_salt("library_rows").max_height(max_h).auto_shrink([false, true]).show_rows(ui, ROW, shown.len(), |ui, rows| {
                for i in rows {
                    if let Some(a) = self.library_row(ui, shown[i], i, ROW, busy) {
                        act = a;
                    }
                }
            });
        });
        act
    }

    /// One song of the library: its name and, on the right, its data and small signs.
    fn library_row(&mut self, ui: &mut egui::Ui, e: &SongEntry, i: usize, h: f32, busy: bool) -> Option<LibAct> {
        let dim = self.th.dim;
        let mut act = None;
        // (a little room on the right for the scroll bar)
        let (r, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width() - 10.0, h), egui::Sense::click());
        let over = ui.rect_contains_pointer(r);
        let picked = self.libview.picked.contains(&e.txt);
        if picked || over {
            ui.painter().rect_filled(r, 5.0, self.th.accent.linear_multiply(if picked { 0.28 } else { 0.14 }));
        } else if i % 2 == 1 {
            ui.painter().rect_filled(r, 5.0, ui.visuals().faint_bg_color);
        }
        let mut removing = false;
        let inner = r.shrink2(Vec2::new(8.0, 0.0));
        ui.scope_builder(egui::UiBuilder::new().max_rect(inner).layout(egui::Layout::right_to_left(egui::Align::Center)), |ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            // the ✖ only shows on the one being pointed at, in a place of its own
            let (x, _) = ui.allocate_exact_size(Vec2::new(20.0, h), egui::Sense::hover());
            if over && !busy && !self.libview.picking {
                let b = ui.put(x, egui::Button::new("✖").small().frame(false)).on_hover_text(t("Quitar de la lista o borrar…"));
                if b.clicked() {
                    self.libview.ask_remove = Some(RemoveAsk { txts: vec![e.txt.clone()], from_library: true });
                }
                removing = b.clicked();
            }
            // signs: always in the same column
            let mut sign = |on: bool, icon: &str, col: Color32, tip: &dyn Fn() -> String| {
                let (x, resp) = ui.allocate_exact_size(Vec2::new(18.0, h), egui::Sense::hover());
                if on {
                    ui.painter().text(x.center(), egui::Align2::CENTER_CENTER, icon, egui::FontId::proportional(13.0), col);
                    resp.on_hover_text(tip());
                }
            };
            sign(!e.missing.is_empty() || !e.has_audio, "⚠", crate::theme::warn(), &|| if e.missing.is_empty() { t("sin audio").to_string() } else { tf("⚠ falta: {}", &[e.missing.join(", ")]) });
            sign(e.has_video, "🎬", dim, &|| t("Tiene vídeo").to_string());
            sign(e.duet, "👥", dim, &|| t("Dueto").to_string());
            let info: Vec<&str> = [e.genre.as_str(), e.language.as_str(), e.year.as_str()].into_iter().filter(|s| !s.trim().is_empty()).collect();
            let room = ui.available_width();
            ui.allocate_ui_with_layout(Vec2::new((room * 0.36).min(300.0), h), egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.set_width((room * 0.36).min(300.0));
                ui.add(egui::Label::new(RichText::new(info.join(" · ")).small().color(dim)).truncate().selectable(false));
            });
            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                if self.libview.picking {
                    // (the whole line can be clicked: the box only shows it)
                    let mut on = picked;
                    ui.add_enabled(true, egui::Checkbox::without_text(&mut on)).clicked().then(|| self.pick_song(&e.txt));
                }
                ui.add(egui::Label::new(RichText::new(format!("{} — {}", e.artist, e.title)).strong()).truncate().selectable(false));
            });
        });
        if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() && !removing {
            if self.libview.picking {
                self.pick_song(&e.txt);
            } else if !busy {
                act = Some(LibAct::Open(e.txt.clone()));
            }
        }
        act
    }

    fn pick_song(&mut self, txt: &Path) {
        if !self.libview.picked.remove(txt) {
            self.libview.picked.insert(txt.to_path_buf());
        }
    }

    /// Ask how to remove songs: only from the list, or their files too (to the trash).
    pub(super) fn remove_window(&mut self, ctx: &egui::Context) {
        let Some(ask) = &self.libview.ask_remove else { return };
        let (txts, from_library) = (ask.txts.clone(), ask.from_library);
        let mut open = true;
        let mut choice = 0; // 1 = only from the list, 2 = files to the trash, 3 = cancel
        let dim = self.th.dim;
        let files: Vec<PathBuf> = txts.iter().flat_map(|p| files_to_delete(p, &self.library)).collect();
        let title = if txts.len() == 1 { t("Quitar canción") } else { t("Quitar canciones") };
        Win::new(title).open(&mut open).collapsible(false).default_width(480.0).show(ctx, |ui| {
            for p in txts.iter().take(8) {
                ui.label(RichText::new(format!("🎵 {}", p.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default())).strong());
            }
            if txts.len() > 8 {
                ui.label(tf("… y {} más", &[(txts.len() - 8).to_string()]));
            }
            ui.add_space(6.0);
            let list_text = if from_library {
                t("Quitar de la lista: la canción deja de verse en la biblioteca, pero sus archivos no se tocan.")
            } else {
                t("Quitar de la lista: deja de salir en «Proyectos recientes», pero sus archivos no se tocan.")
            };
            ui.label(list_text);
            if ui.button(RichText::new(t("Quitar solo de la lista")).strong()).clicked() {
                choice = 1;
            }
            ui.separator();
            ui.label(t("Borrar los archivos: se mandan a la papelera del sistema (puedes recuperarlos desde allí). Se borrará:"));
            egui::ScrollArea::vertical().max_height(120.0).show(ui, |ui| {
                for f in &files {
                    let kind = if f.is_dir() { t("carpeta del proyecto") } else { t("archivo") };
                    ui.label(RichText::new(format!("{kind}: {}", f.display())).small().color(dim));
                }
            });
            if ui.button(RichText::new(t("🗑 Borrar los archivos (a la papelera)")).color(crate::theme::warn())).clicked() {
                choice = 2;
            }
            ui.add_space(4.0);
            if ui.button(t("Cancelar")).clicked() {
                choice = 3;
            }
        });
        match choice {
            1 => {
                if from_library {
                    self.libview.hidden.extend(txts.iter().cloned());
                } else {
                    self.recents.retain(|r| !txts.contains(r));
                }
                for p in &txts {
                    self.libview.picked.remove(p);
                }
                self.status = tf("Quitadas de la lista: {}", &[txts.len().to_string()]);
                self.save_config();
            }
            2 => match trash::delete_all(&files) {
                Ok(()) => {
                    self.recents.retain(|r| !txts.contains(r));
                    for p in &txts {
                        self.libview.picked.remove(p);
                        self.libview.hidden.remove(p);
                    }
                    self.library_list = None;
                    self.status = tf("Enviadas a la papelera: {}", &[txts.len().to_string()]);
                    self.save_config();
                }
                Err(e) => {
                    self.status = tf("No se pudieron mandar a la papelera (no se ha borrado nada): {}", &[e.to_string()]);
                }
            },
            _ => {}
        }
        if choice != 0 || !open {
            self.libview.ask_remove = None;
        }
    }

    pub(super) fn tags_window(&mut self, ctx: &egui::Context) {
        let mut open = true;
        let mut apply = false;
        let n = self.libview.picked.len();
        let dim = self.th.dim;
        Win::new(t("🏷 Cambiar datos de varias canciones")).open(&mut open).default_width(420.0).show(ctx, |ui| {
            ui.label(tf("Se cambiarán {} canciones. Deja en blanco lo que no quieras tocar.", &[n.to_string()]));
            ui.add_space(4.0);
            let lv = &mut self.libview;
            egui::Grid::new("batch_tags").num_columns(2).show(ui, |ui| {
                for (label, v) in [(t("Género"), &mut lv.tag_genre), (t("Idioma"), &mut lv.tag_language), (t("Edición"), &mut lv.tag_edition), (t("Año"), &mut lv.tag_year), (t("Autor del .txt"), &mut lv.tag_creator)] {
                    ui.label(label);
                    ui.add(egui::TextEdit::singleline(v).desired_width(240.0));
                    ui.end_row();
                }
            });
            ui.checkbox(&mut lv.to_utf8, t("Guardar también en UTF-8 las que tengan codificación antigua"));
            ui.label(RichText::new(t("Antes de cambiar un archivo se guarda una copia del original al lado (.txt.bak), y puedes restaurarla.")).small().color(dim));
            ui.separator();
            if ui.button(RichText::new(t("✔ Aplicar")).strong()).clicked() {
                apply = true;
            }
        });
        if apply {
            let lv = &self.libview;
            let vals = [("GENRE", lv.tag_genre.trim().to_string()), ("LANGUAGE", lv.tag_language.trim().to_string()), ("EDITION", lv.tag_edition.trim().to_string()), ("YEAR", lv.tag_year.trim().to_string()), ("CREATOR", lv.tag_creator.trim().to_string())];
            let tags: Vec<(&str, &str)> = vals.iter().filter(|(_, v)| !v.is_empty()).map(|(k, v)| (*k, v.as_str())).collect();
            let list = self.library_list.clone().unwrap_or_default();
            let (mut ok, mut failed) = (0, 0);
            for p in lv.picked.clone() {
                let old_enc = list.iter().find(|e| e.txt == p).map(|e| e.old_encoding).unwrap_or(false);
                if tags.is_empty() && !(lv.to_utf8 && old_enc) {
                    continue;
                }
                match set_tags(&p, &tags) {
                    Ok(()) => ok += 1,
                    Err(_) => failed += 1,
                }
            }
            self.status = if failed == 0 { tf("Datos cambiados en {} canciones", &[ok.to_string()]) } else { tf("Datos cambiados en {} canciones; {} no se pudieron guardar", &[ok.to_string(), failed.to_string()]) };
            self.library_list = None;
            open = false;
        }
        if !open {
            self.libview.show_tags = false;
        }
    }

    pub(super) fn export_songbook(&mut self) {
        let list = self.library_list.clone().unwrap_or_default();
        let shown: Vec<SongEntry> = self.library_shown(&list).into_iter().cloned().collect();
        let shown = &shown;
        let Some(path) = rfd::FileDialog::new().set_title(t("Guardar cancionero")).set_file_name(format!("{}.pdf", t("Cancionero"))).add_filter("PDF", &["pdf"]).save_file() else { return };
        let mut rows: Vec<crate::pdf::Row> = shown
            .iter()
            .map(|e| {
                let extra: Vec<&str> = [e.year.as_str(), e.language.as_str()].into_iter().filter(|s| !s.trim().is_empty()).collect();
                crate::pdf::Row { artist: if e.artist.trim().is_empty() { t("Sin artista").to_string() } else { e.artist.clone() }, title: e.title.clone(), extra: extra.join(" · ") }
            })
            .collect();
        rows.sort_by(|a, b| a.artist.to_lowercase().cmp(&b.artist.to_lowercase()).then(a.title.to_lowercase().cmp(&b.title.to_lowercase())));
        let artists: BTreeSet<String> = rows.iter().map(|r| r.artist.to_lowercase()).collect();
        let sub = tf("{} canciones · {} artistas", &[rows.len().to_string(), artists.len().to_string()]);
        let bytes = crate::pdf::songbook(t("Cancionero"), &sub, &rows, "UltraStarT");
        match std::fs::write(&path, bytes) {
            Ok(()) => {
                self.status = tf("Cancionero guardado: {}", &[path.display().to_string()]);
                crate::net::open_url(&path.display().to_string());
            }
            Err(e) => self.status = tf("Error: {}", &[e.to_string()]),
        }
    }
}

#[cfg(test)]
mod remove_tests {
    use super::*;

    #[test]
    fn deletes_the_folder_only_when_it_holds_just_this_song() {
        let lib = std::env::temp_dir().join(format!("ust-del-{}", std::process::id()));
        let one = lib.join("Ana - Una");
        let shared = lib.join("Varias");
        std::fs::create_dir_all(&one).unwrap();
        std::fs::create_dir_all(&shared).unwrap();
        for p in [one.join("a.txt"), shared.join("b.txt"), shared.join("c.txt"), lib.join("suelta.txt")] {
            std::fs::write(&p, "#TITLE:x\n").unwrap();
        }
        assert_eq!(files_to_delete(&one.join("a.txt"), &lib), vec![one.clone()]);
        assert_eq!(files_to_delete(&shared.join("b.txt"), &lib), vec![shared.join("b.txt")]);
        // a song lying directly in the library folder never takes the library with it
        assert_eq!(files_to_delete(&lib.join("suelta.txt"), &lib), vec![lib.join("suelta.txt")]);
        let _ = std::fs::remove_dir_all(&lib);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn batch_tags_keep_the_song_and_fix_the_encoding() {
        let dir = std::env::temp_dir().join(format!("ust-tags-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("a.txt");
        // Windows-1252 «canción»
        let mut bytes = b"#TITLE:Canci".to_vec();
        bytes.push(0xF3);
        bytes.extend_from_slice(b"n\r\n#ARTIST:Ana\r\n#GENRE:Pop\r\n#BPM:300\r\n: 0 2 0 Ho\r\nE\r\n");
        std::fs::write(&p, &bytes).unwrap();
        set_tags(&p, &[("GENRE", "Rock"), ("YEAR", "1999")]).unwrap();
        let out = std::fs::read_to_string(&p).unwrap();
        assert!(out.contains("#TITLE:Canción\n") && out.contains("#GENRE:Rock\n") && !out.contains("Pop"));
        let year = out.find("#YEAR:1999").unwrap();
        assert!(year < out.find(": 0 2 0 Ho").unwrap(), "new tags go in the header");
        assert_eq!(std::fs::read(p.with_extension("txt.bak")).unwrap(), bytes);
        let e = crate::project::read_entry(&p).unwrap();
        assert_eq!((e.genre.as_str(), e.year.as_str(), e.old_encoding), ("Rock", "1999", false));
        assert!(e.missing.contains(&"#MP3".to_string()));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
