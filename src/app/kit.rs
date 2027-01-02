//! The look shared by the windows with options: the sections in a column on the left with the main
//! button under them, and on the right the page of the chosen one, made of boxes.

use super::*;
use crate::i18n::t;
use crate::theme::{good, warn, Theme};
use egui::RichText;

/// How wide the column of sections is.
pub(super) const SECTIONS_W: f32 = 210.0;

/// A box for one thing of the page.
pub(super) fn frame(th: &Theme) -> egui::Frame {
    egui::Frame::new().fill(th.panel).stroke(egui::Stroke::new(1.0_f32, th.dim.gamma_multiply(0.25))).corner_radius(10).inner_margin(egui::Margin::symmetric(16, 14))
}

/// A box with its title and, if it needs one, a short explanation (both can be empty).
pub(super) fn block<R>(ui: &mut egui::Ui, th: &Theme, title: &str, hint: &str, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    let r = frame(th)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().slider_width = 220.0;
            if !title.is_empty() {
                let size = at_least(ui, 16.0);
                ui.label(RichText::new(title).size(size).strong());
            }
            if !hint.is_empty() {
                ui.label(RichText::new(hint).color(th.dim));
            }
            add(ui)
        })
        .inner;
    ui.add_space(6.0);
    r
}

/// The title of a page and what it is for.
pub(super) fn head(ui: &mut egui::Ui, th: &Theme, title: &str, hint: &str) {
    ui.label(RichText::new(title).size(20.0).strong().color(th.accent));
    if !hint.is_empty() {
        ui.label(RichText::new(hint).color(th.dim));
    }
    ui.add_space(6.0);
}

/// The size of a text here: never smaller than the buttons around it (they are bigger in the kiosk).
fn at_least(ui: &egui::Ui, size: f32) -> f32 {
    size.max(egui::TextStyle::Button.resolve(ui.style()).size)
}

/// A small explanation in the column on the left.
pub(super) fn note(ui: &mut egui::Ui, text: &str, col: Color32) {
    // (the column stretches its buttons to its width, but a text must not be stretched)
    ui.with_layout(egui::Layout::top_down(egui::Align::LEFT), |ui| ui.add(egui::Label::new(RichText::new(text).size(12.0).color(col)).wrap()));
}

/// A section in the column on the left.
pub(super) fn tab<T: PartialEq>(ui: &mut egui::Ui, current: &mut T, this: T, title: &str) {
    let size = at_least(ui, 15.0);
    if ui.selectable_label(*current == this, RichText::new(title).size(size)).clicked() {
        *current = this;
    }
}

/// What goes between the sections and the buttons under them.
pub(super) fn tabs_end(ui: &mut egui::Ui) {
    ui.add_space(6.0);
    ui.separator();
    ui.add_space(6.0);
}

/// The main button of a window.
pub(super) fn go(ui: &mut egui::Ui, th: &Theme, ready: bool, text: &str) -> bool {
    let b = egui::Button::new(RichText::new(text).size(15.0).strong()).fill(th.accent.linear_multiply(0.45));
    ui.add_enabled(ready, b).clicked()
}

/// The main button of a box: as wide as it.
pub(super) fn main_button(ui: &mut egui::Ui, th: &Theme, ready: bool, text: &str) -> egui::Response {
    let b = egui::Button::new(RichText::new(text).size(at_least(ui, 14.5)).strong()).fill(th.accent.linear_multiply(0.5));
    let size = Vec2::new(ui.available_width(), 34.0);
    ui.add_enabled_ui(ready, |ui| ui.add_sized(size, b)).inner
}

/// Another button of a box, as wide as it too.
pub(super) fn wide(ui: &mut egui::Ui, ready: bool, text: &str) -> egui::Response {
    let size = Vec2::new(ui.available_width(), ui.text_style_height(&egui::TextStyle::Button) + 2.0 * ui.spacing().button_padding.y);
    ui.add_enabled_ui(ready, |ui| ui.add_sized(size, egui::Button::new(text))).inner
}

/// How wide the buttons of a box are: half of it, or all of it if one of their texts is longer.
pub(super) fn tile_width<S: AsRef<str>>(ui: &egui::Ui, texts: impl IntoIterator<Item = S>) -> f32 {
    let all = ui.available_width();
    let half = ((all - ui.spacing().item_spacing.x) / 2.0).floor() - 1.0;
    if fit(ui, texts).x <= half {
        half
    } else {
        all
    }
}

/// A button of that width.
pub(super) fn tile(w: f32, text: &str) -> egui::Button<'_> {
    egui::Button::new(text).min_size(Vec2::new(w, 0.0))
}

/// One of the buttons of `tiles`.
pub(super) struct Tile<'a, A> {
    act: A,
    text: &'a str,
    tip: &'a str,
    ready: bool,
    on: bool,
}

impl<'a, A> Tile<'a, A> {
    pub(super) fn new(act: A, text: &'a str, tip: &'a str) -> Self {
        Tile { act, text, tip, ready: true, on: false }
    }

    pub(super) fn ready(self, ready: bool) -> Self {
        Tile { ready, ..self }
    }

    /// What is going on now.
    pub(super) fn on(self, on: bool) -> Self {
        Tile { on, ..self }
    }
}

/// Buttons two by two, all of them as wide (those with a long text take the whole row). Returns
/// what the one clicked does.
pub(super) fn tiles<A: Copy>(ui: &mut egui::Ui, th: &Theme, list: &[Tile<A>]) -> Option<A> {
    let all = ui.available_width();
    let half = ((all - ui.spacing().item_spacing.x) / 2.0).floor();
    let h = ui.text_style_height(&egui::TextStyle::Button) + 2.0 * ui.spacing().button_padding.y;
    let short = |ui: &egui::Ui, x: Option<&Tile<A>>| x.is_some_and(|x| fit(ui, [x.text]).x <= half);
    let mut clicked = None;
    let mut draw = |ui: &mut egui::Ui, x: &Tile<A>, w: f32| {
        let b = egui::Button::new(x.text);
        let b = if x.on { b.fill(th.accent.linear_multiply(0.5)) } else { b };
        let r = ui.add_enabled_ui(x.ready, |ui| ui.add_sized([w, h], b)).inner;
        if r.clicked() {
            clicked = Some(x.act);
        }
        if !x.tip.is_empty() {
            r.on_hover_text(x.tip).on_disabled_hover_text(x.tip);
        }
    };
    let mut k = 0;
    while k < list.len() {
        if short(ui, list.get(k)) && short(ui, list.get(k + 1)) {
            ui.horizontal(|ui| {
                draw(ui, &list[k], half);
                draw(ui, &list[k + 1], half);
            });
            k += 2;
        } else {
            draw(ui, &list[k], all);
            k += 1;
        }
    }
    clicked
}

/// One of a few options, side by side and as wide as the box (or one under another, if their
/// texts don't fit). True when it changes.
pub(super) fn segmented<V: PartialEq + Copy>(ui: &mut egui::Ui, current: &mut V, options: &[(V, &str)]) -> bool {
    let before = *current;
    egui::Frame::new().fill(ui.visuals().extreme_bg_color).corner_radius(6.0).inner_margin(egui::Margin::same(3)).show(ui, |ui| {
        ui.spacing_mut().item_spacing = Vec2::new(3.0, 3.0);
        let all = ui.available_width();
        let each = ((all - 3.0 * (options.len() as f32 - 1.0)) / options.len() as f32).floor();
        let h = ui.text_style_height(&egui::TextStyle::Button) + 2.0 * ui.spacing().button_padding.y;
        let mut draw = |ui: &mut egui::Ui, w: f32| {
            for (v, text) in options {
                if ui.add_sized([w, h], egui::SelectableLabel::new(*current == *v, *text)).clicked() {
                    *current = *v;
                }
            }
        };
        if fit(ui, options.iter().map(|o| o.1)).x <= each {
            ui.horizontal(|ui| draw(ui, each));
        } else {
            ui.vertical(|ui| draw(ui, all));
        }
    });
    *current != before
}

/// Sizes of the panel beside the map: small texts that can be read and buttons that can be hit.
pub(super) fn panel_style(ui: &mut egui::Ui) {
    let style = ui.style_mut();
    if let Some(f) = style.text_styles.get_mut(&egui::TextStyle::Small) {
        f.size = f.size.max(11.5);
    }
    style.spacing.item_spacing = Vec2::new(8.0, 7.0);
    style.spacing.button_padding = Vec2::new(9.0, 5.0);
    style.spacing.slider_width = 150.0;
    // names and values of a row at the same height
    let text = ui.text_style_height(&egui::TextStyle::Button);
    ui.spacing_mut().interact_size.y = text + 10.0;
}

/// A short state with its own soft background.
pub(super) fn pill(ui: &mut egui::Ui, text: &str, col: Color32) {
    egui::Frame::new().fill(col.gamma_multiply(0.16)).corner_radius(9).inner_margin(egui::Margin::symmetric(9, 2)).show(ui, |ui| {
        ui.add(egui::Label::new(RichText::new(text).size(12.0).strong().color(col)).wrap_mode(egui::TextWrapMode::Extend));
    });
}

pub(super) fn installed_pill(ui: &mut egui::Ui, there: bool) {
    if there {
        pill(ui, t("✔ instalado"), good());
    } else {
        pill(ui, t("no instalado"), warn());
    }
}

/// Something to take into account, over a soft colour.
pub(super) fn notice(ui: &mut egui::Ui, col: Color32, add: impl FnOnce(&mut egui::Ui)) {
    egui::Frame::new().fill(col.gamma_multiply(0.12)).stroke(egui::Stroke::new(1.0_f32, col.gamma_multiply(0.45))).corner_radius(8).inner_margin(egui::Margin::symmetric(12, 9)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        add(ui);
    });
}

/// Names on the left, values on the right.
pub(super) fn grid(id: &'static str) -> egui::Grid {
    egui::Grid::new(id).num_columns(2).min_col_width(130.0).spacing([22.0, 12.0])
}

/// A row of controls with their middles at the same height (a row starts as low as its first
/// control: with a taller one after it, they came out a little above one another).
pub(super) fn row<R>(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    ui.scope(|ui| {
        let text = ui.text_style_height(&egui::TextStyle::Button).max(ui.spacing().icon_width);
        let s = ui.spacing_mut();
        s.interact_size.y = s.interact_size.y.max(text + 2.0 * s.button_padding.y);
        ui.horizontal_wrapped(add).inner
    })
    .inner
}

/// A drop-down list of exactly this width: a long choice is cut with «…» instead of pushing the
/// rest (the whole text is in the list and when hovering).
pub(super) fn combo(ui: &mut egui::Ui, id: impl std::hash::Hash, width: f32, chosen: impl Into<egui::WidgetText>, list: impl FnOnce(&mut egui::Ui)) -> egui::Response {
    // (its real height: with less, those in a row came out a little lower one after another)
    let h = ui.spacing().interact_size.y.max(ui.text_style_height(&egui::TextStyle::Button).max(ui.spacing().icon_width) + 2.0 * ui.spacing().button_padding.y);
    ui.allocate_ui_with_layout(Vec2::new(width, h), egui::Layout::left_to_right(egui::Align::Center), |ui| {
        ui.set_max_width(width);
        egui::ComboBox::from_id_salt(id).width(width).height(320.0).truncate().selected_text(chosen).show_ui(ui, list).response
    })
    .inner
}

/// A drop-down list as wide as its longest option (at least `min`), whichever is chosen: what is
/// beside it stays in its place.
pub(super) fn choice<S: AsRef<str>>(ui: &mut egui::Ui, id: impl std::hash::Hash, min: f32, chosen: impl Into<egui::WidgetText>, options: impl IntoIterator<Item = S>, list: impl FnOnce(&mut egui::Ui)) -> egui::Response {
    let chosen = chosen.into();
    let text = widest(ui, options).max(widest(ui, [chosen.text()]));
    let s = ui.spacing();
    let w = (text + s.icon_spacing + s.icon_width + 2.0 * s.button_padding.x).ceil() + 1.0;
    // never wider than the place it is in
    let left = ui.available_width();
    let room = if ui.layout().main_wrap() || left < 150.0 { ui.max_rect().width() } else { left };
    combo(ui, id, w.max(min).min(460.0).min(room.max(110.0)), chosen, list)
}

/// The least size of a button whose text changes: that of the longest one it can have, so it
/// doesn't push the ones beside it.
pub(super) fn fit<S: AsRef<str>>(ui: &egui::Ui, texts: impl IntoIterator<Item = S>) -> Vec2 {
    Vec2::new((widest(ui, texts) + 2.0 * ui.spacing().button_padding.x).ceil(), 0.0)
}

/// How wide the longest of these texts is in a button.
fn widest<S: AsRef<str>>(ui: &egui::Ui, texts: impl IntoIterator<Item = S>) -> f32 {
    let font = egui::TextStyle::Button.resolve(ui.style());
    // (of a long list, only the ones with most letters are measured)
    let mut all: Vec<(usize, S)> = texts.into_iter().map(|s| (s.as_ref().chars().count(), s)).collect();
    all.sort_by_key(|x| std::cmp::Reverse(x.0));
    ui.fonts(|f| all.iter().take(12).map(|(_, s)| f.layout_no_wrap(s.as_ref().to_owned(), font.clone(), Color32::WHITE).size().x).fold(0.0, f32::max))
}

/// The name of a file, without its folder.
pub(super) fn file_name(p: &std::path::Path) -> String {
    p.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default()
}

/// Where the files go: next to the originals or in a folder of their own.
pub(super) fn folder_choice(ui: &mut egui::Ui, th: &Theme, dir: &mut Option<PathBuf>, beside: &str) {
    if ui.radio(dir.is_none(), beside).clicked() {
        *dir = None;
    }
    let pick = ui.radio(dir.is_some(), t("Otra carpeta…")).clicked();
    if let Some(d) = dir.as_ref() {
        ui.horizontal(|ui| {
            ui.add_space(24.0);
            ui.add(egui::Label::new(RichText::new(d.display().to_string()).color(th.dim)).truncate()).on_hover_text(d.display().to_string());
        });
    }
    if pick {
        if let Some(d) = rfd::FileDialog::new().pick_folder() {
            *dir = Some(d);
        }
    }
}

impl App {
    /// The sections in a column on the left and the page of the chosen one on the right (or one
    /// over the other, when there is no room).
    pub(super) fn in_two_columns(&mut self, ui: &mut egui::Ui, page_id: (&'static str, u8), sections: fn(&mut App, &mut egui::Ui), page: fn(&mut App, &mut egui::Ui)) {
        if ui.available_width() < 560.0 {
            ui.horizontal_wrapped(|ui| sections(self, ui));
            ui.separator();
            page(self, ui);
            return;
        }
        let h = ui.available_height();
        ui.horizontal_top(|ui| {
            self.sections_column(ui, page_id.0, sections);
            ui.separator();
            // each section remembers how far down it was
            egui::ScrollArea::vertical().id_salt(page_id).max_height(h).auto_shrink([false, false]).show(ui, |ui| {
                ui.set_max_width(ui.available_width() - 12.0);
                ui.vertical(|ui| page(self, ui));
            });
        });
    }

    /// The column of sections: buttons as wide as it.
    pub(super) fn sections_column(&mut self, ui: &mut egui::Ui, id: &'static str, sections: fn(&mut App, &mut egui::Ui)) {
        let h = ui.available_height();
        ui.allocate_ui_with_layout(Vec2::new(SECTIONS_W, h), egui::Layout::top_down_justified(egui::Align::LEFT), |ui| {
            ui.set_width(SECTIONS_W);
            ui.spacing_mut().item_spacing.y = 4.0;
            ui.spacing_mut().button_padding = Vec2::new(12.0, 9.0);
            // (in a very low window they scroll too, so the main button can be reached)
            egui::ScrollArea::vertical().id_salt((id, "sections")).auto_shrink([false, false]).show(ui, |ui| sections(self, ui));
        });
    }

    /// The task going on, in the column of sections.
    pub(super) fn job_ui(&self, ui: &mut egui::Ui) {
        if let Some(j) = &self.job {
            ui.add_space(4.0);
            note(ui, j.label, self.th.dim);
            ui.add(egui::ProgressBar::new(j.progress.get()).show_percentage());
        }
    }

    /// A program that is needed here and isn't installed, with its button.
    pub(super) fn missing_tool(&mut self, ui: &mut egui::Ui, key: &'static str, text: &str) {
        notice(ui, warn(), |ui| {
            ui.horizontal(|ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    self.install_button(ui, key, false);
                    ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                        ui.add(egui::Label::new(RichText::new(text).color(warn())).wrap());
                    });
                });
            });
        });
        ui.add_space(6.0);
    }
}
