//! What each AI and each of its models is good for, and where it falls short: for the window of
//! the AI tools and for the lists where a model is chosen.

use super::toolswin::ToolsTab;
use crate::i18n::t;

/// What a program does, what it is good for and its limits.
pub(super) struct About {
    pub what: &'static str,
    pub good: &'static str,
    pub limits: &'static str,
}

/// An AI, ffmpeg or yt-dlp.
pub(super) fn tool(tool: &str) -> About {
    let (what, good, limits) = match tool {
        "demucs" => (
            t("Separa la voz de la música. Unos 3 GB con PyTorch."),
            t("casi cualquier canción y casi cualquier ordenador. Es la única que también separa batería, bajo, guitarra y piano."),
            t("pueden quedar restos de música en la voz, y deja los coros junto a la voz principal."),
        ),
        "karaoke" => (
            t("Separa la voz de la música y, con sus modelos de coros, la voz principal de las demás. Usa el PyTorch de Demucs."),
            t("conseguir la voz más limpia, y canciones con segundas voces."),
            t("es más lento que Demucs, sobre todo sin GPU, y no separa los instrumentos entre sí."),
        ),
        "rmvpe" => (
            t("Detecta qué nota canta la voz en cada momento. Unos 450 MB, no necesita PyTorch."),
            t("voces cantadas, aunque queden restos de instrumentos. Va bien en ordenadores sin GPU."),
            t("sigue una sola voz: si cantan varias a la vez, puede saltar de una a otra. No aprovecha la GPU."),
        ),
        "crepe" => (
            t("También detecta qué nota canta la voz. Ocupa poco más: usa el PyTorch de Demucs."),
            t("una voz sola, bien separada de la música."),
            t("se confunde más que RMVPE con los restos de instrumentos y con los coros."),
        ),
        "whisper" => (
            t("Escucha la canción y escribe la letra. Usa el PyTorch de Demucs."),
            t("sacar la letra cuando no la encuentras escrita, en decenas de idiomas."),
            t("con canciones se equivoca más que con voz hablada, sobre todo con coros, gritos o rap. Puede inventarse frases donde nadie canta, y el momento de cada palabra es aproximado. Repasa siempre la letra."),
        ),
        "whisperx" => (
            t("Whisper con un segundo paso que busca el momento exacto de cada palabra. Unos 2–3 GB, en su propia carpeta."),
            t("que cada palabra caiga en su sitio y haya que mover menos notas."),
            t("entiende la letra igual que Whisper, con los mismos fallos. Los números y símbolos no los sitúa bien, y el segundo paso no existe para todos los idiomas. De las GPU, solo usa las de NVIDIA."),
        ),
        "ffmpeg" => (
            t("Abre y convierte el audio y el vídeo."),
            t("ver los vídeos de fondo, convertir archivos y usar audio Opus. Whisper y WhisperX también lo necesitan."),
            t("sin él puedes cantar con MP3 o M4A, pero sin vídeo, y no se convierte nada."),
        ),
        "yt-dlp" => (
            t("Descarga de YouTube y otras webs."),
            t("bajar el audio, el vídeo y la imagen de una canción a partir de su enlace."),
            t("YouTube cambia a menudo y deja de funcionar hasta que se actualiza. No puede con webs protegidas, como Spotify o Netflix. Sin él, todo lo demás funciona igual."),
        ),
        _ => ("", "", ""),
    };
    About { what, good, limits }
}

/// A model of one of the AIs: when to use it and what to expect ("" if there is none).
pub(super) fn model(tool: &str, model: &str) -> &'static str {
    match (tool, model) {
        ("demucs", "htdemucs") => t("El punto medio: rápido y con buen resultado. Puede dejar algún resto de música en la voz."),
        ("demucs", "htdemucs_ft") => t("El mismo, más afinado: la voz sale algo mejor, pero tarda 4 veces más y no siempre se nota."),
        ("demucs", "mdx_extra") => t("Anterior a los otros y más pesado. Pruébalo solo si en una canción los demás dejan restos."),
        ("demucs", "htdemucs_6s") => t("Solo para «Separar instrumentos»: añade guitarra y piano. El piano suele salir flojo, y la voz no mejora."),
        ("karaoke", "vocals_mel_band_roformer.ckpt") => t("La que menos restos de música deja: la mejor para detectar notas y letra. Muy lenta sin GPU. No quita los coros."),
        ("karaoke", "mel_band_roformer_kim_ft_unwa.ckpt") => t("Hace lo mismo con otro entrenamiento; por eso ocupa igual. No es mejor ni peor: pruébalo si el otro falla en una canción."),
        ("karaoke", "UVR_MDXNET_KARA_2.onnx") => t("Separa la voz principal de los coros. Pequeño y sin GPU, pero puede dejar coros o llevarse trozos de la voz."),
        ("karaoke", "mel_band_roformer_karaoke_aufr33_viperx_sdr_10.1956.ckpt") => t("Separa la voz principal de los coros con más limpieza. Muy lento sin GPU. Falla si las dos voces cantan lo mismo a la vez."),
        ("rmvpe", _) => t("Tiene un solo modelo, así que no hay nada que elegir."),
        ("crepe", "tiny") => t("Rápido incluso sin GPU. Falla más con notas cortas y voces flojas."),
        ("crepe", "full") => t("El que más acierta de los dos de CREPE. Muy lento sin GPU."),
        ("whisper" | "whisperx", "tiny") => t("El más rápido, pero con canciones falla mucho. Solo para hacer pruebas."),
        ("whisper" | "whisperx", "base") => t("Algo mejor que tiny, pero aún falla a menudo, sobre todo si no es inglés."),
        ("whisper" | "whisperx", "small") => t("El mejor equilibrio sin GPU. Entiende las voces claras; le cuestan los coros y las letras rápidas."),
        ("whisper" | "whisperx", "medium") => t("Acierta más que small, sobre todo en español y otros idiomas. Lento sin GPU."),
        ("whisper" | "whisperx", "large-v3") => t("El que más acierta y el mejor con idiomas menos comunes. Pide mucha memoria y es lentísimo sin GPU."),
        ("whisper" | "whisperx", "turbo") => t("Casi tan bueno como large-v3 y mucho más rápido. El mejor si cabe en tu GPU."),
        _ => "",
    }
}

/// Which one to choose in a section of the window ("" where there is nothing to choose).
pub(super) fn which(tab: ToolsTab) -> &'static str {
    match tab {
        ToolsTab::Voice => t("Con GPU, «RoFormer — La voz más limpia». Sin GPU o con prisa, «Demucs — Equilibrado». Los dos modelos de coros son para otra cosa: solo hacen falta si la canción tiene segundas voces."),
        ToolsTab::Pitch => t("RMVPE, casi siempre. Deja CREPE para cuando RMVPE no acierte en una canción. Sin ninguna de las dos, la app usa su detección integrada: es rápida, pero falla más."),
        ToolsTab::Lyrics => t("El modelo turbo si cabe en tu GPU; si no, small. WhisperX usa los mismos modelos y ajusta mejor el momento de cada palabra."),
        ToolsTab::Card => t("Déjalo en «Automático»: solo cámbialo si algo falla o si quieres la GPU libre para otra cosa."),
        ToolsTab::Deps => t("Instala siempre ffmpeg: hace falta para casi todo. yt-dlp, solo si vas a descargar de internet."),
    }
}

#[cfg(test)]
mod tests {
    use super::super::installs::models_of;
    use super::*;

    #[test]
    fn nothing_is_left_without_explanation() {
        for name in ["demucs", "karaoke", "rmvpe", "crepe", "whisper", "whisperx", "ffmpeg", "yt-dlp"] {
            let a = tool(name);
            assert!(![a.what, a.good, a.limits].contains(&""), "{name}");
        }
        for name in ["demucs", "karaoke", "rmvpe", "crepe", "whisper", "whisperx"] {
            let mut texts: Vec<&str> = models_of(name).into_iter().map(|m| model(name, m)).collect();
            assert!(!texts.contains(&""), "a model of {name} isn't explained");
            let n = texts.len();
            texts.sort();
            texts.dedup();
            assert_eq!(texts.len(), n, "two models of {name} say the same");
        }
    }
}
