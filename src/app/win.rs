//! Tool windows that open as real windows of their own (they can be moved outside the main one,
//! made bigger than it and resized freely). When that isn't possible (a system that only allows
//! one window, the screenshots, or the person turned it off) they float inside the main window.

use eframe::egui;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

static APART: AtomicBool = AtomicBool::new(true);

/// The windows the person has just asked for, and for how many frames they have been waiting.
static ASKED: Mutex<Vec<(egui::Id, u8)>> = Mutex::new(Vec::new());

/// The person asked for a window (by its id or, if it has none, its title). If it was already
/// open, behind the others or minimised, it comes to the front instead of seeming to do nothing.
pub(crate) fn raise(key: &str) {
    if let Ok(mut a) = ASKED.lock() {
        let id = egui::Id::new(key);
        a.retain(|x| x.0 != id);
        a.push((id, 0));
    }
}

fn take_asked(id: egui::Id) -> bool {
    ASKED.lock().is_ok_and(|mut a| {
        let n = a.len();
        a.retain(|x| x.0 != id);
        a.len() < n
    })
}

/// At the end of each frame: what was asked for after its window was drawn waits for the next
/// one, and what nobody draws is forgotten.
pub(crate) fn tidy(ctx: &egui::Context) {
    if let Ok(mut a) = ASKED.lock() {
        a.iter_mut().for_each(|x| x.1 += 1);
        a.retain(|x| x.1 < 3);
        if !a.is_empty() {
            ctx.request_repaint();
        }
    }
}

/// Wayland doesn't let a program bring its own windows to the front: there the window is closed
/// and opened again where it was left.
fn cannot_focus() -> bool {
    cfg!(target_os = "linux") && ["WAYLAND_DISPLAY", "WAYLAND_SOCKET"].iter().any(|v| std::env::var_os(v).is_some_and(|x| !x.is_empty()))
}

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
                    d.remove::<Again>(id);
                });
                return;
            }
        }
        // asked for again while it was already open?
        let frame = ctx.cumulative_pass_nr();
        let was_open = ctx.data(|d| d.get_temp::<Seen>(id)).is_some_and(|s| s.0 + 1 >= frame);
        ctx.data_mut(|d| d.insert_temp(id, Seen(frame)));
        let to_front = take_asked(id) && was_open;
        if self.anchor.is_some() || !APART.load(Ordering::Relaxed) || ctx.embed_viewports() {
            if to_front {
                ctx.move_to_top(egui::LayerId::new(egui::Order::Middle, id));
                if let Some(mut c) = egui::collapsing_header::CollapsingState::load(ctx, id.with("collapsing")) {
                    c.set_open(true);
                    c.store(ctx);
                }
            }
            self.inside(ctx, add_contents);
            return;
        }
        let Win { title, open, width, height, .. } = self;
        let mut open = open;
        let w = width.unwrap_or(460.0);
        let vid = egui::ViewportId::from_hash_of(id);
        let mut again = ctx.data(|d| d.get_temp::<Again>(id));
        if to_front {
            let (focused, max) = ctx.input(|i| i.raw.viewports.get(&vid).map_or((false, false), |v| (v.focused == Some(true), v.maximized == Some(true))));
            if focused {
                // it already is the one in front
            } else if cannot_focus() {
                let size = ctx.data(|d| d.get_temp::<Fit>(sized)).and_then(|f| f.now).filter(|_| !max);
                again = Some(Again { frame, size: size.or(again.and_then(|a| a.size)), max });
                ctx.data_mut(|d| again.map(|a| d.insert_temp(id, a)));
            } else {
                ctx.send_viewport_cmd_to(vid, egui::ViewportCommand::Minimized(false));
                ctx.send_viewport_cmd_to(vid, egui::ViewportCommand::Focus);
            }
        }
        if again.is_some_and(|a| frame < a.frame + 3) {
            // not drawn for a moment: the system closes it, and then it opens in front
            ctx.request_repaint();
            return;
        }
        let size = again.and_then(|a| a.size).unwrap_or(egui::vec2(w, height.unwrap_or(420.0)));
        let mut builder = egui::ViewportBuilder::default().with_title(plain_title(&title)).with_inner_size(size).with_min_inner_size([260.0, 160.0]);
        if again.is_some_and(|a| a.max) {
            builder = builder.with_maximized(true);
        }
        let mut add = Some(add_contents);
        ctx.show_viewport_immediate(vid, builder, |ctx, class| {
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

/// The last pass in which the window was open.
#[derive(Clone, Copy, Default)]
struct Seen(u64);

/// The window was closed and opened again to bring it to the front: in which pass, and how it was.
#[derive(Clone, Copy, Default)]
struct Again {
    frame: u64,
    size: Option<egui::Vec2>,
    max: bool,
}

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
    /// what it measures
    now: Option<egui::Vec2>,
}

/// The window takes the size of what it shows (taller, shorter or wider), never more than most
/// of the screen, until the person resizes it by hand. Contents that fill whatever room they get
/// (long lists) keep the size they started with.
fn fit_to_content(ctx: &egui::Context, key: egui::Id, w0: f32, h0: Option<f32>, content: egui::Vec2, shown: egui::Vec2) {
    let mut fit = ctx.data(|d| d.get_temp::<Fit>(key)).unwrap_or_default();
    fit.frames += 1;
    // what the window really measures (on some systems only this is known)
    let now = Some(ctx.screen_rect().size());
    fit.now = now;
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;
    use std::rc::Rc;

    fn frame(ctx: &egui::Context, draw: impl FnMut(&egui::Context)) -> egui::FullOutput {
        ctx.run(egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 600.0))), ..Default::default() }, draw)
    }

    #[test]
    fn asked_again_comes_to_the_front_inside_the_main_window() {
        let ctx = egui::Context::default();
        let draw = |ctx: &egui::Context| {
            for k in ["raise_test_a", "raise_test_b"] {
                let mut open = true;
                Win::new(k).id(egui::Id::new(k)).open(&mut open).default_pos([50.0, 50.0]).default_width(200.0).show(ctx, |ui| {
                    ui.label("text");
                });
            }
        };
        let top = || ctx.layer_id_at(egui::pos2(100.0, 65.0)).map(|l| l.id);
        for _ in 0..4 {
            frame(&ctx, draw);
        }
        let front = top().expect("a window");
        let behind = if front == egui::Id::new("raise_test_a") { "raise_test_b" } else { "raise_test_a" };
        // the one behind, and folded too
        let fold = egui::Id::new(behind).with("collapsing");
        let mut c = egui::collapsing_header::CollapsingState::load(&ctx, fold).expect("its state");
        c.set_open(false);
        c.store(&ctx);
        raise(behind);
        for _ in 0..3 {
            frame(&ctx, draw);
        }
        assert_eq!(top(), Some(egui::Id::new(behind)));
        assert!(egui::collapsing_header::CollapsingState::load(&ctx, fold).expect("its state").is_open());
    }

    #[test]
    fn asked_again_comes_to_the_front_as_a_window_of_its_own() {
        let ctx = egui::Context::default();
        ctx.set_embed_viewports(false);
        let drawn = Rc::new(Cell::new(0));
        let d = drawn.clone();
        egui::Context::set_immediate_viewport_renderer(move |ctx, v| {
            d.set(d.get() + 1);
            let mut ui = Some(v.viewport_ui_cb);
            let input = egui::RawInput { viewport_id: v.ids.this, viewports: std::iter::once((v.ids.this, Default::default())).collect(), ..Default::default() };
            let _ = ctx.run(input, |ctx| {
                if let Some(mut ui) = ui.take() {
                    ui(ctx);
                }
            });
        });
        let key = "raise_test_apart";
        let vid = egui::ViewportId::from_hash_of(egui::Id::new(key));
        let draw = |ctx: &egui::Context| {
            let mut open = true;
            Win::new(key).open(&mut open).show(ctx, |_| {});
            tidy(ctx);
        };
        // the first time it just opens
        raise(key);
        for _ in 0..5 {
            frame(&ctx, draw);
        }
        assert_eq!(drawn.get(), 5);
        raise(key);
        let (mut gone, mut focus) = (false, false);
        for _ in 0..8 {
            let out = frame(&ctx, draw);
            match out.viewport_output.get(&vid) {
                None => gone = true,
                Some(v) => focus |= v.commands.contains(&egui::ViewportCommand::Focus),
            }
        }
        assert!(if cannot_focus() { gone } else { focus && !gone });
        // and it is there again afterwards
        let n = drawn.get();
        frame(&ctx, draw);
        assert_eq!(drawn.get(), n + 1);
    }
}
