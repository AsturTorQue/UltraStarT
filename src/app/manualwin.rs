//! The window of the user manual: the chapters in groups on the left, and on the right the page of
//! the chosen one, with its sections in boxes, tips that stand out, and a search over everything.

use super::*;
use egui::{RichText, Sense};

/// The groups of chapters, in order.
fn groups() -> [&'static str; 4] {
    [t("Para empezar"), t("Crear canciones"), t("Más funciones"), t("Consulta rápida")]
}

/// The sign and the group of each chapter, in the order of the manual (with the keys in theirs).
pub(super) const CHAPTERS: [(&str, usize); 20] = [
    ("⭐", 0),
    ("🚀", 0),
    ("🎓", 0),
    ("💡", 0),
    ("📄", 0),
    ("🔀", 1),
    ("📚", 1),
    ("🎤", 1),
    ("🎵", 1),
    ("🎯", 1),
    ("📝", 1),
    ("🏷", 1),
    ("💾", 1),
    ("🎹", 2),
    ("🔧", 2),
    ("⬇", 3),
    ("❓", 3),
    ("⌨", 3),
    ("📖", 3),
    ("🔬", 3),
];

/// Where the chapter with the keys goes: it isn't in the texts, it comes from `shortcuts`.
const KEYS_AT: usize = 17;

const INDEX_W: f32 = 250.0;
const SIZES: std::ops::RangeInclusive<f32> = 13.0..=22.0;
pub(super) const TEXT_SIZE: f32 = 15.5;

/// The keys of the editor by what they are for: (title, [(keys, what they do)]).
pub(super) fn shortcuts() -> Vec<(&'static str, Vec<(String, &'static str)>)> {
    let k = |s: &str| s.replace("Ctrl", t("Ctrl")).replace("Mayús", t("Mayús")).replace("Supr", t("Supr"));
    vec![
        (
            t("Reproducir y moverse"),
            vec![
                (t("Espacio").into(), t("Reproducir / pausa")),
                (t("Clic en la onda").into(), t("Ir a ese momento")),
                (k("O"), t("Repetir la frase una y otra vez")),
                (t("Rueda").into(), t("Desplazar en el tiempo")),
                (t("Ctrl + rueda").into(), t("Zoom")),
                (t("Alt + rueda").into(), t("Subir / bajar tonos")),
                (k("F7 / F8"), t("Ocultar o mostrar el panel izquierdo / derecho")),
            ],
        ),
        (
            t("Elegir y mover notas"),
            vec![
                (t("Clic / Ctrl+clic o Mayús+clic").into(), t("Seleccionar / añadir a la selección")),
                (t("Tab / Mayús+Tab").into(), t("Nota siguiente / anterior")),
                (k("Ctrl+A"), t("Seleccionar todo")),
                (t("Arrastrar nota").into(), t("Mover (tiempo y tono)")),
                (t("Mayús + arrastrar").into(), t("Mover en línea recta (solo tiempo o solo tono)")),
                (k("← →  /  ↑ ↓"), t("Mover selección / cambiar tono")),
                (t("Mayús + ↑ ↓").into(), t("Octava arriba / abajo")),
                (k("Ctrl + ← →"), t("Mover esta nota y todas las de detrás")),
                (t("Alt + arrastrar en un hueco").into(), t("Mover todas las notas desde ahí hasta el final (abrir o cerrar un hueco)")),
                (t("Alt + Mayús + arrastrar").into(), t("Mover toda la canción (cambia el GAP)")),
            ],
        ),
        (
            t("Crear y cambiar notas"),
            vec![
                (t("Doble clic").into(), t("Crear nota")),
                (t("Clic derecho").into(), t("Menú de la nota")),
                (t("Arrastrar borde").into(), t("Cambiar duración")),
                (t("Mayús + ← →").into(), t("Acortar / alargar")),
                (k("S / M"), t("Dividir / unir")),
                (k("K"), t("Cortar la nota en la línea de reproducción")),
                (k("G F R N"), t("Dorada, libre, rap, normal")),
                (k("X"), t("Pincel borrador")),
                (k("Supr"), t("Borrar")),
            ],
        ),
        (
            t("Revisar y corregir"),
            vec![
                (k("J / Mayús+J"), t("Revisión rápida: sitio sospechoso siguiente / anterior")),
                (k("H / U"), t("Arreglar el sitio / darlo por bueno")),
                (k("E"), t("Escuchar la nota con la voz")),
                (k("B"), t("Comparar la voz y el tono (A/B)")),
                (k("P"), t("Tono desde el audio")),
                (k("A"), t("Ajustar la nota a la voz")),
            ],
        ),
        (
            t("Letra y frases"),
            vec![
                (k("L"), t("Fin de frase")),
                (k("Alt + ← / →"), t("Mover la letra una nota antes / después")),
                (k("Mayús+Supr"), t("Borrar la nota y pasar su sílaba a la siguiente")),
                (t("T (modo pulsación)").into(), t("Mantener durante cada sílaba")),
                (k("Ctrl+F"), t("Buscar y reemplazar")),
            ],
        ),
        (
            t("Guardar, copiar y deshacer"),
            vec![
                (k("Ctrl+S"), t("Guardar")),
                (t("Ctrl+Z / Ctrl+Y").into(), t("Deshacer / rehacer")),
                (k("Ctrl+C / Ctrl+V"), t("Copiar / pegar notas")),
                (k("Ctrl+Mayús+V"), t("Pegar solo la melodía")),
                (k("F1"), t("Manual de uso")),
            ],
        ),
    ]
}

/// The keys as a chapter of the manual («| keys | what they do»).
fn keys_text() -> String {
    let mut s = format!("# {}\n{}\n", t("Atajos de teclado"), t("No hace falta aprenderlos todos: con Espacio, J, E, H, U y Ctrl+Z ya se trabaja muy deprisa."));
    for (title, rows) in shortcuts() {
        s += &format!("## {title}\n");
        for (k, d) in rows {
            s += &format!("| {k} | {d}\n");
        }
    }
    s
}

/// One chapter of the manual: its title and its lines.
struct Chapter<'a> {
    title: &'a str,
    lines: Vec<&'a str>,
}

/// A part of a chapter (the first one, before any title, has none).
struct Section<'a> {
    title: &'a str,
    lines: Vec<&'a str>,
}

impl<'a> Chapter<'a> {
    fn sections(&self) -> Vec<Section<'a>> {
        let mut out = vec![Section { title: "", lines: vec![] }];
        for l in &self.lines {
            if let Some(h) = l.strip_prefix("## ") {
                out.push(Section { title: h, lines: vec![] });
            } else if !l.trim().is_empty() {
                if let Some(s) = out.last_mut() {
                    s.lines.push(l);
                }
            }
        }
        out
    }
}

fn chapters_of(text: &str) -> Vec<Chapter<'_>> {
    let mut out: Vec<Chapter> = Vec::new();
    for line in text.lines() {
        if let Some(h) = line.strip_prefix("# ") {
            out.push(Chapter { title: h.trim(), lines: Vec::new() });
        } else if let Some(c) = out.last_mut() {
            c.lines.push(line);
        }
    }
    out
}

/// For searching: lower case and without accents, so «dúo» finds «duo».
fn fold(c: char) -> char {
    match c.to_lowercase().next().unwrap_or(c) {
        'á' | 'à' | 'ä' | 'â' | 'ã' => 'a',
        'é' | 'è' | 'ë' | 'ê' => 'e',
        'í' | 'ì' | 'ï' | 'î' => 'i',
        'ó' | 'ò' | 'ö' | 'ô' | 'õ' => 'o',
        'ú' | 'ù' | 'ü' | 'û' => 'u',
        'ñ' => 'n',
        'ç' => 'c',
        'ß' => 's',
        '\u{a0}' => ' ',
        x => x,
    }
}

/// Where `q` appears in `text` (both already folded), as char positions.
fn find_all(text: &[char], q: &[char]) -> Vec<usize> {
    if q.is_empty() || q.len() > text.len() {
        return Vec::new();
    }
    (0..=text.len() - q.len()).filter(|&i| text[i..i + q.len()] == *q).collect()
}

/// A line without the mark that says what it is.
fn strip_marks(l: &str) -> &str {
    ["## ", "- ", "> ", "| ", "💡 ", "⚠ ", "✔ "].iter().find_map(|m| l.strip_prefix(m)).unwrap_or(l)
}

fn has(l: &str, query: &[char]) -> bool {
    !find_all(&strip_marks(l).chars().map(fold).collect::<Vec<_>>(), query).is_empty()
}

/// «What it is: the explanation» in two, when what goes before the colon is short.
fn lead(s: &str) -> Option<(&str, &str)> {
    let mut quoted = false;
    for (n, (i, c)) in s.char_indices().enumerate() {
        match c {
            '«' => quoted = true,
            '»' => quoted = false,
            ':' if !quoted => {
                let rest = s[i + 1..].strip_prefix(' ')?.trim_start();
                return (!rest.is_empty()).then(|| (s[..i].trim_end(), rest));
            }
            '.' | '!' | '?' if !quoted && s[i + 1..].starts_with(' ') => return None,
            _ => {}
        }
        if n > 75 {
            return None;
        }
    }
    None
}

/// A long explanation in pieces of a few sentences, so it isn't a wall of text.
fn pieces(s: &str) -> Vec<&str> {
    const LONG: usize = 300;
    const PIECE: usize = 150;
    let mut out = vec![];
    let (mut from, mut word, mut quoted, mut round) = (0, 0, false, 0i32);
    let all: Vec<(usize, char)> = s.char_indices().collect();
    if all.len() > LONG {
        let mut count = 0;
        for (n, &(i, c)) in all.iter().enumerate() {
            count += 1;
            match c {
                '«' => quoted = true,
                '»' => quoted = false,
                '(' => round += 1,
                ')' => round -= 1,
                _ => {}
            }
            // (a full stop after a whole word: not that of «z. B.» or «5.»)
            let end = c == '.' && word >= 3 && !quoted && round <= 0 && all.get(n + 1).is_some_and(|x| x.1 == ' ') && all.get(n + 2).is_some_and(|x| !x.1.is_lowercase());
            if end && count >= PIECE && all.len() - n > 60 {
                out.push(s[from..=i].trim());
                from = i + 1;
                count = 0;
            }
            word = if c.is_alphabetic() || c == '»' || c == ')' { word + if c.is_alphabetic() { 1 } else { 3 } } else { 0 };
        }
    }
    out.push(s[from..].trim());
    out
}

/// The same text with its first letter in capitals.
fn capital(s: &str) -> String {
    let mut c = s.chars();
    c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
}

/// How the page is drawn: its colours, the size of its text and what is being searched.
struct Look<'a> {
    text: Color32,
    strong: Color32,
    dim: Color32,
    accent: Color32,
    size: f32,
    query: &'a [char],
}

impl Look<'_> {
    /// The names of buttons and menus «like this» stand out, and what is being searched is marked.
    fn job(&self, s: &str, size: f32, base: Color32) -> egui::text::LayoutJob {
        let chars: Vec<char> = s.chars().collect();
        let folded: Vec<char> = chars.iter().map(|&c| fold(c)).collect();
        let mut marked = vec![false; chars.len()];
        for i in find_all(&folded, self.query) {
            marked[i..i + self.query.len()].fill(true);
        }
        let mut job = egui::text::LayoutJob::default();
        let mut put = |run: &str, (quoted, mark): (bool, bool)| {
            let mut f = egui::TextFormat { font_id: egui::FontId::proportional(size), color: if quoted { self.accent } else { base }, line_height: Some(size * 1.45), ..Default::default() };
            if mark {
                f.background = GOLD;
                f.color = Color32::BLACK;
            }
            job.append(run, 0.0, f);
        };
        let (mut quoted, mut run, mut style) = (false, String::new(), (false, false));
        for (i, &c) in chars.iter().enumerate() {
            quoted |= c == '«';
            if style != (quoted, marked[i]) {
                if !run.is_empty() {
                    put(&run, style);
                    run.clear();
                }
                style = (quoted, marked[i]);
            }
            run.push(c);
            quoted &= c != '»';
        }
        if !run.is_empty() {
            put(&run, style);
        }
        job
    }

    /// For an explanation: a little softer than the name of what it explains.
    fn soft(&self) -> Color32 {
        self.text.lerp_to_gamma(self.dim, 0.35)
    }

    fn label(&self, ui: &mut egui::Ui, s: &str, size: f32, col: Color32) {
        ui.add(egui::Label::new(self.job(s, size, col)).wrap());
    }

    /// The lines of a section, one under another.
    fn lines(&self, ui: &mut egui::Ui, lines: &[&str]) {
        // the explanations of a list go all beside their name, or all under it if they are long
        let rest: Vec<usize> = lines.iter().filter_map(|l| lead(l.strip_prefix("- ")?)).map(|x| x.1.chars().count()).collect();
        let under = !rest.is_empty() && rest.iter().sum::<usize>() > 85 * rest.len();
        let mut k = 0;
        while k < lines.len() {
            if k > 0 {
                ui.add_space(if lines[k - 1].starts_with("- ") && lines[k].starts_with("- ") { 3.0 } else { 5.0 });
            }
            let same = |m: &str| lines[k..].iter().take_while(|l| l.starts_with(m)).count();
            let n = same("> ");
            if n > 0 {
                self.file(ui, &lines[k..k + n]);
                k += n;
                continue;
            }
            let n = same("| ");
            if n > 0 {
                self.keys(ui, &lines[k..k + n]);
                k += n;
                continue;
            }
            self.line(ui, lines[k], under);
            k += 1;
        }
    }

    fn line(&self, ui: &mut egui::Ui, l: &str, under: bool) {
        let boxes = [("💡 ", GOLD), ("⚠ ", crate::theme::warn()), ("✔ ", crate::theme::good())];
        if let Some((m, col, s)) = boxes.iter().find_map(|(m, col)| l.strip_prefix(m).map(|s| (m.trim(), *col, s))) {
            kit::notice(ui, col, |ui| {
                ui.horizontal_top(|ui| {
                    ui.add(egui::Label::new(RichText::new(m).size(self.size + 1.5).color(if ui.visuals().dark_mode { col } else { self.strong })).selectable(false));
                    ui.vertical(|ui| self.label(ui, s, self.size, self.text));
                });
            });
        } else if let Some(b) = l.strip_prefix("- ") {
            // «- 1. Text»: a numbered step; «- Text»: a point
            let (step, rest) = match b.split_once(". ") {
                Some((n, rest)) if !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()) => (Some(n), rest),
                _ => (None, b),
            };
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 9.0;
                let (r, _) = ui.allocate_exact_size(Vec2::new(22.0, self.size * 1.45), Sense::hover());
                let r = r.translate(Vec2::new(0.0, -2.0));
                match step {
                    Some(n) => {
                        ui.painter().circle_filled(r.center(), 11.0, self.accent.gamma_multiply(0.22));
                        ui.painter().text(r.center(), egui::Align2::CENTER_CENTER, n, egui::FontId::proportional(13.0), self.strong);
                    }
                    None => {
                        ui.painter().circle_filled(r.center() + Vec2::new(3.0, 0.0), 2.6, self.accent);
                    }
                }
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 4.0;
                    match lead(rest).filter(|_| step.is_none()) {
                        Some((name, rest)) if under => {
                            self.label(ui, name, self.size, self.strong);
                            self.text(ui, &capital(rest), self.soft());
                        }
                        Some((name, _)) => {
                            let mut job = self.job(name, self.size, self.strong);
                            let more = self.job(&rest[name.len()..], self.size, self.soft());
                            for s in &more.sections {
                                job.append(&more.text[s.byte_range.clone()], 0.0, s.format.clone());
                            }
                            ui.add(egui::Label::new(job).wrap());
                        }
                        None => self.text(ui, rest, self.text),
                    }
                });
            });
        } else {
            self.text(ui, l, self.text);
        }
    }

    fn text(&self, ui: &mut egui::Ui, s: &str, col: Color32) {
        for p in pieces(s) {
            self.label(ui, p, self.size, col);
        }
    }

    /// Lines of a file, as they are written in it.
    fn file(&self, ui: &mut egui::Ui, lines: &[&str]) {
        egui::Frame::new().fill(ui.visuals().extreme_bg_color).corner_radius(8).inner_margin(egui::Margin::symmetric(14, 10)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 4.0;
            for l in lines {
                // (the notes and the details, in different colours)
                let l = strip_marks(l);
                ui.add(egui::Label::new(RichText::new(l).monospace().size(self.size - 1.5).color(if l.starts_with('#') { self.accent } else { self.text })).wrap());
            }
        });
    }

    /// Keys on the left and what they do on the right.
    fn keys(&self, ui: &mut egui::Ui, lines: &[&str]) {
        let w = (ui.available_width() * 0.42).clamp(110.0, 270.0);
        ui.spacing_mut().item_spacing.y = 8.0;
        for (k, d) in lines.iter().filter_map(|l| strip_marks(l).split_once(" | ")) {
            ui.horizontal_top(|ui| {
                ui.allocate_ui_with_layout(Vec2::new(w, 0.0), egui::Layout::top_down(egui::Align::LEFT), |ui| {
                    ui.set_width(w);
                    egui::Frame::new().fill(ui.visuals().extreme_bg_color).stroke(egui::Stroke::new(1.0_f32, self.dim.gamma_multiply(0.45))).corner_radius(5).inner_margin(egui::Margin::symmetric(8, 2)).show(ui, |ui| {
                        self.label(ui, k, self.size - 1.5, self.strong);
                    });
                });
                ui.vertical(|ui| {
                    ui.add_space(2.0);
                    self.label(ui, d, self.size, self.text);
                });
            });
        }
    }

    /// The title of a section, with its mark.
    fn section_title(&self, ui: &mut egui::Ui, s: &str) {
        ui.horizontal_top(|ui| {
            let (r, _) = ui.allocate_exact_size(Vec2::new(4.0, self.size * 1.65), Sense::hover());
            ui.painter().rect_filled(r.shrink2(Vec2::new(0.0, 2.0)), 2.0, self.accent);
            self.label(ui, s, self.size + 2.5, self.strong);
        });
        ui.add_space(3.0);
    }
}

/// A chapter in the list on the left.
fn index_row(ui: &mut egui::Ui, th: &crate::theme::Theme, sign: &str, title: &str, count: Option<usize>, on: bool) -> bool {
    let strong = ui.visuals().strong_text_color();
    let col = if on { strong } else { th.text };
    let count = count.map(|n| ui.fonts(|f| f.layout_no_wrap(n.to_string(), egui::FontId::proportional(12.5), th.accent)));
    let w = ui.available_width();
    let room = w - 48.0 - count.as_ref().map_or(0.0, |g| g.size().x + 8.0);
    let g = ui.fonts(|f| f.layout(title.to_owned(), egui::FontId::proportional(14.5), col, room));
    let (r, resp) = ui.allocate_exact_size(Vec2::new(w, g.size().y + 13.0), Sense::click());
    resp.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::SelectableLabel, true, on, title));
    let p = ui.painter();
    if on || resp.hovered() || resp.has_focus() {
        p.rect_filled(r, 7.0, th.accent.gamma_multiply(if on { 0.22 } else { 0.09 }));
    }
    if on {
        p.rect_filled(egui::Rect::from_min_size(r.min + Vec2::new(0.0, 5.0), Vec2::new(3.5, r.height() - 10.0)), 2.0, th.accent);
    }
    p.text(egui::pos2(r.min.x + 21.0, r.center().y), egui::Align2::CENTER_CENTER, sign, egui::FontId::proportional(15.0), if on { th.accent } else { th.dim });
    p.galley(egui::pos2(r.min.x + 38.0, r.center().y - g.size().y / 2.0), g, col);
    if let Some(c) = count {
        p.galley(egui::pos2(r.max.x - 9.0 - c.size().x, r.center().y - c.size().y / 2.0), c, th.accent);
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

impl App {
    pub(super) fn manual_window(&mut self, ctx: &egui::Context) {
        let mut open = self.show_manual;
        let keys = keys_text();
        let mut chapters = chapters_of(crate::manual::text(crate::i18n::lang()));
        chapters.splice(KEYS_AT.min(chapters.len())..KEYS_AT.min(chapters.len()), chapters_of(&keys));
        self.manual_chapter = self.manual_chapter.min(chapters.len() - 1);
        Win::new(t("📖 Manual de uso")).open(&mut open).default_size([1000.0, 720.0]).resizable(true).show(ctx, |ui| {
            // panels share out the window exactly (search on top, ◀ ▶ at the bottom, chapters
            // on the left): measuring by hand made the window grow a little on every click
            let k = self.manual_chapter;
            let mut go_to: Option<(usize, Option<usize>)> = None;
            let th = self.th;
            let mut found = vec![];
            egui::TopBottomPanel::top("manual_search").frame(egui::Frame::default()).show_separator_line(false).show_inside(ui, |ui| {
                found = self.manual_search_ui(ui, &chapters);
                ui.add_space(8.0);
            });
            let query: Vec<char> = self.manual_query.trim().chars().map(fold).collect();
            let searching = query.len() >= 2;
            let look = Look { text: th.text, strong: ui.visuals().strong_text_color(), dim: th.dim, accent: th.accent, size: self.manual_size, query: if searching { &query } else { &[] } };
            let sign = |k: usize| CHAPTERS.get(k).map_or("📖", |c| c.0);
            let narrow = ui.available_width() < 680.0;
            if !searching {
                egui::TopBottomPanel::bottom("manual_nav").frame(egui::Frame::default()).show_separator_line(false).show_inside(ui, |ui| {
                    ui.add_space(8.0);
                    // (the names are cut if they don't fit, so both are always in sight)
                    let w = ((ui.available_width() - 130.0) / 2.0).max(60.0);
                    let button = |s: String| egui::Button::new(s).truncate();
                    ui.horizontal(|ui| {
                        let size = Vec2::new(w, 30.0);
                        if k > 0 {
                            if ui.add_sized(size, button(format!("◀  {}", chapters[k - 1].title))).clicked() {
                                go_to = Some((k - 1, None));
                            }
                        } else {
                            ui.allocate_space(size);
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if k + 1 < chapters.len() {
                                if ui.add_sized(size, button(format!("{}  ▶", chapters[k + 1].title))).clicked() {
                                    go_to = Some((k + 1, None));
                                }
                            } else {
                                ui.allocate_space(size);
                            }
                            ui.centered_and_justified(|ui| ui.label(RichText::new(tf("{} de {}", &[(k + 1).to_string(), chapters.len().to_string()])).color(th.dim)));
                        });
                    });
                });
            }
            if narrow {
                if !searching {
                    let title = |k: usize| format!("{}  {}", sign(k), chapters[k].title);
                    egui::TopBottomPanel::top("manual_pick").frame(egui::Frame::default()).show_separator_line(false).show_inside(ui, |ui| {
                        let w = ui.available_width();
                        kit::combo(ui, "manual_pick", w, title(k), |ui| {
                            for n in 0..chapters.len() {
                                if ui.selectable_label(n == k, title(n)).clicked() {
                                    go_to = Some((n, None));
                                }
                            }
                        });
                        ui.add_space(8.0);
                    });
                }
            } else {
                // the chapters (with how many results each has while searching)
                egui::SidePanel::left("manual_index").frame(egui::Frame::default()).show_separator_line(false).resizable(false).exact_width(INDEX_W).show_inside(ui, |ui| {
                    egui::ScrollArea::vertical().id_salt("manual_index").auto_shrink([false, false]).show(ui, |ui| {
                        ui.set_max_width(ui.available_width() - 8.0);
                        ui.spacing_mut().item_spacing.y = 2.0;
                        let mut last = None;
                        for (n, c) in chapters.iter().enumerate() {
                            if searching && found[n] == 0 {
                                continue;
                            }
                            let group = CHAPTERS.get(n).map_or(3, |c| c.1);
                            if last != Some(group) {
                                ui.add_space(if last.is_some() { 12.0 } else { 2.0 });
                                ui.horizontal(|ui| {
                                    ui.add_space(8.0);
                                    ui.label(RichText::new(groups()[group]).size(12.5).strong().color(th.accent));
                                });
                                ui.add_space(2.0);
                                last = Some(group);
                            }
                            if index_row(ui, &th, sign(n), c.title, searching.then(|| found[n]), !searching && n == k) {
                                go_to = Some((n, None));
                            }
                        }
                    });
                });
            }
            egui::CentralPanel::default().frame(egui::Frame::default().inner_margin(egui::Margin { left: if narrow { 0 } else { 14 }, ..Default::default() })).show_inside(ui, |ui| {
                let page = |ui: &mut egui::Ui| {
                    ui.set_max_width((ui.available_width() - 12.0).min(50.0 * look.size));
                    ui.spacing_mut().item_spacing.y = 6.0;
                };
                if searching {
                    egui::ScrollArea::vertical().id_salt("manual_found").auto_shrink([false, false]).show(ui, |ui| {
                        page(ui);
                        if found.iter().all(|n| *n == 0) {
                            kit::notice(ui, crate::theme::warn(), |ui| {
                                look.label(ui, t("Nada encontrado"), look.size, look.strong);
                                look.label(ui, t("Prueba con una palabra más corta o con otra que signifique lo mismo."), look.size, look.text);
                            });
                        }
                        for (n, c) in chapters.iter().enumerate().filter(|(n, _)| found[*n] > 0) {
                            ui.add_space(6.0);
                            if ui.link(RichText::new(format!("{}  {}", sign(n), c.title)).size(look.size + 3.0).strong().color(look.accent)).on_hover_text(t("Abrir el capítulo")).clicked() {
                                go_to = Some((n, None));
                            }
                            for (i, s) in c.sections().iter().enumerate() {
                                let hits: Vec<&str> = s.lines.iter().copied().filter(|l| has(l, look.query)).collect();
                                let in_title = has(s.title, look.query);
                                if hits.is_empty() && !in_title {
                                    continue;
                                }
                                kit::frame(&th).show(ui, |ui| {
                                    ui.set_width(ui.available_width());
                                    if !s.title.is_empty() && ui.link(RichText::new(format!("›  {}", s.title)).size(look.size).color(look.dim)).on_hover_text(t("Ir a este apartado")).clicked() {
                                        go_to = Some((n, Some(i)));
                                    }
                                    look.lines(ui, &hits);
                                });
                            }
                        }
                        ui.add_space(10.0);
                    });
                    return;
                }
                // a new scroll for each chapter, so each one opens at its top
                egui::ScrollArea::vertical().id_salt(("manual_ch", k)).auto_shrink([false, false]).show(ui, |ui| {
                    page(ui);
                    let sections = chapters[k].sections();
                    let jump = self.manual_jump.take();
                    ui.label(RichText::new(groups()[CHAPTERS.get(k).map_or(3, |c| c.1)]).size(13.0).color(look.dim));
                    ui.add(egui::Label::new(RichText::new(format!("{}  {}", sign(k), chapters[k].title)).size(look.size + 9.5).strong().color(look.accent)).wrap());
                    ui.add_space(4.0);
                    let (first, rest) = sections.split_at(1);
                    // what it is about, and a box for the rest of what goes before the first section
                    let intro = &first[0].lines;
                    let plain = intro.iter().take_while(|l| strip_marks(l) == **l).count();
                    look.lines(ui, &intro[..plain]);
                    if rest.len() >= 3 {
                        kit::frame(&th).show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.label(RichText::new(t("En este capítulo")).size(13.0).strong().color(look.dim));
                            ui.add_space(2.0);
                            ui.spacing_mut().item_spacing = Vec2::new(18.0, 7.0);
                            ui.horizontal_wrapped(|ui| {
                                ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
                                for (i, s) in rest.iter().enumerate() {
                                    if ui.link(RichText::new(s.title).size(look.size - 0.5).color(look.accent)).on_hover_text(t("Ir a este apartado")).clicked() {
                                        go_to = Some((k, Some(i + 1)));
                                    }
                                }
                            });
                        });
                        ui.add_space(4.0);
                    }
                    let card = |ui: &mut egui::Ui, i: usize, title: &str, lines: &[&str]| {
                        let r = kit::frame(&th).show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            if !title.is_empty() {
                                look.section_title(ui, title);
                            }
                            look.lines(ui, lines);
                        });
                        if jump == Some(i) {
                            ui.scroll_to_rect(r.response.rect.expand(6.0), Some(egui::Align::TOP));
                        }
                        ui.add_space(4.0);
                    };
                    // (only tips: they have a box of their own already)
                    if intro[plain..].iter().all(|l| l.starts_with("💡 ") || l.starts_with("⚠ ") || l.starts_with("✔ ")) {
                        look.lines(ui, &intro[plain..]);
                    } else {
                        card(ui, 0, "", &intro[plain..]);
                    }
                    for (i, s) in rest.iter().enumerate() {
                        card(ui, i + 1, s.title, &s.lines);
                    }
                    ui.add_space(10.0);
                });
            });
            if let Some((n, section)) = go_to {
                self.manual_chapter = n;
                self.manual_jump = section;
                self.manual_query.clear();
                ui.ctx().request_repaint();
            }
        });
        self.show_manual = open;
    }

    /// The search and the size of the text. Returns how many results each chapter has.
    fn manual_search_ui(&mut self, ui: &mut egui::Ui, chapters: &[Chapter]) -> Vec<usize> {
        let mut found = vec![0; chapters.len()];
        ui.horizontal(|ui| {
            let w = (ui.available_width() - 250.0).clamp(140.0, 430.0);
            ui.add(egui::TextEdit::singleline(&mut self.manual_query).hint_text(t("🔍 Buscar en el manual (por ejemplo: GAP, dueto, micrófono)")).margin(egui::Margin::symmetric(10, 7)).desired_width(w));
            if !self.manual_query.is_empty() && ui.button("✖").on_hover_text(t("Borrar la búsqueda")).clicked() {
                self.manual_query.clear();
            }
            let query: Vec<char> = self.manual_query.trim().chars().map(fold).collect();
            if query.len() >= 2 {
                for (n, c) in found.iter_mut().zip(chapters) {
                    *n = c.lines.iter().filter(|l| has(l, &query)).count();
                }
                let total: usize = found.iter().sum();
                let (s, col) = if total == 0 { (t("Nada encontrado").to_string(), crate::theme::warn()) } else { (tf("{} resultados", &[total.to_string()]), self.th.dim) };
                ui.label(RichText::new(s).color(col));
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let before = self.manual_size;
                let size = Vec2::new(34.0, 28.0);
                if ui.add_enabled(before < *SIZES.end(), egui::Button::new(RichText::new("A+").size(16.0)).min_size(size)).on_hover_text(t("Letra más grande")).clicked() {
                    self.manual_size = (before + 1.5).min(*SIZES.end());
                }
                if ui.add_enabled(before > *SIZES.start(), egui::Button::new(RichText::new("A−").size(13.0)).min_size(size)).on_hover_text(t("Letra más pequeña")).clicked() {
                    self.manual_size = (before - 1.5).max(*SIZES.start());
                }
                if self.manual_size != before {
                    self.config.set("manual_letra", self.manual_size);
                    self.config.save();
                }
            });
        });
        found
    }
}

/// The size of the text of the manual that was chosen the last time.
pub(super) fn saved_size(config: &crate::config::Config) -> f32 {
    config.get_f32("manual_letra", TEXT_SIZE).clamp(*SIZES.start(), *SIZES.end())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_manual_search_ignores_accents_and_capitals() {
        let q: Vec<char> = "duo".chars().map(fold).collect();
        let line: Vec<char> = "Un DÚO y otro dúo".chars().map(fold).collect();
        assert_eq!(find_all(&line, &q), vec![3, 14]);
        assert!(find_all(&line, &[]).is_empty());
        let ch = chapters_of("# Uno\nhola\n\n# Dos\n- a\n## b\n\n💡 c\n");
        assert_eq!((ch.len(), ch[0].title), (2, "Uno"));
        let s = ch[1].sections();
        assert_eq!((s[0].title, s[0].lines.clone()), ("", vec!["- a"]));
        assert_eq!((s[1].title, s[1].lines.clone()), ("b", vec!["💡 c"]));
        assert!(has(s[1].lines[0], &['c']) && !has(s[1].lines[0], &['💡']));
    }

    #[test]
    fn names_go_apart_from_their_explanation() {
        assert_eq!(lead("GAP: el comienzo"), Some(("GAP", "el comienzo")));
        assert_eq!(lead("Rap : compte"), Some(("Rap", "compte")));
        assert_eq!(lead("«: 10 3 4  el» es una nota normal"), None);
        assert_eq!(lead("Una frase. Otra: cosa"), None);
        assert_eq!(lead("A las 10:30"), None);
    }

    #[test]
    fn long_texts_are_cut_between_sentences() {
        for lang in 0..crate::i18n::LANGS.len() {
            for l in crate::manual::text(lang).lines() {
                let p = pieces(strip_marks(l));
                assert_eq!(p.join(" "), strip_marks(l).trim(), "nada se pierde");
                assert!(p.iter().all(|x| x.chars().count() > 50) || p.len() == 1, "{p:?}");
            }
        }
    }

    /// Every chapter has its sign and its group, in every language.
    #[test]
    fn every_chapter_has_its_place() {
        for lang in 0..crate::i18n::LANGS.len() {
            assert_eq!(chapters_of(crate::manual::text(lang)).len() + 1, CHAPTERS.len(), "{lang}");
        }
        assert!(CHAPTERS.windows(2).all(|w| w[0].1 <= w[1].1));
        assert_eq!(CHAPTERS[KEYS_AT].0, "⌨");
    }
}
