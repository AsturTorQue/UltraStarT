//! «Revisión rápida»: every suspicious spot of the song in one list (notes without voice,
//! ghost notes, notes on top of others, one long note cut in pieces, octave jumps, odd tones,
//! notes without a syllable…), visited one by one with the keyboard and fixed with one key:
//! J next · Mayús+J previous · H fix · U it's fine · E listen · B A/B.
//! And the editing tips, always at hand.

use super::assist::Doubt;
use super::*;
use egui::RichText;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum TourKind {
    Silent,
    Ghost,
    Overlap,
    /// the same sung note cut in two: (the second piece)
    Split(usize),
    Octave(i32),
    Pitch(i32),
    NoLyric,
    NoVoice,
    Long,
}

impl TourKind {
    fn what(self) -> String {
        match self {
            TourKind::Silent => t("nota sin voz: puede ser falsa (y haber descolocado la letra de su frase)").to_string(),
            TourKind::Ghost => t("nota fantasma: muy corta, suelta o lejos del tono de la voz").to_string(),
            TourKind::Overlap => Doubt::Overlap.text(),
            TourKind::Split(_) => t("parece el mismo canto partido en dos notas").to_string(),
            TourKind::Octave(s) => tf("salta una octava respecto a la melodía de alrededor ({})", &[format!("{s:+}")]),
            TourKind::Pitch(d) => Doubt::Pitch(d).text(),
            TourKind::NoLyric => Doubt::NoLyric.text(),
            TourKind::NoVoice => Doubt::NoVoice.text(),
            TourKind::Long => Doubt::Long.text(),
        }
    }

    /// What «H» does (None: no automatic fix, listen and decide).
    fn fix(self) -> Option<String> {
        Some(match self {
            TourKind::Silent | TourKind::Ghost => t("Borrar y pasar su sílaba a la siguiente").to_string(),
            TourKind::Overlap => t("Arreglar el solape").to_string(),
            TourKind::Split(_) => t("Unir las dos notas").to_string(),
            TourKind::Octave(s) => tf("Mover {} semitonos", &[format!("{s:+}")]),
            TourKind::Pitch(d) => tf("Poner el tono de la voz ({} semitonos)", &[format!("{d:+}")]),
            TourKind::NoLyric => t("Poner «~» (alarga la sílaba anterior)").to_string(),
            TourKind::NoVoice | TourKind::Long => return None,
        })
    }
}

/// The editing tips (shown in the note panel and in the quick review).
fn tips() -> Vec<&'static str> {
    vec![
        t("J salta al siguiente problema (Mayús+J al anterior), H lo arregla y U lo da por bueno."),
        t("E escucha la nota con la canción; B alterna audio, nota y los dos (A/B) para comparar."),
        t("Rojo: la voz no canta ahí · naranja: nota dudosa · morado: «Limpiar notas» la cambiaría."),
        t("Una nota falsa que se ha comido una sílaba: Mayús+Supr la borra y su sílaba pasa a la siguiente."),
        t("Letra adelantada o atrasada: selecciona la nota donde empieza el fallo y pulsa Alt+← o Alt+→."),
        t("Una frase con la letra revuelta: escríbela en «Letra de la frase» y pulsa «✏ Repartir», o «🎤 Recolocar con la voz»."),
        t("Arrastra la sílaba (el texto encima de la nota) a otra nota para moverla; si ya tiene una, se intercambian."),
        t("Un canto largo partido en varias notas: selecciónalas (Mayús+clic) y pulsa M para unirlas; las sílabas se juntan."),
        t("Una nota que debería ser dos: K la corta donde está la línea de reproducción; S la parte por la mitad."),
        t("Tono: P pone el que canta la voz; ↑/↓ un semitono; Mayús+↑/↓ una octava."),
        t("Tiempo: ←/→ mueve la nota un pulso; Mayús+←/→ la alarga o acorta; A la ajusta a donde canta la voz."),
        t("Dónde acaba una nota: donde la voz deja de sostener la vocal (la línea naranja se corta o salta de tono, o la onda baja). La consonante final no cuenta."),
        t("Mejor un pelín corta que larga: entre sílabas deja 1 o 2 pulsos libres, y al final de la frase corta donde el sonido se apaga, sin la respiración ni el eco."),
        t("Clic en el borde de una nota (se marca en amarillo): ←/→ cambian ese borde. Clic en el centro: ←/→ vuelven a moverla."),
        t("Ctrl+←/→ mueve esta nota y todas las de detrás (para acortar o alargar una pausa); con Mayús, de 4 en 4."),
        t("X activa la goma: borra las notas por las que pasas el ratón (otra vez X para quitarla)."),
        t("Ctrl+Z deshace cualquier cambio; Ctrl+Mayús+Z lo rehace."),
    ]
}

impl App {
    /// Every suspicious spot of the singer being edited, in order.
    pub(super) fn tour_items(&self) -> Vec<(usize, TourKind)> {
        let mut found: std::collections::BTreeMap<usize, TourKind> = Default::default();
        let mut put = |i: usize, k: TourKind| {
            found.entry(i).or_insert(k);
        };
        let mine = |i: usize| self.song.notes.get(i).is_some_and(|n| n.player == self.active_player);
        let ok = |i: usize| !self.reviewed.contains(&fixes::review_key(&self.song.notes[i]));
        // most certain first: a note keeps the first reason found
        let mut silent: Vec<usize> = self.silent_set().into_iter().collect();
        silent.sort();
        for i in silent {
            if mine(i) && ok(i) {
                put(i, TourKind::Silent);
            }
        }
        let plan = self.cleanup_plan();
        // a ghost with a syllable may well be a real quick syllable (fast songs, rap): only
        // the ones without lyrics, which go without touching anything else (the ones with a
        // syllable and without voice are already above)
        for &i in &plan.ghosts {
            let t = self.song.notes[i].text.trim();
            if ok(i) && (t.is_empty() || t == "~") {
                put(i, TourKind::Ghost);
            }
        }
        let doubts = self.doubtful_notes();
        for &(i, d) in &doubts {
            if d == Doubt::Overlap {
                put(i, TourKind::Overlap);
            }
        }
        for &(a, b) in &plan.joins {
            if ok(a) {
                put(a, TourKind::Split(b));
            }
        }
        for &(i, s) in &plan.octaves {
            if ok(i) {
                put(i, TourKind::Octave(s));
            }
        }
        for &(i, d) in &doubts {
            put(
                i,
                match d {
                    Doubt::Pitch(x) => TourKind::Pitch(x),
                    Doubt::NoVoice => TourKind::NoVoice,
                    Doubt::NoLyric => TourKind::NoLyric,
                    Doubt::Overlap => TourKind::Overlap,
                    Doubt::Long => TourKind::Long,
                },
            );
        }
        let mut v: Vec<(usize, TourKind)> = found.into_iter().collect();
        v.sort_by_key(|x| (self.song.notes[x.0].start, x.0));
        v
    }

    /// Go to the next (or previous) spot after the selected note, and listen to it.
    pub(super) fn tour_go(&mut self, dir: i32) {
        self.tour_open = true;
        let items = self.tour_items();
        if items.is_empty() {
            self.status = t("No queda nada sospechoso").into();
            return;
        }
        let cur = self.sel_vec().first().map(|&i| (self.song.notes[i].start, i));
        let key = |x: &(usize, TourKind)| (self.song.notes[x.0].start, x.0);
        let pick = match (cur, dir > 0) {
            (None, _) => items.first(),
            (Some(c), true) => items.iter().find(|x| key(x) > c).or(items.first()),
            (Some(c), false) => items.iter().rev().find(|x| key(x) < c).or(items.last()),
        };
        if let Some(&(i, k)) = pick {
            self.tour_show(i, k);
        }
    }

    fn tour_show(&mut self, i: usize, k: TourKind) {
        self.selected = [i].into_iter().collect();
        let n = &self.song.notes[i];
        let b = n.start as f64;
        let w = 40.0;
        if b < self.view.scroll_beat + 4.0 || b > self.view.scroll_beat + w * 1.5 {
            self.view.scroll_beat = b - 12.0;
        }
        self.view.pitch_top = n.pitch as f32 + 60.0 + 8.0;
        self.status = tf("Nota «{}»: {}", &[n.text.trim().to_string(), k.what()]);
        if self.audition_on_change {
            self.audition_selected(Listen::Both);
        }
    }

    /// The spot of the selected note, if it is one.
    fn tour_current(&self, items: &[(usize, TourKind)]) -> Option<(usize, TourKind)> {
        let sel = self.sel_vec();
        if sel.len() != 1 {
            return None;
        }
        items.iter().find(|x| x.0 == sel[0]).copied()
    }

    /// «H»: fix the spot of the selected note, then go on to the next one.
    pub(super) fn tour_fix(&mut self) {
        let items = self.tour_items();
        let Some((i, k)) = self.tour_current(&items) else {
            self.tour_go(1);
            return;
        };
        let start = self.song.notes[i].start;
        match k {
            TourKind::Silent | TourKind::Ghost => {
                self.selected = [i].into_iter().collect();
                self.delete_selected_keep_lyrics();
            }
            TourKind::Overlap => {
                self.push_undo();
                crate::check::fix(&mut self.song, &[crate::check::Kind::Overlap]);
                self.song.sort_notes();
            }
            TourKind::Split(b) => {
                self.push_undo();
                let plan = cleanup::CleanupPlan { joins: vec![(i, b)], ..Default::default() };
                self.song.notes = cleanup::apply(&self.song, &plan);
                self.song.sort_notes();
            }
            TourKind::Octave(s) | TourKind::Pitch(s) => {
                self.push_undo();
                self.song.notes[i].pitch += s;
                self.after_pitch_change();
            }
            TourKind::NoLyric => {
                self.push_undo();
                self.song.notes[i].text = "~".into();
            }
            TourKind::NoVoice | TourKind::Long => {
                self.status = t("Esta no tiene arreglo automático: escúchala (E o B) y corrígela a mano, o pulsa U si está bien").into();
                return;
            }
        }
        self.dirty = true;
        let fixed = k.fix().unwrap_or_default();
        // on to the next spot after where this one was
        let items = self.tour_items();
        let next = items.iter().find(|x| self.song.notes[x.0].start > start).or(items.first()).copied();
        match next {
            Some((j, kk)) => {
                self.tour_show(j, kk);
                self.status = format!("✔ {fixed} · {}", self.status);
            }
            None => {
                self.selected.clear();
                self.status = format!("✔ {fixed} · {}", t("No queda nada sospechoso"));
            }
        }
    }

    /// «U»: this one is fine (it isn't shown again; saved with the song).
    pub(super) fn tour_ok(&mut self) {
        let items = self.tour_items();
        if let Some((i, _)) = self.tour_current(&items) {
            self.reviewed.insert(fixes::review_key(&self.song.notes[i]));
            self.dirty = true;
        }
        self.tour_go(1);
    }

    pub(super) fn tips_ui(&self, ui: &mut egui::Ui) {
        for tip in tips() {
            ui.label(RichText::new(format!("• {tip}")).small());
        }
    }

    /// The other ways of reviewing and the tips, folded.
    pub(super) fn tips_panel(&mut self, ui: &mut egui::Ui) {
        let list = [
            kit::Tile::new(false, t("🔎 Revisión rápida (J)"), t("Recorre uno a uno todos los sitios sospechosos y arréglalos con una tecla")),
            kit::Tile::new(true, t("🎯 Revisión final"), t("Con la canción terminada: escúchala frase a frase y comprueba que las notas casan con la voz")),
        ];
        match kit::tiles(ui, &self.th, &list) {
            Some(false) => self.tour_go(1),
            Some(true) => self.open_final_check(),
            None => {}
        }
        egui::CollapsingHeader::new(t("💡 Trucos para corregir")).id_salt("tips_panel").default_open(false).show(ui, |ui| {
            self.tips_ui(ui);
        });
    }

    pub(super) fn tour_window(&mut self, ctx: &egui::Context) {
        if !self.tour_open || self.screen != Screen::Editor {
            return;
        }
        let items = self.tour_items();
        let cur = self.tour_current(&items);
        let mut open = true;
        let (mut go, mut fix, mut ok, mut listen) = (0, false, false, None);
        let dim = self.th.dim;
        Win::new(t("🔎 Revisión rápida"))
            .id(egui::Id::new("tour_window"))
            .open(&mut open)
            .collapsible(true)
            .resizable(false)
            .default_width(380.0)
            // over the map, next to the note panel; it can be moved
            .default_pos(ctx.screen_rect().right_bottom() - Vec2::new(380.0 + 380.0, 330.0))
            .show(ctx, |ui| {
                if items.is_empty() {
                    ui.label(RichText::new(t("✔ No queda nada sospechoso")).color(pitchcheck::MATCH_GOOD).strong());
                } else {
                    let pos = cur.and_then(|c| items.iter().position(|x| x.0 == c.0));
                    match (cur, pos) {
                        (Some((i, k)), Some(p)) => {
                            let n = &self.song.notes[i];
                            ui.label(RichText::new(tf("{} de {} · «{}»", &[(p + 1).to_string(), items.len().to_string(), n.text.trim().to_string()])).strong());
                            ui.label(k.what());
                        }
                        _ => {
                            ui.label(tf("{} sitios para revisar. Pulsa J para ir al primero.", &[items.len().to_string()]));
                        }
                    }
                    ui.horizontal_wrapped(|ui| {
                        if ui.button(t("◀ (Mayús+J)")).clicked() {
                            go = -1;
                        }
                        if ui.button(RichText::new(t("Siguiente ▶ (J)")).strong()).clicked() {
                            go = 1;
                        }
                    });
                    ui.horizontal_wrapped(|ui| {
                        let fix_label = cur.and_then(|c| c.1.fix());
                        let label = match &fix_label {
                            Some(f) => format!("🔧 {f} (H)"),
                            None => t("🔧 Sin arreglo automático").to_string(),
                        };
                        if ui.add_enabled(fix_label.is_some(), egui::Button::new(label)).clicked() {
                            fix = true;
                        }
                        if ui.add_enabled(cur.is_some(), egui::Button::new(t("✔ Está bien (U)"))).on_hover_text(t("No vuelve a salir (se guarda con la canción)")).clicked() {
                            ok = true;
                        }
                    });
                    ui.horizontal_wrapped(|ui| {
                        if ui.button(t("🔊 Escuchar (E)")).clicked() {
                            listen = Some(Listen::Both);
                        }
                        if ui.button(t("A/B (B)")).on_hover_text(t("Audio, nota y los dos, uno detrás de otro")).clicked() {
                            listen = Some(Listen::Alternate);
                        }
                    });
                }
                ui.add_space(4.0);
                egui::CollapsingHeader::new(t("💡 Trucos para corregir")).id_salt("tour_tips").default_open(false).show(ui, |ui| {
                    self.tips_ui(ui);
                });
                ui.label(RichText::new(t("Todo se puede deshacer con Ctrl+Z.")).small().color(dim));
            });
        if !open {
            self.tour_open = false;
        }
        if go != 0 {
            self.tour_go(go);
        }
        if fix {
            self.tour_fix();
        }
        if ok {
            self.tour_ok();
        }
        if let Some(l) = listen {
            self.audition_selected(l);
        }
    }
}
