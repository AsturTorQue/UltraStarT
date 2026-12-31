//! Panels around the editor: menu, transport, workflow sections, note inspector, karaoke line.

use crate::i18n::{t, tf};

use super::*;
use egui::{RichText, Sense};

pub(super) struct Section {
    title: String,
}

impl Section {
    pub(super) fn show<R>(self, ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
        ui.add_space(4.0);
        ui.label(RichText::new(self.title).strong().size(19.0));
        ui.add_space(6.0);
        add(ui)
    }
}

/// One block of the side panel: a framed box with a title, an optional short explanation and its
/// controls, so every step reads the same way.
/// The day a development ffmpeg was built («N-118896-g9f0970ee35-20250317» → «17/03/2025»).
fn dev_build_date(version: &str) -> Option<String> {
    let d = version.rsplit('-').next()?;
    (d.len() == 8 && d.chars().all(|c| c.is_ascii_digit())).then(|| format!("{}/{}/{}", &d[6..8], &d[4..6], &d[0..4]))
}

/// Name of a #BPM multiplier in the analysis options.
pub(super) fn resolution_label(m: f64) -> &'static str {
    match m as i32 {
        1 => t("×1 (Mismo BPM)"),
        2 => t("×2 (Fina)"),
        8 => t("×8 (Placebo)"),
        _ => t("×4 (Muy fina)"),
    }
}

pub(super) fn card<R>(ui: &mut egui::Ui, title: &str, hint: Option<&str>, dim: Color32, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    let fill = ui.visuals().faint_bg_color;
    let stroke = ui.visuals().widgets.noninteractive.bg_stroke;
    let r = egui::Frame::new()
        .fill(fill)
        .stroke(stroke)
        .corner_radius(8.0)
        .inner_margin(egui::Margin::same(10))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 6.0;
            ui.label(RichText::new(title).strong().size(15.0));
            if let Some(h) = hint {
                ui.label(RichText::new(h).small().color(dim));
            }
            ui.add_space(2.0);
            add(ui)
        })
        .inner;
    ui.add_space(8.0);
    r
}

impl App {
    /// Some files glue the word after a held note «~» to the one before («so~numb» reads
    /// «sonumb»): list them so the person ticks which are two words, and separate those.
    fn glued_words_ui(&mut self, ui: &mut egui::Ui) {
        let glued = song::glued_after_hold(&self.song, self.active_player);
        if glued.is_empty() {
            return;
        }
        // keep the ticks while the list stays the same
        if self.glue_ticks.len() != glued.len() || self.glue_ticks.iter().zip(&glued).any(|(a, b)| a.0 != b.0) {
            // nothing ticked at first: most are one word held in the middle («ca~da»)
            self.glue_ticks = glued.iter().map(|g| (g.0, false)).collect();
        }
        egui::CollapsingHeader::new(RichText::new(tf("{} palabras pegadas tras una nota «~»", &[glued.len().to_string()])).color(crate::theme::warn()))
            .id_salt("glued_words")
            .default_open(true)
            .show(ui, |ui| {
                let (_, a, b) = &glued[0];
                ui.label(RichText::new(tf("En el archivo, después de una nota alargada «~» lo que sigue no lleva espacio: en el karaoke se ve como en UltraStar («{}~{}») y en el texto de la letra sale junto («{}»). Casi siempre es una sola palabra alargada y está bien así. Si alguna son dos palabras distintas (como «so ~ numb»), márcala y pulsa separar.", &[a.clone(), b.clone(), format!("{a}{b}")])).small().color(self.th.dim));
                ui.horizontal_wrapped(|ui| {
                    for (k, (_, a, b)) in glued.iter().enumerate() {
                        ui.checkbox(&mut self.glue_ticks[k].1, format!("{a} ~ {b}"));
                    }
                });
                let n = self.glue_ticks.iter().filter(|g| g.1).count();
                if ui.add_enabled(n > 0, egui::Button::new(tf("✂ Separar las {} marcadas", &[n.to_string()]))).clicked() {
                    self.push_undo();
                    for &(i, on) in &self.glue_ticks {
                        if on {
                            if let Some(note) = self.song.notes.get_mut(i) {
                                note.text.insert(0, ' ');
                            }
                        }
                    }
                    self.dirty = true;
                    self.lyrics = song::lyrics_from_notes(&self.song, self.active_player);
                    self.status = tf("{} palabras separadas", &[n.to_string()]);
                }
            });
    }

    pub(super) fn top_bar(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::top("menu").show(ctx, |ui| {
            let r = ui.max_rect();
            self.anchor("menu", r);
            let adv = !self.simple;
            let mut two_rows = false;
            // a narrow window: the menus go on to a second row instead of being cut off
            ui.horizontal_wrapped(|ui| {
                menu_bar_style(ui);
                ui.label(RichText::new("⭐ UltraStarT").strong().color(self.th.accent).size(16.0));
                ui.separator();
                if ui.button(t("🏠 Inicio")).on_hover_text(t("Proyectos, YouTube y biblioteca")).clicked() {
                    self.go_home();
                }
                let has_notes = !self.song.notes.is_empty();
                let has_audio = self.audio.is_some();
                let has_song = has_notes || has_audio || self.txt_path.is_some();
                let busy = self.busy();
                let need_notes = t("Primero abre o crea una canción con notas");
                let need_both = t("Hace falta una canción con notas y su audio");
                ui.menu_button(t("Archivo"), |ui| {
                    // ---- start
                    if ui.button(t("Nuevo proyecto…")).on_hover_text(t("Desde un archivo de audio o vídeo, o desde YouTube (pantalla de inicio)")).clicked() {
                        ui.close_menu();
                        self.go_home();
                    }
                    if ui.button(t("Nueva canción vacía")).clicked() {
                        ui.close_menu();
                        self.ask_close_song(true);
                    }
                    ui.separator();
                    // ---- open
                    if ui.button(t("Abrir canción UltraStar (.txt)…")).clicked() {
                        ui.close_menu();
                        self.open_txt_dialog();
                    }
                    if ui.button(t("Abrir audio o vídeo…  (Ctrl+O)")).clicked() {
                        ui.close_menu();
                        self.open_audio_dialog();
                    }
                    if adv && ui.button(t("🎹 Importar MIDI…")).clicked() {
                        ui.close_menu();
                        self.open_midi_dialog();
                    }
                    if ui.add_enabled(!busy, egui::Button::new(t("Cargar el ejemplo"))).clicked() {
                        ui.close_menu();
                        self.load_demo();
                    }
                    ui.separator();
                    // ---- save
                    if ui.add_enabled(has_song, egui::Button::new(t("Guardar .txt  (Ctrl+S)"))).on_disabled_hover_text(need_notes).clicked() {
                        ui.close_menu();
                        self.save_txt(false);
                    }
                    if ui.add_enabled(has_song, egui::Button::new(t("Guardar como…"))).on_disabled_hover_text(need_notes).clicked() {
                        ui.close_menu();
                        self.save_txt(true);
                    }
                    if ui.add_enabled(has_notes, egui::Button::new(t("Exportar carpeta completa para UltraStar…"))).on_disabled_hover_text(need_notes).clicked() {
                        ui.close_menu();
                        self.export_folder();
                    }
                    if ui.add_enabled(has_notes, egui::Button::new(t("🎤 Enviar a UltraStar"))).on_disabled_hover_text(need_notes).clicked() {
                        ui.close_menu();
                        self.send_to_ultrastar();
                    }
                    if adv && ui.add_enabled(has_notes, egui::Button::new(t("Exportar las notas a MIDI…"))).on_disabled_hover_text(need_notes).clicked() {
                        ui.close_menu();
                        self.export_midi();
                    }
                    ui.separator();
                    // ---- this song
                    if ui
                        .add_enabled(has_audio && !busy, egui::Button::new(t("🔁 Reemplazar el audio…")))
                        .on_hover_text(t("Pon otra grabación de la misma canción (mejor calidad, otra fuente…) y conserva las notas: se busca cuánto se ha desplazado para moverlas con ella"))
                        .on_disabled_hover_text(t("Primero abre una canción con su audio"))
                        .clicked()
                    {
                        ui.close_menu();
                        self.replace_audio_dialog();
                    }
                    if ui
                        .add_enabled(has_song, egui::Button::new(t("👻 Comparar con otro .txt (fantasma)…")))
                        .on_hover_text(t("Dibuja otra canción UltraStar en el mapa, transparente, para comparar sus notas con las tuyas. Se mueve aparte y no cambia tu canción."))
                        .on_disabled_hover_text(need_notes)
                        .clicked()
                    {
                        ui.close_menu();
                        self.open_ghost_dialog();
                    }
                    if let Some(g) = &mut self.ghost {
                        if !g.show_window && ui.button(t("👻 Ventana del fantasma")).clicked() {
                            g.show_window = true;
                            ui.close_menu();
                        }
                    }
                    if ui.add_enabled(self.project_dir.is_some(), egui::Button::new(t("Abrir la carpeta del proyecto"))).clicked() {
                        ui.close_menu();
                        if let Some(d) = &self.project_dir {
                            tools::open_folder(d);
                        }
                    }
                    if ui
                        .add_enabled(has_song && !busy, egui::Button::new(t("✖ Cerrar la canción")))
                        .on_hover_text(t("Quita la canción del editor (si tiene cambios sin guardar, te pregunta antes). Sus archivos no se borran."))
                        .clicked()
                    {
                        ui.close_menu();
                        self.ask_close_song(false);
                    }
                    ui.separator();
                    if ui.button(t("👤 Exportar o importar el perfil…")).on_hover_text(t("Tus ajustes, estadísticas y proyectos recientes en un solo archivo, para hacer una copia o pasarlos a otro ordenador")).clicked() {
                        ui.close_menu();
                        self.open_profile();
                    }
                });
                ui.menu_button(t("Editar"), |ui| {
                    let u = self.undo_label().map(|l| tf("Deshacer: {}  (Ctrl+Z)", &[t(l).to_string()])).unwrap_or_else(|| t("Deshacer  (Ctrl+Z)").to_string());
                    if ui.add_enabled(self.undo_label().is_some(), egui::Button::new(u)).clicked() {
                        ui.close_menu();
                        self.do_undo();
                    }
                    let r = self.redo_label().map(|l| tf("Rehacer: {}  (Ctrl+Y)", &[t(l).to_string()])).unwrap_or_else(|| t("Rehacer  (Ctrl+Y)").to_string());
                    if ui.add_enabled(self.redo_label().is_some(), egui::Button::new(r)).clicked() {
                        ui.close_menu();
                        self.do_redo();
                    }
                    if adv && ui.add_enabled(has_song, egui::Button::new(t("📜 Historial de cambios…"))).clicked() {
                        ui.close_menu();
                        self.history.show = true;
                    }
                    ui.separator();
                    if ui.add_enabled(has_notes, egui::Button::new(t("Seleccionar todo  (Ctrl+A)"))).clicked() {
                        ui.close_menu();
                        self.selected = (0..self.song.notes.len()).collect();
                    }
                    self.clip_menu_items(ui);
                    ui.separator();
                    // ---- check the song (the most used, first)
                    ui.add_enabled_ui(has_notes, |ui| {
                        if ui.button(t("🔎 Revisión rápida (J)")).on_hover_text(t("Recorre uno a uno todos los sitios sospechosos y arréglalos con una tecla")).on_disabled_hover_text(need_notes).clicked() {
                            ui.close_menu();
                            self.tour_go(1);
                        }
                        if ui
                            .add_enabled(has_audio, egui::Button::new(t("🎯 Revisión final")))
                            .on_hover_text(t("Con la canción terminada: escúchala frase a frase y comprueba que las notas casan con la voz"))
                            .on_disabled_hover_text(need_both)
                            .clicked()
                        {
                            ui.close_menu();
                            self.open_final_check();
                        }
                        if ui.button(t("🔎 Comprobar la canción…")).on_disabled_hover_text(need_notes).clicked() {
                            ui.close_menu();
                            self.open_checks();
                        }
                        if ui.button(t("🔤 Revisar ortografía")).on_disabled_hover_text(need_notes).clicked() {
                            ui.close_menu();
                            self.open_spelling();
                        }
                    });
                    ui.separator();
                    // ---- grouped tools
                    ui.add_enabled_ui(has_notes && has_audio && !busy, |ui| {
                        ui.menu_button(t("🎤 Notas y voz"), |ui| {
                            if ui
                                .button(t("🎤 Encajar las notas con la voz"))
                                .on_hover_text(t("Escucha la voz del audio y busca el GAP y el BPM con los que tus notas casan con lo que canta. Sirve aunque sea otra versión (un cover, otra velocidad u otra tonalidad)."))
                                .clicked()
                            {
                                ui.close_menu();
                                self.align_notes_to_voice();
                            }
                            if ui.button(t("🎯 Ajustar el GAP con la voz")).clicked() {
                                ui.close_menu();
                                self.auto_gap();
                            }
                            if ui.button(t("🎯 Ajustar todas las notas a la voz")).clicked() {
                                ui.close_menu();
                                self.selected = (0..self.song.notes.len()).filter(|&i| self.song.notes[i].player == self.active_player).collect();
                                self.fit_selected_to_voice();
                            }
                            if ui.button(t("Recalcular el tono de todas las notas desde el audio")).clicked() {
                                ui.close_menu();
                                self.repitch(false);
                            }
                            ui.separator();
                            if ui.button(t("🎤 Puntuación de prueba")).clicked() {
                                ui.close_menu();
                                self.open_score();
                            }
                            if ui.button(t("Gráfico del tono…")).clicked() {
                                ui.close_menu();
                                self.save_pitch_picture();
                            }
                        })
                        .response
                        .on_disabled_hover_text(need_both);
                    });
                    ui.add_enabled_ui(has_notes, |ui| {
                        ui.menu_button(t("🔧 Limpiar y corregir notas"), |ui| {
                            if ui.button(t("🔧 Limpiar notas…")).clicked() {
                                ui.close_menu();
                                self.cleanup.show = true;
                            }
                            if ui.button(t("Corregir notas solapadas")).clicked() {
                                ui.close_menu();
                                self.fix_overlaps();
                            }
                            if ui.button(t("🔇 Borrar las notas sin voz")).on_hover_text(t("Las notas donde la voz no canta (en rojo en el mapa) suelen ser falsos positivos: se borran y su sílaba pasa a la nota siguiente de su frase")).clicked() {
                                ui.close_menu();
                                self.delete_silent_notes();
                            }
                            ui.checkbox(&mut self.mark_silent, t("Marcar en rojo las notas sin voz"));
                            if adv {
                                ui.separator();
                                if ui.button(t("Juntar notas de vibrato (toda la canción)")).clicked() {
                                    ui.close_menu();
                                    self.selected.clear();
                                    self.join_vibrato();
                                }
                                if ui.button(t("Quitar notas de 1 pulso sin letra")).clicked() {
                                    ui.close_menu();
                                    self.push_undo();
                                    let before = self.song.notes.len();
                                    self.song.notes.retain(|n| !(n.len <= 1 && n.is_hold()));
                                    self.status = tf("Quitadas {} notas", &[(before - self.song.notes.len()).to_string()]);
                                    self.selected.clear();
                                }
                                if ui.button(t("Transponer todo +1 octava")).clicked() {
                                    ui.close_menu();
                                    self.push_undo();
                                    self.song.notes.iter_mut().for_each(|n| n.pitch += 12);
                                }
                                if ui.button(t("Transponer todo −1 octava")).clicked() {
                                    ui.close_menu();
                                    self.push_undo();
                                    self.song.notes.iter_mut().for_each(|n| n.pitch -= 12);
                                }
                                if ui.button(t("Empezar la primera nota en el pulso 0")).clicked() {
                                    ui.close_menu();
                                    self.normalize_start();
                                }
                            }
                        })
                        .response
                        .on_disabled_hover_text(need_notes);
                        ui.menu_button(t("📝 Frases y notas doradas"), |ui| {
                            if ui.button(t("Poner los saltos de frase en las pausas de la voz")).on_hover_text(t("Vuelve a colocar todos los finales de frase donde la voz calla, y corta las frases demasiado largas")).clicked() {
                                ui.close_menu();
                                self.breaks_at_pauses();
                            }
                            if ui.button(t("⭐ Marcar notas doradas automáticamente")).on_hover_text(t("Convierte en doradas las notas largas más destacadas (alrededor del 8% del canto) si la canción no tiene ninguna")).clicked() {
                                ui.close_menu();
                                self.auto_golden();
                            }
                        })
                        .response
                        .on_disabled_hover_text(need_notes);
                    });
                    ui.menu_button(t("👥 Dueto"), |ui| {
                        if adv && ui.add_enabled(has_audio, egui::Button::new(t("👥 Dueto desde dos pistas de voz…"))).clicked() {
                            ui.close_menu();
                            self.duet.show = true;
                        }
                        self.duet_menu_items(ui);
                    });
                });
                ui.menu_button(t("Herramientas"), |ui| {
                    if ui.button(t("Herramientas de IA local y dependencias…")).on_hover_text(t("Instala, actualiza o comprueba ffmpeg, yt-dlp, Demucs, Whisper y las demás IA")).clicked() {
                        ui.close_menu();
                        self.show_tools = true;
                    }
                    if ui.button(t("⬇ Preparar el programa…")).on_hover_text(t("Instala ffmpeg, las herramientas de IA y yt-dlp")).clicked() {
                        ui.close_menu();
                        self.show_setup = true;
                    }
                    ui.separator();
                    if ui.button(t("📚 Gestor de canciones…")).on_hover_text(t("Todas tus canciones en una tabla: qué les falta, cambiar datos, ordenar nombres y listas de UltraStar")).clicked() {
                        ui.close_menu();
                        self.open_manager();
                    }
                    if adv && ui.button(t("🔧 Revisar y arreglar la biblioteca…")).clicked() {
                        ui.close_menu();
                        self.libcheck.show = true;
                    }
                    ui.separator();
                    if ui.button(t("📝 Transcribir audio a texto…")).clicked() {
                        ui.close_menu();
                        self.open_transcribe();
                    }
                    if ui.button(t("🔁 Convertir audio y vídeo…")).on_hover_text(t("Pasa archivos a MP3, OGG, MP4… con ffmpeg")).clicked() {
                        ui.close_menu();
                        self.open_converter();
                    }
                    if ui.button(t("🎸 Separar instrumentos…")).on_hover_text(t("Separa canciones en pistas (voz, batería, bajo, guitarra…) con IA y las guarda como archivos. No toca el proyecto abierto.")).clicked() {
                        ui.close_menu();
                        self.open_stems();
                    }
                    if adv {
                        ui.separator();
                        if ui.button(t("Ver registro de tareas")).clicked() {
                            ui.close_menu();
                            self.show_log = true;
                        }
                    }
                });
                ui.menu_button(t("Ver"), |ui| {
                    if ui.add_enabled(has_song, egui::Button::new(t("Ajustar a toda la canción"))).clicked() {
                        ui.close_menu();
                        self.fit_pending = true;
                    }
                    let mut split = self.split_view;
                    if ui.checkbox(&mut split, t("Dividir el mapa en dos vistas")).clicked() {
                        self.toggle_split_view();
                    }
                    ui.label(t("Seguir la reproducción"));
                    for (m, name) in [(1u8, t("Seguir: por páginas")), (2, t("Seguir: continuo")), (0, t("No seguir"))] {
                        if ui.radio_value(&mut self.follow, m, name).changed() {
                            self.follow_hold = false;
                            self.save_config();
                        }
                    }
                    ui.separator();
                    if ui.button(t("⚙ Preferencias…  (Ctrl+,)")).clicked() {
                        ui.close_menu();
                        self.show_prefs = true;
                    }
                });
                ui.menu_button(t("❓ Ayuda"), |ui| {
                    if ui.button(t("📖 Manual de uso  (F1)")).clicked() {
                        ui.close_menu();
                        self.show_manual = true;
                    }
                    if ui.button(t("Ayuda y atajos")).clicked() {
                        ui.close_menu();
                        self.show_help = true;
                    }
                    if ui.button(t("🧭 Ver el recorrido guiado")).clicked() {
                        ui.close_menu();
                        self.start_tour();
                    }
                    if ui.button(t("⬇ Preparar el programa…")).on_hover_text(t("Instala ffmpeg, las herramientas de IA y yt-dlp")).clicked() {
                        ui.close_menu();
                        self.show_setup = true;
                    }
                    ui.separator();
                    self.update_menu(ui);
                    if ui.button(t("🐞 Informe para depurar…")).on_hover_text(t("Versiones, herramientas y micrófonos que ve la app, para avisar de un problema")).clicked() {
                        ui.close_menu();
                        self.show_debug = true;
                    }
                    if ui.button(t("ℹ Acerca de UltraStarT")).clicked() {
                        ui.close_menu();
                        self.show_about = true;
                    }
                });
                if ui
                    .button(t("⚙ Preferencias"))
                    .on_hover_text(t("Idioma, colores, tamaño de la interfaz, modo sencillo o avanzado y más"))
                    .clicked()
                {
                    self.show_prefs = !self.show_prefs;
                }
                ui.separator();
                // simple / advanced always at hand
                let mut simple = self.simple;
                ui.selectable_value(&mut simple, true, t("Sencillo")).on_hover_text(t("Solo lo imprescindible para crear una canción: menos botones y opciones"));
                ui.selectable_value(&mut simple, false, t("Avanzado")).on_hover_text(t("Todas las herramientas y ajustes"));
                if simple != self.simple {
                    self.simple = simple;
                    self.save_config();
                }
                ui.separator();
                let title = format!(
                    "{} — {}{}",
                    if self.song.artist.is_empty() { t("Sin artista") } else { &self.song.artist },
                    if self.song.title.is_empty() { t("Sin título") } else { &self.song.title },
                    if self.dirty { "  •" } else { "" }
                );
                // with a big interface or a narrow window the buttons on the right go to a second
                // row instead of drawing over the menus; the song title is cut to the space left
                let right_w = self.top_right_w;
                let free = ui.available_size_before_wrap().x - right_w - 12.0;
                two_rows = free < 60.0;
                if !two_rows {
                    let h = ui.spacing().interact_size.y;
                    ui.allocate_ui(egui::Vec2::new(free, h), |ui| {
                        ui.horizontal(|ui| self.song_in_progress(ui, title));
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| self.top_right(ui));
                }
            });
            if two_rows {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| self.top_right(ui));
            }
        });
    }

    /// The song being worked on, in the top bar: outside the editor its name takes you back to it,
    /// and ✖ discards it (asking first if there are changes not saved).
    fn song_in_progress(&mut self, ui: &mut egui::Ui, title: String) {
        let has_song = !self.song.notes.is_empty() || self.audio.is_some() || self.txt_path.is_some();
        let in_editor = self.screen == Screen::Editor;
        if !has_song {
            if in_editor {
                ui.add(egui::Label::new(RichText::new(title).color(self.th.dim)).truncate());
            }
            return;
        }
        let discard_w = 30.0;
        let room = (ui.available_size_before_wrap().x - discard_w).max(40.0);
        ui.scope(|ui| {
            ui.set_max_width(room);
            if in_editor {
                ui.add(egui::Label::new(RichText::new(title).color(self.th.dim)).truncate());
            } else {
                let b = egui::Button::new(RichText::new(format!("✏ {title}")).color(self.th.text)).fill(self.th.accent.linear_multiply(0.35)).truncate();
                if ui.add(b).on_hover_text(t("Volver al editor con esta canción")).clicked() {
                    self.player.pause();
                    self.screen = Screen::Editor;
                }
            }
        });
        let busy = self.busy();
        if ui
            .add_enabled(!busy, egui::Button::new("✖").small())
            .on_hover_text(t("Descartar la canción en curso (si tiene cambios sin guardar, te pregunta antes). Sus archivos no se borran."))
            .clicked()
        {
            self.ask_close_song(in_editor);
        }
    }

    /// Save and open audio: the right end of the top bar (language and colours are in Preferencias).
    /// Only in the editor: on the start screen and in the game there is nothing to save.
    fn top_right(&mut self, ui: &mut egui::Ui) {
        if self.screen != Screen::Editor {
            self.top_right_w = 0.0;
            return;
        }
        // with changes not saved yet it lights up (and breathes softly), so it is seen at a glance
        let unsaved = self.unsaved();
        let save = if unsaved {
            let time = ui.input(|i| i.time);
            let glow = 0.75 + 0.25 * (time * 2.5).sin() as f32;
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(60));
            egui::Button::new(RichText::new(t("💾 Guardar .txt")).strong().color(Color32::WHITE))
                .fill(self.th.accent.gamma_multiply(glow))
                .stroke(egui::Stroke::new(1.5_f32, self.th.accent))
        } else {
            egui::Button::new(RichText::new(t("💾 Guardar .txt")).strong())
        };
        let r = ui.add(save);
        let r = if unsaved { r.on_hover_text(t("Hay cambios sin guardar (Ctrl+S)")) } else { r.on_hover_text(t("No hay cambios sin guardar (Ctrl+S)")) };
        if r.clicked() {
            self.save_txt(false);
        }
        if ui.button(t("📂 Abrir audio")).clicked() {
            self.open_audio_dialog();
        }
        let w = ui.min_rect().width();
        if w > 0.0 {
            self.top_right_w = w;
        }
    }

    pub(super) fn bottom_bar(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::bottom("status").show(ctx, |ui| {
            ui.horizontal(|ui| {
                if let Some(j) = &self.job {
                    ui.add(egui::Spinner::new());
                    ui.label(format!("{} ({:.0} s)", j.label, j.started.elapsed().as_secs_f32()));
                    ui.add(egui::ProgressBar::new(j.progress.get()).desired_width(200.0).show_percentage());
                } else {
                    ui.label(RichText::new(&self.status).color(self.th.dim));
                }
            });
        });
        egui::TopBottomPanel::bottom("transport").min_height(46.0).show(ctx, |ui| {
            let r = ui.max_rect();
            self.anchor("transport", r);
            ui.add_space(4.0);
            // a narrow window: the controls go on to more rows instead of being cut off
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.y = 6.0;
                let big = |s: &str| RichText::new(s).size(18.0);
                if ui.button(big("⏮")).on_hover_text(t("Al principio (Inicio). Si la canción tiene un inicio fijado, va ahí")).clicked() {
                    self.go_to_start();
                }
                let play_label = if self.player.playing { "⏸" } else { "▶" };
                if ui
                    .add(egui::Button::new(big(play_label)).fill(self.th.accent.linear_multiply(0.6)))
                    .on_hover_text(t("Reproducir / pausa (Espacio)"))
                    .clicked()
                {
                    self.toggle_play();
                }
                if ui.button(big("⏹")).clicked() {
                    self.audition = None;
                    self.safety.loop_range = None;
                    self.player.stop();
                }
                self.loop_button(ui);
                // the simple mode keeps only what is needed to listen and look
                if !self.simple {
                    self.speed_box(ui);
                    self.metronome_button(ui);
                    self.follow_button(ui);
                }
                let pos = self.player.position();
                keep_together(ui, 240.0);
                ui.label(RichText::new(format!("{} / {}", fmt_time(pos), fmt_time(self.duration()))).monospace().size(15.0));
                if !self.simple {
                    ui.label(RichText::new(tf("pulso {}", &[format!("{:.0}", self.song.sec_to_beat(pos).floor())])).monospace().color(self.th.dim));
                }
                ui.separator();
                self.mix_bar(ui);
                ui.separator();
                if !self.simple {
                    self.mic_bar(ui);
                }
                if ui.button(t("⛶ Vista previa")).on_hover_text(t("Karaoke a pantalla completa, como en UltraStar (Esc para salir)")).clicked() {
                    let ctx = ui.ctx().clone();
                    self.enter_preview(&ctx);
                }
                ui.separator();
                keep_together(ui, ui.spacing().slider_width + 60.0);
                ui.label(t("Zoom"));
                ui.add(egui::Slider::new(&mut self.view.px_per_beat, 1.0..=80.0).logarithmic(true).show_value(false));
                if self.simple {
                    return;
                }
                ui.separator();
                let brush_btn = if self.brush {
                    egui::Button::new(RichText::new(t("✖ Pincel borrador")).color(Color32::WHITE).strong()).fill(Color32::from_rgb(200, 70, 60))
                } else {
                    egui::Button::new(RichText::new(t("✖ Pincel borrador")).color(self.th.dim))
                };
                if ui.add(brush_btn)
                    .on_hover_text(t("Mantén pulsado el ratón y pásalo por encima de las notas que sobran para borrarlas (tecla X). Se deshace con Ctrl+Z"))
                    .clicked()
                {
                    self.brush = !self.brush;
                }
                ui.separator();
                let tap_color = if self.tap_mode { crate::theme::warn() } else { self.th.dim };
                let tap = ui.toggle_value(&mut self.tap_mode, RichText::new(t("👆 Modo pulsación")).color(tap_color));
                tap.on_hover_text(t("Mientras suena la canción, mantén pulsada la tecla T durante cada sílaba: se crea una nota con la siguiente sílaba de la letra y el tono detectado."));
                if self.tap_mode {
                    let total = self.tap_syllables().len();
                    ui.label(tf("sílaba {}/{}", &[(self.tap_index.min(total)).to_string(), (total).to_string()]));
                    if ui.small_button(t("reiniciar")).clicked() {
                        self.tap_index = 0;
                    }
                }
            });
        });
    }

    pub(super) fn left_panel(&mut self, ctx: &egui::Context) {
        egui::SidePanel::left("left").resizable(true).default_width(340.0).min_width(280.0).show(ctx, |ui| {
            let r = ui.max_rect();
            self.anchor("left", r);
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                if self.step == 0 && self.audio.is_some() {
                    self.auto_card(ui);
                }
                match self.step {
                    0 => self.section_audio(ui),
                    1 => self.section_analysis(ui),
                    2 => self.section_lyrics(ui),
                    3 => self.section_song(ui),
                    _ => self.section_export(ui),
                }
                self.step_nav(ui);
            });
        });
    }

    fn header(n: &str, title: &str, _open: bool) -> Section {
        Section { title: tf("{}. {}", &[n.to_string(), title.to_string()]) }
    }

    fn section_audio(&mut self, ui: &mut egui::Ui) {
        let dim = self.th.dim;
        Self::header("1", t("Audio y voz"), true).show(ui, |ui| {
            card(ui, t("🎵 Audio de la canción"), None, dim, |ui| {
                ui.horizontal_wrapped(|ui| {
                    if ui.add_enabled(!self.busy(), egui::Button::new(t("📂 Abrir audio o vídeo…"))).clicked() {
                        self.open_audio_dialog();
                    }
                    if ui.checkbox(&mut self.auto_analyze, t("Analizar al abrir")).changed() {
                        self.save_config();
                    }
                });
                self.yt_offer_button(ui);
                match &self.audio {
                    Some(a) => {
                        ui.label(RichText::new(a.file_name()).strong());
                        ui.label(
                            RichText::new(format!(
                                "{} · {} Hz · {}",
                                fmt_time(a.duration()),
                                a.sr,
                                if a.channels.len() > 1 { t("estéreo") } else { t("mono") }
                            ))
                            .color(dim),
                        );
                    }
                    None => {
                        ui.label(RichText::new(t("Sin audio. Formatos: MP3, OGG, WAV, FLAC, M4A, MP4…")).color(dim));
                    }
                }
            });
            card(ui, t("🎤 Aislar la voz"), Some(t("Quitar la música mejora mucho la detección de tonos y de la letra.")), dim, |ui| {
                egui::Grid::new("iso_grid").num_columns(2).spacing([8.0, 6.0]).show(ui, |ui| {
                    ui.label(t("Método"));
                    ui.horizontal(|ui| {
                        ui.selectable_value(&mut self.sep_ai, false, t("Rápido (integrado)"));
                        ui.selectable_value(&mut self.sep_ai, true, t("IA de alta calidad"));
                    });
                    ui.end_row();
                    if self.sep_ai && (self.has_demucs || self.has_karaoke) {
                        ui.label(t("Modelo"));
                        egui::ComboBox::from_id_salt("dm").selected_text(tools::vocal_model_name(&self.demucs_model)).show_ui(ui, |ui| {
                            for (m, _) in tools::VOCAL_MODELS {
                                let r = ui.selectable_value(&mut self.demucs_model, m.to_string(), tools::vocal_model_name(m)).on_hover_text(m);
                                if r.changed() {
                                    self.save_config();
                                }
                            }
                        });
                        ui.end_row();
                    } else if !self.sep_ai && !self.simple {
                        ui.label(t("Intensidad"));
                        ui.add(egui::Slider::new(&mut self.sep_strength, 0.0..=1.0))
                            .on_hover_text(t("Más intensidad quita más música, pero puede recortar la voz"));
                        ui.end_row();
                    }
                });
                if self.sep_ai && tools::is_roformer(&self.demucs_model) && (self.has_demucs || self.has_karaoke) {
                    ui.label(RichText::new(t("RoFormer es más nuevo que Demucs y deja la voz más limpia, con menos restos de instrumentos. La primera vez descarga el modelo (unos 200–900 MB).")).small().color(dim));
                }
                if self.sep_ai && !self.ai_isolation_ready() {
                    if tools::is_roformer(&self.demucs_model) {
                        ui.label(RichText::new(t("RoFormer necesita el separador con IA (audio-separator), que no está instalado.")).color(crate::theme::warn()));
                        if ui.add_enabled(!self.busy(), egui::Button::new(t("Instalar el separador con IA"))).clicked() {
                            self.start_install_extra("karaoke");
                        }
                    } else {
                        ui.label(RichText::new(t("Demucs no está instalado todavía.")).color(crate::theme::warn()));
                        if ui.add_enabled(!self.busy(), egui::Button::new(t("Instalar herramientas de IA…"))).clicked() {
                            self.show_tools = true;
                        }
                    }
                }
                ui.horizontal_wrapped(|ui| {
                    let can = self.audio.is_some() && !self.busy() && (!self.sep_ai || self.ai_isolation_ready());
                    if ui
                        .add_enabled(can, egui::Button::new(RichText::new(t("🎤 Aislar voz")).strong()).fill(self.th.accent.linear_multiply(0.45)))
                        .clicked()
                    {
                        self.save_config();
                        self.start_isolation();
                    }
                    if !self.simple
                        && ui
                            .add_enabled(!self.busy(), egui::Button::new(t("Cargar pista de voz…")))
                            .on_hover_text(t("Si ya tienes la voz aislada (por ejemplo de UVR o Demucs), cárgala aquí"))
                            .clicked()
                    {
                        if let Some(p) = rfd::FileDialog::new().add_filter("Audio", &["wav", "mp3", "flac", "ogg", "m4a"]).pick_file() {
                            self.spawn_job(t("Cargando pista de voz"), move |_| JobMsg::Vocal(audio::load_audio(&p)));
                        }
                    }
                });
                if self.vocal.is_some() {
                    ui.separator();
                    ui.horizontal_wrapped(|ui| {
                        ui.colored_label(RAP, t("✔ Voz aislada lista"));
                        ui.checkbox(&mut self.use_vocal, t("Usarla al analizar"));
                    });
                    ui.horizontal_wrapped(|ui| {
                        ui.checkbox(&mut self.listen_vocal, t("Escuchar solo la voz"));
                        if ui.small_button(t("Guardar voz…")).clicked() {
                            self.save_track(true);
                        }
                        if self.instrumental.is_some() && ui.small_button(t("Guardar instrumental…")).clicked() {
                            self.save_track(false);
                        }
                        if ui.small_button(t("Quitar")).clicked() {
                            self.vocal = None;
                            self.instrumental = None;
                            self.voice_full = None;
                            self.backing = None;
                            self.listen_vocal = false;
                        }
                    });
                }
                self.inst_ghosts_ui(ui);
            });
            if !self.simple {
                self.section_choirs(ui);
            }
        });
    }

    fn section_analysis(&mut self, ui: &mut egui::Ui) {
        let dim = self.th.dim;
        Self::header("2", t("Análisis: tonos, ritmo y notas"), true).show(ui, |ui| {
            card(ui, t("🔍 Sacar las notas"), Some(t("Detecta el tono de la voz y el ritmo, y crea las notas.")), dim, |ui| {
                let can = self.audio.is_some() && !self.busy();
                ui.horizontal_wrapped(|ui| {
                    if ui
                        .add_enabled(can, egui::Button::new(RichText::new(t("🔍 Analizar audio")).strong()).fill(self.th.accent.linear_multiply(0.55)))
                        .clicked()
                    {
                        self.start_analysis();
                    }
                    if ui
                        .add_enabled(self.analysis.is_some() && !self.busy(), egui::Button::new(t("↻ Regenerar notas")))
                        .on_hover_text(t("Rehace las notas con el BPM, GAP y ajustes actuales sin volver a analizar"))
                        .clicked()
                    {
                        self.requantize();
                    }
                    if !self.simple
                        && ui
                            .button(t("🎹 Importar MIDI…"))
                            .on_hover_text(t("¿Tienes la melodía en MIDI? Impórtala y parte de ella en lugar de detectar las notas"))
                            .clicked()
                    {
                        self.open_midi_dialog();
                    }
                });
                if !self.song.notes.is_empty()
                    && !self.simple
                    && ui
                        .checkbox(&mut self.keep_grid, tf("Mantener el BPM ({}) y el GAP de la canción", &[format!("{:.2}", self.song.bpm)]))
                        .on_hover_text(t("Al analizar, las notas nuevas se colocan en la rejilla de la canción que ya tienes, con la misma resolución, en vez de cambiar el BPM por el que detecte el análisis. Si solo quieres corregir tonos sin tocar los tiempos, usa «Recalcular solo los tonos»."))
                        .changed()
                {
                    self.save_config();
                }
                if let Some(a) = &self.analysis {
                    ui.separator();
                    egui::Grid::new("res").num_columns(2).spacing([8.0, 4.0]).show(ui, |ui| {
                        ui.label(RichText::new(t("Tempo detectado")).color(dim));
                        ui.label(RichText::new(tf("{} pulsaciones/min", &[format!("{:.1}", a.tempo)])).strong());
                        ui.end_row();
                        ui.label(RichText::new(t("Tonalidad")).color(dim));
                        ui.label(RichText::new(&a.key_name).strong());
                        ui.end_row();
                        let voiced = a.track.midi.iter().filter(|m| !m.is_nan()).count();
                        ui.label(RichText::new(t("Voz detectada")).color(dim));
                        ui.label(tf("{}% del audio", &[format!("{:.0}", 100.0 * voiced as f32 / a.track.midi.len().max(1) as f32)]));
                        ui.end_row();
                    });
                }
            });
            card(ui, t("🎵 Comprobar y arreglar los tonos"), Some(t("Para una canción que ya tiene notas.")), dim, |ui| {
                let can_pitch = self.audio.is_some() && !self.song.notes.is_empty() && !self.busy();
                ui.horizontal_wrapped(|ui| {
                    if ui
                        .add_enabled(can_pitch, egui::Button::new(RichText::new(t("🎯 Revisión final")).strong()))
                        .on_hover_text(t("Con la canción terminada: escúchala frase a frase y comprueba que las notas casan con la voz"))
                        .clicked()
                    {
                        self.open_final_check();
                    }
                    if ui
                        .add_enabled(can_pitch, egui::Button::new(t("🎵 Recalcular solo los tonos")))
                        .on_hover_text(t("Mantiene la letra y los tiempos y pone a cada nota el tono que canta la voz (en la octava más cercana a la que tenía)"))
                        .clicked()
                    {
                        self.repitch(false);
                    }
                    if !self.simple
                        && ui
                        .add_enabled(!self.song.notes.is_empty(), egui::Button::new(t("🔧 Limpiar notas…")))
                        .on_hover_text(t("Quita notas fantasma, corrige saltos de octava y une cantos alargados partidos en varias notas"))
                        .clicked()
                    {
                        self.cleanup.show = true;
                    }
                    if !self.simple
                        && ui
                        .add_enabled(!self.song.notes.is_empty() && !self.busy(), egui::Button::new(t("🔇 Borrar las notas sin voz")))
                        .on_hover_text(t("Las notas donde la voz no canta (en rojo en el mapa) suelen ser falsos positivos: se borran y su sílaba pasa a la nota siguiente de su frase"))
                        .clicked()
                    {
                        self.delete_silent_notes();
                    }
                    if !self.simple
                        && ui
                            .add_enabled(can_pitch, egui::Button::new(t("🎤 Puntuación de prueba")))
                            .on_hover_text(t("Qué puntuación sacaría alguien que cantase exactamente como la voz original. Si sale baja, hay notas que no casan."))
                            .clicked()
                    {
                        self.open_score();
                    }
                    if !self.simple
                        && ui
                            .add_enabled(can_pitch, egui::Button::new(t("Gráfico del tono…")))
                            .on_hover_text(t("Guarda una imagen con la curva de la voz sobre las notas"))
                            .clicked()
                    {
                        self.save_pitch_picture();
                    }
                });
            });
            if self.simple {
                ui.label(RichText::new(t("Modo sencillo: el tempo, el GAP, los ajustes de detección y las demás herramientas están en el modo Avanzado (botón «Avanzado» de la barra de arriba).")).small().color(dim));
                return;
            }
            card(ui, t("⏱ Tempo y GAP"), Some(t("En UltraStar un pulso dura 15/BPM segundos; el GAP es el momento del audio donde cae el pulso 0.")), dim, |ui| {
                self.tempo_grid(ui);
            });
            card(ui, t("⚙ Cómo se detectan las notas"), Some(t("Se usa la próxima vez que pulses «Analizar audio».")), dim, |ui| {
                self.detection_grid(ui);
                egui::CollapsingHeader::new(t("Ajustes avanzados de detección")).default_open(false).show(ui, |ui| {
                    let s = &mut self.settings;
                    ui.checkbox(&mut s.vocal_focus, t("Realzar la voz (centro y frecuencias medias)"));
                    ui.add(egui::Slider::new(&mut s.yin_threshold, 0.05..=0.5).text(t("Tolerancia de tono")));
                    ui.add(egui::Slider::new(&mut s.energy_gate_db, 15.0..=60.0).text(t("Umbral de silencio (dB)")));
                    ui.add(egui::Slider::new(&mut s.min_note_ms, 40.0..=300.0).text(t("Nota mínima (ms)")));
                    ui.add(egui::Slider::new(&mut s.split_semitones, 0.4..=2.0).text(t("Cambio de nota (semitonos)")));
                    ui.add(egui::Slider::new(&mut s.phrase_gap_s, 0.2..=2.0).text(t("Pausa entre frases (s)")));
                    ui.add(egui::Slider::new(&mut s.max_line_notes, 4..=30).text(t("Notas máx. por frase")));
                    ui.horizontal(|ui| {
                        ui.label(t("Rango de voz"));
                        ui.add(egui::DragValue::new(&mut s.min_midi).range(24.0..=80.0).custom_formatter(|v, _| song::midi_name(v as i32)));
                        ui.label(t("a"));
                        ui.add(egui::DragValue::new(&mut s.max_midi).range(40.0..=100.0).custom_formatter(|v, _| song::midi_name(v as i32)));
                    });
                    ui.checkbox(&mut s.fill_small_gaps, t("Unir huecos de 1 pulso"));
                    ui.checkbox(&mut s.golden_long_notes, t("Marcar notas largas como doradas"));
                    if ui.button(t("Restaurar valores")).clicked() {
                        *s = AnalysisSettings::default();
                    }
                });
            });
        });
    }

    /// #BPM, #GAP and a fixed tempo.
    fn tempo_grid(&mut self, ui: &mut egui::Ui) {
        egui::Grid::new("bpm").num_columns(2).spacing([8.0, 6.0]).show(ui, |ui| {
            ui.label("#BPM").on_hover_text(t("En UltraStar un pulso dura 15/BPM segundos"));
            ui.horizontal_wrapped(|ui| {
                ui.add(egui::DragValue::new(&mut self.bpm_edit).speed(0.1).range(10.0..=2000.0).max_decimals(2));
                if (self.bpm_edit - self.song.bpm).abs() > 1e-6 {
                    if ui.small_button(t("aplicar")).on_hover_text(t("Cambia solo el BPM: las notas se desplazan en el tiempo")).clicked() {
                        self.song.bpm = self.bpm_edit;
                        self.dirty = true;
                    }
                    if ui.small_button(t("sin mover notas")).on_hover_text(t("Reescala las notas para que sigan sonando en el mismo momento")).clicked() {
                        let b = self.bpm_edit;
                        self.rescale_bpm(b);
                    }
                }
            });
            ui.end_row();
            ui.label("");
            ui.horizontal_wrapped(|ui| {
                if ui.small_button("×2").on_hover_text(t("Doble resolución, mismas posiciones")).clicked() {
                    let b = self.song.bpm * 2.0;
                    self.rescale_bpm(b);
                }
                if ui.small_button("÷2").clicked() {
                    let b = self.song.bpm / 2.0;
                    self.rescale_bpm(b);
                }
                if ui.small_button(t("👏 Tocar el ritmo")).on_hover_text(t("Pulsa varias veces al ritmo de la música para medir el tempo")).clicked() {
                    let now = Instant::now();
                    if self.tempo_taps.last().map(|t| now.duration_since(*t).as_secs_f64() > 2.0).unwrap_or(false) {
                        self.tempo_taps.clear();
                    }
                    self.tempo_taps.push(now);
                    if self.tempo_taps.len() > 9 {
                        self.tempo_taps.remove(0);
                    }
                    if self.tempo_taps.len() >= 3 {
                        let span = self.tempo_taps.last().unwrap().duration_since(self.tempo_taps[0]).as_secs_f64();
                        let tempo = 60.0 * (self.tempo_taps.len() - 1) as f64 / span;
                        self.tempo_override_val = (tempo * 10.0).round() / 10.0;
                        self.tempo_override_on = true;
                        self.status = tf("Tempo tocado: {}. Pulsa «Analizar audio» para usarlo.", &[format!("{:.1}", tempo)]);
                    }
                }
            });
            ui.end_row();
            let (step, tempo) = super::listen::metronome_step(self.song.bpm);
            if step != 4.0 {
                ui.label("");
                ui.label(RichText::new(tf("metrónomo a {} ppm", &[format!("{tempo:.1}")])).small().color(self.th.dim)).on_hover_text(t(
                    "Este BPM es un múltiplo del ritmo real (muchas canciones lo usan para colocar las notas con más detalle). No hace falta cambiarlo: el metrónomo marca el ritmo real.",
                ));
                ui.end_row();
            }
            ui.label("#GAP (ms)").on_hover_text(t("Momento del audio donde cae el pulso 0"));
            ui.horizontal_wrapped(|ui| {
                if ui.add(egui::DragValue::new(&mut self.song.gap).speed(5.0).range(-10000.0..=600000.0).max_decimals(0)).changed() {
                    self.dirty = true;
                }
                if ui.small_button("−10").clicked() {
                    self.song.gap -= 10.0;
                    self.dirty = true;
                }
                if ui.small_button("+10").clicked() {
                    self.song.gap += 10.0;
                    self.dirty = true;
                }
                if ui
                    .add_enabled(!self.busy(), egui::Button::new(t("🎯 Con la voz")).small())
                    .on_hover_text(t("Escucha dónde canta la voz y mueve el GAP para que las notas caigan justo ahí"))
                    .clicked()
                {
                    self.auto_gap();
                }
            });
            ui.end_row();
            ui.label(t("Tempo fijo"));
            ui.horizontal(|ui| {
                ui.checkbox(&mut self.tempo_override_on, "");
                ui.add_enabled(self.tempo_override_on, egui::DragValue::new(&mut self.tempo_override_val).speed(0.1).range(30.0..=300.0).suffix(t(" ppm")));
            });
            ui.end_row();
        });
    }

    /// Resolution, pitch engine and false-note filter.
    fn detection_grid(&mut self, ui: &mut egui::Ui) {
        egui::Grid::new("detect").num_columns(2).spacing([8.0, 6.0]).show(ui, |ui| {
            ui.label(t("Resolución"));
            ui.vertical(|ui| {
                let before = self.settings.bpm_multiplier;
                egui::ComboBox::from_id_salt("res_combo").selected_text(resolution_label(self.settings.bpm_multiplier)).show_ui(ui, |ui| {
                    for m in [1.0, 2.0, 4.0, 8.0] {
                        ui.selectable_value(&mut self.settings.bpm_multiplier, m, resolution_label(m));
                    }
                });
                if self.settings.bpm_multiplier != before {
                    self.config.set("resolucion", self.settings.bpm_multiplier);
                    self.config.save();
                }
                let m = self.settings.bpm_multiplier;
                let hint = if m <= 1.0 {
                    t("El #BPM del texto es el tempo de la canción (80 BPM = #BPM:80). Las notas solo pueden caer cada semicorchea.").to_string()
                } else {
                    tf("Una canción a 80 BPM se guarda con #BPM:{} en el texto: suena igual, pero las notas se colocan con más precisión.", &[format!("{}", 80.0 * m)])
                };
                ui.label(RichText::new(hint).small().color(self.th.dim));
                if m >= 8.0 {
                    ui.label(RichText::new(t("×8 apenas se nota frente a ×4: solo hace los números más grandes.")).small().color(crate::theme::warn()));
                }
            });
            ui.end_row();
            ui.label(t("Detección de tono"));
            ui.vertical(|ui| {
                let name = |k: &str| match k {
                    "tiny" => t("IA rápida (CREPE tiny)"),
                    "full" => t("IA precisa (CREPE full)"),
                    "rmvpe" => t("IA para canto (RMVPE)"),
                    _ => t("Integrada (rápida)"),
                };
                let before = self.pitch_engine.clone();
                egui::ComboBox::from_id_salt("pitch_engine")
                    .selected_text(name(&self.pitch_engine))
                    .show_ui(ui, |ui| {
                        for k in ["integrado", "tiny", "full", "rmvpe"] {
                            let ok = match k {
                                "integrado" => true,
                                "rmvpe" => self.has_rmvpe,
                                _ => self.has_crepe,
                            };
                            ui.add_enabled_ui(ok, |ui| {
                                ui.selectable_value(&mut self.pitch_engine, k.to_string(), name(k));
                            });
                        }
                    })
                    .response
                    .on_hover_text(t("CREPE y RMVPE son IAs que siguen el tono de la voz mejor que la detección integrada, sobre todo con música de fondo. CREPE «tiny» es rápida y «full» precisa pero lenta sin tarjeta gráfica. RMVPE está entrenada con canto: suele acertar más con voces que cantan y aguanta mejor los restos de instrumentos. Se usa al analizar."));
                if self.pitch_engine != before {
                    self.save_config();
                }
                if !self.has_crepe || !self.has_rmvpe {
                    let txt = if self.has_crepe { t("Instalar RMVPE…") } else if self.has_rmvpe { t("Instalar CREPE…") } else { t("Instalar CREPE o RMVPE…") };
                    if ui.add_enabled(!self.busy(), egui::Button::new(txt).small()).clicked() {
                        self.show_tools = true;
                    }
                }
            });
            ui.end_row();
            ui.label(t("Filtro de notas falsas"));
            let r = ui
                .add(egui::Slider::new(&mut self.settings.strictness, 0.0..=1.0).show_value(true).custom_formatter(|v, _| {
                    if v <= 0.01 {
                        t("Apagado").to_string()
                    } else if v < 0.3 {
                        t("Suave").to_string()
                    } else if v < 0.65 {
                        t("Normal").to_string()
                    } else {
                        t("Estricto").to_string()
                    }
                }))
                .on_hover_text(t("Súbelo si salen notas donde no se canta (respiraciones, instrumentos, ruido). Bájalo si faltan notas. Se aplica al momento, sin volver a analizar."));
            if r.drag_stopped() || (r.changed() && !r.dragged()) {
                self.save_config();
                if self.analysis.is_some() && !self.busy() {
                    self.requantize();
                }
            }
            ui.end_row();
        });
    }

    fn section_lyrics(&mut self, ui: &mut egui::Ui) {
        let dim = self.th.dim;
        Self::header("3", t("Letra"), true).show(ui, |ui| {
            card(ui, t("📝 Texto de la letra"), None, dim, |ui| {
                // how to write it: every sign the box understands, with an example
                egui::CollapsingHeader::new(RichText::new(t("Cómo se escribe")).small().strong()).id_salt("lyrics_syntax").default_open(true).show(ui, |ui| {
                    egui::Grid::new("lyrics_syntax_grid").num_columns(2).spacing([10.0, 6.0]).show(ui, |ui| {
                        let rows: [(&str, &str); 6] = [
                            ("La no-che\nnos cu-bri-rá", t("Cada línea es una frase: lo que sale junto en la pantalla del juego (aquí, 2 frases)")),
                            ("can-ción\ncan·ción", t("El guion «-» o el punto «·» separan sílabas: cada sílaba va en una nota (can-ción = 2 notas; «La no-che» = 3)")),
                            ("de_a", t("El guion bajo junta palabras en una sola nota (sinalefa); se canta «de a»")),
                            ("vo-lar ~ ~", t("Cada ~ es una nota más para la sílaba de antes (un «laaa» con varios tonos)")),
                            ("tiem-po_a ~", t("Se pueden mezclar: «tiem», «po a» y una nota más para «po a»")),
                            (t("(línea vacía)"), t("Separa estrofas para leer mejor; el juego no la ve")),
                        ];
                        for (ex, what) in rows {
                            ui.label(RichText::new(ex).monospace().small().color(self.th.accent));
                            // the explanation wraps to the width of the panel instead of being cut off
                            let room = (ui.available_width() - 4.0).max(120.0);
                            ui.with_layout(egui::Layout::top_down(egui::Align::Min), |ui| {
                                ui.set_max_width(room);
                                ui.add(egui::Label::new(RichText::new(what).small().color(dim)).wrap());
                            });
                            ui.end_row();
                        }
                    });
                });
                // a long text scrolls inside its own box instead of taking the whole panel
                egui::Frame::new()
                    .fill(ui.visuals().extreme_bg_color)
                    .inner_margin(egui::Margin::same(4))
                    .stroke(ui.visuals().widgets.inactive.bg_stroke)
                    .corner_radius(4.0)
                    .show(ui, |ui| {
                        egui::ScrollArea::vertical().id_salt("lyrics_scroll").max_height(self.lyrics_box_h).auto_shrink([false, true]).show(ui, |ui| {
                            self.lyrics_box(ui);
                        });
                    });
                // drag handle to make the box taller or shorter
                let (r, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 8.0), Sense::drag());
                let c = if resp.hovered() || resp.dragged() { self.th.accent } else { dim.linear_multiply(0.6) };
                ui.painter().line_segment([r.center() - Vec2::new(18.0, 0.0), r.center() + Vec2::new(18.0, 0.0)], egui::Stroke::new(2.0_f32, c));
                if resp.hovered() || resp.dragged() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeVertical);
                }
                if resp.dragged() {
                    self.lyrics_box_h = (self.lyrics_box_h + resp.drag_delta().y).clamp(80.0, 900.0);
                }
                let syl = self.tap_syllables().len();
                let notes = self.player_note_indices().len();
                ui.colored_label(if syl == notes { RAP } else { crate::theme::warn() }, tf("{} sílabas · {} notas", &[(syl).to_string(), (notes).to_string()]));
                self.pending_lyrics_ui(ui);
                self.glued_words_ui(ui);
                self.romanize_ui(ui);
                ui.horizontal_wrapped(|ui| {
                    ui.label(t("Sílabas en"));
                    let name = |l: SyllableLang| match l {
                        SyllableLang::Spanish => t("Español"),
                        SyllableLang::English => t("Inglés"),
                        SyllableLang::Words => t("Por palabras"),
                    };
                    egui::ComboBox::from_id_salt("syl").selected_text(name(self.syl_lang)).show_ui(ui, |ui| {
                        for l in [SyllableLang::Spanish, SyllableLang::English, SyllableLang::Words] {
                            ui.selectable_value(&mut self.syl_lang, l, name(l));
                        }
                    });
                    if ui.button(t("✂ Separar sílabas")).clicked() {
                        self.push_undo();
                        self.lyrics = song::hyphenate_text(&self.lyrics, self.syl_lang);
                    }
                    if ui
                        .button(t("✂‿ Separar y juntar sinalefas"))
                        .on_hover_text(t("Separa las sílabas y une con «_» las palabras que se cantan en una sola nota: una que acaba en vocal con la siguiente que empieza por vocal (vuel-ve_a, que_el, la_ho-ra). Pensado para el español; revisa el resultado y deshazlo con Ctrl+Z si no te convence."))
                        .clicked()
                    {
                        self.push_undo();
                        let before = self.lyrics.matches('_').count();
                        self.lyrics = song::join_sinalefas(&song::hyphenate_text(&self.lyrics, self.syl_lang));
                        let n = self.lyrics.matches('_').count().saturating_sub(before);
                        self.status = tf("Sílabas separadas · {} sinalefas juntas con «_»", &[n.to_string()]);
                    }
                });
                ui.horizontal_wrapped(|ui| {
                    if ui.add(egui::Button::new(RichText::new(t("Poner letra en las notas")).strong()).fill(self.th.accent.linear_multiply(0.45))).clicked() {
                        self.assign_lyrics(true);
                    }
                    if ui.button(t("⟲ Leer de las notas")).clicked() {
                        self.lyrics = song::lyrics_from_notes(&self.song, self.active_player);
                    }
                });
                if ui.checkbox(&mut self.lyrics_jump, t("Al pulsar una línea de la caja, ir a ella en el mapa")).on_hover_text(t("El mapa y la línea de reproducción van a la frase de esa línea; con el mapa dividido va la última vista que pulsaste (la del borde de color)")).changed() {
                    self.save_config();
                }
                ui.checkbox(&mut self.lyrics_follow, t("Rehacer la caja al cambiar las notas en el mapa"))
                    .on_hover_text(t("Si cambias sílabas, unes, borras o partes notas en el mapa, la caja vuelve a escribirse con lo que dicen las notas"));
                ui.checkbox(&mut self.lyrics_live, t("Aplicar al momento lo que cambies en una línea"))
                    .on_hover_text(t("Al escribir en una línea de la caja, su frase de notas cambia a la vez (una sílaba por nota). Solo funciona si la caja tiene una línea por frase."));
                let (box_lines, phrases) = self.lyric_lines_match();
                if self.lyrics_live && box_lines != phrases && box_lines > 0 {
                    ui.label(RichText::new(tf("La caja tiene {} líneas y las notas {} frases: hasta que coincidan, usa «Poner letra en las notas».", &[box_lines.to_string(), phrases.to_string()])).small().color(crate::theme::warn()));
                }
                let marked = self.lyrics_sel.as_ref().map(|s| song::syllables_from_hyphenated(s).iter().map(std::vec::Vec::len).sum::<usize>()).unwrap_or(0);
                let tip = t("Marca un trozo de la letra en la caja y pulsa aquí: sus sílabas van a las notas seleccionadas (o, si no hay, desde la nota donde estás). El resto de la canción no cambia");
                if ui.add_enabled(marked > 0, egui::Button::new(t("✏ Poner solo lo marcado"))).on_hover_text(tip).on_disabled_hover_text(tip).clicked() {
                    self.assign_marked_lyrics();
                }
                let tip = t("Marca en la caja las líneas de un estribillo ya ajustado y pulsa aquí: se copian con sus notas encima de otro sitio donde se repite");
                if ui.add_enabled(self.lyrics_sel_lines.is_some(), egui::Button::new(t("🔁 Clonar estas líneas en otro sitio…"))).on_hover_text(tip).on_disabled_hover_text(tip).clicked() {
                    self.open_clone();
                }
                {
                    let n = self.sel_vec().into_iter().filter(|&i| self.song.notes[i].player == self.active_player).count();
                    let info = if marked == 0 {
                        t("Marca un trozo de la letra para ponerlo solo en algunas notas").to_string()
                    } else if n > 0 {
                        tf("{} sílabas marcadas → {} notas seleccionadas", &[marked.to_string(), n.to_string()])
                    } else {
                        tf("{} sílabas marcadas → desde la nota donde estás", &[marked.to_string()])
                    };
                    ui.label(RichText::new(info).small().color(if marked > 0 && n > 0 && n != marked { crate::theme::warn() } else { dim }));
                }
                ui.checkbox(&mut self.auto_assign, t("Poner la letra automáticamente tras analizar"));
            });
            card(ui, t("🎤 Reconocer la letra del audio"), Some(t("Whisper escucha la voz y escribe lo que se canta; WhisperX además sabe el momento de cada palabra.")), dim, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.label(t("Modelo"));
                    egui::ComboBox::from_id_salt("wm").selected_text(self.whisper_model.clone()).show_ui(ui, |ui| {
                        for m in ["tiny", "base", "small", "medium", "large-v3", "turbo"] {
                            ui.selectable_value(&mut self.whisper_model, m.to_string(), m);
                        }
                    });
                    let can = self.can_transcribe() && !self.busy() && self.audio.is_some();
                    if ui
                        .add_enabled(can, egui::Button::new(RichText::new(t("Transcribir")).strong()).fill(self.th.accent.linear_multiply(0.45)))
                        .on_hover_text(t("Usa la voz aislada si la hay; el idioma es el de «Datos de la canción»"))
                        .clicked()
                    {
                        self.save_config();
                        self.start_whisper();
                    }
                });
                if !self.simple {
                    ui.horizontal_wrapped(|ui| {
                        let r = ui
                            .add_enabled(self.has_whisperx, egui::Checkbox::new(&mut self.use_whisperx, t("Usar WhisperX (cada palabra en su momento exacto)")))
                            .on_hover_text(t("WhisperX alinea cada palabra con la voz: la letra cae mucho mejor en las notas. Usa los mismos modelos que Whisper."));
                        if r.changed() {
                            self.save_config();
                        }
                        if !self.has_whisperx && ui.add_enabled(!self.busy(), egui::Button::new(t("Instalar WhisperX…")).small()).clicked() {
                            self.show_tools = true;
                        }
                    });
                }
                if !self.can_transcribe() {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new(t("Whisper no está instalado.")).color(dim));
                        if ui.add_enabled(!self.busy(), egui::Button::new(t("Instalar herramientas de IA…"))).clicked() {
                            self.show_tools = true;
                        }
                    });
                }
                if !self.whisper_words.is_empty() {
                    ui.separator();
                    ui.horizontal_wrapped(|ui| {
                        if ui.button(t("Colocar la letra por tiempos")).on_hover_text(t("Usa el momento en que se canta cada palabra")).clicked() {
                            self.assign_by_time();
                        }
                        if ui
                            .add_enabled(!self.busy(), egui::Button::new(t("🎯 Ajustar las palabras a la voz")))
                            .on_hover_text(t("Whisper y WhisperX a veces colocan una frase segundos antes o después (sobre todo tras una introducción de música). Esto mueve cada frase a donde la voz canta de verdad, según la voz del audio y las notas."))
                            .clicked()
                        {
                            self.fit_words_to_voice();
                        }
                        if self.words_before_fit.is_some() && ui.small_button(t("↩ Deshacer el ajuste")).clicked() {
                            self.undo_fit_words();
                        }
                    });
                    if !self.simple
                        && ui
                            .checkbox(&mut self.show_words, t("Ver las palabras sobre la onda"))
                            .on_hover_text(t("Las palabras que reconoció Whisper, en el momento en que se cantan. Se guardan con el proyecto."))
                            .changed()
                    {
                        self.save_config();
                    }
                }
            });
            card(ui, t("🔎 Buscar y revisar"), None, dim, |ui| {
                ui.horizontal_wrapped(|ui| {
                    if ui
                        .add_enabled(!self.busy(), egui::Button::new(t("🌐 Buscar letra sincronizada en internet…")))
                        .on_hover_text(t("Busca la letra en LRCLIB; si trae tiempos, se coloca sola en las notas"))
                        .clicked()
                    {
                        self.open_lrc();
                    }
                    if ui
                        .add_enabled(!self.busy() && !self.song.notes.is_empty(), egui::Button::new(t("🔤 Revisar ortografía")))
                        .on_hover_text(t("Marca las palabras de la letra que no están en el diccionario del idioma de la canción"))
                        .clicked()
                    {
                        self.open_spelling();
                    }
                    let has_text = self.song.notes.iter().any(|n| n.player == self.active_player && !n.text.trim().is_empty() && !n.is_hold());
                    let tip = if self.whisper_words.is_empty() {
                        t("Primero transcribe con Whisper (o busca la letra sincronizada): así se sabe qué se oye y cuándo")
                    } else {
                        t("Compara la letra de las notas con lo que se oye: palabras fuera de sitio o que no se cantan ahí")
                    };
                    if ui
                        .add_enabled(has_text && !self.whisper_words.is_empty(), egui::Button::new(t("🔎 ¿Casa la letra con lo que se oye?")))
                        .on_hover_text(tip)
                        .on_disabled_hover_text(tip)
                        .clicked()
                    {
                        self.open_lyrics_check();
                    }
                });
            });
        });
    }

    fn section_song(&mut self, ui: &mut egui::Ui) {
        let dim = self.th.dim;
        Self::header("4", t("Datos de la canción"), false).show(ui, |ui| {
            let mut changed = false;
            // the genres, editions… already used in the songs, to choose one or write a new one
            let known: Vec<&crate::project::SongEntry> = self.library_list.iter().flatten().chain(self.game.source_list.iter().flatten()).chain(self.manager.rows.iter().map(|r| &r.e)).collect();
            let choices = |f: usize| super::manager::values_of(known.iter().copied(), f);
            let (genres, editions, creators) = (choices(4), choices(3), choices(6));
            // the languages are written to the file in English
            let mut langs: Vec<String> = ["Spanish", "English", "Portuguese", "French", "German", "Italian", "Catalan", "Japanese", "Korean"].iter().map(std::string::ToString::to_string).collect();
            for l in choices(2) {
                if !langs.iter().any(|x| x.eq_ignore_ascii_case(&l)) {
                    langs.push(l);
                }
            }
            card(ui, t("📋 Datos"), Some(t("Con «▾» eliges uno de los que ya usan tus canciones; si no está, escríbelo y se añade.")), dim, |ui| {
                let s = &mut self.song;
                egui::Grid::new("meta").num_columns(2).spacing([8.0, 6.0]).show(ui, |ui| {
                    let w = (ui.available_width() - 40.0).max(120.0);
                    let mut row = |ui: &mut egui::Ui, label: &str, v: &mut String| {
                        ui.label(label);
                        changed |= ui.add(egui::TextEdit::singleline(v).desired_width(f32::INFINITY)).changed();
                        ui.end_row();
                    };
                    row(ui, t("Título"), &mut s.title);
                    row(ui, t("Artista"), &mut s.artist);
                    row(ui, t("Año"), &mut s.year);
                    row(ui, t("Archivo de audio"), &mut s.audio_file);
                    for (label, v, opts, id) in [(t("Género"), &mut s.genre, &genres, "meta_genre"), (t("Edición"), &mut s.edition, &editions, "meta_edition"), (t("Idioma"), &mut s.language, &langs, "meta_lang"), (t("Autor del txt"), &mut s.creator, &creators, "meta_creator")] {
                        ui.label(label);
                        changed |= super::manager::text_with_choices(ui, id, v, opts, w, "");
                        ui.end_row();
                    }
                });
            });
            card(
                ui,
                t("⏱ Tiempos de la canción"),
                Some(t("Pon la reproducción donde quieras (clic en la onda o en la regla) y pulsa «📍 Aquí» para usar ese momento.")),
                dim,
                |ui| self.timing_block(ui),
            );
            card(ui, t("👥 Dueto"), None, dim, |ui| {
                let mut duet = self.song.duet;
                let mut duet_changed = false;
                ui.horizontal_wrapped(|ui| {
                    duet_changed = ui.checkbox(&mut duet, t("Dueto (dos cantantes)")).changed();
                    if ui.small_button(t("👥 Desde dos pistas…")).on_hover_text(t("Saca las notas de cada cantante de su propia pista de voz")).clicked() {
                        self.duet.show = true;
                    }
                });
                if duet_changed {
                    self.song.duet = duet;
                    changed = true;
                    if !duet {
                        for n in self.song.notes.iter_mut() {
                            n.player = 0;
                        }
                        self.active_player = 0;
                    }
                }
                if self.song.duet {
                    ui.horizontal(|ui| {
                        ui.add(egui::TextEdit::singleline(&mut self.song.p1_name).desired_width(120.0));
                        ui.add(egui::TextEdit::singleline(&mut self.song.p2_name).desired_width(120.0));
                    });
                    ui.horizontal(|ui| {
                        ui.label(t("Editando:"));
                        if ui.selectable_label(self.active_player == 0, RichText::new(t("Cantante 1")).color(NOTE_BLUE)).clicked() {
                            self.active_player = 0;
                            self.selected.clear();
                        }
                        if ui.selectable_label(self.active_player == 1, RichText::new(t("Cantante 2")).color(NOTE_P2)).clicked() {
                            self.active_player = 1;
                            self.selected.clear();
                        }
                    });
                    ui.label(RichText::new(t("Al analizar se generan las notas del cantante que estás editando.")).small().color(dim));
                }
            });
            if changed {
                self.dirty = true;
            }
            card(ui, t("🖼 Portada, fondo y vídeo"), None, dim, |ui| {
                egui::Grid::new("media").num_columns(2).spacing([8.0, 6.0]).show(ui, |ui| {
                    for (which, label) in [(0u8, t("Portada…")), (1, t("Fondo…")), (2, t("Vídeo…"))] {
                        if ui.button(label).clicked() {
                            self.pick_media(which);
                        }
                        let v = match which {
                            0 => &self.song.cover,
                            1 => &self.song.background,
                            _ => &self.song.video,
                        };
                        ui.add(egui::Label::new(RichText::new(if v.is_empty() { t("—") } else { v.as_str() }).color(dim)).truncate());
                        ui.end_row();
                    }
                    if !self.song.video.is_empty() {
                        ui.label(t("Desfase del vídeo (s)"));
                        if ui
                            .add(egui::DragValue::new(&mut self.song.video_gap).speed(0.01))
                            .on_hover_text(t("#VIDEOGAP: segundos que se adelanta o retrasa el vídeo respecto al audio"))
                            .changed()
                        {
                            self.dirty = true;
                        }
                        ui.end_row();
                        ui.label("");
                        self.auto_video_gap_button(ui);
                        ui.end_row();
                    }
                });
            });
        });
    }

    fn section_export(&mut self, ui: &mut egui::Ui) {
        let dim = self.th.dim;
        Self::header("5", t("Guardar"), true).show(ui, |ui| {
            card(ui, t("💾 Guardar el archivo"), None, dim, |ui| {
                ui.horizontal(|ui| {
                    ui.label(t("Formato"));
                    ui.selectable_value(&mut self.format, FormatVersion::Classic, t("Clásico (compatible)"));
                    ui.selectable_value(&mut self.format, FormatVersion::V110, "1.1.0");
                });
                ui.horizontal_wrapped(|ui| {
                    if ui.add(egui::Button::new(RichText::new(t("💾 Guardar .txt")).strong()).fill(self.th.accent.linear_multiply(0.45))).clicked() {
                        self.save_txt(false);
                    }
                    if ui.button(t("Guardar como…")).clicked() {
                        self.save_txt(true);
                    }
                    if ui.button(t("Exportar carpeta")).on_hover_text(t("Crea «Artista - Título» con el txt, el audio y las imágenes")).clicked() {
                        self.export_folder();
                    }
                    if !self.simple && ui.button(t("Exportar MIDI")).clicked() {
                        self.export_midi();
                    }
                    if ui.button(t("Copiar txt")).clicked() {
                        ui.ctx().copy_text(self.song.to_txt(self.format));
                        self.status = t("Texto UltraStar copiado al portapapeles").into();
                    }
                });
                if let Some(p) = &self.txt_path {
                    ui.label(RichText::new(p.display().to_string()).small().color(dim));
                }
                self.checks_line(ui);
            });
            card(ui, t("🎤 Cantarla en UltraStar"), None, dim, |ui| {
                ui.horizontal_wrapped(|ui| {
                    if ui
                        .add(egui::Button::new(RichText::new(t("🎤 Enviar a UltraStar")).strong()).fill(self.th.accent.linear_multiply(0.5)))
                        .on_hover_text(t("Copia la canción (txt, audio, vídeo e imágenes) a la carpeta de canciones de UltraStar"))
                        .clicked()
                    {
                        self.send_to_ultrastar();
                    }
                    if ui.button(t("⛶ Vista previa")).clicked() {
                        let ctx = ui.ctx().clone();
                        self.enter_preview(&ctx);
                    }
                });
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(self.ultrastar_dir_label()).small().color(dim));
                    if ui.small_button(t("Cambiar…")).clicked() {
                        self.choose_ultrastar_dir();
                    }
                });
            });
            egui::CollapsingHeader::new(t("Ver el archivo .txt")).default_open(false).show(ui, |ui| {
                let mut t = self.song.to_txt(self.format);
                egui::ScrollArea::vertical().max_height(260.0).show(ui, |ui| {
                    ui.add(egui::TextEdit::multiline(&mut t).font(egui::TextStyle::Monospace).desired_width(f32::INFINITY).interactive(false));
                });
            });
        });
    }

    pub(super) fn right_panel(&mut self, ctx: &egui::Context) {
        egui::SidePanel::right("right").resizable(true).default_width(250.0).min_width(220.0).show(ctx, |ui| {
            let r = ui.max_rect();
            self.anchor("right", r);
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                if !self.simple {
                    self.mixer_panel(ui);
                }
                ui.heading(t("Nota"));
                let sel = self.sel_vec();
                if sel.len() != 1 || self.inspector_undo_for != sel.first().cloned() {
                    self.inspector_undo_for = None;
                }
                if sel.is_empty() {
                    ui.label(
                        RichText::new(t("Haz clic en una nota para editarla.\nDoble clic en un hueco crea una nota.\nArrastra en vacío para seleccionar varias."))
                            .color(self.th.dim),
                    );
                } else if sel.len() == 1 {
                    let i = sel[0];
                    let before = self.song.notes[i].clone();
                    let mut n = before.clone();
                    egui::Grid::new("note").num_columns(2).show(ui, |ui| {
                        ui.label(t("Sílaba"));
                        ui.add(egui::TextEdit::singleline(&mut n.text).desired_width(120.0));
                        ui.end_row();
                        ui.label(t("Tipo"));
                        egui::ComboBox::from_id_salt("kind").selected_text(n.kind.label()).show_ui(ui, |ui| {
                            for k in NoteKind::ALL {
                                ui.selectable_value(&mut n.kind, k, k.label());
                            }
                        });
                        ui.end_row();
                        ui.label(t("Tono"));
                        ui.horizontal(|ui| {
                            ui.add(egui::DragValue::new(&mut n.pitch).range(-48..=48));
                            ui.label(RichText::new(song::midi_name(n.pitch + 60)).strong());
                        });
                        ui.end_row();
                        ui.label(t("Inicio (pulso)"));
                        ui.add(egui::DragValue::new(&mut n.start));
                        ui.end_row();
                        ui.label(t("Duración"));
                        ui.add(egui::DragValue::new(&mut n.len).range(1..=10000));
                        ui.end_row();
                        ui.label(t("Tiempo"));
                        ui.label(format!(
                            "{} – {}",
                            fmt_time(self.song.beat_to_sec(n.start as f64)),
                            fmt_time(self.song.beat_to_sec(n.end() as f64))
                        ));
                        ui.end_row();
                        ui.label(t("Fin de frase"));
                        ui.checkbox(&mut n.line_break_after, "");
                        ui.end_row();
                        if self.song.duet {
                            ui.label(t("Cantante"));
                            ui.horizontal(|ui| {
                                ui.selectable_value(&mut n.player, 0, "1");
                                ui.selectable_value(&mut n.player, 1, "2");
                            });
                            ui.end_row();
                        }
                    });
                    ui.horizontal(|ui| {
                        if ui.small_button(t("fin de palabra")).on_hover_text(t("Añade el espacio que separa palabras")).clicked() && !n.text.ends_with(' ') {
                            n.text.push(' ');
                        }
                        if ui.small_button("~").on_hover_text(t("Continúa la sílaba anterior")).clicked() {
                            n.text = "~".into();
                        }
                    });
                    if n != before {
                        // coalesce typing into one undo step per note
                        if self.inspector_undo_for != Some(i) {
                            self.push_undo();
                            self.inspector_undo_for = Some(i);
                        }
                        self.dirty = true;
                        let moved = n.start != before.start || n.player != before.player;
                        self.song.notes[i] = n;
                        if moved {
                            self.resort_keep_selection();
                        }
                    }
                } else {
                    ui.label(tf("{} notas seleccionadas", &[(sel.len()).to_string()]));
                }
                if sel.len() == 1 && self.silent_set().contains(&sel[0]) {
                    if let Some(why) = self.silent_reason(sel[0]) {
                        ui.add_space(4.0);
                        egui::Frame::new().fill(Color32::from_rgba_unmultiplied(225, 35, 35, 40)).inner_margin(6.0).corner_radius(4.0).show(ui, |ui| {
                            ui.label(RichText::new(t("🔴 Nota sin voz")).strong().color(Color32::from_rgb(235, 80, 80)));
                            ui.label(RichText::new(why).small());
                        });
                    }
                }
                if !sel.is_empty() {
                    ui.add_space(4.0);
                    ui.horizontal_wrapped(|ui| {
                        if ui
                            .button(RichText::new(t("🎯 Ajustar a la voz (A)")).strong())
                            .on_hover_text(t("Alarga, acorta o mueve la nota para que cubra justo lo que canta la voz"))
                            .clicked()
                        {
                            self.fit_selected_to_voice();
                        }
                        if !self.simple && ui.button(t("Frase +8va")).on_hover_text(t("Sube una octava toda la frase de esta nota")).clicked() {
                            self.phrase_octave(1);
                        }
                        if !self.simple && ui.button(t("Frase −8va")).on_hover_text(t("Baja una octava toda la frase de esta nota")).clicked() {
                            self.phrase_octave(-1);
                        }
                        if !self.simple && sel.len() > 1 && ui.button(t("Juntar vibrato")).on_hover_text(t("Une en una sola nota las notas seguidas del mismo tono sin sílaba propia")).clicked() {
                            self.join_vibrato();
                        }
                    });
                    ui.horizontal_wrapped(|ui| {
                        if ui.button(t("Dorada (G)")).clicked() {
                            self.set_kind(NoteKind::Golden);
                        }
                        if !self.simple && ui.button(t("Libre (F)")).clicked() {
                            self.set_kind(NoteKind::Freestyle);
                        }
                        if !self.simple && ui.button(t("Rap (R)")).clicked() {
                            self.set_kind(NoteKind::Rap);
                        }
                        if !self.simple && ui.button(t("Normal (N)")).clicked() {
                            self.set_kind(NoteKind::Normal);
                        }
                        if ui.button(t("Fin de frase (L)")).clicked() {
                            self.toggle_break();
                        }
                        if ui.button(t("Dividir (S)")).on_hover_text(t("Parte la nota en dos mitades")).clicked() {
                            self.split_selected();
                        }
                        let playhead = self.song.sec_to_beat(self.player.position()).round() as i32;
                        let can_cut = sel.len() == 1 && {
                            let n = &self.song.notes[sel[0]];
                            playhead > n.start && playhead < n.end()
                        };
                        if ui
                            .add_enabled(can_cut, egui::Button::new(t("✂ Cortar aquí (K)")))
                            .on_hover_text(t("Parte la nota justo en la posición de reproducción (la línea rosa)"))
                            .clicked()
                        {
                            self.cut_at_playhead();
                        }
                        let merge_tip = if sel.len() == 1 { t("Une esta nota con la siguiente; las sílabas se juntan") } else { t("Une las notas seleccionadas en una; las sílabas se juntan") };
                        if ui.button(t("Unir (M)")).on_hover_text(merge_tip).clicked() {
                            self.merge_selected();
                        }
                        if ui.button(t("Tono del audio (P)")).clicked() {
                            self.repitch(true);
                        }
                        if ui.button(RichText::new(t("Borrar")).color(self.th.accent)).clicked() {
                            self.delete_selected();
                        }
                    });
                    self.lyric_tools(ui);
                }
                self.compare_panel(ui);
                self.review_panel(ui);
                self.tips_panel(ui);
                if !self.simple {
                    self.phrase_review_panel(ui);
                }
                if self.simple {
                    return;
                }
                ui.separator();
                ui.heading(t("Resumen"));
                let notes = &self.song.notes;
                let lines = self.song.lines(0).len() + if self.song.duet { self.song.lines(1).len() } else { 0 };
                let golden: i32 = notes.iter().filter(|n| matches!(n.kind, NoteKind::Golden | NoteKind::RapGolden)).map(|n| n.len).sum();
                let total = notes.iter().map(|n| n.len).sum::<i32>().max(1);
                egui::Grid::new("stats").num_columns(2).show(ui, |ui| {
                    ui.label(t("Notas"));
                    ui.label(notes.len().to_string());
                    ui.end_row();
                    ui.label(t("Frases"));
                    ui.label(lines.to_string());
                    ui.end_row();
                    ui.label(t("Doradas"));
                    ui.label(tf("{}% de los pulsos", &[format!("{:.0}", 100.0 * golden as f32 / total as f32)]));
                    ui.end_row();
                    if let (Some(lo), Some(hi)) = (notes.iter().map(|n| n.pitch).min(), notes.iter().map(|n| n.pitch).max()) {
                        ui.label(t("Rango"));
                        ui.label(format!("{} – {}", song::midi_name(lo + 60), song::midi_name(hi + 60)));
                        ui.end_row();
                    }
                    ui.label(t("BPM / GAP"));
                    ui.label(format!("{:.2} / {} ms", self.song.bpm, self.song.gap));
                    ui.end_row();
                });
                ui.separator();
                ui.heading(t("Colores"));
                for (c, t) in [
                    (NOTE_BLUE, t("Normal")),
                    (GOLD, t("Dorada (más puntos)")),
                    (FREE, t("Libre (sin puntuar)")),
                    (RAP, t("Rap")),
                    (RAPG, t("Rap dorado")),
                    (PITCH_CURVE, t("Tono detectado en el audio")),
                ] {
                    ui.horizontal(|ui| {
                        let (r, _) = ui.allocate_exact_size(Vec2::new(18.0, 10.0), Sense::hover());
                        ui.painter().rect_filled(r, 3.0, c);
                        ui.label(t);
                    });
                }
                self.inst_ghosts_legend(ui);
            });
        });
    }

    /// Apply the saved interface size once, and remember it when it is changed with Ctrl + / Ctrl −.
    pub(super) fn ui_zoom_tick(&mut self, ctx: &egui::Context) {
        if self.screenshot.is_some() {
            return;
        }
        if !self.ui_zoom_applied {
            self.ui_zoom_applied = true;
            ctx.set_zoom_factor(self.ui_zoom);
            return;
        }
        // a few frames in (the screen's size is known by then): a window that doesn't fit on
        // the screen (a TV with big scaling in Windows…) fills it instead, and on a first start
        // the interface gets smaller if the screen is small
        if self.fit_check > 0 {
            self.fit_check -= 1;
            ctx.request_repaint();
            if self.fit_check == 0 {
                let (mon, inner) = ctx.input(|i| (i.viewport().monitor_size, i.viewport().inner_rect));
                if let (Some(mon), Some(inner)) = (mon, inner) {
                    if mon.x > 100.0 && mon.y > 100.0 && (inner.width() > mon.x * 0.98 || inner.height() > mon.y * 0.92) {
                        if self.ui_zoom_auto && mon.y < 860.0 {
                            let z = (self.ui_zoom * mon.y / 860.0).clamp(0.6, 1.0);
                            self.ui_zoom = (z * 10.0).floor() / 10.0;
                            ctx.set_zoom_factor(self.ui_zoom);
                        }
                        ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(true));
                    }
                }
            }
        }
        let z = ctx.zoom_factor();
        if (z - self.ui_zoom).abs() > 0.001 {
            self.ui_zoom = z;
            self.save_config();
        }
    }

    pub(super) fn karaoke_strip(&mut self, ui: &mut egui::Ui) {
        let beat = self.song.sec_to_beat(self.player.position());
        let lines = self.song.lines(self.active_player);
        let cur = self.song.line_at(&lines, beat);
        egui::Frame::new().fill(self.th.karaoke_bg).inner_margin(egui::Margin::symmetric(14, 6)).show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            for (k, li) in [cur, cur + 1].iter().enumerate() {
                let size = if k == 0 { 22.0 } else { 16.0 };
                let Some(line) = lines.get(*li) else {
                    ui.label(RichText::new(" ").size(size));
                    continue;
                };
                if k == 0 {
                    // painted by hand so the syllable being sung can fill with colour and grow
                    let (rect, _) = ui.allocate_exact_size(egui::Vec2::new(ui.available_width(), size * 1.5), Sense::hover());
                    let p = ui.painter_at(rect.expand2(egui::Vec2::new(0.0, 6.0)));
                    self.paint_lyric_line(ui, &p, line, beat, size, rect.min.x, rect.center().y, false, [GOLD, self.th.accent, Color32::WHITE], false);
                    continue;
                }
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 0.0;
                    for &i in line {
                        let n = &self.song.notes[i];
                        let t = if n.is_hold() { String::new() } else { n.text.replace(' ', "\u{00a0}") };
                        let color = if k > 0 {
                            Color32::from_gray(120)
                        } else if (n.start as f64) <= beat && beat < n.end() as f64 {
                            self.th.accent
                        } else if (n.end() as f64) <= beat {
                            GOLD
                        } else {
                            Color32::WHITE
                        };
                        let mut rt = RichText::new(t).size(size).color(color);
                        if matches!(n.kind, NoteKind::Golden | NoteKind::RapGolden) {
                            rt = rt.strong();
                        }
                        if n.kind == NoteKind::Freestyle {
                            rt = rt.italics();
                        }
                        ui.label(rt);
                    }
                });
            }
        });
    }

    pub(super) fn tools_window(&mut self, ctx: &egui::Context) {
        let mut open = self.show_tools;
        Win::new(t("Herramientas de IA local y dependencias")).open(&mut open).default_width(560.0).show(ctx, |ui| {
            ui.label(t("Todas las IAs funcionan en tu ordenador y se instalan dentro de la carpeta de la aplicación, sin tocar el resto del sistema. Instala las que quieras: en cada paso solo se pueden elegir las que estén instaladas."));
            ui.add_space(4.0);
            let busy = self.busy();
            // (name, installed, id, what it does)
            type Tool<'a> = (&'a str, bool, &'static str, &'a str);
            let groups: [(&str, Vec<Tool>); 3] = [
                (t("Separar la voz de la música (paso 1)"), vec![
                    ("Demucs", self.has_demucs, "demucs", t("Separa la voz de la música. Equilibrado y probado. Unos 3 GB con PyTorch.")),
                    ("RoFormer", self.has_karaoke, "karaoke", t("Separador con IA (audio-separator): aísla la voz con los modelos RoFormer y separa la voz principal de los coros. Los modelos se descargan al usarlos.")),
                ]),
                (t("Detectar el tono de la voz (paso 2)"), vec![
                    ("CREPE", self.has_crepe, "crepe", t("Detecta el tono de la voz con IA (más preciso). Poco más de espacio: usa el PyTorch de Demucs.")),
                    ("RMVPE", self.has_rmvpe, "rmvpe", t("Detecta el tono de la voz con una IA entrenada con canto; aguanta bien la música de fondo. Unos 450 MB, no necesita PyTorch.")),
                ]),
                (t("Reconocer la letra (paso 3)"), vec![
                    ("Whisper", self.has_whisper, "whisper", t("Reconoce la letra cantada. Usa el PyTorch de Demucs.")),
                    ("WhisperX", self.has_whisperx, "whisperx", t("Reconoce la letra con el momento exacto de cada palabra. Unos 2–3 GB, en su propia carpeta.")),
                ]),
            ];
            for (gi, (title, rows)) in groups.into_iter().enumerate() {
                ui.label(RichText::new(title).strong().color(self.th.accent));
                egui::Grid::new(("tools_grid_ai", gi)).num_columns(4).min_col_width(90.0).spacing([10.0, 6.0]).show(ui, |ui| {
                    for (name, ok, key, help) in rows {
                        ui.label(RichText::new(format!("  {name}")).strong()).on_hover_text(help);
                        if ok {
                            ui.colored_label(RAP, t("✔ instalado"));
                        } else {
                            ui.colored_label(crate::theme::warn(), t("no instalado"));
                        }
                        let label = if ok { tf("Actualizar {}", &[name.to_string()]) } else { tf("Instalar {}", &[name.to_string()]) };
                        if ui.add_enabled(!busy, egui::Button::new(label).min_size(egui::vec2(190.0, 0.0))).on_hover_text(help).clicked() {
                            self.start_install_extra(key);
                        }
                        ui.label(RichText::new(help).small().color(self.th.dim));
                        ui.end_row();
                    }
                });
                ui.add_space(2.0);
            }
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                let all = self.has_demucs && self.has_whisper;
                let label = if all { t("Actualizar Demucs y Whisper") } else { t("Instalar lo recomendado (Demucs + Whisper)") };
                if ui.add_enabled(!busy, egui::Button::new(RichText::new(label).strong()).fill(self.th.accent.linear_multiply(0.45))).clicked() {
                    self.start_install();
                }
                if ui.button(t("Volver a comprobar")).clicked() {
                    self.refresh_ai_tools();
                    self.has_ytdlp = tools::find_ytdlp().is_some();
                    self.has_ffmpeg = tools::has_ffmpeg();
                    self.deps_asked = false;
                    self.deps_latest_asked = false;
                }
                if ui.button(t("Ver registro")).clicked() {
                    self.show_log = true;
                }
            });
            ui.label(RichText::new(t("Con una tarjeta gráfica NVIDIA todo va mucho más rápido. Cada modelo se descarga la primera vez que se usa; los ya descargados no hace falta actualizarlos.")).small().color(self.th.dim));
            // the graphics card found, and what the AIs run on
            {
                ui.add_space(4.0);
                let g = tools::gpu();
                let installed = self.has_demucs || self.has_whisper || self.has_crepe;
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(t("Tarjeta gráfica:")).strong());
                    if g.name.is_empty() {
                        ui.label(t("no se ha encontrado"));
                    } else {
                        ui.label(&g.name);
                    }
                    if g.usable() {
                        ui.colored_label(RAP, t("✔ las IAs pueden usarla"));
                    } else if !g.name.is_empty() {
                        ui.colored_label(crate::theme::warn(), t("las IAs no pueden usarla: irán con el procesador"));
                    }
                });
                ui.horizontal_wrapped(|ui| {
                    ui.label(t("Las IAs usan"));
                    let mut d = tools::ai_device();
                    let before = d;
                    ui.radio_value(&mut d, tools::AiDevice::Auto, t("Automático")).on_hover_text(t("La tarjeta gráfica si hay una compatible y tiene memoria libre; si no, el procesador"));
                    ui.add_enabled_ui(g.usable(), |ui| {
                        ui.radio_value(&mut d, tools::AiDevice::Gpu, t("Tarjeta gráfica")).on_hover_text(t("Siempre la tarjeta gráfica (si se queda sin memoria, se repite con el procesador)"));
                    });
                    ui.radio_value(&mut d, tools::AiDevice::Cpu, t("Procesador")).on_hover_text(t("Siempre el procesador: más lento, pero deja la tarjeta gráfica libre"));
                    if d != before {
                        tools::set_ai_device(d);
                        self.save_config();
                    }
                });
                if installed && tools::torch_needs_card() {
                    ui.horizontal_wrapped(|ui| {
                        ui.colored_label(crate::theme::warn(), t("El PyTorch instalado no es el de tu tarjeta gráfica."));
                        if ui
                            .add_enabled(!busy, egui::Button::new(t("Preparar PyTorch para tu tarjeta")))
                            .on_hover_text(t("Cambia el PyTorch de Demucs, Whisper y CREPE por el de tu tarjeta. Son varios GB."))
                            .clicked()
                        {
                            self.start_install_extra("torch");
                        }
                    });
                }
                ui.label(
                    RichText::new(t("Al instalar, se pone el PyTorch de tu tarjeta: NVIDIA en Linux y Windows, y AMD recientes (Radeon RX 6000 o más nuevas) en Linux. Intel, Mac y AMD en Windows usan el procesador. WhisperX solo usa tarjetas NVIDIA, y el separador RoFormer siempre el procesador. Vulkan y VA-API no sirven para estas IAs."))
                        .small()
                        .color(self.th.dim),
                );
            }
            ui.label(RichText::new(tf("Carpeta: {}", &[tools::venv_dir().display().to_string()])).small().color(self.th.dim));
            ui.separator();
            ui.label(RichText::new(t("Dependencias")).strong());
            ui.label(RichText::new(t("YouTube cambia a menudo: si una descarga falla, actualiza yt-dlp. ffmpeg solo hace falta actualizarlo si un formato no se convierte.")).color(self.th.dim));
            // version and place, looked up in the background (each one is run once)
            if !self.deps_asked && !self.busy() {
                self.deps_asked = true;
                let (slot, ctx) = (self.deps.clone(), ui.ctx().clone());
                std::thread::spawn(move || {
                    let found = [tools::dep_info("yt-dlp"), tools::dep_info("ffmpeg")];
                    if let Ok(mut s) = slot.lock() {
                        *s = Some(found);
                    }
                    ctx.request_repaint();
                });
            }
            // and the newest ones published, once per session (it asks GitHub)
            if !self.deps_latest_asked {
                self.deps_latest_asked = true;
                let (slot, ctx) = (self.deps_latest.clone(), ui.ctx().clone());
                std::thread::spawn(move || {
                    let found = [crate::net::latest_ytdlp(), crate::net::latest_ffmpeg()];
                    if let Ok(mut s) = slot.lock() {
                        *s = Some(found);
                    }
                    ctx.request_repaint();
                });
            }
            let deps = self.deps.lock().ok().and_then(|d| d.clone());
            let latest = self.deps_latest.lock().ok().and_then(|d| d.clone());
            let busy = self.busy();
            for (i, (name, ok, yt)) in [("yt-dlp", self.has_ytdlp, true), ("ffmpeg", self.has_ffmpeg, false)].into_iter().enumerate() {
                let info = deps.as_ref().and_then(|d| d[i].clone());
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.add_sized([70.0, 18.0], egui::Label::new(RichText::new(name).strong()));
                    if ok {
                        ui.colored_label(RAP, t("✔ instalado"));
                    } else {
                        ui.colored_label(crate::theme::warn(), t("no instalado"));
                    }
                    if let Some(d) = &info {
                        let v = if d.version.is_empty() { "?".to_string() } else { d.version.clone() };
                        ui.label(RichText::new(tf("versión {}", &[v])).strong());
                    } else if ok && deps.is_none() {
                        ui.add(egui::Spinner::new().size(12.0));
                    }
                    let label = if ok { tf("Actualizar {}", &[name.to_string()]) } else { tf("Instalar {}", &[name.to_string()]) };
                    if ui.add_enabled(!busy, egui::Button::new(label)).clicked() {
                        self.show_log = true;
                        if yt {
                            self.start_install_ytdlp();
                        } else {
                            self.start_install_ffmpeg();
                        }
                    }
                });
                // the newest one published, and whether the installed one is behind
                ui.horizontal_wrapped(|ui| {
                    ui.add_space(74.0);
                    let small = RichText::new;
                    match latest.as_ref().map(|l| l[i].clone()) {
                        None => {
                            ui.add(egui::Spinner::new().size(11.0));
                            ui.label(small(t("Buscando la última versión…").to_string()).color(self.th.dim));
                        }
                        Some(None) => {
                            ui.label(small(t("No se pudo consultar la última versión (¿sin internet?)").to_string()).color(self.th.dim));
                        }
                        Some(Some(last)) => {
                            let what = if yt { t("Última disponible: {}") } else { t("Última estable: {}") };
                            ui.label(small(tf(what, std::slice::from_ref(&last))).strong());
                            if let Some(d) = info.as_ref().filter(|_| ok) {
                                match crate::net::is_outdated(&d.version, &last) {
                                    Some(false) => {
                                        ui.label(small(t("✔ tienes la última").to_string()).color(RAP));
                                    }
                                    Some(true) => {
                                        ui.label(small(tf("⬆ hay una más nueva: pulsa «Actualizar {}»", &[name.to_string()])).color(crate::theme::warn()));
                                    }
                                    None => {
                                        let when = dev_build_date(&d.version).map(|d| tf("la tuya es una versión de desarrollo del {}", &[d])).unwrap_or_else(|| t("la tuya es una versión de desarrollo").to_string());
                                        ui.label(small(format!("({when})")).color(self.th.dim));
                                    }
                                }
                            }
                        }
                    }
                });
                if let Some(d) = &info {
                    ui.horizontal_wrapped(|ui| {
                        ui.add_space(74.0);
                        let from = if d.own { t("Descargado por la app, en:") } else { t("Del sistema (PATH), en:") };
                        ui.label(RichText::new(from).small().color(self.th.dim));
                        let place = d.real.as_ref().unwrap_or(&d.found);
                        ui.add(egui::Label::new(RichText::new(place.display().to_string()).small().monospace()).selectable(true));
                        if ui.small_button("📂").on_hover_text(t("Abrir la carpeta")).clicked() {
                            if let Some(dir) = place.parent() {
                                tools::open_folder(dir);
                            }
                        }
                    });
                    if d.real.is_some() {
                        ui.horizontal_wrapped(|ui| {
                            ui.add_space(74.0);
                            ui.label(RichText::new(tf("(se llama desde {}, que es un enlace a ese archivo)", &[d.found.display().to_string()])).small().color(self.th.dim));
                        });
                    }
                }
            }
        });
        if !open {
            // look again the next time the window opens
            self.deps_asked = false;
        }
        self.show_tools = open;
    }

    pub(super) fn log_window(&mut self, ctx: &egui::Context) {
        let mut open = self.show_log;
        Win::new(t("Registro de tareas")).open(&mut open).default_size([620.0, 320.0]).show(ctx, |ui| {
            if let Some(j) = &self.job {
                ui.horizontal(|ui| {
                    ui.add(egui::Spinner::new());
                    ui.label(j.label);
                    ui.add(egui::ProgressBar::new(j.progress.get()).show_percentage());
                });
            }
            let lines = self.tool_log.lock().map(|l| l.clone()).unwrap_or_default();
            let text = lines.join("\n");
            ui.horizontal_wrapped(|ui| {
                if ui.button(t("📋 Copiar todo")).on_hover_text(t("Copia el registro entero para pegarlo en otro sitio")).clicked() {
                    ui.ctx().copy_text(text.clone());
                    self.status = t("Registro copiado").to_string();
                }
                if ui.button(t("💾 Guardar en un archivo…")).clicked() {
                    if let Some(p) = rfd::FileDialog::new().set_title(t("Guardar el registro")).set_file_name("registro_tareas.txt").add_filter("txt", &["txt"]).save_file() {
                        self.status = match std::fs::write(&p, &text) {
                            Ok(()) => tf("Guardado en {}", &[p.display().to_string()]),
                            Err(e) => e.to_string(),
                        };
                    }
                }
                if ui.button(t("📄 Abrir en el editor de texto")).clicked() {
                    let p = crate::config::data_dir().join("registro_tareas.txt");
                    match std::fs::write(&p, &text) {
                        Ok(()) => tools::open_folder(&p),
                        Err(e) => self.status = e.to_string(),
                    }
                }
                if ui.add_enabled(self.job.is_none(), egui::Button::new(t("🗑 Vaciar"))).on_hover_text(t("Borra lo que hay en esta ventana (no toca ningún archivo)")).clicked() {
                    if let Ok(mut l) = self.tool_log.lock() {
                        l.clear();
                    }
                }
            });
            ui.label(RichText::new(t("Para copiar un trozo: selecciónalo con el ratón (Mayús+clic amplía la selección, Ctrl+A lo selecciona todo) y pulsa Ctrl+C.")).small().color(self.th.dim));
            // one block of text (not a label per line): it can be selected whole and copied
            egui::ScrollArea::vertical().stick_to_bottom(true).auto_shrink([false, false]).show(ui, |ui| {
                let mut view = text.as_str();
                ui.add(egui::TextEdit::multiline(&mut view).font(egui::TextStyle::Monospace).desired_width(f32::INFINITY).desired_rows(1));
            });
        });
        self.show_log = open;
    }

    /// Name, version, license, and the notices: independent project, third-party tools, rights.
    pub(super) fn about_window(&mut self, ctx: &egui::Context) {
        let mut open = self.show_about;
        Win::new(t("Acerca de UltraStarT")).open(&mut open).collapsible(false).default_width(460.0).show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new("UltraStarT").size(26.0).strong().color(self.th.accent));
                ui.label(RichText::new(tf("versión {}", &[crate::net::version_text()])).color(self.th.dim));
            });
            ui.label(RichText::new(t("Creador de canciones para UltraStar")).size(15.0));
            ui.add_space(6.0);
            ui.label(t("Software libre y gratuito, de código abierto, con licencia MIT."));
            let url = format!("https://github.com/{}", crate::net::REPO);
            if ui.link(&url).clicked() {
                crate::net::open_url(&url);
            }
            ui.separator();
            ui.label(RichText::new(t("Proyecto independiente")).strong());
            ui.label(t("UltraStarT no está relacionado con UltraStar Deluxe, UltraStar WorldParty, Vocaluxe, Performous ni sus autores, ni lo respaldan. El nombre «UltraStar» solo indica con qué programas de karaoke son compatibles las canciones que crea."));
            ui.add_space(4.0);
            ui.label(RichText::new(t("Herramientas y servicios de terceros")).strong());
            ui.label(t("ffmpeg, yt-dlp, Demucs y Whisper se instalan aparte y tienen sus propias licencias. Los diccionarios del corrector son de LibreOffice y las letras sincronizadas vienen de LRCLIB. Ninguno forma parte de UltraStarT."));
            ui.add_space(4.0);
            ui.label(RichText::new(t("Derechos de las canciones")).strong());
            ui.label(t("La música, las letras, los vídeos y las portadas tienen sus propios derechos de autor. Úsalos solo cuando tengas permiso y respeta las condiciones de las páginas de donde los descargues."));
            ui.add_space(4.0);
            ui.label(RichText::new(t("Sin garantía")).strong());
            ui.label(t("Se ofrece tal cual, sin garantías de ningún tipo, como dice la licencia MIT."));
            ui.separator();
            ui.label(RichText::new(t("Hecho con egui/eframe, Symphonia, rustfft, image, rfd, serde_json y cpal.")).small().color(self.th.dim));
        });
        self.show_about = open;
    }

    pub(super) fn help_window(&mut self, ctx: &egui::Context) {
        let mut open = self.show_help;
        Win::new(t("Ayuda y atajos")).open(&mut open).default_width(460.0).default_height(560.0).vscroll(true).show(ctx, |ui| {
            if ui.button(t("📖 Abrir el manual (F1)")).clicked() {
                self.show_manual = true;
            }
            ui.label(RichText::new(t("Cómo crear una canción (lo más fiable)")).strong());
            ui.label(t("0. Ayuda → «⬇ Preparar el programa»: ffmpeg, Demucs + Whisper y RMVPE."));
            ui.label(t("1. Inicio → «Nuevo desde un archivo» o «Nuevo desde YouTube», con «Todo automático»."));
            ui.label(t("2. Aísla la voz con IA (RoFormer) y, si hay coros, sepáralos."));
            ui.label(t("3. Analiza con RMVPE; si el tempo sale al doble o a la mitad, corrígelo."));
            ui.label(t("4. Pega la letra real, sepárala en sílabas y ponla en las notas."));
            ui.label(t("5. Editar → «🔎 Revisión rápida» (J, H, U) y luego «🎯 Revisión final»."));
            ui.label(t("6. Guarda con Ctrl+S y pruébala en el Modo Juego."));
            ui.add_space(4.0);
            ui.label(RichText::new(t("Arreglar un .txt que ya tienes")).strong());
            ui.label(t("Ábrelo, pulsa «🎤 Escuchar la voz», ajusta el GAP con la voz (Editar → Notas y voz), recalcula solo los tonos si hace falta y repasa con las dos revisiones."));
            ui.add_space(4.0);
            ui.label(RichText::new(t("Cambiar el audio por otra versión")).strong());
            ui.label(t("Archivo → «🔁 Reemplazar el audio…» y «🎤 Encajar las notas con la voz»; después, «🎯 Revisión final»."));
            ui.separator();
            egui::Grid::new("keys").num_columns(2).striped(true).show(ui, |ui| {
                for (k, d) in [
                    (t("Espacio"), t("Reproducir / pausa")),
                    (t("Clic / Ctrl+clic o Mayús+clic"), t("Seleccionar / añadir a la selección")),
                    (t("Arrastrar nota"), t("Mover (tiempo y tono)")),
                    (t("Mayús + arrastrar"), t("Mover en línea recta (solo tiempo o solo tono)")),
                    (t("Alt + arrastrar en un hueco"), t("Mover todas las notas desde ahí hasta el final (abrir o cerrar un hueco)")),
                    (t("Alt + Mayús + arrastrar"), t("Mover toda la canción (cambia el GAP)")),
                    (t("Arrastrar borde"), t("Cambiar duración")),
                    (t("Doble clic"), t("Crear nota")),
                    (t("Clic derecho"), t("Menú de la nota")),
                    (t("Clic en la onda"), t("Ir a ese momento")),
                    ("← →  /  ↑ ↓", t("Mover selección / cambiar tono")),
                    (t("Mayús + ← →"), t("Acortar / alargar")),
                    (t("Mayús + ↑ ↓"), t("Octava arriba / abajo")),
                    (t("Tab / Mayús+Tab"), t("Nota siguiente / anterior")),
                    ("G F R N", t("Dorada, libre, rap, normal")),
                    ("L", t("Fin de frase")),
                    ("S / M", t("Dividir / unir")),
                    ("K", t("Cortar la nota en la línea de reproducción")),
                    ("O", t("Repetir la frase una y otra vez")),
                    ("A", t("Ajustar la nota a la voz")),
                    ("X", t("Pincel borrador")),
                    ("Alt + ← / →", t("Mover la letra una nota antes / después")),
                    ("P", t("Tono desde el audio")),
                    (t("Supr"), t("Borrar")),
                    (t("Rueda"), t("Desplazar en el tiempo")),
                    (t("Ctrl + rueda"), t("Zoom")),
                    (t("Alt + rueda"), t("Subir / bajar tonos")),
                    (t("T (modo pulsación)"), t("Mantener durante cada sílaba")),
                    (t("Ctrl+Z / Ctrl+Y"), t("Deshacer / rehacer")),
                    ("J / Mayús+J", t("Revisión rápida: sitio sospechoso siguiente / anterior")),
                    ("H / U", t("Arreglar el sitio / darlo por bueno")),
                    ("E", t("Escuchar la nota con la voz")),
                    ("B", t("Comparar la voz y el tono (A/B)")),
                    ("Ctrl+C / Ctrl+V", t("Copiar / pegar notas")),
                    ("Ctrl+A", t("Seleccionar todo")),
                    ("Ctrl+F", t("Buscar y reemplazar")),
                    ("Ctrl+S", t("Guardar")),
                    ("F1", t("Manual de uso")),
                ] {
                    ui.label(RichText::new(k).monospace().strong());
                    ui.label(d);
                    ui.end_row();
                }
            });
        });
        self.show_help = open;
    }
}

/// The look of egui's menu bar (flat buttons), for a menu row that can wrap.
fn menu_bar_style(ui: &mut egui::Ui) {
    let st = ui.style_mut();
    st.spacing.button_padding = egui::vec2(2.0, 0.0);
    st.visuals.widgets.active.bg_stroke = egui::Stroke::NONE;
    st.visuals.widgets.hovered.bg_stroke = egui::Stroke::NONE;
    st.visuals.widgets.inactive.weak_bg_fill = Color32::TRANSPARENT;
    st.visuals.widgets.inactive.bg_stroke = egui::Stroke::NONE;
}

/// In a row that wraps: start a new row now if the next `w` points don't fit in this one,
/// so a name and its control are never split across two rows.
pub(super) fn keep_together(ui: &mut egui::Ui, w: f32) {
    if ui.available_size_before_wrap().x < w && ui.cursor().min.x > ui.max_rect().min.x + 1.0 {
        ui.end_row();
    }
}
