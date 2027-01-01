//! Song manager ▸ its window: the sections in a column on the left, like in the other windows,
//! and on the right the table of songs with what each section does with them beside it.

use super::manager::*;
use super::*;
use crate::project::SongEntry;
use crate::theme::{good, warn};
use egui::{Align2, FontId, Rect, RichText, Sense, Stroke};
use std::collections::{BTreeSet, HashMap};
use std::path::PathBuf;

const RED: Color32 = Color32::from_rgb(230, 75, 75);

/// The sections of the manager. The table is always there; what changes is what goes beside it.
#[derive(Clone, Copy, PartialEq, Default)]
pub(crate) enum ManagerTab {
    #[default]
    Songs,
    Tasks,
    Lists,
    Figures,
}

impl ManagerTab {
    const ALL: [ManagerTab; 4] = [ManagerTab::Songs, ManagerTab::Tasks, ManagerTab::Lists, ManagerTab::Figures];

    fn title(self) -> &'static str {
        match self {
            ManagerTab::Songs => t("🎵 Canciones"),
            ManagerTab::Tasks => t("🔧 Tareas"),
            ManagerTab::Lists => t("📃 Listas de canciones"),
            ManagerTab::Figures => t("📊 Cifras"),
        }
    }

    fn hint(self) -> &'static str {
        match self {
            ManagerTab::Songs => t("Qué le falta a cada canción. Marca una para ver a la derecha sus datos y sus archivos."),
            ManagerTab::Tasks => t("Marca canciones en la tabla, elige tareas y pulsa «Ejecutar»: antes de cambiar nada verás la lista de cambios. Cada .txt cambiado guarda una copia (.txt.bak) la primera vez."),
            ManagerTab::Lists => t("Las listas de UltraStar (.upl): se eligen en el juego al buscar canciones. Aquí también se pueden cantar."),
            ManagerTab::Figures => t("Pulsa en uno para verlas en la tabla."),
        }
    }
}

impl App {
    /// What the reading of the folder and the look at each song have found since the last frame.
    fn manager_poll(&mut self, ctx: &egui::Context) {
        if let Some(slot) = &self.manager.loading {
            let got = crate::files::lock(slot).take();
            match got {
                Some(rows) => {
                    let paths: BTreeSet<PathBuf> = rows.iter().map(|r| r.e.txt.clone()).collect();
                    self.manager.picked.retain(|p| paths.contains(p));
                    self.manager.rows = rows;
                    self.manager.loading = None;
                    if let Some(s) = self.manager.analysis_stop.take() {
                        s.store(true, std::sync::atomic::Ordering::Relaxed);
                    }
                    let (rx, stop) = super::collection::start_analysis(&self.manager.rows);
                    self.manager.analysis = Some(rx);
                    self.manager.analysis_stop = Some(stop);
                }
                None => ctx.request_repaint_after(std::time::Duration::from_millis(150)),
            }
        }
        if let Some(rx) = &self.manager.analysis {
            let mut got: Vec<(PathBuf, super::collection::Analysis)> = vec![];
            let mut done = false;
            loop {
                match rx.try_recv() {
                    Ok(x) => got.push(x),
                    Err(std::sync::mpsc::TryRecvError::Empty) => break,
                    Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                        done = true;
                        break;
                    }
                }
            }
            if !got.is_empty() {
                let at: HashMap<PathBuf, usize> = self.manager.rows.iter().enumerate().map(|(i, r)| (r.e.txt.clone(), i)).collect();
                for (p, a) in got {
                    if let Some(&i) = at.get(&p) {
                        let r = &mut self.manager.rows[i];
                        r.quality = Some(a.quality);
                        r.quality_tip = a.tip;
                        r.secs = a.secs;
                        r.kbps = a.kbps;
                        r.afmt = a.afmt;
                        r.vfmt = a.vfmt;
                        r.vshort = a.vshort;
                        r.vkbps = a.vkbps;
                        r.probs.extend(a.probs);
                    }
                }
            }
            if done {
                self.manager.analysis = None;
                self.manager.analysis_stop = None;
            } else {
                ctx.request_repaint_after(std::time::Duration::from_millis(200));
            }
        }
    }

    pub(super) fn manager_window(&mut self, ctx: &egui::Context) {
        self.manager_poll(ctx);
        let mut open = self.manager.show;
        let screen = ctx.screen_rect();
        Win::new(t("📚 Gestor de canciones"))
            .id(egui::Id::new("manager_window"))
            .open(&mut open)
            .default_size([(screen.width() - 40.0).clamp(900.0, 1560.0), (screen.height() - 90.0).clamp(500.0, 860.0)])
            .max_width(screen.width() - 20.0)
            .resizable(true)
            .collapsible(false)
            .show(ctx, |ui| {
                win::roomy_ui(ui);
                let none = egui::Frame::default();
                egui::SidePanel::left("manager_sections").frame(none.inner_margin(egui::Margin { right: 8, ..Default::default() })).resizable(false).exact_width(kit::SECTIONS_W + 8.0).show_inside(ui, |ui| {
                    self.sections_column(ui, "manager_page", Self::manager_sections);
                });
                egui::CentralPanel::default().frame(none.inner_margin(egui::Margin { left: 10, ..Default::default() })).show_inside(ui, |ui| self.manager_page(ui));
                // its questions open over the manager, not over the main window: when the manager
                // is a window of its own, this is its context
                let here = ui.ctx().clone();
                self.manager_pending_window(&here);
                self.manager_undo_window(&here);
                self.manager_quick_window(&here);
            });
        // (it may have been closed from inside, to open a song)
        self.manager.show &= open;
    }

    /// The column on the left: the sections, the main button of the chosen one and what can be
    /// done from any of them.
    fn manager_sections(&mut self, ui: &mut egui::Ui) {
        let th = self.th;
        for tab in ManagerTab::ALL {
            kit::tab(ui, &mut self.manager.tab, tab, tab.title());
        }
        kit::tabs_end(ui);
        let n = self.manager.picked.len();
        let marked = match n {
            0 => t("Primero marca canciones en la tabla.").to_string(),
            1 => t("1 canción marcada").to_string(),
            _ => tf("{} canciones marcadas", &[n.to_string()]),
        };
        match self.manager.tab {
            ManagerTab::Songs => {
                if kit::go(ui, &th, n == 1, t("📝 Abrir en el editor")) {
                    if let Some(p) = self.manager.picked.iter().next().cloned() {
                        self.manager.show = false;
                        self.leave_song(safety::Leave::Open(p));
                    }
                }
                kit::note(ui, if n == 1 { &marked } else { t("Marca una sola canción") }, th.dim);
            }
            ManagerTab::Tasks => {
                if kit::go(ui, &th, n > 0 && self.manager_has_tasks(), t("▶ Ejecutar tareas")) {
                    self.manager_run_tasks();
                }
                kit::note(ui, &marked, th.dim);
            }
            ManagerTab::Lists => {
                let ready = if self.manager.pl_path.is_some() { self.manager.pl_ready } else { 0 };
                if kit::go(ui, &th, ready > 0, t("🎤 Cantar esta lista")) {
                    self.manager_sing_list();
                }
                kit::note(ui, &if self.manager.pl_path.is_some() { tf("{} canciones", &[ready.to_string()]) } else { t("Elige una lista").to_string() }, th.dim);
            }
            ManagerTab::Figures => {
                if kit::go(ui, &th, !self.manager.rows.is_empty(), t("📤 Exportar a Excel (CSV)…")) {
                    self.export_csv();
                }
                kit::note(ui, t("Guarda las canciones que se ven ahora, en su orden, para abrirlas con Excel, LibreOffice o Google Sheets"), th.dim);
            }
        }
        kit::tabs_end(ui);
        let undo = self.manager.undo_info.clone();
        let tip = undo.as_ref().map(|u| tf("«{}» ({}, {} canciones)", &[u.1.clone(), u.2.clone(), u.3.to_string()])).unwrap_or_else(|| t("Todavía no hay cambios en lote que deshacer").to_string());
        if ui.add_enabled(undo.is_some(), egui::Button::new(t("↩ Deshacer el último lote"))).on_hover_text(&tip).on_disabled_hover_text(&tip).clicked() {
            self.manager.undo_ask = undo;
        }
        if self.manager.tab != ManagerTab::Figures && ui.button(t("📤 Exportar a Excel (CSV)…")).on_hover_text(t("Guarda las canciones que se ven ahora, en su orden, para abrirlas con Excel, LibreOffice o Google Sheets")).clicked() {
            self.export_csv();
        }
        if ui.button(t("📥 Importar datos desde un CSV…")).on_hover_text(t("Lee una lista exportada (y corregida en Excel, LibreOffice…) y pone en cada canción el idioma, edición, género, año, autor, artista y título de su fila. Antes verás la lista de cambios")).clicked() {
            self.import_csv();
        }
        if ui.button(t("📄 Registro de cambios")).on_hover_text(t("Abre en tu editor de texto la lista de todo lo que ha cambiado el gestor")).clicked() {
            let log = super::undo::log_path();
            if !log.exists() {
                super::undo::log(&[t("Registro del gestor de canciones de UltraStarT").to_string()]);
            }
            tools::open_folder(&log);
        }
        kit::tabs_end(ui);
        let all = self.manager.rows.len();
        let with = self.manager.rows.iter().filter(|r| !r.probs.is_empty()).count();
        kit::note(ui, &tf("{} canciones · {} con problemas · {} marcadas", &[all.to_string(), with.to_string(), n.to_string()]), th.dim);
        if self.manager.analysis.is_some() {
            let done = self.manager.rows.iter().filter(|r| r.quality.is_some()).count();
            kit::note(ui, &tf("Revisando la calidad: {} de {}", &[done.to_string(), all.to_string()]), th.dim);
            ui.add(egui::ProgressBar::new(done as f32 / all.max(1) as f32).desired_height(6.0));
        }
    }

    /// On the right: what the section is for, which songs are seen, the table and, beside it,
    /// what the section does.
    fn manager_page(&mut self, ui: &mut egui::Ui) {
        let th = self.th;
        let none = egui::Frame::default();
        let tab = self.manager.tab;
        egui::TopBottomPanel::top("manager_top").frame(none.inner_margin(egui::Margin { bottom: 8, ..Default::default() })).show_separator_line(false).show_inside(ui, |ui| {
            kit::head(ui, &th, tab.title(), tab.hint());
            kit::frame(&th).show(ui, |ui| {
                ui.set_width(ui.available_width());
                self.manager_filters(ui);
            });
        });
        let side_w = ui.available_width() * 0.5;
        egui::SidePanel::right("manager_side")
            .frame(none.inner_margin(egui::Margin { left: 10, ..Default::default() }))
            .show_separator_line(false)
            .resizable(true)
            .default_width(340.0)
            .width_range(240.0..=side_w.max(260.0))
            .show_inside(ui, |ui| {
                // each section remembers how far down it was
                egui::ScrollArea::vertical().id_salt(("manager_side", tab as u8)).auto_shrink([false, false]).show(ui, |ui| {
                    ui.set_max_width(ui.available_width() - 12.0);
                    ui.vertical(|ui| match tab {
                        ManagerTab::Songs => self.manager_detail(ui),
                        ManagerTab::Tasks => self.manager_tasks_ui(ui),
                        ManagerTab::Lists => self.manager_lists(ui),
                        ManagerTab::Figures => self.stats_ui(ui),
                    });
                });
            });
        egui::CentralPanel::default().frame(kit::frame(&th).inner_margin(egui::Margin::symmetric(10, 10))).show_inside(ui, |ui| {
            egui::TopBottomPanel::bottom("manager_marks").frame(none.inner_margin(egui::Margin { top: 8, ..Default::default() })).show_inside(ui, |ui| self.manager_marks(ui));
            egui::CentralPanel::default().frame(none).show_inside(ui, |ui| self.manager_table(ui));
        });
    }

    /// Which folder, and which of its songs are seen in the table.
    fn manager_filters(&mut self, ui: &mut egui::Ui) {
        let mut chosen = None;
        kit::row(ui, |ui| {
            let cur = self.manager.root.clone();
            let shown = cur.as_ref().map(|p| p.display().to_string()).unwrap_or_default();
            ui.label(t("Canciones de:"));
            let w = (ui.max_rect().width() * 0.3).clamp(200.0, 380.0);
            kit::combo(ui, "manager_root", w, shown.as_str(), |ui| {
                for d in self.game_sources() {
                    if ui.selectable_label(cur.as_ref() == Some(&d), d.display().to_string()).clicked() {
                        chosen = Some(d);
                    }
                }
            })
            .on_hover_text(&shown);
            if ui.button(t("📁 Otra carpeta…")).clicked() {
                chosen = rfd::FileDialog::new().set_title(t("Carpeta de canciones")).pick_folder();
            }
            if ui.add_enabled(self.manager.loading.is_none(), egui::Button::new(t("🔄 Volver a leer"))).clicked() {
                self.manager_reload();
            }
        });
        if let Some(d) = chosen {
            self.manager_load(d);
        }
        kit::row(ui, |ui| {
            let h = ui.spacing().interact_size.y;
            ui.add_sized([260.0, h], egui::TextEdit::singleline(&mut self.manager.filter).vertical_align(egui::Align::Center).hint_text(format!("🔍 {}", t("Buscar artista, título, género…"))));
            self.manager_problem_filter(ui);
            if ui.checkbox(&mut self.manager.only_copies, t("Solo las repetidas")).on_hover_text(t("Canciones que están más de una vez (el mismo artista y título, aunque cambien mayúsculas, tildes o lo que va entre paréntesis)")).changed() && self.manager.only_copies {
                self.manager.sort = Col::Artist;
                self.manager.desc = false;
            }
        });
    }

    /// Which songs to show by their problems: all, those with any, or those with one kind
    /// (also when they have others).
    fn manager_problem_filter(&mut self, ui: &mut egui::Ui) {
        let m = &mut self.manager;
        let shown = match (&m.prob_kind, m.only_problems) {
            (Some(k), _) => k.clone(),
            (None, true) => t("Con algún problema").to_string(),
            (None, false) => t("Todas").to_string(),
        };
        ui.label(t("Problemas:"));
        kit::combo(ui, "manager_prob_kind", 230.0, shown, |ui| {
                if ui.selectable_label(!m.only_problems && m.prob_kind.is_none(), t("Todas")).clicked() {
                    m.only_problems = false;
                    m.prob_kind = None;
                }
                let any = m.rows.iter().filter(|r| !r.probs.is_empty()).count();
                if ui.selectable_label(m.only_problems && m.prob_kind.is_none(), format!("{} ({any})", t("Con algún problema"))).clicked() {
                    m.only_problems = true;
                    m.prob_kind = None;
                }
                let mut kinds: HashMap<String, usize> = HashMap::new();
                for r in &m.rows {
                    let mut seen: Vec<String> = r.probs.iter().map(|p| problem_kind(p)).collect();
                    seen.sort();
                    seen.dedup();
                    for k in seen {
                        *kinds.entry(k).or_default() += 1;
                    }
                }
                let mut kinds: Vec<(String, usize)> = kinds.into_iter().collect();
                kinds.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
                if !kinds.is_empty() {
                    ui.separator();
                }
                for (k, n) in kinds {
                    if ui.selectable_label(m.prob_kind.as_deref() == Some(k.as_str()), format!("{k} ({n})")).clicked() {
                        m.only_problems = false;
                        m.prob_kind = Some(k);
                    }
                }
            })
            .on_hover_text(t("Elige un problema para ver solo las canciones que lo tienen (aunque tengan otros)"));
    }

    /// Under the table: marking all the songs seen or none, and how they are marked.
    fn manager_marks(&mut self, ui: &mut egui::Ui) {
        let view = self.manager_view();
        let size = kit::fit(ui, [tf("Marcar las {} que se ven", &[self.manager.rows.len().to_string()])]);
        kit::row(ui, |ui| {
            if ui.add_enabled(!view.is_empty(), egui::Button::new(tf("Marcar las {} que se ven", &[view.len().to_string()])).min_size(size)).clicked() {
                for i in view {
                    let p = self.manager.rows[i].e.txt.clone();
                    self.manager.picked.insert(p);
                }
            }
            if ui.add_enabled(!self.manager.picked.is_empty(), egui::Button::new(t("Quitar las marcas"))).clicked() {
                self.manager.picked.clear();
            }
            ui.label(RichText::new(t("Clic: marcar · Ctrl+clic: añadir · Mayús+clic: un tramo · doble clic: abrir en el editor · clic derecho: más opciones")).small().color(self.th.dim));
        });
    }

    fn manager_table(&mut self, ui: &mut egui::Ui) {
        let dim = self.th.dim;
        if self.manager.loading.is_some() {
            ui.horizontal(|ui| {
                ui.add(egui::Spinner::new());
                ui.label(t("Leyendo las canciones…"));
            });
            return;
        }
        if self.manager.rows.is_empty() {
            ui.label(RichText::new(t("No hay canciones de UltraStar en esta carpeta.")).color(dim));
            return;
        }
        ui.spacing_mut().item_spacing = Vec2::new(8.0, 3.0);
        let view = self.manager_view();
        let font = FontId::proportional(13.5);
        let row_h = 22.0;
        let total = ui.available_width() - 14.0;
        let cols = columns();
        // widths: the ones set by hand (dragging the edge of a title), else the fixed ones, and
        // the flexible ones share what is left
        let set = self.manager.col_w.clone();
        let fixed_w = |c: &ColSpec| set.get(&(c.c as u8)).copied().or((c.w > 0.0).then_some(c.w));
        let fixed: f32 = cols.iter().filter_map(fixed_w).sum();
        let shares: f32 = cols.iter().filter(|c| fixed_w(c).is_none()).map(|c| -c.w).sum::<f32>().max(0.01);
        let rest = (total - fixed).max(620.0);
        let width = |c: &ColSpec| fixed_w(c).unwrap_or(-c.w / shares * rest);
        let total = cols.iter().map(width).sum::<f32>().max(total);
        let (cmd, shift) = ui.input(|i| (i.modifiers.command, i.modifiers.shift));
        let mut clicked: Option<(usize, bool)> = None;
        let mut menu: Option<(SongEntry, u8)> = None;
        let mut edit: Option<(PathBuf, usize)> = None;
        let mut resized: Option<(u8, Option<f32>)> = None;
        let mut resize_done = false;
        // wider than the window: it scrolls sideways
        egui::ScrollArea::horizontal().id_salt("manager_h").auto_shrink([false, false]).show(ui, |ui| {
        // the header: a click sorts by that column (again: the other way round)
        let (hr, _) = ui.allocate_exact_size(Vec2::new(total, row_h + 2.0), Sense::hover());
        ui.painter().rect_filled(hr, 2.0, ui.visuals().faint_bg_color);
        let mut x = hr.left();
        for c in &cols {
            let w = width(c);
            let cell = Rect::from_min_size(Pos2::new(x, hr.top()), Vec2::new(w, hr.height()));
            let mut r = ui.interact(cell, ui.id().with(("mh", c.c as u8)), Sense::click());
            if !c.tip.is_empty() {
                r = r.on_hover_text(c.tip);
            }
            let arrow = if self.manager.sort == c.c { if self.manager.desc { "▼" } else { "▲" } } else { "" };
            let col = if r.hovered() { self.th.accent } else { ui.visuals().strong_text_color() };
            let p = ui.painter().with_clip_rect(cell);
            if c.w > 0.0 && c.w < 30.0 {
                p.text(cell.center(), Align2::CENTER_CENTER, if arrow.is_empty() { c.head.to_string() } else { arrow.to_string() }, font.clone(), col);
            } else {
                let sep = if arrow.is_empty() { "" } else { " " };
                p.text(Pos2::new(x + 4.0, cell.center().y), Align2::LEFT_CENTER, format!("{}{sep}{arrow}", c.head), font.clone(), col);
            }
            ui.painter().vline(cell.right() - 1.0, cell.y_range(), Stroke::new(1.0_f32, ui.visuals().widgets.noninteractive.bg_stroke.color));
            if r.clicked() {
                if self.manager.sort == c.c {
                    self.manager.desc = !self.manager.desc;
                } else {
                    self.manager.sort = c.c;
                    self.manager.desc = false;
                }
            }
            // the right edge of the title: drag it to make the column wider or narrower
            let handle = Rect::from_min_max(Pos2::new(cell.right() - 4.0, cell.top()), Pos2::new(cell.right() + 3.0, cell.bottom()));
            let h = ui.interact(handle, ui.id().with(("mhw", c.c as u8)), Sense::click_and_drag()).on_hover_text(t("Arrastra para cambiar el ancho de la columna; doble clic: su ancho de siempre"));
            if h.hovered() || h.dragged() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeColumn);
                ui.painter().vline(cell.right() - 1.0, cell.y_range(), Stroke::new(2.0_f32, self.th.accent));
            }
            if h.dragged() {
                resized = Some((c.c as u8, Some((w + h.drag_delta().x).clamp(22.0, 900.0))));
            }
            if h.double_clicked() {
                resized = Some((c.c as u8, None));
                resize_done = true;
            }
            if h.drag_stopped() {
                resize_done = true;
            }
            x += w;
        }
        let green = good();
        let red = Color32::from_rgb(230, 75, 75);
        egui::ScrollArea::vertical().auto_shrink([false, false]).show_rows(ui, row_h, view.len(), |ui, range| {
            for vi in range {
                let row = &self.manager.rows[view[vi]];
                let (rect, resp) = ui.allocate_exact_size(Vec2::new(total, row_h), Sense::click());
                let picked = self.manager.picked.contains(&row.e.txt);
                let p = ui.painter();
                if picked {
                    p.rect_filled(rect, 3.0, self.th.accent.gamma_multiply(0.45));
                } else if resp.hovered() {
                    p.rect_filled(rect, 3.0, ui.visuals().widgets.hovered.weak_bg_fill);
                } else if vi % 2 == 1 {
                    p.rect_filled(rect, 0.0, ui.visuals().faint_bg_color);
                }
                let text_col = ui.visuals().text_color();
                let mut x = rect.left();
                for c in &cols {
                    let w = width(c);
                    let cell = Rect::from_min_size(Pos2::new(x, rect.top()), Vec2::new(w - 4.0, row_h));
                    let pc = p.with_clip_rect(cell);
                    let y = cell.center().y;
                    if let Some(m) = mark(row, c.c) {
                        let (s, col) = match m {
                            Mark::Yes => ("✔", green),
                            Mark::No => ("✖", dim.gamma_multiply(0.5)),
                            Mark::Bad => ("✖", red),
                            Mark::Warn => ("⚠", crate::theme::warn()),
                            Mark::Duet => ("👥", text_col),
                            Mark::Blank => ("", text_col),
                        };
                        pc.text(Pos2::new(x + w / 2.0 - 2.0, y), Align2::CENTER_CENTER, s, font.clone(), col);
                    } else if c.c == Col::Quality {
                        if let Some(q) = row.quality {
                            pc.text(Pos2::new(x + w / 2.0 - 2.0, y), Align2::CENTER_CENTER, q.to_string(), font.clone(), super::collection::quality_color(q));
                        } else {
                            pc.text(Pos2::new(x + w / 2.0 - 2.0, y), Align2::CENTER_CENTER, "…", font.clone(), dim);
                        }
                    } else if matches!(c.c, Col::AFmt | Col::VFmt) {
                        let k = |k: Option<u32>| k.map(|k| format!(" · {k}")).unwrap_or_default();
                        let s = match c.c {
                            // the codec is enough here: «Vorbis», not «Vorbis (OGG)»
                            Col::AFmt if !row.afmt.is_empty() => row.afmt.split(" (").next().unwrap_or("").to_string() + &k(row.kbps),
                            Col::VFmt if !row.vshort.is_empty() => row.vshort.clone() + &k(row.vkbps),
                            _ => String::new(),
                        };
                        let (s, col) = if s.is_empty() { ((if row.quality.is_some() { "-" } else { "…" }).to_string(), dim) } else { (s, text_col) };
                        pc.text(Pos2::new(x + 4.0, y), Align2::LEFT_CENTER, s, font.clone(), col);
                    } else if c.c == Col::Problems {
                        let (s, col) = if row.probs.is_empty() { ("✔".to_string(), green) } else { (row.probs.join(", "), crate::theme::warn()) };
                        pc.text(Pos2::new(x + 4.0, y), Align2::LEFT_CENTER, s, font.clone(), col);
                    } else {
                        let e = &row.e;
                        let s = match c.c {
                            Col::Artist => &e.artist,
                            Col::Title => &e.title,
                            Col::Language => &e.language,
                            Col::Genre => &e.genre,
                            Col::Edition => &e.edition,
                            Col::Year => &e.year,
                            _ => &e.creator,
                        };
                        let s = if s.trim().is_empty() && !matches!(c.c, Col::Artist | Col::Title) { "-" } else { s.as_str() };
                        pc.text(Pos2::new(x + 4.0, y), Align2::LEFT_CENTER, s, font.clone(), if s == "-" { dim } else { text_col });
                    }
                    x += w;
                }
                let mut tip = row.probs.join("\n");
                if let Some(q) = row.quality.filter(|q| *q < 100) {
                    if !tip.is_empty() {
                        tip.push_str("\n\n");
                    }
                    tip.push_str(&tf("Calidad {}: {}", &[q.to_string(), row.quality_tip.clone()]));
                }
                let resp = if tip.is_empty() { resp } else { resp.on_hover_text(tip) };
                resp.context_menu(|ui| {
                    ui.label(RichText::new(format!("{} — {}", row.e.artist, row.e.title)).strong());
                    ui.separator();
                    if ui.button(t("📝 Abrir en el editor")).clicked() {
                        menu = Some((row.e.clone(), 0));
                        ui.close_menu();
                    }
                    if ui.add_enabled(row.e.has_audio && row.e.notes > 0, egui::Button::new(t("🎤 Cantarla"))).clicked() {
                        menu = Some((row.e.clone(), 1));
                        ui.close_menu();
                    }
                    if ui.button(t("📂 Abrir la carpeta")).clicked() {
                        menu = Some((row.e.clone(), 2));
                        ui.close_menu();
                    }
                    ui.separator();
                    let picked = self.manager.picked.contains(&row.e.txt);
                    let n = if picked { self.manager.picked.len() } else { 1 };
                    let head = if n > 1 { tf("✏ Cambiar en las {} marcadas", &[n.to_string()]) } else { t("✏ Cambiar").to_string() };
                    ui.menu_button(head, |ui| {
                        for i in 0..FIELDS.len() {
                            if ui.button(format!("{}…", field_label(i))).clicked() {
                                edit = Some((row.e.txt.clone(), i));
                                ui.close_menu();
                            }
                        }
                    });
                });
                if resp.double_clicked() {
                    clicked = Some((vi, true));
                } else if resp.clicked() {
                    clicked = Some((vi, false));
                }
            }
        });
        });
        if let Some((id, w)) = resized {
            match w {
                Some(w) => self.manager.col_w.insert(id, w),
                None => self.manager.col_w.remove(&id),
            };
        }
        if resize_done {
            self.save_config();
        }
        if let Some((path, i)) = edit {
            let targets: Vec<PathBuf> = if self.manager.picked.contains(&path) { self.manager.picked.iter().cloned().collect() } else { vec![path] };
            let vals: Vec<String> = values_of(self.manager.rows.iter().filter(|r| targets.contains(&r.e.txt)).map(|r| &r.e), i);
            let value = if vals.len() == 1 { vals[0].clone() } else { String::new() };
            self.manager.quick = Some(QuickEdit { targets, field: i, value });
        }
        match menu {
            Some((e, 0)) => {
                self.manager.show = false;
                self.leave_song(safety::Leave::Open(e.txt));
                return;
            }
            Some((e, 1)) => {
                self.game.playlist = vec![e];
                self.manager.show = false;
                self.open_game();
                return;
            }
            Some((e, _)) => {
                if let Some(d) = e.txt.parent() {
                    tools::open_folder(d);
                }
            }
            None => {}
        }
        if let Some((vi, double)) = clicked {
            let path = self.manager.rows[view[vi]].e.txt.clone();
            if double {
                self.manager.show = false;
                self.leave_song(safety::Leave::Open(path));
                return;
            }
            let m = &mut self.manager;
            if shift {
                let a = m.anchor.unwrap_or(vi).min(view.len().saturating_sub(1));
                let (lo, hi) = (a.min(vi), a.max(vi));
                for &i in &view[lo..=hi] {
                    m.picked.insert(m.rows[i].e.txt.clone());
                }
            } else if cmd {
                if !m.picked.remove(&path) {
                    m.picked.insert(path);
                }
                m.anchor = Some(vi);
            } else {
                let only = m.picked.len() == 1 && m.picked.contains(&path);
                m.picked.clear();
                if !only {
                    m.picked.insert(path);
                }
                m.anchor = Some(vi);
            }
        }
    }

    /// «Canciones»: the marked song, with its cover, its data and its files.
    fn manager_detail(&mut self, ui: &mut egui::Ui) {
        let th = self.th;
        let dim = th.dim;
        let n = self.manager.picked.len();
        if n != 1 {
            let msg = if n == 0 { t("Marca una canción en la tabla para ver aquí sus datos y sus archivos.").to_string() } else { tf("{} canciones marcadas", &[n.to_string()]) };
            kit::block(ui, &th, t("Canción"), &msg, |_| {});
            return;
        }
        let path = self.manager.picked.iter().next().cloned().unwrap_or_default();
        let Some(row) = self.manager.rows.iter().find(|r| r.e.txt == path).cloned() else { return };
        // the cover, loaded when the song changes
        if self.manager.detail.as_ref().map(|d| d.0 != path).unwrap_or(true) {
            let tex = super::kiosk::cover_image(&path).map(|img| ui.ctx().load_texture("manager_cover", img, egui::TextureOptions::LINEAR));
            self.manager.detail = Some((path.clone(), tex));
        }
        let e = &row.e;
        let mut use_cover = None;
        kit::block(ui, &th, "", "", |ui| {
            let room = Vec2::new(ui.available_width(), 220.0);
            if let Some((_, Some(tex))) = &self.manager.detail {
                ui.vertical_centered(|ui| ui.add(egui::Image::new(tex).max_size(room).fit_to_exact_size(room).corner_radius(6.0)));
            } else {
                let (r, _) = ui.allocate_exact_size(Vec2::new(room.x, 90.0), Sense::hover());
                ui.painter().rect_filled(r, 6.0, ui.visuals().faint_bg_color);
                ui.painter().text(r.center(), Align2::CENTER_CENTER, t("sin portada"), FontId::proportional(13.0), dim);
            }
            ui.add(egui::Label::new(RichText::new(&e.title).strong().size(17.0)).wrap());
            ui.add(egui::Label::new(RichText::new(&e.artist).color(dim)).wrap());
            if let Some(h) = &row.cover_hint {
                ui.label(RichText::new(tf("💡 Portada sugerida: «{}» (es la imagen de arriba)", std::slice::from_ref(h))).color(warn()));
                if ui.button(t("🖼 Usar como portada")).on_hover_text(t("La pone como #COVER en el .txt (se puede deshacer)")).clicked() {
                    use_cover = Some(h.clone());
                }
            }
        });
        if !row.probs.is_empty() {
            kit::block(ui, &th, t("Problemas"), "", |ui| {
                for p in &row.probs {
                    ui.add(egui::Label::new(RichText::new(format!("• {p}")).color(warn())).wrap());
                }
            });
        }
        kit::block(ui, &th, t("Datos de la canción"), "", |ui| {
            egui::Grid::new("manager_detail_grid").num_columns(2).spacing([14.0, 6.0]).show(ui, |ui| {
                let mut line = |k: &str, v: String| {
                    ui.label(RichText::new(k).color(dim));
                    ui.add(egui::Label::new(if v.trim().is_empty() { "-".to_string() } else { v }).truncate());
                    ui.end_row();
                };
                for (k, v) in [(t("Idioma"), &e.language), (t("Edición"), &e.edition), (t("Género"), &e.genre), (t("Año"), &e.year), (t("Autor"), &e.creator)] {
                    line(k, v.clone());
                }
                line(t("Notas"), e.notes.to_string());
                if let Some(s) = row.secs {
                    let k = row.kbps.map(|k| format!(" · {k} kbps")).unwrap_or_default();
                    let f = if row.afmt.is_empty() { String::new() } else { format!("{} · ", row.afmt) };
                    line(t("Audio"), format!("{f}{}:{:02}{k}", s as u64 / 60, s as u64 % 60));
                }
                if !row.vfmt.is_empty() {
                    line(t("Vídeo"), row.vfmt.clone());
                    if let Some(k) = row.vkbps {
                        line(t("kbps del vídeo"), k.to_string());
                    }
                }
                if let Some(q) = row.quality {
                    ui.label(RichText::new(t("Calidad")).color(dim));
                    ui.label(RichText::new(q.to_string()).strong().color(super::collection::quality_color(q))).on_hover_text(&row.quality_tip);
                    ui.end_row();
                }
                if row.copies > 1 {
                    ui.label(RichText::new(t("Repetida")).color(dim));
                    ui.label(RichText::new(tf("{} veces", &[row.copies.to_string()])).color(warn()));
                    ui.end_row();
                }
            });
        });
        kit::block(ui, &th, t("Archivos"), "", |ui| {
            for (icon, name) in [("🎵", &e.audio), ("🖼", &e.cover), ("🌄", &e.background), ("🎬", &e.video)] {
                ui.horizontal(|ui| {
                    ui.label(icon);
                    if name.is_empty() {
                        ui.label(RichText::new(t("(ninguno)")).color(dim));
                    } else if e.missing.iter().any(|m| m == name) {
                        ui.add(egui::Label::new(RichText::new(format!("✖ {name}")).color(RED)).truncate()).on_hover_text(t("No está en la carpeta"));
                    } else {
                        ui.add(egui::Label::new(RichText::new(name).color(good())).truncate());
                    }
                });
            }
            if let Some(d) = path.parent() {
                ui.add(egui::Label::new(RichText::new(d.display().to_string()).small().color(dim)).wrap());
                if ui.button(t("📂 Abrir la carpeta")).clicked() {
                    tools::open_folder(d);
                }
            }
        });
        if let Some(h) = use_cover {
            let ch = Change { txt: path.clone(), what: format!("{} — {}: #COVER → {h}", e.artist, e.title), tags: vec![("COVER".into(), h)], ..Default::default() };
            let (ok, errors) = self.manager_run(t("Usar la portada sugerida"), &[ch]);
            self.status = if errors.is_empty() { tf("{} canciones cambiadas", &[ok.to_string()]) } else { tf("{} canciones cambiadas; error: {}", &[ok.to_string(), errors[0].clone()]) };
            self.manager.detail = None;
            self.manager_reload();
        }
    }

    fn manager_undo_window(&mut self, ctx: &egui::Context) {
        let Some((dir, title, when, n)) = self.manager.undo_ask.clone() else { return };
        let th = self.th;
        let mut open = true;
        let (mut go, mut cancel) = (false, false);
        Win::new(t("↩ Deshacer el último lote")).id(egui::Id::new("manager_undo")).open(&mut open).collapsible(false).resizable(false).anchor(Align2::CENTER_CENTER, Vec2::ZERO).show(ctx, |ui| {
            ui.label(tf("Se va a deshacer «{}» ({}): {} canciones vuelven a como estaban, con sus nombres de carpeta y de archivo de antes.", &[title.clone(), when.clone(), n.to_string()]));
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                go = kit::go(ui, &th, true, t("Deshacer"));
                cancel = ui.button(t("Cancelar")).clicked();
            });
        });
        if go {
            let (ok, errors) = super::undo::undo(&dir);
            self.status = if errors.is_empty() { tf("Deshecho: {} canciones como estaban", &[ok.to_string()]) } else { tf("Deshecho en {} canciones; error: {}", &[ok.to_string(), errors[0].clone()]) };
            self.manager.undo_ask = None;
            self.manager.picked.clear();
            self.manager_reload();
        } else if cancel || !open {
            self.manager.undo_ask = None;
        }
    }

    fn manager_quick_window(&mut self, ctx: &egui::Context) {
        let Some(mut q) = self.manager.quick.clone() else { return };
        let mut open = true;
        let (mut go, mut cancel) = (false, false);
        let options = values_of(self.manager.rows.iter().map(|r| &r.e), q.field);
        let label = field_label(q.field);
        Win::new(tf("✏ Cambiar «{}»", &[label.to_string()])).id(egui::Id::new("manager_quick")).open(&mut open).collapsible(false).resizable(false).anchor(Align2::CENTER_CENTER, Vec2::ZERO).show(ctx, |ui| {
            if q.targets.len() == 1 {
                if let Some(r) = self.manager.rows.iter().find(|r| r.e.txt == q.targets[0]) {
                    ui.label(RichText::new(format!("{} — {}", r.e.artist, r.e.title)).strong());
                }
            } else {
                ui.label(tf("En las {} canciones marcadas", &[q.targets.len().to_string()]));
            }
            ui.add_space(4.0);
            let r = text_with_choices(ui, "quick_choices", &mut q.value, &options, 280.0, label);
            let enter = ui.input(|i| i.key_pressed(egui::Key::Enter));
            let _ = r;
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                go = ui.add_enabled(!q.value.trim().is_empty() || q.field >= 2, egui::Button::new(RichText::new(t("Guardar")).size(15.0).strong()).fill(self.th.accent.linear_multiply(0.45))).clicked() || (enter && !q.value.trim().is_empty());
                cancel = ui.button(t("Cancelar")).clicked();
            });
            ui.label(RichText::new(t("Se guarda una copia y se puede deshacer con «↩ Deshacer el último lote».")).small().color(self.th.dim));
        });
        if go {
            let open_txt = self.txt_path.clone();
            let key = FIELDS[q.field];
            let changes: Vec<Change> = self
                .manager
                .rows
                .iter()
                .filter(|r| q.targets.contains(&r.e.txt) && Some(&r.e.txt) != open_txt.as_ref() && field_of(&r.e, q.field).trim() != q.value.trim())
                .map(|r| Change { txt: r.e.txt.clone(), what: format!("{} — {}: #{key}:{}", r.e.artist, r.e.title, q.value.trim()), tags: vec![(key.to_string(), q.value.trim().to_string())], ..Default::default() })
                .collect();
            let title = format!("{}: {}", label, q.value.trim());
            let (ok, errors) = self.manager_run(&title, &changes);
            self.status = if errors.is_empty() { tf("{} canciones cambiadas", &[ok.to_string()]) } else { tf("{} canciones cambiadas; error: {}", &[ok.to_string(), errors[0].clone()]) };
            self.manager.quick = None;
            self.manager_reload();
        } else if cancel || !open {
            self.manager.quick = None;
        } else {
            self.manager.quick = Some(q);
        }
    }

    fn manager_pending_window(&mut self, ctx: &egui::Context) {
        let Some((title, changes, skipped)) = self.manager.pending.clone() else { return };
        let th = self.th;
        let dim = th.dim;
        let mut open = true;
        let mut go = false;
        let mut cancel = false;
        Win::new(title.clone()).id(egui::Id::new("manager_pending")).open(&mut open).collapsible(false).default_width(640.0).anchor(Align2::CENTER_CENTER, Vec2::ZERO).show(ctx, |ui| {
            if changes.is_empty() {
                ui.label(t("No hay nada que cambiar en las canciones marcadas."));
            } else {
                // one block of text (not a label per song): it can be selected whole, with
                // Ctrl+A, dragging or Shift+click, and copied with Ctrl+C
                let list = changes.iter().map(|c| c.what.as_str()).collect::<Vec<_>>().join("\n");
                ui.horizontal(|ui| {
                    ui.label(tf("Se van a cambiar {} canciones:", &[changes.len().to_string()]));
                    if ui.small_button(t("📋 Copiar la lista")).on_hover_text(t("Copia la lista entera para pegarla en otro sitio")).clicked() {
                        ui.ctx().copy_text(list.clone());
                    }
                });
                egui::ScrollArea::vertical().max_height(320.0).auto_shrink([false, true]).show(ui, |ui| {
                    let mut view = list.as_str();
                    ui.add(egui::TextEdit::multiline(&mut view).font(FontId::proportional(13.0)).desired_width(f32::INFINITY).desired_rows(1));
                });
            }
            if skipped > 0 {
                ui.label(RichText::new(tf("{} se quedan como están (ya estaban bien, no está claro qué archivo es, están abiertas en el editor, o comparten carpeta o nombre con otra).", &[skipped.to_string()])).small().color(dim));
            }
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if !changes.is_empty() && kit::go(ui, &th, true, t("Hacer los cambios")) {
                    go = true;
                }
                if ui.button(t("Cancelar")).clicked() {
                    cancel = true;
                }
            });
        });
        if go {
            let (ok, errors) = self.manager_run(&title, &changes);
            self.status = if errors.is_empty() { tf("{} canciones cambiadas", &[ok.to_string()]) } else { tf("{} canciones cambiadas; error: {}", &[ok.to_string(), errors[0].clone()]) };
            self.manager.picked.clear();
            self.manager.pending = None;
            self.manager_reload();
        } else if cancel || !open {
            self.manager.pending = None;
        }
    }

    /// The place in the table of each song of the list (None: it isn't in this folder).
    fn manager_list_rows(&self) -> Vec<Option<usize>> {
        self.manager.pl.items.iter().map(|(a, b)| self.manager.rows.iter().position(|r| same_song(&r.e, a, b))).collect()
    }

    /// Sing the songs of the list that are here.
    fn manager_sing_list(&mut self) {
        let playable: Vec<SongEntry> = self.manager_list_rows().into_iter().flatten().map(|i| self.manager.rows[i].e.clone()).filter(|e| e.has_audio && e.notes > 0).collect();
        if !playable.is_empty() {
            self.game.playlist = playable;
            self.manager.show = false;
            self.open_game();
        }
    }

    /// «Listas»: the playlists of UltraStar.
    fn manager_lists(&mut self, ui: &mut egui::Ui) {
        let th = self.th;
        let dim = th.dim;
        let mut pick: Option<PathBuf> = None;
        let mut folder = None;
        let mut create = false;
        kit::block(ui, &th, &tf("📃 Listas ({})", &[self.manager.pl_files.len().to_string()]), "", |ui| {
            let cur = self.manager.pl_path.clone();
            let sel = cur.as_ref().map(|_| self.manager.pl.name.clone()).unwrap_or_else(|| t("Elige una lista").to_string());
            let w = ui.available_width();
            kit::combo(ui, "manager_pl", w, sel, |ui| {
                for f in &self.manager.pl_files {
                    let name = f.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
                    if ui.selectable_label(cur.as_ref() == Some(f), name).clicked() {
                        pick = Some(f.clone());
                    }
                }
            });
            kit::row(ui, |ui| {
                let h = ui.spacing().interact_size.y;
                let w = (ui.available_width() - kit::fit(ui, [t("➕ Crear")]).x - 12.0).max(110.0);
                ui.add_sized([w, h], egui::TextEdit::singleline(&mut self.manager.pl_new).vertical_align(egui::Align::Center).hint_text(t("Nombre de una lista nueva")));
                create = ui.add_enabled(!self.manager.pl_new.trim().is_empty(), egui::Button::new(t("➕ Crear"))).clicked();
            });
            ui.horizontal_wrapped(|ui| {
                let shown = self.manager.pl_dir.as_ref().map(|p| p.display().to_string()).unwrap_or_else(|| t("(no se ha encontrado la carpeta de listas)").to_string());
                ui.label(RichText::new(shown).small().color(dim));
                if ui.small_button(t("Cambiar…")).clicked() {
                    folder = rfd::FileDialog::new().set_title(t("Carpeta de las listas de UltraStar")).pick_folder();
                }
            });
            if let Some(e) = &self.manager.pl_error {
                ui.colored_label(RED, e);
            }
        });
        if let Some(d) = folder {
            self.manager.pl_files = list_upl(&d);
            self.manager.pl_chosen = Some(d.clone());
            self.manager.pl_dir = Some(d);
            self.manager_playlist_open(None);
            self.save_config();
        }
        if let Some(p) = pick {
            self.manager_playlist_open(Some(p));
        }
        if create {
            self.manager_playlist_new();
        }
        if self.manager.pl_path.is_none() {
            return;
        }
        let n = self.manager.picked.len();
        let found = self.manager_list_rows();
        self.manager.pl_ready = found.iter().flatten().filter(|&&i| self.manager.rows[i].e.has_audio && self.manager.rows[i].e.notes > 0).count();
        let (mut add, mut wipe) = (false, false);
        let mut action: Option<(usize, i32)> = None;
        let name = self.manager.pl.name.clone();
        kit::block(ui, &th, &name, "", |ui| {
            kit::row(ui, |ui| {
                let size = kit::fit(ui, [tf("➕ Añadir las {} marcadas", &["00".to_string()])]);
                add = ui.add_enabled(n > 0, egui::Button::new(tf("➕ Añadir las {} marcadas", &[n.to_string()])).min_size(size)).clicked();
                wipe = ui.button(t("🗑 Borrar la lista")).clicked();
            });
            if self.manager.pl.items.is_empty() {
                ui.label(RichText::new(t("La lista está vacía: marca canciones en la tabla y pulsa «Añadir».")).color(dim));
            }
            ui.spacing_mut().item_spacing.y = 4.0;
            for (k, (a, b)) in self.manager.pl.items.iter().enumerate() {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    for (text, what) in [("⬆", -1), ("⬇", 1), ("✖", 0)] {
                        let r = ui.small_button(text);
                        if (if what == 0 { r.on_hover_text(t("Quitar de la lista")) } else { r }).clicked() {
                            action = Some((k, what));
                        }
                    }
                    let txt = format!("{}. {a} — {b}", k + 1);
                    if found.get(k).copied().flatten().is_some() {
                        ui.add(egui::Label::new(txt).truncate());
                    } else {
                        ui.add(egui::Label::new(RichText::new(txt).italics().color(dim)).truncate()).on_hover_text(t("No está en esta carpeta de canciones"));
                    }
                });
            }
        });
        if wipe {
            if let Some(p) = self.manager.pl_path.clone() {
                match trash::delete(&p) {
                    Ok(()) => {
                        self.manager_playlist_open(None);
                        self.manager.pl_files = self.manager.pl_dir.as_deref().map(list_upl).unwrap_or_default();
                        self.status = t("Lista enviada a la papelera").to_string();
                    }
                    Err(e) => self.manager.pl_error = Some(e.to_string()),
                }
            }
            return;
        }
        let mut changed = false;
        if add {
            for i in self.manager_view() {
                let e = &self.manager.rows[i].e;
                if self.manager.picked.contains(&e.txt) && !self.manager.pl.items.iter().any(|(a, b)| same_song(e, a, b)) {
                    let item = (e.artist.trim().to_string(), e.title.trim().to_string());
                    self.manager.pl.items.push(item);
                    changed = true;
                }
            }
        }
        if let Some((k, d)) = action {
            let items = &mut self.manager.pl.items;
            match d {
                0 => {
                    items.remove(k);
                }
                -1 if k > 0 => items.swap(k, k - 1),
                1 if k + 1 < items.len() => items.swap(k, k + 1),
                _ => {}
            }
            changed = true;
        }
        if changed {
            self.manager_playlist_save();
        }
    }
}
