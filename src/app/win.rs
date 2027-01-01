//! Tool windows that open as real windows of their own (they can be moved outside the main one,
//! made bigger than it and resized freely). When that isn't possible (a system that only allows
//! one window, the screenshots, or the person turned it off) they float inside the main window.

use eframe::egui;
use std::sync::atomic::{AtomicBool, Ordering};

static APART: AtomicBool = AtomicBool::new(true);

/// Open tool windows as windows of their own (true) or inside the main window (false).
pub(crate) fn set_apart(on: bool) {
    APART.store(on, Ordering::Relaxed);
}

pub(crate) struct Win<'a> {
    title: String,
    id: Option<egui::Id>,
    open: Option<&'a mut bool>,
    width: Option<f32>,
    height: Option<f32>,
    max_width: Option<f32>,
    pos: Option<egui::Pos2>,
    resizable: Option<bool>,
    vscroll: bool,
    collapsible: Option<bool>,
    anchor: Option<(egui::Align2, egui::Vec2)>,
}

impl<'a> Win<'a> {
    pub fn new(title: impl Into<String>) -> Self {
        Win { title: title.into(), id: None, open: None, width: None, height: None, max_width: None, pos: None, resizable: None, vscroll: false, collapsible: None, anchor: None }
    }
    pub fn id(mut self, id: egui::Id) -> Self {
        self.id = Some(id);
        self
    }
    pub fn open(mut self, open: &'a mut bool) -> Self {
        self.open = Some(open);
        self
    }
    pub fn default_width(mut self, w: f32) -> Self {
        self.width = Some(w);
        self
    }
    pub fn default_height(mut self, h: f32) -> Self {
        self.height = Some(h);
        self
    }
    pub fn default_size(mut self, s: impl Into<egui::Vec2>) -> Self {
        let s = s.into();
        self.width = Some(s.x);
        self.height = Some(s.y);
        self
    }
    pub fn max_width(mut self, w: f32) -> Self {
        self.max_width = Some(w);
        self
    }
    pub fn default_pos(mut self, p: impl Into<egui::Pos2>) -> Self {
        self.pos = Some(p.into());
        self
    }
    pub fn resizable(mut self, r: bool) -> Self {
        self.resizable = Some(r);
        self
    }
    pub fn vscroll(mut self, v: bool) -> Self {
        self.vscroll = v;
        self
    }
    pub fn collapsible(mut self, c: bool) -> Self {
        self.collapsible = Some(c);
        self
    }
    /// A window pinned to a place of the main window (a question): it always stays inside it.
    pub fn anchor(mut self, a: egui::Align2, off: egui::Vec2) -> Self {
        self.anchor = Some((a, off));
        self
    }

    pub fn show(self, ctx: &egui::Context, add_contents: impl FnOnce(&mut egui::Ui)) {
        let id = self.id.unwrap_or_else(|| egui::Id::new(&self.title));
        let sized = id.with("apart_sized");
        // the windows with options get more room between them, while everything fits; those
        // with a height of their own (long lists) stay as they are
        let roomy = self.height.is_none() && !ctx.data(|d| d.get_temp::<Tight>(id)).is_some_and(|t| t.0);
        let main = ctx.clone();
        let add_contents = move |ui: &mut egui::Ui| {
            if roomy {
                roomy_ui(ui);
            }
            // how much height there is before it has to scroll
            let apart = ui.ctx().viewport_id() != main.viewport_id();
            let max = if apart { ui.input(|i| i.viewport().monitor_size).map_or(900.0, |m| m.y) * 0.85 } else { main.screen_rect().height() - 60.0 };
            let used = ui.scope(add_contents).response.rect.height();
            if roomy && used > max {
                main.data_mut(|d| d.insert_temp(id, Tight(true)));
                ui.ctx().request_repaint();
            }
        };
        if let Some(o) = &self.open {
            if !**o {
                ctx.data_mut(|d| {
                    d.remove::<Fit>(sized);
                    d.remove::<Tight>(id);
                });
                return;
            }
        }
        if self.anchor.is_some() || !APART.load(Ordering::Relaxed) || ctx.embed_viewports() {
            self.inside(ctx, add_contents);
            return;
        }
        let Win { title, open, width, height, .. } = self;
        let mut open = open;
        let w = width.unwrap_or(460.0);
        let builder = egui::ViewportBuilder::default()
            .with_title(plain_title(&title))
            .with_inner_size([w, height.unwrap_or(420.0)])
            .with_min_inner_size([260.0, 160.0]);
        let mut add = Some(add_contents);
        ctx.show_viewport_immediate(egui::ViewportId::from_hash_of(id), builder, |ctx, class| {
            let Some(add) = add.take() else { return };
            if class == egui::ViewportClass::Embedded {
                let mut win = egui::Window::new(title.clone()).id(id).default_width(w).vscroll(true);
                if let Some(o) = open.as_deref_mut() {
                    win = win.open(o);
                }
                win.show(ctx, add);
                return;
            }
            let (content, shown) = egui::CentralPanel::default()
                .show(ctx, |ui| {
                    let o = egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, add);
                    (o.content_size, o.inner_rect.size())
                })
                .inner;
            fit_to_content(ctx, sized, w, height, content, shown);
            if ctx.input(|i| i.viewport().close_requested()) {
                if let Some(o) = open.as_deref_mut() {
                    *o = false;
                }
            }
        });
    }

    fn inside(self, ctx: &egui::Context, add_contents: impl FnOnce(&mut egui::Ui)) {
        let id = self.id.unwrap_or_else(|| egui::Id::new(&self.title));
        let mut win = egui::Window::new(self.title).id(id);
        if let Some(o) = self.open {
            win = win.open(o);
        }
        if let Some(w) = self.width {
            win = win.default_width(w);
        }
        if let Some(h) = self.height {
            win = win.default_height(h);
        }
        if let Some(w) = self.max_width {
            win = win.max_width(w);
        }
        if let Some(p) = self.pos {
            win = win.default_pos(p);
        }
        if let Some(r) = self.resizable {
            win = win.resizable(r);
        }
        if let Some(c) = self.collapsible {
            win = win.collapsible(c);
        }
        if let Some((a, off)) = self.anchor {
            win = win.anchor(a, off);
        }
        // never taller than the main window: what doesn't fit scrolls
        win.vscroll(self.vscroll || self.anchor.is_none()).show(ctx, add_contents);
    }
}

/// This window doesn't fit with room to spare: it goes back to the usual spacing until it closes.
#[derive(Clone, Copy, Default)]
struct Tight(bool);

/// More room between the options and inside the buttons.
pub(crate) fn roomy_ui(ui: &mut egui::Ui) {
    let s = ui.spacing_mut();
    s.item_spacing = egui::vec2(10.0, 9.0);
    s.button_padding = egui::vec2(10.0, 6.0);
}

/// The same for the menus that drop down (egui leaves no room at all around each option).
pub(crate) fn roomy_menu(ui: &mut egui::Ui) {
    let s = ui.spacing_mut();
    s.item_spacing.y = 4.0;
    s.button_padding = egui::vec2(8.0, 4.0);
}

/// How a window of its own is being fitted to what it shows.
#[derive(Clone, Copy, Default)]
struct Fit {
    frames: u32,
    /// the size it was last given
    asked: Option<egui::Vec2>,
    /// the person resized it: leave it as they want
    by_hand: bool,
}

/// The window takes the size of what it shows (taller, shorter or wider), never more than most
/// of the screen, until the person resizes it by hand. Contents that fill whatever room they get
/// (long lists) keep the size they started with.
fn fit_to_content(ctx: &egui::Context, key: egui::Id, w0: f32, h0: Option<f32>, content: egui::Vec2, shown: egui::Vec2) {
    let mut fit = ctx.data(|d| d.get_temp::<Fit>(key)).unwrap_or_default();
    fit.frames += 1;
    // what the window really measures (on some systems only this is known)
    let now = Some(ctx.screen_rect().size());
    if let (Some(asked), Some(now)) = (fit.asked, now) {
        // a few frames after it was resized by us, a different size means the person did it
        if fit.frames > 8 && ((asked.x - now.x).abs() > 4.0 || (asked.y - now.y).abs() > 4.0) {
            fit.by_hand = true;
        }
    }
    if !fit.by_hand && fit.frames >= 2 {
        if let Some(now) = now {
            let screen = ctx.input(|i| i.viewport().monitor_size).unwrap_or(egui::vec2(1600.0, 900.0));
            let pad = now - shown;
            let fills = (content.y - shown.y).abs() < 1.0;
            let mut want = now;
            if !fills {
                want.y = (content.y + pad.y).clamp(160.0, screen.y * 0.85);
            } else if fit.asked.is_none() {
                want.y = h0.unwrap_or(now.y);
            }
            if content.x > shown.x + 1.0 {
                want.x = (content.x + pad.x + 4.0).min(screen.x * 0.9).max(w0);
            }
            if (want.x - now.x).abs() > 3.0 || (want.y - now.y).abs() > 3.0 {
                ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(want));
                fit.asked = Some(want);
                fit.frames = fit.frames.min(3);
            } else if fit.asked.is_none() {
                fit.asked = Some(now);
            }
        }
    }
    ctx.data_mut(|d| d.insert_temp(key, fit));
    if !fit.by_hand && fit.frames < 10 {
        ctx.request_repaint();
    }
}

/// Window titles of the system can't always draw emoji: keep the words.
fn plain_title(title: &str) -> String {
    let t: String = title.chars().filter(|c| c.is_alphanumeric() || c.is_whitespace() || ".,:;!?¿¡«»()'-–—/&+".contains(*c)).collect();
    let t = t.trim();
    if t.is_empty() { "UltraStarT".into() } else { format!("{t} — UltraStarT") }
}
