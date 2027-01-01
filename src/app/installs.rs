//! Downloads in the background: the AI tools, their models, ffmpeg and yt-dlp install one after
//! another in a queue of their own, while the rest of the program goes on working (they used to
//! take the place of the only task, so nothing else could be done until they ended).

use super::*;
use crate::i18n::{t, tf};
use egui::RichText;
use std::collections::VecDeque;

/// Something to install or download.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Install {
    /// "demucs", "whisper", "crepe", "rmvpe", "whisperx", "karaoke", "kakasi", "torch",
    /// "ffmpeg" or "yt-dlp"
    Tool(&'static str),
    /// a model of one of them, before it is needed: (tool, model)
    Model(&'static str, &'static str),
}

impl Install {
    fn name(self) -> String {
        match self {
            Install::Tool(k) => match k {
                "demucs" => "Demucs".into(),
                "whisper" => "Whisper".into(),
                "crepe" => "CREPE".into(),
                "rmvpe" => "RMVPE".into(),
                "whisperx" => "WhisperX".into(),
                "karaoke" => "RoFormer".into(),
                "torch" => "PyTorch".into(),
                "kakasi" => t("diccionario de kanji").into(),
                other => other.into(),
            },
            Install::Model(tool, m) => tf("modelo de {}: {}", &[tool_name(tool).to_string(), model_name(tool, m)]),
        }
    }
}

pub(super) fn tool_name(tool: &str) -> &'static str {
    match tool {
        "demucs" => "Demucs",
        "whisper" => "Whisper",
        "whisperx" => "WhisperX",
        "crepe" => "CREPE",
        "rmvpe" => "RMVPE",
        _ => "RoFormer",
    }
}

/// The models of each tool.
pub(super) fn models_of(tool: &str) -> Vec<&'static str> {
    match tool {
        "demucs" => tools::VOCAL_MODELS.iter().map(|m| m.0).filter(|m| !tools::is_roformer(m)).chain(["htdemucs_6s"]).collect(),
        "karaoke" => tools::VOCAL_MODELS.iter().map(|m| m.0).filter(|m| tools::is_roformer(m)).chain(tools::KARAOKE_MODELS.iter().map(|m| m.0)).collect(),
        "crepe" => vec!["tiny", "full"],
        "rmvpe" => vec!["rmvpe"],
        _ => tools::WHISPER_MODELS.to_vec(),
    }
}

pub(super) fn model_name(tool: &str, m: &str) -> String {
    if let Some(k) = tools::KARAOKE_MODELS.iter().find(|k| k.0 == m) {
        return format!("{} — {}", t("Coros"), t(k.1));
    }
    if m == "htdemucs_6s" {
        return t("Demucs — 6 pistas: también guitarra y piano").to_string();
    }
    match (tool, m) {
        ("demucs" | "karaoke", _) => tools::vocal_model_name(m).to_string(),
        ("crepe", "tiny") => t("Rápido (tiny)").to_string(),
        ("crepe", _) => t("Preciso (full)").to_string(),
        ("rmvpe", _) => "RMVPE".to_string(),
        _ => m.to_string(),
    }
}

struct Running {
    what: Install,
    rx: Receiver<JobMsg>,
    progress: Arc<Progress>,
    started: Instant,
    /// it replaces something already installed: nothing else should be using it meanwhile
    alone: bool,
}

#[derive(Default)]
pub(super) struct Installs {
    running: Option<Running>,
    queue: VecDeque<Install>,
    /// the last one that failed, until it is read
    error: Option<String>,
    /// the last one that ended well, shown for a moment
    done: Option<(String, Instant)>,
    /// the models already on this computer (None until they are looked for)
    have: Option<std::collections::HashSet<(&'static str, &'static str)>>,
}

impl Installs {
    /// Put it in the queue (once).
    fn add(&mut self, what: Install) {
        if !self.has(what) {
            self.queue.push_back(what);
            self.error = None;
        }
    }

    /// It is being installed or waiting for its turn.
    pub fn has(&self, what: Install) -> bool {
        self.queue.contains(&what) || self.running.as_ref().is_some_and(|r| r.what == what)
    }

    /// Something already installed is being replaced right now.
    pub fn alone(&self) -> bool {
        self.running.as_ref().is_some_and(|r| r.alone)
    }

    /// What the last one that failed said.
    pub fn failed(&self) -> Option<&str> {
        self.error.as_deref()
    }

    pub fn active(&self) -> bool {
        self.running.is_some() || !self.queue.is_empty()
    }
}

impl App {
    /// This tool is being installed or waiting for it.
    pub(super) fn installing(&self, key: &'static str) -> bool {
        self.installs.has(Install::Tool(key))
    }

    /// How far its installation is (0…1), if it is the one going on.
    pub(super) fn install_progress(&self, key: &'static str) -> Option<f32> {
        if !self.installing(key) {
            return None;
        }
        Some(self.installs.running.as_ref().filter(|r| r.what == Install::Tool(key)).map(|r| r.progress.get()).unwrap_or(0.0))
    }

    /// Install a tool in the background, after the ones already waiting.
    pub(super) fn start_install_extra(&mut self, what: &'static str) {
        self.queue_install(Install::Tool(what));
    }

    /// Demucs, Whisper and the separator with AI, one after another (what is missing; all of them
    /// again when they are already there, to update them).
    pub(super) fn start_install_recommended(&mut self) {
        let all = self.has_demucs && self.has_whisper;
        for (key, there) in [("demucs", self.has_demucs), ("whisper", self.has_whisper), ("karaoke", self.has_karaoke)] {
            if all || !there {
                self.start_install_extra(key);
            }
        }
    }

    pub(super) fn queue_install(&mut self, what: Install) {
        self.installs.add(what);
        if self.installs.running.is_some() && self.installs.queue.contains(&what) {
            self.status = tf("En cola: {}", &[what.name()]);
        }
    }

    /// Installing it now would replace files that another task may be using.
    fn replaces(&self, what: Install) -> bool {
        // these live in the same place as Demucs, and may change its PyTorch
        let shared = self.has_demucs || self.has_whisper || self.has_crepe || self.has_karaoke;
        match what {
            Install::Tool("torch") => true,
            Install::Tool("demucs") => self.has_demucs || (shared && tools::torch_needs_card()),
            Install::Tool("whisper") => self.has_whisper || (shared && tools::torch_needs_card()),
            Install::Tool("crepe") => self.has_crepe || (shared && tools::torch_needs_card()),
            Install::Tool("karaoke") => self.has_karaoke || (shared && tools::torch_needs_card()),
            Install::Tool("rmvpe") => self.has_rmvpe,
            Install::Tool("whisperx") => self.has_whisperx,
            // (the system's own ffmpeg is not touched)
            Install::Tool("ffmpeg") => self.has_ffmpeg && tools::ffmpeg_local_dir().is_dir(),
            Install::Tool("yt-dlp") => self.has_ytdlp,
            _ => false,
        }
    }

    /// Every frame: take what ended and start the next one.
    pub(super) fn installs_tick(&mut self, ctx: &egui::Context) {
        use std::sync::mpsc::TryRecvError;
        if let Some(r) = &self.installs.running {
            match r.rx.try_recv() {
                Ok(msg) => {
                    let (what, secs) = (r.what, r.started.elapsed().as_secs_f32());
                    crate::debug::log(format!("descarga terminada: {} ({secs:.1} s)", what.name()));
                    self.installs.running = None;
                    self.install_done(what, msg);
                }
                Err(TryRecvError::Disconnected) => {
                    let name = r.what.name();
                    self.installs.running = None;
                    self.installs.error = Some(format!("{name}: {}", t("La tarea se interrumpió")));
                }
                Err(TryRecvError::Empty) => {}
            }
        }
        if self.installs.running.is_none() {
            if let Some(&what) = self.installs.queue.front() {
                let alone = self.replaces(what);
                // one that replaces something waits for the current task to end
                if !(alone && self.job.is_some()) {
                    self.installs.queue.pop_front();
                    self.launch_install(what, alone);
                }
            }
        }
        if self.installs.active() {
            ctx.request_repaint_after(std::time::Duration::from_millis(250));
        }
    }

    fn launch_install(&mut self, what: Install, alone: bool) {
        let log = self.tool_log.clone();
        let (tx, rx) = channel();
        let progress = Progress::new();
        let p = progress.clone();
        crate::debug::log(format!("descarga: {}", what.name()));
        std::thread::spawn(move || {
            let p = &p;
            let msg = match what {
                Install::Tool("ffmpeg") => JobMsg::FfInstall(tools::install_ffmpeg(&log, p)),
                Install::Tool("yt-dlp") => JobMsg::YtInstall(tools::install_ytdlp(&log, p)),
                Install::Tool("karaoke") => JobMsg::KaraokeInstall(tools::install_karaoke(&log, p)),
                Install::Tool(k) => JobMsg::ExtraInstall(
                    match k {
                        "crepe" => tools::install_crepe(&log, p),
                        "demucs" => tools::install_demucs(&log, p),
                        "whisper" => tools::install_whisper(&log, p),
                        "kakasi" => tools::install_kakasi(&log, p),
                        "rmvpe" => tools::install_rmvpe(&log, p),
                        "torch" => tools::prepare_torch(&log, p),
                        _ => tools::install_whisperx(&log, p),
                    },
                    k,
                ),
                Install::Model(tool, m) => JobMsg::ModelDone(tools::download_model(tool, m, &log, p)),
            };
            let _ = tx.send(msg);
        });
        self.installs.running = Some(Running { what, rx, progress, started: Instant::now(), alone });
    }

    fn install_done(&mut self, what: Install, msg: JobMsg) {
        let failed = match &msg {
            JobMsg::ExtraInstall(Err(e), _) | JobMsg::KaraokeInstall(Err(e)) | JobMsg::YtInstall(Err(e)) | JobMsg::FfInstall(Err(e)) | JobMsg::ModelDone(Err(e)) => Some(e.clone()),
            _ => None,
        };
        match failed {
            Some(e) => {
                // said in the strip, without opening anything over what is being done
                self.installs.error = Some(format!("{}: {e}", what.name()));
                self.refresh_ai_tools();
            }
            None => {
                self.installs.done = Some((what.name(), Instant::now()));
                if matches!(what, Install::Model(..)) {
                    self.forget_models();
                } else {
                    self.job_done(msg);
                }
            }
        }
    }

    /// This model is already on the computer.
    pub(super) fn has_model(&mut self, tool: &'static str, m: &'static str) -> bool {
        self.installs
            .have
            .get_or_insert_with(|| {
                let all = ["demucs", "karaoke", "whisper", "whisperx"].into_iter().flat_map(|tool| models_of(tool).into_iter().map(move |m| (tool, m)));
                all.filter(|(tool, m)| crate::aimodels::on_disk(tool, m)).collect()
            })
            .contains(&(tool, m))
    }

    /// Look for the models again the next time they are shown.
    pub(super) fn forget_models(&mut self) {
        self.installs.have = None;
    }

    /// The download of this model: None when there is none, Some(None) while it waits its turn.
    pub(super) fn model_progress(&self, what: Install) -> Option<Option<f32>> {
        self.installs.has(what).then(|| self.installs.running.as_ref().filter(|r| r.what == what).map(|r| r.progress.get()))
    }

    /// The strip at the bottom of the window while something installs (and for a moment after).
    pub(super) fn installs_strip(&mut self, ctx: &egui::Context) {
        let recent = self.installs.done.as_ref().is_some_and(|d| d.1.elapsed().as_secs() < 10);
        if !recent {
            self.installs.done = None;
        }
        if !self.installs.active() && !recent && self.installs.error.is_none() {
            return;
        }
        ctx.request_repaint_after(std::time::Duration::from_millis(500));
        let (mut forget, mut drop) = (false, None);
        egui::TopBottomPanel::bottom("installs").frame(egui::Frame::new().fill(self.th.panel).inner_margin(egui::Margin::symmetric(10, 6))).show(ctx, |ui| {
            ui.horizontal_wrapped(|ui| {
                if let Some(r) = &self.installs.running {
                    ui.add(egui::Spinner::new().size(14.0));
                    ui.label(RichText::new(tf("⬇ Instalando {}", &[r.what.name()])).strong());
                    ui.add(egui::ProgressBar::new(r.progress.get()).desired_width(180.0).show_percentage());
                    let tip = if r.alone {
                        t("Está cambiando algo que ya estaba instalado: hasta que acabe no se puede empezar otra tarea.")
                    } else {
                        t("Va en segundo plano: puedes seguir usando el programa y añadir más descargas a la cola.")
                    };
                    ui.label(RichText::new("ℹ").color(self.th.dim)).on_hover_text(tip);
                } else if let Some((name, _)) = self.installs.done.as_ref().filter(|_| self.installs.error.is_none()) {
                    ui.label(RichText::new(tf("✔ Instalado: {}", std::slice::from_ref(name))).strong().color(pitchcheck::MATCH_GOOD));
                }
                if !self.installs.queue.is_empty() {
                    ui.separator();
                    ui.label(RichText::new(if self.installs.running.is_some() { t("En cola:") } else { t("Espera a que acabe la tarea actual:") }).color(self.th.dim));
                    for w in &self.installs.queue {
                        if ui.small_button(format!("{}  ✖", w.name())).on_hover_text(t("Quitar de la cola")).clicked() {
                            drop = Some(*w);
                        }
                    }
                }
                if let Some(e) = &self.installs.error {
                    ui.separator();
                    ui.add(egui::Label::new(RichText::new(tf("No se pudo instalar {}", std::slice::from_ref(e))).color(crate::theme::warn())).truncate()).on_hover_text(e);
                }
                if ui.small_button(t("Ver registro")).clicked() {
                    self.show_log = true;
                }
                if self.installs.error.is_some() && ui.small_button("✖").on_hover_text(t("Cerrar este aviso")).clicked() {
                    forget = true;
                }
            });
        });
        if let Some(w) = drop {
            self.installs.queue.retain(|x| *x != w);
        }
        if forget {
            self.installs.error = None;
        }
    }

    /// The same in the log's window: what is going on, with its progress.
    pub(super) fn installs_row(&self, ui: &mut egui::Ui) {
        if let Some(r) = &self.installs.running {
            ui.horizontal(|ui| {
                ui.add(egui::Spinner::new());
                ui.label(tf("⬇ Instalando {}", &[r.what.name()]));
                ui.add(egui::ProgressBar::new(r.progress.get()).show_percentage());
            });
        }
    }

    /// The button to install (or update) a tool, or what its download is doing.
    pub(super) fn install_button(&mut self, ui: &mut egui::Ui, key: &'static str, there: bool) {
        let size = egui::vec2(140.0, 0.0);
        if self.installing(key) {
            let going = self.installs.running.as_ref().filter(|r| r.what == Install::Tool(key)).map(|r| r.progress.get());
            let txt = match going {
                Some(p) => tf("⏳ Instalando… {} %", &[format!("{:.0}", p * 100.0)]),
                None => t("⏳ En cola").to_string(),
            };
            ui.add_enabled(false, egui::Button::new(txt).min_size(size));
            return;
        }
        let b = if there { egui::Button::new(t("Actualizar")) } else { egui::Button::new(RichText::new(t("Instalar")).strong()).fill(self.th.accent.linear_multiply(0.45)) };
        if ui.add(b.min_size(size)).on_hover_text(t("En segundo plano: puedes pulsar varios y se ponen en cola mientras sigues trabajando")).clicked() {
            self.start_install_extra(key);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_queue_keeps_the_order_and_never_repeats() {
        let mut q = Installs::default();
        assert!(!q.active());
        q.add(Install::Tool("demucs"));
        q.add(Install::Tool("whisper"));
        q.add(Install::Tool("demucs"));
        q.add(Install::Model("whisper", "small"));
        assert_eq!(q.queue, [Install::Tool("demucs"), Install::Tool("whisper"), Install::Model("whisper", "small")]);
        assert!(q.active() && q.has(Install::Tool("whisper")) && !q.has(Install::Tool("crepe")));
        // nothing is being replaced: other tasks can go on
        assert!(!q.alone());
    }

    #[test]
    fn every_tool_offers_its_own_models() {
        assert!(models_of("demucs").iter().all(|m| !tools::is_roformer(m)));
        assert!(models_of("karaoke").contains(&"UVR_MDXNET_KARA_2.onnx"));
        assert!(models_of("whisper").contains(&"small"));
        for tool in ["demucs", "karaoke", "crepe", "rmvpe", "whisper", "whisperx"] {
            // the window says how much memory each one needs
            assert!(models_of(tool).iter().all(|m| crate::aimodels::needs(tool, m).is_some()), "{tool}");
            let mut names: Vec<String> = models_of(tool).into_iter().map(|m| model_name(tool, m)).collect();
            let n = names.len();
            names.sort();
            names.dedup();
            assert_eq!(names.len(), n, "two models of {tool} look the same");
        }
    }
}
