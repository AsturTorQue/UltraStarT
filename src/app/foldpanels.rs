//! The panels at the sides of the editor can be folded to leave more room for the map. Between each
//! one and the map there is a narrow strip with an arrow: it folds the panel and, once folded, it
//! stays at the edge of the window to bring it back. Also with F7 and F8 and in the menu «Ver».

use super::*;
use egui::Sense;

#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Side {
    Left,
    Right,
}

/// How wide the strip is beside its panel, and when it is all that is left of it.
pub(super) const STRIP_W: f32 = 14.0;
pub(super) const FOLDED_W: f32 = 28.0;

impl App {
    /// Whether that panel is hidden now (the guided tour shows both: it talks about them).
    pub(super) fn panel_folded(&self, side: Side) -> bool {
        self.tour.is_none()
            && match side {
                Side::Left => self.left_folded,
                Side::Right => self.right_folded,
            }
    }

    pub(super) fn fold_panel(&mut self, side: Side, fold: bool) {
        let (now, key) = match side {
            Side::Left => (&mut self.left_folded, "panel_izquierdo"),
            Side::Right => (&mut self.right_folded, "panel_derecho"),
        };
        if *now != fold {
            *now = fold;
            self.config.set(key, if fold { "0" } else { "1" });
            self.config.save();
        }
    }

    /// The strip beside a panel, or what is left of it when it is folded.
    pub(super) fn fold_strip(&mut self, ctx: &egui::Context, side: Side) {
        let folded = self.panel_folded(side);
        let (id, name) = match side {
            Side::Left => ("left_strip", tf("{}. {}", &[(self.step + 1).to_string(), t(home::STEPS[self.step]).to_string()])),
            Side::Right => ("right_strip", t("Nota y revisión").to_string()),
        };
        let panel = if side == Side::Left { egui::SidePanel::left(id) } else { egui::SidePanel::right(id) };
        let th = self.th;
        let w = if folded { FOLDED_W } else { STRIP_W };
        panel.resizable(false).exact_width(w).show_separator_line(folded).frame(egui::Frame::new().fill(if folded { th.panel } else { th.bg })).show(ctx, |ui| {
            let all = ui.max_rect();
            // beside the panel only the arrow is pressed, so its edge can still be dragged
            let r = if folded { all } else { egui::Rect::from_center_size(all.center(), Vec2::new(all.width() - 2.0, 84.0f32.min(all.height()))) };
            let resp = ui.allocate_rect(r, Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
            let tip = match (side, folded) {
                (Side::Left, false) => t("Ocultar el panel izquierdo (F7)"),
                (Side::Left, true) => t("Mostrar el panel izquierdo (F7)"),
                (Side::Right, false) => t("Ocultar el panel derecho (F8)"),
                (Side::Right, true) => t("Mostrar el panel derecho (F8)"),
            };
            resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, tip));
            let hot = resp.hovered() || resp.has_focus();
            let p = ui.painter();
            if hot || !folded {
                p.rect_filled(r, if folded { 0.0 } else { 5.0 }, th.accent.gamma_multiply(if hot { 0.45 } else { 0.18 }));
            }
            let col = if hot { th.text } else { th.accent };
            let arrow = if (side == Side::Left) == folded { "▶" } else { "◀" };
            let at = if folded { egui::pos2(r.center().x, r.top() + 20.0) } else { r.center() };
            p.text(at, egui::Align2::CENTER_CENTER, arrow, egui::FontId::proportional(if folded { 14.0 } else { 10.0 }), col);
            if folded {
                // what it is, written upwards
                let g = p.layout_no_wrap(name, egui::FontId::proportional(14.0), th.text);
                let size = g.size();
                if size.x + 60.0 < r.height() {
                    let from = egui::pos2(r.center().x - size.y / 2.0, r.top() + 44.0 + size.x);
                    p.add(egui::epaint::TextShape::new(from, g, th.text).with_angle(-std::f32::consts::FRAC_PI_2));
                }
            }
            if resp.on_hover_text(tip).clicked() {
                self.fold_panel(side, !folded);
            }
        });
    }

    /// Both panels in the menu «Ver».
    pub(super) fn panels_menu(&mut self, ui: &mut egui::Ui) {
        for (side, name) in [(Side::Left, t("Panel izquierdo  (F7)")), (Side::Right, t("Panel derecho  (F8)"))] {
            let mut shown = !self.panel_folded(side);
            if ui.checkbox(&mut shown, name).changed() {
                self.fold_panel(side, !shown);
            }
        }
    }
}
