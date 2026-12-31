//! How the full-screen singing view looks (game mode and preview): how dark the video is,
//! how solid the notes are, lyric size and what is shown. Saved in the settings.

use crate::i18n::t;

use super::*;
use egui::RichText;

#[derive(Clone, PartialEq)]
pub(super) struct Look {
    /// 0 = video / picture as it is, 0.95 = almost black
    pub dim: f32,
    /// how solid the notes are (0.1 … 1)
    pub notes: f32,
    /// lyric size, 1 = normal
    pub lyrics: f32,
    /// where the notes sit: 0 = up high, 1 = close to the lyrics
    pub lane_low: f32,
    pub next_line: bool,
    pub voice: bool,
    pub header: bool,
    pub keys: bool,
    pub video: bool,
    /// where the lyrics sit: 0 = just under the notes, 1 = at the bottom
    pub lyric_y: f32,
    /// behind the lyrics: 0 nothing, 1 shadow, 2 outline, 3 dark band
    pub backdrop: u8,
    /// colour of what has been sung (index into SUNG_COLORS; 0 = the app's colour)
    pub sung: u8,
    /// the syllable being sung jumps a little
    pub bounce: bool,
    /// the syllable being sung glows
    pub glow: bool,
    /// a new line fades and slides in
    pub fade: bool,
    /// lyrics in capital letters
    pub upper: bool,
    /// one lane of notes per player (like UltraStar) instead of one shared lane
    pub split: bool,
    /// behind the notes: 0 nothing, 1 soft shade, 2 dark
    pub box_bg: u8,
    /// a thin border around the notes' box
    pub box_border: bool,
    /// width of the notes' box (share of the screen)
    pub box_w: f32,
    /// height of the notes' box, 1 = normal
    pub box_h: f32,
    /// thickness of the notes, 1 = normal
    pub note_size: f32,
    /// guide lines behind the notes
    pub guides: bool,
    /// a countdown before the lyrics start again after a pause
    pub countdown: bool,
    /// sparks where the voice hits the note
    pub sparks: bool,
    /// a flash and a ring when a note is sung well
    pub bursts: bool,
    /// «¡Genial!» and the streak after each phrase
    pub rating: bool,
    /// moving background when there is no video and no background picture (scenes::SCENES)
    pub scene: u8,
    /// with no background picture, show the cover instead of the moving background
    pub cover_bg: bool,
    /// a shaded strip across the whole screen behind the lyrics: 0 none, 1 soft, 2 dark
    pub band: u8,
    /// the singing line slides in from the left before each phrase, so you see it coming
    pub lead_in: bool,
    /// «contraste al revés»: notes pale and whitish, the sung part in strong colour
    pub pale: bool,
}

/// Colours for the sung part of the lyrics (the first one is the app's own colour).
pub(super) const SUNG_COLORS: [(&str, Color32); 5] = [
    ("Del tema", Color32::from_rgb(240, 80, 140)),
    ("Dorado", Color32::from_rgb(255, 200, 60)),
    ("Verde", Color32::from_rgb(70, 230, 110)),
    ("Azul", Color32::from_rgb(90, 170, 255)),
    ("Blanco", Color32::WHITE),
];

impl Default for Look {
    fn default() -> Self {
        Look {
            dim: 0.0,
            notes: 0.55,
            lyrics: 1.12,
            lane_low: 0.0,
            next_line: true,
            voice: true,
            header: true,
            keys: true,
            video: true,
            lyric_y: 0.65,
            backdrop: 1,
            sung: 0,
            bounce: false,
            glow: false,
            fade: true,
            upper: false,
            split: true,
            box_bg: 0,
            box_border: false,
            box_w: 0.95,
            box_h: 1.17,
            note_size: 1.0,
            guides: false,
            countdown: true,
            sparks: true,
            bursts: true,
            rating: true,
            scene: 0,
            cover_bg: false,
            band: 0,
            lead_in: false,
            pale: false,
        }
    }
}

impl Look {
    pub fn from_config(s: Option<&str>) -> Self {
        let mut l = Look::default();
        for kv in s.unwrap_or("").split(';') {
            let Some((k, v)) = kv.split_once('=') else { continue };
            let f = v.parse::<f32>().ok();
            let b = v == "1";
            match k {
                "oscuro" => l.dim = f.unwrap_or(l.dim).clamp(0.0, 0.95),
                "notas" => l.notes = f.unwrap_or(l.notes).clamp(0.1, 1.0),
                "letra" => l.lyrics = f.unwrap_or(l.lyrics).clamp(0.6, 2.5),
                "carril" => l.lane_low = f.unwrap_or(l.lane_low).clamp(0.0, 1.0),
                "siguiente" => l.next_line = b,
                "voz" => l.voice = b,
                "cabecera" => l.header = b,
                "teclas" => l.keys = b,
                "video" => l.video = b,
                "letra_y" => l.lyric_y = f.unwrap_or(l.lyric_y).clamp(0.0, 1.0),
                "fondo_letra" => l.backdrop = v.parse().unwrap_or(l.backdrop).min(3),
                "color_cantado" => l.sung = v.parse().unwrap_or(l.sung).min(SUNG_COLORS.len() as u8 - 1),
                "rebote" => l.bounce = b,
                "brillo" => l.glow = b,
                "aparecer" => l.fade = b,
                "mayus" => l.upper = b,
                "carriles" => l.split = b,
                "cuadro" => l.box_bg = v.parse().unwrap_or(l.box_bg).min(2),
                "borde" => l.box_border = b,
                "ancho" => l.box_w = f.unwrap_or(l.box_w).clamp(0.5, 0.98),
                "alto" => l.box_h = f.unwrap_or(l.box_h).clamp(0.6, 1.4),
                "grosor" => l.note_size = f.unwrap_or(l.note_size).clamp(0.5, 1.8),
                "guias" => l.guides = b,
                "aviso" => l.countdown = b,
                "chispas" => l.sparks = b,
                "destellos" => l.bursts = b,
                "valoracion" => l.rating = b,
                "escena" => l.scene = v.parse().unwrap_or(l.scene).min(super::scenes::SCENES.len() as u8 - 1),
                "portada_fondo" => l.cover_bg = b,
                "franja_letra" => l.band = v.parse().unwrap_or(l.band).min(2),
                "llegada" => l.lead_in = b,
                "apagadas" => l.pale = b,
                _ => {}
            }
        }
        l
    }

    pub fn to_config(&self) -> String {
        let b = |x: bool| if x { "1" } else { "0" };
        format!(
            "oscuro={:.2};notas={:.2};letra={:.2};carril={:.2};siguiente={};voz={};cabecera={};teclas={};video={};letra_y={:.2};fondo_letra={};color_cantado={};rebote={};brillo={};aparecer={};mayus={};carriles={};cuadro={};borde={};ancho={:.2};alto={:.2};grosor={:.2};guias={};aviso={};chispas={};destellos={};valoracion={};escena={};portada_fondo={};franja_letra={};llegada={};apagadas={}",
            self.dim,
            self.notes,
            self.lyrics,
            self.lane_low,
            b(self.next_line),
            b(self.voice),
            b(self.header),
            b(self.keys),
            b(self.video),
            self.lyric_y,
            self.backdrop,
            self.sung,
            b(self.bounce),
            b(self.glow),
            b(self.fade),
            b(self.upper),
            b(self.split),
            self.box_bg,
            b(self.box_border),
            self.box_w,
            self.box_h,
            self.note_size,
            b(self.guides),
            b(self.countdown),
            b(self.sparks),
            b(self.bursts),
            b(self.rating),
            self.scene,
            b(self.cover_bg),
            self.band,
            b(self.lead_in),
            b(self.pale)
        )
    }

    /// Colour of what has been sung (`accent` = the app's colour).
    pub fn sung_color(&self, accent: Color32) -> Color32 {
        if self.sung == 0 {
            accent
        } else {
            SUNG_COLORS[(self.sung as usize).min(SUNG_COLORS.len() - 1)].1
        }
    }

    /// Tint for the background picture / video.
    pub fn shade(&self) -> Color32 {
        Color32::from_gray((255.0 * (1.0 - self.dim)).round() as u8)
    }
}

impl App {
    /// The settings for how the singing screen looks.
    pub(super) fn look_ui(&mut self, ui: &mut egui::Ui) {
        let before = (self.look.clone(), self.lyric_zoom);
        let dim = self.th.dim;
        egui::Grid::new("look").num_columns(2).spacing([12.0, 6.0]).show(ui, |ui| {
            ui.label(t("Oscurecer el vídeo o la imagen"));
            ui.add(egui::Slider::new(&mut self.look.dim, 0.0..=0.95).custom_formatter(|v, _| format!("{:.0} %", v * 100.0)))
                .on_hover_text(t("Cuanto más oscuro, mejor se leen las notas y la letra"));
            ui.end_row();
            ui.label(t("Notas opacas"));
            ui.add(egui::Slider::new(&mut self.look.notes, 0.1..=1.0).custom_formatter(|v, _| format!("{:.0} %", v * 100.0)))
                .on_hover_text(t("Bájalo para que las notas sean más transparentes y se vea más el vídeo"));
            ui.end_row();
            ui.label(t("Tamaño de la letra"));
            ui.add(egui::Slider::new(&mut self.look.lyrics, 0.6..=2.5).custom_formatter(|v, _| format!("{:.0} %", v * 100.0)));
            ui.end_row();
            ui.label(t("Altura de las notas"));
            ui.add(egui::Slider::new(&mut self.look.lane_low, 0.0..=1.0).custom_formatter(|v, _| if v < 0.5 { t("arriba").to_string() } else { t("cerca de la letra").to_string() }))
                .on_hover_text(t("Sube o baja las notas en la pantalla"));
            ui.end_row();
        });
        ui.add_space(4.0);
        ui.label(RichText::new(t("Cuadro de las notas")).strong());
        egui::Grid::new("look_box").num_columns(2).spacing([12.0, 6.0]).show(ui, |ui| {
            ui.label(t("Fondo"));
            ui.horizontal_wrapped(|ui| {
                for (v, name) in [(0u8, t("Sin sombreado")), (1, t("Suave")), (2, t("Oscuro"))] {
                    ui.selectable_value(&mut self.look.box_bg, v, name);
                }
                ui.checkbox(&mut self.look.box_border, t("Con borde"));
            });
            ui.end_row();
            ui.label(t("Ancho"));
            ui.add(egui::Slider::new(&mut self.look.box_w, 0.5..=0.98).custom_formatter(|v, _| format!("{:.0} %", v * 100.0)));
            ui.end_row();
            ui.label(t("Alto"));
            ui.add(egui::Slider::new(&mut self.look.box_h, 0.6..=1.4).custom_formatter(|v, _| format!("{:.0} %", v * 100.0)));
            ui.end_row();
            ui.label(t("Grosor de las notas"));
            ui.add(egui::Slider::new(&mut self.look.note_size, 0.5..=1.8).custom_formatter(|v, _| format!("{:.0} %", v * 100.0)));
            ui.end_row();
        });
        ui.checkbox(&mut self.look.pale, t("Notas apagadas que se encienden al cantarlas"))
            .on_hover_text(t("Contraste al revés: las notas se ven blanquecinas y apagadas, y lo que cantas bien se pinta con el color fuerte"));
        ui.checkbox(&mut self.look.lead_in, t("La línea de canto va llegando antes de cada frase"))
            .on_hover_text(t("Antes de que empiece una frase, la línea que marca por dónde vas entra desde la izquierda y llega a la primera nota justo cuando hay que cantar"));
        ui.checkbox(&mut self.look.guides, t("Líneas de guía detrás de las notas")).on_hover_text(t("Una línea cada dos semitonos, para ver mejor cuánto sube o baja cada nota"));
        ui.horizontal_wrapped(|ui| {
            ui.label(t("Notas con varios jugadores"));
            ui.selectable_value(&mut self.look.split, false, t("Compartidas")).on_hover_text(t("Todos cantan sobre las mismas notas, cada uno con su color"));
            ui.selectable_value(&mut self.look.split, true, t("Una fila por jugador")).on_hover_text(t("Como en UltraStar: cada jugador tiene sus propias notas y en los duetos ve las de su cantante"));
        });
        ui.add_space(4.0);
        ui.label(RichText::new(t("Subtítulos")).strong());
        egui::Grid::new("look_lyrics").num_columns(2).spacing([12.0, 6.0]).show(ui, |ui| {
            ui.label(t("Posición de la letra"));
            ui.add(egui::Slider::new(&mut self.look.lyric_y, 0.0..=1.0).custom_formatter(|v, _| if v < 0.5 { t("bajo las notas").to_string() } else { t("abajo del todo").to_string() }));
            ui.end_row();
            ui.label(t("Detrás de la letra"));
            ui.horizontal_wrapped(|ui| {
                for (v, name) in [(0u8, t("Nada")), (1, t("Sombra")), (2, t("Contorno")), (3, t("Banda oscura"))] {
                    ui.selectable_value(&mut self.look.backdrop, v, name);
                }
            });
            ui.end_row();
            ui.label(t("Franja detrás de la letra"));
            ui.horizontal_wrapped(|ui| {
                for (v, name) in [(0u8, t("Sin franja")), (1, t("Suave")), (2, t("Oscura"))] {
                    ui.selectable_value(&mut self.look.band, v, name)
                        .on_hover_text(t("Una franja sombreada de lado a lado de la pantalla detrás de la letra (y de la línea siguiente), para leerla bien sobre cualquier vídeo o imagen"));
                }
            });
            ui.end_row();
            ui.label(t("Color de lo cantado"));
            ui.horizontal_wrapped(|ui| {
                let names = [t("Del tema"), t("Dorado"), t("Verde"), t("Azul"), t("Blanco")];
                for (k, ((_, col), name)) in SUNG_COLORS.iter().zip(names).enumerate() {
                    // white would vanish on the light theme: show it in the normal text colour
                    let col = if k == 0 {
                        self.th.accent
                    } else if *col == Color32::WHITE {
                        self.th.text
                    } else {
                        *col
                    };
                    // once chosen it sits on the selection colour: then white, so it can be read
                    let col = if self.look.sung == k as u8 { Color32::WHITE } else { col };
                    let txt = RichText::new(name).color(col).strong();
                    ui.selectable_value(&mut self.look.sung, k as u8, txt);
                }
            });
            ui.end_row();
        });
        ui.label(RichText::new(t("Efectos de la letra")).strong());
        ui.horizontal_wrapped(|ui| {
            ui.checkbox(&mut self.lyric_zoom, t("Crece al cantar"));
            ui.checkbox(&mut self.look.bounce, t("Rebota")).on_hover_text(t("La sílaba que suena da un saltito"));
            ui.checkbox(&mut self.look.glow, t("Brilla")).on_hover_text(t("La sílaba que suena se ilumina"));
            ui.checkbox(&mut self.look.fade, t("Frases que aparecen")).on_hover_text(t("Cada frase nueva entra con un fundido suave"));
            ui.checkbox(&mut self.look.upper, t("En mayúsculas"));
        });
        ui.label(RichText::new(t("Efectos del juego")).strong());
        ui.horizontal_wrapped(|ui| {
            ui.checkbox(&mut self.look.sparks, t("Chispas al acertar")).on_hover_text(t("Saltan chispas del color del jugador donde la voz da en la nota (estrellas doradas en las notas doradas)"));
            ui.checkbox(&mut self.look.bursts, t("Destello al clavar una nota")).on_hover_text(t("La nota se ilumina y suelta un anillo cuando se canta bien entera"));
            ui.checkbox(&mut self.look.rating, t("Valoración de cada frase")).on_hover_text(t("Al acabar cada frase: ¡Perfecto!, ¡Genial!, ¡Bien! o Regular, y la racha de notas acertadas seguidas"));
        });
        ui.label(RichText::new(t("Qué se ve")).strong());
        ui.horizontal_wrapped(|ui| {
            ui.checkbox(&mut self.look.video, t("Vídeo de fondo")).on_hover_text(t("Si lo quitas se ve la imagen de fondo o un degradado"));
            ui.checkbox(&mut self.look.next_line, t("Ver la frase siguiente"));
            ui.checkbox(&mut self.look.countdown, t("Aviso antes de que empiece la letra")).on_hover_text(t("Una cuenta atrás y una barra que se vacía cuando la letra va a empezar tras una pausa"));
            ui.checkbox(&mut self.look.voice, t("Ver lo que se canta")).on_hover_text(t("Los puntos de color con el tono de cada micrófono"));
            ui.checkbox(&mut self.look.header, t("Título y progreso"));
            ui.checkbox(&mut self.look.keys, t("Ayuda de teclas"));
        });
        ui.horizontal_wrapped(|ui| {
            ui.label(t("Sin vídeo ni imagen de fondo"));
            let names = super::scenes::SCENES;
            egui::ComboBox::from_id_salt("look_scene").selected_text(t(names[self.look.scene as usize])).show_ui(ui, |ui| {
                for (i, n) in names.iter().enumerate() {
                    ui.selectable_value(&mut self.look.scene, i as u8, t(n));
                }
            });
            ui.checkbox(&mut self.look.cover_bg, t("Mejor la portada")).on_hover_text(t("Si la canción no tiene imagen de fondo, usa su portada en lugar del fondo animado"));
        });
        ui.horizontal(|ui| {
            if ui.small_button(t("↩ Valores de siempre")).clicked() {
                self.look = Look::default();
                self.lyric_zoom = true;
            }
            ui.label(RichText::new(t("También se usa en la vista previa del editor.")).small().color(dim));
        });
        if before != (self.look.clone(), self.lyric_zoom) {
            self.save_config();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn look_is_saved_and_read_back() {
        let l = Look { dim: 0.8, notes: 0.3, lyrics: 1.25, lane_low: 1.0, next_line: false, voice: true, header: false, keys: false, video: false, lyric_y: 1.0, backdrop: 3, sung: 2, bounce: true, glow: true, fade: false, upper: true, split: true, box_bg: 2, box_border: true, box_w: 0.9, box_h: 1.2, note_size: 1.5, guides: true, countdown: false, sparks: false, bursts: true, rating: false, scene: 3, cover_bg: true, band: 2, lead_in: true, pale: true };
        assert!(Look::from_config(Some(&l.to_config())) == l);
        assert!(Look::from_config(None) == Look::default());
        assert!(Look::from_config(Some("oscuro=5;notas=x")) == Look { dim: 0.95, ..Look::default() });
    }
}
