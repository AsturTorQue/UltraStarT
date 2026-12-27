//! «🎯 Calcular solo» the video delay (#VIDEOGAP): the sound of the video is compared with the
//! song's audio, the same way «Reemplazar el audio» finds how much a new recording is shifted.
//! Handy for fan-made videos (AMV) whose music starts at another moment.

use super::replace::{find_sync, SyncFound};
use super::*;
use crate::i18n::{t, tf};

impl App {
    /// There is a video with its file, the song's audio and ffmpeg to read the video's sound.
    pub(super) fn can_auto_video_gap(&self) -> bool {
        self.video_src.as_ref().is_some_and(|s| s.is_file()) && self.audio.is_some() && tools::has_ffmpeg() && !self.busy()
    }

    pub(super) fn auto_video_gap(&mut self) {
        let (Some(src), Some(song)) = (self.video_src.clone(), self.audio.clone()) else {
            self.status = t("Hace falta el vídeo y el audio de la canción").into();
            return;
        };
        self.spawn_job(t("Calculando el retraso del vídeo"), move |p| {
            let r = (|| -> Result<Option<SyncFound>, String> {
                p.set(0.05);
                let tmp = tools::temp_work_dir("videogap").join("sonido_del_video.wav");
                tools::decode_to_wav(&src, &tmp).map_err(|_| t("El vídeo no tiene sonido (o ffmpeg no puede leerlo): no hay con qué comparar").to_string())?;
                p.set(0.5);
                let video = audio::load_audio(&tmp);
                let _ = std::fs::remove_file(&tmp);
                let video = video?;
                p.set(0.7);
                Ok(find_sync(&song, &video))
            })();
            JobMsg::VideoSync(r)
        });
    }

    pub(super) fn video_sync_done(&mut self, r: Result<Option<SyncFound>, String>) {
        match r {
            Ok(Some(f)) => {
                self.push_undo();
                // video time = song time + #VIDEOGAP
                self.song.video_gap = (f.offset * 1000.0).round() / 1000.0;
                self.dirty = true;
                let mut s = tf("Retraso del vídeo calculado: {} s (seguridad {} %). Compruébalo en la vista previa.", &[format!("{:+.2}", f.offset), format!("{:.0}", f.confidence * 100.0)]);
                if f.drift {
                    s = format!("{s} {}", t("Ojo: el principio y el final no casan igual (el vídeo va a otra velocidad o está montado distinto)."));
                }
                self.status = s;
            }
            Ok(None) => {
                self.status = t("No he encontrado dónde casa el sonido del vídeo con la canción (quizá el vídeo lleva otra versión de la música). Ajústalo a mano en la vista previa.").into();
            }
            Err(e) => self.status = tf("Error: {}", &[e]),
        }
    }

    /// The button, next to every «video delay» control.
    pub(super) fn auto_video_gap_button(&mut self, ui: &mut egui::Ui) {
        let tip = t("Compara el sonido del vídeo con el audio de la canción y pone solo el retraso del vídeo. Necesita ffmpeg y que el vídeo tenga sonido.");
        if ui.add_enabled(self.can_auto_video_gap(), egui::Button::new(t("🎯 Calcular solo"))).on_hover_text(tip).on_disabled_hover_text(tip).clicked() {
            self.auto_video_gap();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// UST_VIDEO=<video> UST_AUDIO=<audio> cargo test video_gap_from_files -- --ignored --nocapture
    #[test]
    #[ignore]
    fn video_gap_from_files() {
        let (Ok(v), Ok(a)) = (std::env::var("UST_VIDEO"), std::env::var("UST_AUDIO")) else { return };
        let tmp = tools::temp_work_dir("videogap_test").join("v.wav");
        tools::decode_to_wav(std::path::Path::new(&v), &tmp).unwrap();
        let video = audio::load_audio(&tmp).unwrap();
        let song = audio::load_audio(std::path::Path::new(&a)).unwrap();
        let f = find_sync(&song, &video);
        println!("found: {f:?} song {:.1}s video {:.1}s", song.duration(), video.duration());
        assert!(f.is_some());
    }
}
