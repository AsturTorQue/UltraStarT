//! Song files from the internet often have no audio or video next to them, only YouTube links
//! inside the text: «#VIDEO:4U1aaTW8rzE», «#VIDEO:https://www.youtube.com/watch?v=…» or
//! «#VIDEO:a=…,v=…,co=https://…jpg,bg=…» (audio, video, cover, background). When something is
//! missing and there is a link, offer to download it with yt-dlp into the song's folder.

use super::*;
use crate::i18n::{t, tf};
use egui::RichText;
use std::path::Path;

/// The links found in the song's fields.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Links {
    pub audio: Option<String>,
    pub video: Option<String>,
    pub cover: Option<String>,
    pub background: Option<String>,
    /// how the text says to fit the pictures: «co-resize», «co-crop», «bg-resize», «bg-crop»
    pub cover_fit: Fit,
    pub background_fit: Fit,
}

/// Size change (width, height) and then cut (left, top, width, height) of a picture.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Fit {
    pub resize: Option<[u32; 2]>,
    pub crop: Option<[u32; 4]>,
}

impl Fit {
    fn any(&self) -> bool {
        self.resize.is_some() || self.crop.is_some()
    }

    /// The ffmpeg filter for it.
    fn filter(&self) -> String {
        let mut f = vec![];
        if let Some([w, h]) = self.resize {
            f.push(format!("scale={w}:{h}"));
        }
        if let Some([x, y, w, h]) = self.crop {
            f.push(format!("crop={w}:{h}:{x}:{y}"));
        }
        f.join(",")
    }
}

fn numbers<const N: usize>(s: &str) -> Option<[u32; N]> {
    let v: Vec<u32> = s.trim().split(['-', 'x']).map(|n| n.trim().parse().ok()).collect::<Option<_>>()?;
    v.try_into().ok()
}

/// The offer to download what is missing.
pub(super) struct YtOffer {
    pub dir: PathBuf,
    pub base: String,
    pub links: Links,
    pub audio: bool,
    pub video: bool,
    pub cover: bool,
    /// optional: the background picture, and fitting the pictures as the text says
    pub background: bool,
    pub fit: bool,
    /// the window is open (it can be closed and opened again from step 1)
    pub open: bool,
}

/// what was downloaded, and the background picture
pub(super) type YtFetched = Result<(tools::YtFiles, Option<PathBuf>), String>;

fn is_id_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_' || c == '-'
}

/// A YouTube video id on its own: 11 letters, digits, «_» or «-», with a digit or a capital
/// letter (so a file name like «video_final» is not taken for one).
fn bare_id(s: &str) -> Option<String> {
    let s = s.trim();
    (s.chars().count() == 11 && s.chars().all(is_id_char) && s.chars().any(|c| c.is_ascii_digit() || c.is_ascii_uppercase())).then(|| s.to_string())
}

/// The video id in a YouTube link (watch?v=, youtu.be/, shorts/, embed/, live/, music.youtube).
fn id_in_url(s: &str) -> Option<String> {
    let l = s.trim();
    let lower = l.to_lowercase();
    if !(lower.contains("youtube.com") || lower.contains("youtu.be")) {
        return None;
    }
    let take = |rest: &str| -> Option<String> {
        let id: String = rest.chars().take_while(|&c| is_id_char(c)).collect();
        (id.len() == 11).then_some(id)
    };
    for key in ["?v=", "&v=", "youtu.be/", "/shorts/", "/embed/", "/live/", "/v/"] {
        if let Some(i) = lower.find(key) {
            if let Some(id) = take(&l[i + key.len()..]) {
                return Some(id);
            }
        }
    }
    None
}

fn watch_url(id: &str) -> String {
    format!("https://www.youtube.com/watch?v={id}")
}

/// One link (or id) of a field, as something yt-dlp or the picture download can use.
fn link_of(s: &str) -> Option<String> {
    let s = s.trim();
    if let Some(id) = id_in_url(s).or_else(|| bare_id(s)) {
        return Some(watch_url(&id));
    }
    tools::is_picture_url(s).then(|| s.to_string())
}

/// What a field says: the USDB style «a=…,v=…,co=…,bg=…», or one link or id.
/// `plain` says what a link on its own is for («audio», «video», «cover», «background»).
fn parse_field(s: &str, plain: &str, into: &mut Links) {
    let s = s.trim();
    if s.is_empty() {
        return;
    }
    let mut keyed = false;
    for part in s.split(',') {
        let part = part.trim();
        let Some((k, v)) = part.split_once('=') else { continue };
        let key = k.trim().to_lowercase();
        match key.as_str() {
            "co-resize" => into.cover_fit.resize = numbers(v),
            "co-crop" => into.cover_fit.crop = numbers(v),
            "bg-resize" => into.background_fit.resize = numbers(v),
            "bg-crop" => into.background_fit.crop = numbers(v),
            _ => {}
        }
        let slot = match key.as_str() {
            "a" => &mut into.audio,
            "v" => &mut into.video,
            "co" => &mut into.cover,
            "bg" => &mut into.background,
            _ => continue,
        };
        keyed = true;
        if slot.is_none() {
            *slot = link_of(v);
        }
    }
    if keyed {
        return;
    }
    let Some(link) = link_of(s) else { return };
    let picture = tools::is_picture_url(&link);
    let slot = match plain {
        "audio" if !picture => &mut into.audio,
        "video" if !picture => &mut into.video,
        "cover" => &mut into.cover,
        "background" => &mut into.background,
        _ => return,
    };
    if slot.is_none() {
        *slot = Some(link);
    }
}

pub(super) fn links_in(song: &Song) -> Links {
    let mut l = Links::default();
    parse_field(&song.video, "video", &mut l);
    parse_field(&song.audio_file, "audio", &mut l);
    parse_field(&song.cover, "cover", &mut l);
    parse_field(&song.background, "background", &mut l);
    l
}

impl App {
    /// After opening a song: is something missing that a link in the text can bring?
    pub(super) fn offer_yt_download(&mut self, txt: &Path) {
        self.yt_offer = None;
        let links = links_in(&self.song);
        let dir = txt.parent().map(std::path::Path::to_path_buf).unwrap_or_default();
        let missing = |f: &str| f.trim().is_empty() || !dir.join(f.trim()).is_file();
        let audio = missing(&self.song.audio_file) && (links.audio.is_some() || links.video.is_some());
        let video = missing(&self.song.video) && links.video.is_some();
        let cover = missing(&self.song.cover) && (links.cover.is_some() || links.video.is_some());
        if !audio && !video {
            return;
        }
        let base = txt.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| self.default_name());
        self.yt_offer = Some(YtOffer { dir, base, links, audio, video, cover, background: false, fit: false, open: true });
    }

    pub(super) fn yt_offer_button(&mut self, ui: &mut egui::Ui) {
        if let Some(o) = &mut self.yt_offer {
            if !o.open && ui.button(t("⬇ Descargar de YouTube lo que falta")).clicked() {
                o.open = true;
            }
        }
    }

    pub(super) fn yt_offer_window(&mut self, ctx: &egui::Context) {
        let Some(o) = &self.yt_offer else { return };
        if !o.open {
            return;
        }
        let mut open = true;
        let mut go = false;
        let mut later = false;
        let mut install = false;
        let busy = self.busy();
        let has = self.has_ytdlp;
        let getting = self.installing("yt-dlp");
        let dim = self.th.dim;
        let Some(o) = &mut self.yt_offer else { return };
        Win::new(t("⬇ Descargar lo que falta")).open(&mut open).default_width(480.0).show(ctx, |ui| {
            ui.add(egui::Label::new(t("A esta canción le faltan archivos en su carpeta, pero su texto trae enlaces de YouTube. Puedo descargarlos con yt-dlp y dejarlos junto a la canción.")).wrap());
            ui.add_space(4.0);
            let row = |ui: &mut egui::Ui, on: &mut bool, label: &str, link: Option<&String>| {
                ui.horizontal_wrapped(|ui| {
                    ui.checkbox(on, label);
                    if let Some(l) = link {
                        ui.label(RichText::new(l).small().color(dim));
                    }
                });
            };
            let a_link = o.links.audio.as_ref().or(o.links.video.as_ref()).cloned();
            if a_link.is_some() {
                row(ui, &mut o.audio, t("🎵 Audio"), a_link.as_ref());
            }
            if o.links.video.is_some() {
                row(ui, &mut o.video, t("🎬 Vídeo"), o.links.video.as_ref());
            }
            let c_link = o.links.cover.as_ref().or(o.links.video.as_ref()).cloned();
            if c_link.is_some() {
                row(ui, &mut o.cover, t("🖼 Portada"), c_link.as_ref());
            }
            if o.links.background.is_some() {
                row(ui, &mut o.background, t("🖼 Fondo (opcional)"), o.links.background.as_ref());
            }
            if o.links.cover_fit.any() || o.links.background_fit.any() {
                ui.add_enabled(tools::has_ffmpeg(), egui::Checkbox::new(&mut o.fit, t("✂ Recortar y ajustar las imágenes como dice el texto (opcional)"))).on_hover_text(t("El texto indica cómo recortar o cambiar el tamaño de la portada y el fondo. Necesita ffmpeg."));
            }
            ui.label(RichText::new(tf("Se guardan en {}. Después guarda la canción para que apunte a los archivos nuevos.", &[o.dir.display().to_string()])).small().color(dim));
            ui.label(RichText::new(t("Descarga solo lo que tengas derecho a usar.")).small().color(dim));
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                if has {
                    if ui.add_enabled(!busy && (o.audio || o.video || o.cover || o.background), egui::Button::new(t("⬇ Descargar"))).clicked() {
                        go = true;
                    }
                } else {
                    ui.colored_label(crate::theme::warn(), t("Hace falta yt-dlp."));
                    if ui.add_enabled(!getting, egui::Button::new(t("Instalar yt-dlp"))).clicked() {
                        install = true;
                    }
                }
                if ui.button(t("Ahora no")).clicked() {
                    later = true;
                }
            });
        });
        if !open || later {
            o.open = false;
        }
        if install {
            self.start_install_extra("yt-dlp");
        }
        if go {
            self.start_yt_fetch();
        }
    }

    fn start_yt_fetch(&mut self) {
        let Some(o) = &mut self.yt_offer else { return };
        o.open = false;
        let audio = if o.audio { o.links.audio.clone().or_else(|| o.links.video.clone()) } else { None };
        let video = if o.video { o.links.video.clone() } else { None };
        let cover = if o.cover { o.links.cover.clone().or_else(|| o.links.video.clone()) } else { None };
        let background = if o.background { o.links.background.clone() } else { None };
        let fits = if o.fit { (o.links.cover_fit, o.links.background_fit) } else { Default::default() };
        let (dir, base) = (o.dir.clone(), o.base.clone());
        let opts = self.media;
        let log = self.tool_log.clone();
        self.spawn_job(t("Descargando de YouTube"), move |p| {
            let r = (|| {
                let files = tools::yt_download_parts(audio.as_deref(), video.as_deref(), cover.as_deref(), &dir, &base, opts, &log, p)?;
                let mut bg = None;
                if let Some(url) = background.filter(|u| tools::is_picture_url(u)) {
                    tools::push_log(&log, t("Descargando el fondo…"));
                    let lower = url.to_lowercase();
                    let ext = ["png", "webp", "jpeg"].into_iter().find(|e| lower.split('?').next().unwrap_or("").ends_with(e)).unwrap_or("jpg");
                    let out = dir.join(format!("{base} [BG].{ext}"));
                    match crate::net::download_file(&url, &out) {
                        Ok(()) => bg = Some(out),
                        Err(e) => tools::push_log(&log, &tf("No se pudo descargar el fondo: {}", &[e])),
                    }
                }
                for (pic, fit) in [(&files.cover, fits.0), (&bg, fits.1)] {
                    if let (Some(pic), true) = (pic, fit.any()) {
                        if let Err(e) = fit_picture(pic, &fit) {
                            tools::push_log(&log, &tf("No se pudo recortar la imagen: {}", &[e]));
                        }
                    }
                }
                Ok((files, bg))
            })();
            JobMsg::YtFetched(r)
        });
    }

    pub(super) fn yt_fetched(&mut self, r: YtFetched) {
        let (files, bg) = match r {
            Ok(f) => f,
            Err(e) => {
                self.status = tf("Error: {}", &[e]);
                self.show_log = true;
                if let Some(o) = &mut self.yt_offer {
                    o.open = true;
                }
                return;
            }
        };
        self.push_undo();
        let mut got = vec![];
        if let Some(a) = &files.audio {
            self.song.audio_file = Self::file_name_of(a);
            got.push(t("audio"));
        }
        if let Some(v) = &files.video {
            self.song.video = Self::file_name_of(v);
            self.video_src = Some(v.clone());
            got.push(t("vídeo"));
        }
        if let Some(c) = &files.cover {
            self.song.cover = Self::file_name_of(c);
            self.cover_src = Some(c.clone());
            got.push(t("portada"));
        }
        if let Some(b) = &bg {
            self.song.background = Self::file_name_of(b);
            self.background_src = Some(b.clone());
            got.push(t("fondo"));
        }
        if got.is_empty() {
            self.status = t("No se ha descargado nada").into();
            self.show_log = true;
            return;
        }
        self.dirty = true;
        self.yt_offer = None;
        if let Some(a) = files.audio {
            self.skip_analyze_once = true;
            self.start_load_audio(a);
        }
        self.status = tf("Descargado: {}. Guarda la canción para que apunte a los archivos nuevos.", &[got.join(", ")]);
    }
}

/// Resize and/or crop a picture in place with ffmpeg.
fn fit_picture(pic: &Path, fit: &Fit) -> Result<(), String> {
    let ff = tools::find_ffmpeg().ok_or_else(|| t("Falta ffmpeg").to_string())?;
    let ext = pic.extension().map(|e| e.to_string_lossy().to_string()).unwrap_or_else(|| "jpg".into());
    let tmp = pic.with_extension(format!("tmp.{ext}"));
    let mut c = std::process::Command::new(ff);
    c.arg("-y").arg("-loglevel").arg("error").arg("-i").arg(pic).args(["-vf", &fit.filter(), "-frames:v", "1", "-update", "1"]).arg(&tmp);
    c.stdin(std::process::Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000);
    }
    let out = c.output().map_err(|e| e.to_string())?;
    if !out.status.success() || !tmp.is_file() {
        let _ = std::fs::remove_file(&tmp);
        return Err(String::from_utf8_lossy(&out.stderr).lines().last().unwrap_or("ffmpeg").to_string());
    }
    std::fs::rename(&tmp, pic).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn song(video: &str, mp3: &str, cover: &str) -> Song {
        Song { video: video.into(), audio_file: mp3.into(), cover: cover.into(), ..Default::default() }
    }

    #[test]
    fn pictures_are_resized_and_cropped() {
        let Some(ff) = tools::find_ffmpeg() else { return };
        let pic = tools::temp_work_dir("fit_test").join("p.jpg");
        let ok = std::process::Command::new(ff).args(["-y", "-loglevel", "error", "-f", "lavfi", "-i", "color=c=red:s=800x600", "-frames:v", "1"]).arg(&pic).status().unwrap();
        assert!(ok.success());
        fit_picture(&pic, &Fit { resize: Some([1000, 700]), crop: Some([10, 20, 590, 400]) }).unwrap();
        let img = image::open(&pic).unwrap();
        assert_eq!((img.width(), img.height()), (590, 400));
    }

    #[test]
    fn youtube_links_are_found_in_the_fields() {
        let w = |id: &str| Some(watch_url(id));
        assert_eq!(links_in(&song("4U1aaTW8rzE", "", "")).video, w("4U1aaTW8rzE"));
        assert_eq!(links_in(&song("https://www.youtube.com/watch?v=4U1aaTW8rzE&t=3", "", "")).video, w("4U1aaTW8rzE"));
        assert_eq!(links_in(&song("https://youtu.be/4U1aaTW8rzE", "", "")).video, w("4U1aaTW8rzE"));
        let l = links_in(&song("a=AAAAAAAAAA1,v=4U1aaTW8rzE,co=https://example.com/pic.jpg,bg=https://example.com/bg.png", "Artista - Tema.mp3", ""));
        assert_eq!(l.audio, w("AAAAAAAAAA1"));
        assert_eq!(l.video, w("4U1aaTW8rzE"));
        assert_eq!(l.cover.as_deref(), Some("https://example.com/pic.jpg"));
        assert_eq!(l.background.as_deref(), Some("https://example.com/bg.png"));
        // plain file names are not links
        assert_eq!(links_in(&song("Artista - Tema.mp4", "Artista - Tema.mp3", "Artista - Tema [CO].jpg")), Links::default());
        assert_eq!(links_in(&song("video_final", "", "")), Links::default());
        let l = links_in(&song("v=9_IrA8QLsls,co=https://example.com/c-708.jpg,co-crop=0-0-590-590,bg=https://example.com/b.jpg,bg-resize=1920-1107,bg-crop=0-0-1920-1080", "", ""));
        assert_eq!(l.video, w("9_IrA8QLsls"));
        assert_eq!(l.cover.as_deref(), Some("https://example.com/c-708.jpg"));
        assert_eq!(l.cover_fit, Fit { resize: None, crop: Some([0, 0, 590, 590]) });
        assert_eq!(l.background_fit.filter(), "scale=1920:1107,crop=1920:1080:0:0");
    }
}
