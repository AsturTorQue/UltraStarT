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
    min_width: Option<f32>,
    max_width: Option<f32>,
    pos: Option<egui::Pos2>,
    resizable: Option<bool>,
    vscroll: bool,
    collapsible: Option<bool>,
    anchor: Option<(egui::Align2, egui::Vec2)>,
}

impl<'a> Win<'a> {
    pub fn new(title: impl Into<String>) -> Self {
        Win { title: title.into(), id: None, open: None, width: None, height: None, min_width: None, max_width: None, pos: None, resizable: None, vscroll: false, collapsible: None, anchor: None }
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
    pub fn min_width(mut self, w: f32) -> Self {
        self.min_width = Some(w);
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
        if let Some(o) = &self.open {
            if !**o {
                ctx.data_mut(|d| d.remove::<u8>(sized));
                return;
            }
        }
        if self.anchor.is_some() || !APART.load(Ordering::Relaxed) || ctx.embed_viewports() {
            self.inside(ctx, add_contents);
            return;
        }
        let Win { title, open, width, height, min_width, .. } = self;
        let mut open = open;
        let w = width.unwrap_or(460.0).max(min_width.unwrap_or(0.0));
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
            let content = egui::CentralPanel::default()
                .show(ctx, |ui| egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| add(ui)).content_size)
                .inner;
            // the first frames: a window without a set height takes the height of what it shows
            let frames = ctx.data(|d| d.get_temp::<u8>(sized)).unwrap_or(0);
            if frames < 3 {
                ctx.data_mut(|d| d.insert_temp(sized, frames + 1));
                if height.is_none() && frames >= 1 {
                    let screen_h = ctx.input(|i| i.viewport().monitor_size).map(|s| s.y * 0.85).unwrap_or(800.0);
                    let h = (content.y + 20.0).clamp(160.0, screen_h);
                    ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(egui::vec2(w, h)));
                }
            }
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
        if let Some(w) = self.min_width {
            win = win.min_width(w);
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

/// Window titles of the system can't always draw emoji: keep the words.
fn plain_title(title: &str) -> String {
    let t: String = title.chars().filter(|c| c.is_alphanumeric() || c.is_whitespace() || ".,:;!?¿¡«»()'-–—/&+".contains(*c)).collect();
    let t = t.trim();
    if t.is_empty() { "UltraStarT".into() } else { format!("{t} — UltraStarT") }
}
