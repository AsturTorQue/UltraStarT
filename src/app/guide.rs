//! The guided tour: a card that goes from one part of the program to the next, with the part it
//! talks about lit and the rest in the shade. Some parts can be tried while the card explains them.

use super::*;
use egui::{Align2, FontId, Rect, RichText, Sense, Stroke, StrokeKind};

/// Where a step of the tour happens.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Place {
    Any,
    Home,
    Editor,
}

pub(super) struct Step {
    place: Place,
    /// What is lit (a name given with `anchor`), or nothing.
    pub(super) key: &'static str,
    pub(super) icon: &'static str,
    title: &'static str,
    text: &'static str,
    points: &'static [&'static str],
    /// Points about things that the simple mode hides.
    more: &'static [&'static str],
    tip: &'static str,
    /// What can be tried right now: then the lit part (and its keys) works during the tour.
    try_it: &'static str,
    /// The step of the song shown in the left panel meanwhile.
    open: Option<usize>,
}

const NONE: Step = Step { place: Place::Any, key: "", icon: "", title: "", text: "", points: &[], more: &[], tip: "", try_it: "", open: None };

pub(super) const TOUR: &[Step] = &[
    Step {
        icon: "⭐",
        title: "¡Bienvenido a UltraStarT!",
        text: "Aquí conviertes cualquier canción en un karaoke, sin saber música. En un par de minutos verás dónde está cada cosa y en qué orden se usa.",
        points: &[
            "Inicio: cómo empezar una canción.",
            "El editor: cómo se corrige, con una canción ya abierta.",
            "El final: cómo guardarla y cantarla.",
        ],
        tip: "Muévete con los botones o con las teclas ← y →. Con Esc sales, y puedes repetirlo cuando quieras desde el menú Ayuda.",
        ..NONE
    },
    Step {
        place: Place::Home,
        key: "home_game",
        icon: "🎮",
        title: "¿Solo quieres cantar?",
        text: "Este botón abre el juego de karaoke: eliges una canción de tu biblioteca y se canta a pantalla completa.",
        points: &["Jugadores: hasta 6, cada uno con su micrófono.", "Puntos: cuanto más te acercas al tono de la canción, más sumas.", "Modo kiosko: pensado para la tele y para las fiestas."],
        tip: "Prepara antes los micrófonos en Herramientas → «🎤 Configurar micrófonos…».",
        ..NONE
    },
    Step {
        place: Place::Home,
        key: "home_auto",
        icon: "✨",
        title: "Decide cuánto hace la app",
        text: "Antes de abrir una canción, elige cuánto trabajo quieres que haga la app ella sola.",
        points: &[
            "✨ Todo automático: aísla la voz, quita los coros, saca las notas y pone la letra.",
            "🔍 Solo sacar las notas: encuentra el ritmo y la melodía; la letra la pones tú.",
            "✋ Nada, lo hago yo: se abre el editor y tú decides cada paso.",
        ],
        try_it: "Elige ya la tuya. Para empezar, la mejor es «✨ Todo automático»: tarda varios minutos, pero después solo queda revisar.",
        ..NONE
    },
    Step {
        place: Place::Home,
        key: "home_file",
        icon: "📂",
        title: "Empieza con un archivo",
        text: "Elige una canción o un videoclip de tu ordenador. Se crea un proyecto: una carpeta con el audio, la letra, la portada y todo lo demás.",
        points: &["Formatos: MP3, OGG, OPUS, WAV, FLAC, M4A o casi cualquier vídeo.", "Más rápido: arrastra el archivo y suéltalo sobre la ventana."],
        tip: "Para la primera, busca una canción lenta, con un solo cantante y que te sepas de memoria.",
        ..NONE
    },
    Step {
        place: Place::Home,
        key: "home_yt",
        icon: "▶",
        title: "O con un enlace de YouTube",
        text: "Pega el enlace y pulsa «Descargar y crear proyecto»: se bajan el audio, el vídeo y la portada, y la canción se abre sola.",
        points: &["¿Falta yt-dlp? Es el programa que descarga: aquí mismo sale un botón para instalarlo."],
        more: &["Formatos: ahí se elige la calidad. Si no sabes qué poner, déjalo como está."],
        tip: "Mejor la versión de estudio: algunos videoclips llevan escenas habladas o pausas que descolocan la letra.",
        ..NONE
    },
    Step {
        place: Place::Home,
        key: "home_open",
        icon: "📝",
        title: "O con una canción que ya tienes",
        text: "Abre un .txt de UltraStar para corregirlo: se cargan también su audio y su vídeo.",
        points: &["Probar con el ejemplo: una canción preparada para trastear sin miedo.", "Importar MIDI: empieza desde la melodía de un archivo .mid o .kar."],
        ..NONE
    },
    Step {
        place: Place::Home,
        key: "home_library",
        icon: "📚",
        title: "Tu biblioteca",
        text: "Aquí están todas tus canciones, para buscarlas, filtrarlas y seguir con ellas donde las dejaste.",
        points: &["Cambiar carpeta…: elige la carpeta de canciones de tu UltraStar y verás también las que ya tenías."],
        tip: "Las canciones de esta carpeta son las que salen en el «🎮 Modo Juego».",
        ..NONE
    },
    Step {
        place: Place::Editor,
        key: "steps",
        icon: "🗺",
        title: "Cinco pasos, de izquierda a derecha",
        text: "Esto ya es el editor. Una canción se hace en este orden; pulsa un paso para ir a él. Los que están hechos llevan un ✔.",
        points: &["1 y 2: se separa la voz de la música y se sacan las notas y el ritmo.", "3: se escribe la letra y se reparte en sílabas.", "4 y 5: se ponen el título y la portada, y se guarda."],
        tip: "Puedes volver a un paso anterior cuando quieras: cambiar de paso no borra nada.",
        ..NONE
    },
    Step {
        place: Place::Editor,
        key: "left",
        icon: "🔧",
        title: "Las herramientas de cada paso",
        text: "Aquí salen los botones del paso en el que estás. Empieza por arriba y ve bajando.",
        points: &["¿Para qué sirve un botón? Deja el ratón quieto encima y te lo explica.", "¿Y después? El botón de abajo te lleva al paso siguiente."],
        tip: "¿Quieres ver más mapa? F7 esconde este panel y F8 el de la derecha. Con la misma tecla vuelven.",
        ..NONE
    },
    Step {
        place: Place::Editor,
        key: "editor",
        icon: "🎹",
        title: "El mapa de notas",
        text: "Cada barra es una sílaba que hay que cantar: cuanto más arriba, más aguda; cuanto más larga, más dura.",
        points: &[
            "Línea naranja: la voz de verdad. Las barras deberían seguirla.",
            "Raya bajo la nota: verde, casa con la voz; amarillo, casi; rojo, hay que revisarla.",
            "Con el ratón: arrastra una barra para moverla y su borde para alargarla. Doble clic en un hueco crea otra.",
        ],
        try_it: "Pulsa una barra, o arrástrala. Con Ctrl+Z se deshace.",
        ..NONE
    },
    Step {
        place: Place::Editor,
        key: "right",
        icon: "🔎",
        title: "Arreglar una nota",
        text: "Al elegir una nota, aquí la escuchas, la comparas con la voz y le cambias el tono.",
        points: &[
            "E y B: con E oyes ese trozo de la canción; con B, la canción, la nota y las dos a la vez.",
            "J: te lleva a la siguiente nota dudosa y te dice qué le pasa.",
            "H y U: H aplica el arreglo que propone y U la da por buena.",
        ],
        try_it: "Pulsa la tecla B y fíjate en si la nota suena igual que la voz.",
        ..NONE
    },
    Step {
        place: Place::Editor,
        key: "transport",
        icon: "🔊",
        title: "Escuchar y probar",
        text: "Pon la canción en marcha y comprueba que cada barra llega a la línea justo cuando se canta.",
        points: &["Espacio: reproduce y para.", "Vista previa: la canción a pantalla completa, como se verá al cantarla."],
        more: &["Velocidad: más lenta para oír bien cada sílaba; el tono no cambia.", "🎤 Cantar: pruébala con tu micrófono y mira tu puntuación."],
        try_it: "Pulsa ▶ y sigue la línea por el mapa.",
        ..NONE
    },
    Step {
        place: Place::Editor,
        key: "menu",
        icon: "📋",
        title: "Lo demás está en los menús",
        text: "No hace falta aprendérselos. Basta con saber qué hay en cada uno.",
        points: &[
            "Archivo: abrir, guardar, MIDI y enviar la canción a UltraStar.",
            "Editar: deshacer, la revisión rápida y los arreglos de toda la canción.",
            "Herramientas: micrófonos, entrenar la voz, convertir archivos y la IA.",
            "Ayuda: el manual, los atajos y este recorrido.",
        ],
        ..NONE
    },
    Step {
        place: Place::Editor,
        key: "left",
        icon: "💾",
        title: "Guardar y llevarla al juego",
        text: "En el paso 5 guardas la canción y la copias a tu juego.",
        points: &["Ctrl+S: guarda en cualquier momento.", "Si falta algo: sale una lista, y cada aviso te lleva a su sitio.", "🎤 Enviar a UltraStar: copia la carpeta entera a las canciones de tu juego."],
        open: Some(4),
        ..NONE
    },
    Step {
        icon: "⚠",
        title: "Cántala antes de compartirla",
        text: "La IA ahorra muchísimo trabajo, pero se equivoca: las notas, el ritmo y la letra pueden tener fallos. Corrígelos en este orden:",
        points: &[
            "Primero, el tiempo: si todo va adelantado o atrasado, ajusta el GAP con la voz.",
            "Segundo, la letra: que cada sílaba caiga en su nota.",
            "Tercero, los tonos: con J vas de una nota dudosa a otra.",
        ],
        tip: "Al acabar, cántala entera: donde te pierdas sin motivo, ahí hay algo que corregir.",
        ..NONE
    },
    Step {
        icon: "🚀",
        title: "¡Ya puedes empezar!",
        text: "Elige una canción y deja que la app haga la primera versión. Si te atascas, el manual te lleva de la mano.",
        points: &["F1: abre el manual en cualquier momento.", "Ayuda: desde ese menú puedes repetir este recorrido."],
        ..NONE
    },
];

/// The chapter of the manual offered at the end: «Tu primera canción, paso a paso».
const FIRST_SONG: usize = 2;
const CARD_W: f32 = 460.0;

/// What the tour has to put back when it ends.
#[derive(Default)]
pub(super) struct Guide {
    /// It opened the sample song itself.
    pub(super) demo: bool,
    /// The step of the song that was open in the left panel.
    step_was: Option<usize>,
}

/// The part of the tour a step belongs to.
fn part(i: usize) -> &'static str {
    match TOUR[i].place {
        Place::Home => t("Inicio"),
        Place::Editor => t("El editor"),
        Place::Any if i == 0 => t("Bienvenida"),
        Place::Any => t("Para terminar"),
    }
}

/// Where the card goes: next to what is lit or, if it doesn't fit, where it covers least of it.
fn place_card(screen: Rect, target: Option<Rect>, size: Vec2) -> Pos2 {
    let room = screen.shrink(10.0);
    let inside = |p: Pos2| Pos2::new(p.x.min(room.max.x - size.x).max(room.min.x), p.y.min(room.max.y - size.y).max(room.min.y));
    let Some(r) = target else { return inside(screen.center() - size / 2.0) };
    let gap = 20.0;
    let mid = r.center() - size / 2.0;
    let covers = |p: &Pos2| {
        let c = Rect::from_min_size(*p, size).intersect(r);
        if c.is_positive() { c.area() } else { 0.0 }
    };
    [
        Pos2::new(mid.x, r.max.y + gap),
        Pos2::new(mid.x, r.min.y - gap - size.y),
        Pos2::new(r.max.x + gap, mid.y),
        Pos2::new(r.min.x - gap - size.x, mid.y),
        room.max - size,
        Pos2::new(room.min.x, room.max.y),
        Pos2::new(room.max.x, room.min.y),
        room.min,
    ]
    .map(inside)
    .into_iter()
    .min_by(|a, b| covers(a).total_cmp(&covers(b)))
    .unwrap_or(room.min)
}

/// The arrow from the card to what is lit: its tip and the other two corners.
fn arrow(card: Rect, r: Rect) -> Option<[Pos2; 3]> {
    const L: f32 = 11.0;
    let x = r.center().x.clamp(card.min.x + 26.0, card.max.x - 26.0);
    let y = r.center().y.clamp(card.min.y + 26.0, card.max.y - 26.0);
    let (tip, side) = if r.max.y <= card.min.y {
        (Pos2::new(x, card.min.y - L), Vec2::new(L, L))
    } else if r.min.y >= card.max.y {
        (Pos2::new(x, card.max.y + L), Vec2::new(L, -L))
    } else if r.max.x <= card.min.x {
        (Pos2::new(card.min.x - L, y), Vec2::new(L, L))
    } else if r.min.x >= card.max.x {
        (Pos2::new(card.max.x + L, y), Vec2::new(-L, L))
    } else {
        return None;
    };
    let other = if r.max.y <= card.min.y || r.min.y >= card.max.y { Vec2::new(-side.x, side.y) } else { Vec2::new(side.x, -side.y) };
    Some([tip, tip + side, tip + other])
}

impl App {
    /// Keep where something is, for the tour.
    pub(super) fn anchor(&mut self, key: &'static str, r: Rect) {
        self.anchors.insert(key, r);
    }

    /// The same for the start screen, which may have to be scrolled to see it.
    pub(super) fn anchor_in_view(&mut self, ui: &egui::Ui, key: &'static str, r: Rect) {
        self.anchor(key, r);
        let lit = self.tour.and_then(|i| TOUR.get(i)).is_some_and(|s| s.key == key);
        if lit && !self.show_setup && !ui.clip_rect().expand(1.0).contains_rect(r) {
            ui.scroll_to_rect(r, Some(egui::Align::Center));
        }
    }

    pub(super) fn start_tour(&mut self) {
        self.show_manual = false;
        let first = TOUR.iter().position(|s| s.place == Place::Editor).unwrap_or(0);
        self.tour_to(if self.screen == Screen::Home { 0 } else { first });
    }

    /// Go to a step, opening the screen it talks about.
    pub(super) fn tour_to(&mut self, i: usize) {
        let Some(s) = TOUR.get(i) else { return };
        // (what was being heard belongs to the step before)
        if self.player.playing {
            self.toggle_play();
        }
        match s.place {
            Place::Home => self.screen = Screen::Home,
            Place::Editor => {
                if self.audio.is_none() && self.song.notes.is_empty() && self.job.is_none() {
                    self.load_demo();
                    self.guide.demo = true;
                }
                self.screen = Screen::Editor;
            }
            Place::Any => {}
        }
        match s.open {
            Some(n) => {
                self.guide.step_was.get_or_insert(self.step);
                self.step = n;
            }
            None => self.step = self.guide.step_was.take().unwrap_or(self.step),
        }
        self.tour = Some(i);
    }

    fn finish_tour(&mut self) {
        self.tour = None;
        let was = std::mem::take(&mut self.guide);
        self.step = was.step_was.unwrap_or(self.step);
        // the sample opened for the tour goes away with it, back to where songs are made
        if was.demo && self.txt_path.is_none() && self.song.audio_file == "ejemplo.wav" {
            self.close_song(false);
            self.status.clear();
        }
        self.config.set("recorrido_visto", "1");
        self.config.save();
    }

    /// The keys during the tour. Returns whether the rest of the program must ignore them.
    pub(super) fn tour_keys(&mut self, ctx: &egui::Context) -> bool {
        let Some(i) = self.tour.filter(|i| *i < TOUR.len()) else { return false };
        if ctx.wants_keyboard_input() {
            return false;
        }
        let take = |k: Key| ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, k));
        let last = i + 1 == TOUR.len();
        // (Enter on a button reached with Tab presses that button)
        let enter = ctx.memory(|m| m.focused().is_none()) && take(Key::Enter);
        if take(Key::Escape) || (enter && last) {
            self.finish_tour();
        } else if (take(Key::ArrowRight) || enter) && !last {
            self.tour_to(i + 1);
        } else if take(Key::ArrowLeft) && i > 0 {
            self.tour_to(i - 1);
        } else if !TOUR[i].try_it.is_empty() {
            return !ctx.input(|i| [Key::Space, Key::E, Key::B].iter().any(|k| i.key_pressed(*k)) || (i.modifiers.command && i.key_pressed(Key::Z)));
        }
        true
    }

    pub(super) fn tour_overlay(&mut self, ctx: &egui::Context) {
        let Some(i) = self.tour else { return };
        let Some(s) = TOUR.get(i) else { return self.finish_tour() };
        // something was opened meanwhile (a file dropped on the window): don't hide it
        if (s.place == Place::Home && self.screen != Screen::Home) || (s.place == Place::Editor && self.screen != Screen::Editor) {
            self.finish_tour();
            return;
        }
        if s.key == "right" && self.selected.is_empty() && !self.song.notes.is_empty() {
            // the panel has little to show without a note
            self.selected.insert(8.min(self.song.notes.len() - 1));
        }
        let screen = ctx.screen_rect();
        let target = self.anchors.get(s.key).map(|r| r.expand(5.0).intersect(screen.shrink(3.0))).filter(|r| r.is_positive());
        self.tour_shade(ctx, target, !s.try_it.is_empty());

        // a new card for each step, so that it is measured before being placed
        let id = egui::Id::new("tour_card").with(i);
        let w = CARD_W.min(screen.width() - 20.0);
        let size = ctx.memory(|m| m.area_rect(id)).map_or(Vec2::new(w, 330.0), |r| r.size());
        let mut next = None;
        let th = self.th;
        egui::Area::new(id).order(egui::Order::Tooltip).fixed_pos(place_card(screen, target, size)).show(ctx, |ui| {
            let shadow = egui::Shadow { offset: [0, 8], blur: 28, spread: 2, color: Color32::from_black_alpha(140) };
            let frame = egui::Frame::new().fill(th.window).stroke(Stroke::new(1.5_f32, th.accent)).corner_radius(14.0).inner_margin(18.0).shadow(shadow);
            let card = frame.show(ui, |ui| {
                ui.set_width(w - 36.0);
                self.tour_card(ui, i, screen.height(), &mut next);
            });
            let card = card.response.rect;
            if let Some(a) = target.and_then(|r| arrow(card, r)) {
                ui.painter().with_clip_rect(screen).add(egui::Shape::convex_polygon(a.to_vec(), th.accent, Stroke::NONE));
            }
        });
        match next {
            Some(Go::To(n)) => self.tour_to(n),
            Some(Go::End) => self.finish_tour(),
            Some(Go::Manual) => {
                self.finish_tour();
                self.manual_chapter = FIRST_SONG;
                self.manual_jump = None;
                self.manual_query.clear();
                self.open_manual();
            }
            None => {}
        }
    }

    /// Everything but the target in the shade, where clicks do nothing.
    fn tour_shade(&self, ctx: &egui::Context, target: Option<Rect>, live: bool) {
        let screen = ctx.screen_rect();
        let around = |r: Rect| {
            [
                Rect::from_min_max(screen.min, Pos2::new(screen.max.x, r.min.y)),
                Rect::from_min_max(Pos2::new(screen.min.x, r.max.y), screen.max),
                Rect::from_min_max(Pos2::new(screen.min.x, r.min.y), Pos2::new(r.min.x, r.max.y)),
                Rect::from_min_max(Pos2::new(r.max.x, r.min.y), Pos2::new(screen.max.x, r.max.y)),
            ]
        };
        let blocked = match target {
            Some(r) if live => around(r).to_vec(),
            _ => vec![screen],
        };
        for (k, r) in blocked.into_iter().enumerate() {
            let size = r.size().max(Vec2::ZERO);
            egui::Area::new(egui::Id::new("tour_shade").with(k)).order(egui::Order::Foreground).fixed_pos(r.min).constrain(false).fade_in(false).show(ctx, |ui| {
                ui.allocate_exact_size(size, Sense::click_and_drag());
                if k > 0 {
                    return;
                }
                let p = ui.painter().with_clip_rect(screen);
                let shade = Color32::from_black_alpha(if self.th.dark { 165 } else { 135 });
                let Some(r) = target else {
                    p.rect_filled(screen, 0.0, shade);
                    return;
                };
                // the light slides from one place to the next
                let to = |n: &str, v: f32| ctx.animate_value_with_time(egui::Id::new("tour_light").with(n), v, 0.22);
                let r = Rect::from_min_max(Pos2::new(to("x0", r.min.x), to("y0", r.min.y)), Pos2::new(to("x1", r.max.x), to("y1", r.max.y)));
                for side in around(r) {
                    p.rect_filled(side, 0.0, shade);
                }
                for (out, a) in [(7.0_f32, 0.12), (4.5, 0.25), (2.0, 1.0)] {
                    p.rect_stroke(r.expand(out - 2.0), 1.0 + out, Stroke::new(if a < 1.0 { 5.0_f32 } else { 2.5 }, self.th.accent.gamma_multiply(a)), StrokeKind::Middle);
                }
            });
        }
    }

    fn tour_card(&self, ui: &mut egui::Ui, i: usize, height: f32, next: &mut Option<Go>) {
        let (s, th, total) = (&TOUR[i], self.th, TOUR.len());
        let last = i + 1 == total;
        ui.spacing_mut().item_spacing = Vec2::new(8.0, 7.0);

        // --- how far it is: a bar per step, to jump to any of them
        ui.horizontal(|ui| {
            ui.label(RichText::new(part(i)).size(13.0).strong().color(th.accent));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(RichText::new(tf("{} de {}", &[(i + 1).to_string(), total.to_string()])).size(13.0).color(th.dim));
            });
        });
        let (bar, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 14.0), Sense::hover());
        let each = bar.width() / total as f32;
        for (k, step) in TOUR.iter().enumerate() {
            let r = Rect::from_min_size(Pos2::new(bar.min.x + each * k as f32, bar.min.y), Vec2::new(each, bar.height()));
            let name = format!("{}. {}", k + 1, t(step.title));
            let b = ui.interact(r, ui.id().with(("tour_bar", k)), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(&name);
            b.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, &name));
            let hot = b.hovered() || b.has_focus();
            let col = if k <= i { th.accent } else { th.dim.gamma_multiply(if hot { 0.8 } else { 0.35 }) };
            ui.painter().rect_filled(Rect::from_center_size(r.center(), Vec2::new(each - 4.0, if hot || k == i { 7.0 } else { 4.0 })), 3.5, col);
            if b.clicked() {
                *next = Some(Go::To(k));
            }
        }
        ui.add_space(2.0);

        // --- what it says (it scrolls if the window is very low)
        egui::ScrollArea::vertical().id_salt(("tour_text", i)).max_height((height - 190.0).max(90.0)).show(ui, |ui| {
            ui.horizontal(|ui| {
                let (r, _) = ui.allocate_exact_size(Vec2::splat(42.0), Sense::hover());
                ui.painter().circle_filled(r.center(), 21.0, th.accent.gamma_multiply(0.2));
                ui.painter().text(r.center(), Align2::CENTER_CENTER, s.icon, FontId::proportional(21.0), th.text);
                ui.add(egui::Label::new(RichText::new(t(s.title)).size(21.0).strong().color(th.text)).wrap());
            });
            ui.add(egui::Label::new(RichText::new(t(s.text)).size(15.0).color(th.text)).wrap());
            let more: &[&str] = if self.simple { &[] } else { s.more };
            for p in s.points.iter().chain(more) {
                ui.horizontal_top(|ui| {
                    let (r, _) = ui.allocate_exact_size(Vec2::new(10.0, 20.0), Sense::hover());
                    ui.painter().circle_filled(r.center(), 2.8, th.accent);
                    self.tour_point(ui, t(p));
                });
            }
            for (sign, col, text) in [("💡", GOLD, s.tip), ("👉", crate::theme::good(), s.try_it)] {
                if text.is_empty() {
                    continue;
                }
                ui.add_space(2.0);
                kit::notice(ui, col, |ui| {
                    ui.horizontal_top(|ui| {
                        ui.label(RichText::new(sign).size(15.0).color(if th.dark { col } else { th.text }));
                        ui.vertical(|ui| {
                            if sign == "👉" {
                                ui.label(RichText::new(t("Pruébalo ahora")).size(14.0).strong().color(th.text));
                            }
                            ui.add(egui::Label::new(RichText::new(t(text)).size(14.0).color(th.text)).wrap());
                        });
                    });
                });
            }
        });
        ui.add_space(4.0);

        // --- the buttons, always in the same place
        if last && kit::wide(ui, true, t("📖 Abrir la guía de tu primera canción")).clicked() {
            *next = Some(Go::Manual);
        }
        let size = kit::fit(ui, [t("¡A crear!"), t("Siguiente »"), t("« Anterior")]) + Vec2::new(10.0, 6.0);
        ui.allocate_ui_with_layout(Vec2::new(ui.available_width(), size.y), egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let go = egui::Button::new(RichText::new(if last { t("¡A crear!") } else { t("Siguiente »") }).strong()).fill(th.accent.linear_multiply(0.6));
            if ui.add(go.min_size(size)).clicked() {
                *next = Some(if last { Go::End } else { Go::To(i + 1) });
            }
            if ui.add_enabled(i > 0, egui::Button::new(t("« Anterior")).min_size(size)).clicked() {
                *next = Some(Go::To(i - 1));
            }
            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                if !last && ui.add(egui::Button::new(RichText::new(t("Saltar el recorrido")).size(13.5).color(th.dim)).frame(false)).clicked() {
                    *next = Some(Go::End);
                }
            });
        });
    }

    /// A point of the list; what comes before its first «: » or «? » stands out.
    fn tour_point(&self, ui: &mut egui::Ui, text: &str) {
        let cut = [": ", "? "].iter().filter_map(|m| text.find(m).map(|k| k + 1)).min().unwrap_or(0);
        let (name, rest) = text.split_at(cut);
        let mut job = egui::text::LayoutJob::default();
        let style = |color| egui::TextFormat { font_id: FontId::proportional(14.5), color, ..Default::default() };
        job.append(name, 0.0, style(if self.th.dark { self.th.accent } else { self.th.text }));
        job.append(rest, 0.0, style(self.th.text));
        ui.add(egui::Label::new(job).wrap());
    }
}

/// What was pressed in the card.
enum Go {
    To(usize),
    End,
    Manual,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_text_of_the_tour_is_translated() {
        let known: std::collections::HashSet<&str> = crate::i18n_table::TABLE.iter().filter(|r| r.iter().all(|x| !x.is_empty())).map(|r| r[0]).collect();
        let all = TOUR.iter().flat_map(|s| [s.title, s.text, s.tip, s.try_it].into_iter().chain(s.points.iter().copied()).chain(s.more.iter().copied()));
        let missing: Vec<_> = all.filter(|x| !x.is_empty() && !known.contains(x)).collect();
        assert!(missing.is_empty(), "{missing:#?}");
    }

    #[test]
    fn the_card_stays_in_the_window_and_off_what_it_explains() {
        for screen in [Vec2::new(1280.0, 720.0), Vec2::new(800.0, 600.0), Vec2::new(480.0, 400.0)] {
            let screen = Rect::from_min_size(Pos2::ZERO, screen);
            let size = Vec2::new(CARD_W.min(screen.width() - 20.0), 330.0);
            for r in [Rect::from_min_size(Pos2::new(5.0, 5.0), Vec2::new(200.0, 40.0)), Rect::from_min_size(screen.max - Vec2::new(205.0, 45.0), Vec2::new(200.0, 40.0)), screen.shrink(4.0)] {
                let card = Rect::from_min_size(place_card(screen, Some(r), size), size);
                assert!(screen.contains_rect(card), "{screen:?} {r:?} {card:?}");
                if r.height() < 50.0 && screen.height() > 500.0 {
                    assert!(!card.intersects(r), "{r:?} {card:?}");
                    let a = arrow(card, r).unwrap();
                    assert!(a[0].distance(r.clamp(a[0])) < card.center().distance(r.center()));
                }
            }
        }
    }
}
