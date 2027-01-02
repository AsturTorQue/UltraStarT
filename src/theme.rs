//! Colour themes.

use egui::Color32;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ThemeId {
    Dark,
    Light,
    Neon,
    Ocean,
    Sunset,
    Contrast,
}

impl ThemeId {
    /// The one of who hasn't chosen any.
    pub const FIRST: ThemeId = ThemeId::Neon;
    pub const ALL: [ThemeId; 6] = [ThemeId::Dark, ThemeId::Light, ThemeId::Neon, ThemeId::Ocean, ThemeId::Sunset, ThemeId::Contrast];
    pub fn key(self) -> &'static str {
        match self {
            ThemeId::Dark => "dark",
            ThemeId::Light => "light",
            ThemeId::Neon => "neon",
            ThemeId::Ocean => "ocean",
            ThemeId::Sunset => "sunset",
            ThemeId::Contrast => "contrast",
        }
    }
    pub fn from_key(s: &str) -> ThemeId {
        Self::ALL.into_iter().find(|t| t.key() == s).unwrap_or(ThemeId::FIRST)
    }
    pub fn name(self) -> &'static str {
        use crate::i18n::t;
        match self {
            ThemeId::Dark => t("Oscuro"),
            ThemeId::Light => t("Claro"),
            ThemeId::Neon => t("Neón"),
            ThemeId::Ocean => t("Océano"),
            ThemeId::Sunset => t("Atardecer"),
            ThemeId::Contrast => t("Alto contraste"),
        }
    }
}

#[derive(Clone, Copy)]
pub struct Theme {
    pub dark: bool,
    pub bg: Color32,
    pub panel: Color32,
    pub window: Color32,
    pub extreme: Color32,
    pub roll_white: Color32,
    pub roll_black: Color32,
    pub key_white: Color32,
    pub key_black: Color32,
    pub grid: [Color32; 3],
    pub wave: Color32,
    pub wave_bg: Color32,
    pub header_bg: Color32,
    pub karaoke_bg: Color32,
    pub accent: Color32,
    pub text: Color32,
    pub dim: Color32,
    pub note_text: Color32,
}

const fn c(r: u8, g: u8, b: u8) -> Color32 {
    Color32::from_rgb(r, g, b)
}

pub fn theme(id: ThemeId) -> Theme {
    match id {
        ThemeId::Dark => Theme {
            dark: true,
            bg: c(22, 24, 32),
            panel: c(28, 30, 40),
            window: c(32, 34, 46),
            extreme: c(18, 19, 26),
            roll_white: c(30, 33, 44),
            roll_black: c(25, 27, 37),
            key_white: c(215, 215, 215),
            key_black: c(38, 38, 38),
            grid: [c(40, 40, 40), c(54, 54, 54), c(78, 78, 78)],
            wave: c(70, 140, 200),
            wave_bg: c(20, 22, 30),
            header_bg: c(18, 19, 26),
            karaoke_bg: c(14, 15, 21),
            accent: c(255, 92, 141),
            text: c(220, 220, 225),
            dim: c(150, 150, 160),
            note_text: Color32::WHITE,
        },
        ThemeId::Light => Theme {
            dark: false,
            bg: c(246, 247, 250),
            panel: c(236, 238, 243),
            window: c(250, 250, 252),
            extreme: c(255, 255, 255),
            roll_white: c(250, 251, 253),
            roll_black: c(236, 238, 244),
            key_white: c(255, 255, 255),
            key_black: c(60, 62, 70),
            grid: [c(226, 228, 234), c(205, 208, 216), c(170, 174, 186)],
            wave: c(60, 120, 200),
            wave_bg: c(232, 236, 244),
            header_bg: c(228, 231, 238),
            karaoke_bg: c(32, 34, 46),
            accent: c(220, 40, 100),
            text: c(30, 32, 40),
            dim: c(100, 104, 116),
            note_text: c(20, 22, 30),
        },
        ThemeId::Neon => Theme {
            dark: true,
            bg: c(16, 8, 30),
            panel: c(26, 14, 46),
            window: c(32, 18, 56),
            extreme: c(12, 6, 24),
            roll_white: c(28, 14, 50),
            roll_black: c(21, 10, 40),
            key_white: c(240, 220, 255),
            key_black: c(50, 20, 80),
            grid: [c(44, 26, 70), c(66, 36, 104), c(110, 50, 160)],
            wave: c(0, 230, 255),
            wave_bg: c(18, 8, 36),
            header_bg: c(14, 6, 28),
            karaoke_bg: c(10, 4, 20),
            accent: c(255, 40, 200),
            text: c(240, 230, 255),
            dim: c(170, 150, 200),
            note_text: Color32::WHITE,
        },
        ThemeId::Ocean => Theme {
            dark: true,
            bg: c(10, 24, 36),
            panel: c(14, 32, 48),
            window: c(18, 40, 58),
            extreme: c(6, 18, 28),
            roll_white: c(16, 36, 52),
            roll_black: c(12, 29, 43),
            key_white: c(215, 235, 245),
            key_black: c(20, 50, 70),
            grid: [c(24, 48, 66), c(34, 64, 86), c(56, 96, 124)],
            wave: c(60, 210, 200),
            wave_bg: c(8, 22, 34),
            header_bg: c(6, 18, 28),
            karaoke_bg: c(4, 14, 22),
            accent: c(50, 200, 255),
            text: c(220, 240, 250),
            dim: c(140, 170, 190),
            note_text: Color32::WHITE,
        },
        ThemeId::Sunset => Theme {
            dark: true,
            bg: c(34, 20, 26),
            panel: c(44, 26, 32),
            window: c(52, 30, 38),
            extreme: c(26, 14, 20),
            roll_white: c(46, 27, 34),
            roll_black: c(38, 22, 28),
            key_white: c(255, 232, 214),
            key_black: c(70, 36, 40),
            grid: [c(58, 36, 42), c(78, 48, 54), c(120, 70, 70)],
            wave: c(255, 160, 90),
            wave_bg: c(30, 17, 22),
            header_bg: c(26, 14, 20),
            karaoke_bg: c(22, 12, 16),
            accent: c(255, 120, 80),
            text: c(255, 236, 226),
            dim: c(200, 160, 150),
            note_text: Color32::WHITE,
        },
        ThemeId::Contrast => Theme {
            dark: true,
            bg: c(0, 0, 0),
            panel: c(0, 0, 0),
            window: c(10, 10, 10),
            extreme: c(0, 0, 0),
            roll_white: c(16, 16, 16),
            roll_black: c(0, 0, 0),
            key_white: c(255, 255, 255),
            key_black: c(0, 0, 0),
            grid: [c(50, 50, 50), c(90, 90, 90), c(160, 160, 160)],
            wave: c(255, 255, 0),
            wave_bg: c(0, 0, 0),
            header_bg: c(0, 0, 0),
            karaoke_bg: c(0, 0, 0),
            accent: c(255, 255, 0),
            text: c(255, 255, 255),
            dim: c(220, 220, 220),
            note_text: Color32::WHITE,
        },
    }
}

static LIGHT: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// The colour of warnings and notices: yellow on dark themes, a darker orange on light ones
/// (yellow on white can hardly be read).
pub fn warn() -> Color32 {
    if LIGHT.load(std::sync::atomic::Ordering::Relaxed) {
        Color32::from_rgb(196, 98, 0)
    } else {
        Color32::from_rgb(255, 200, 40)
    }
}

/// The colour of what is right or ready: green, darker on light themes.
pub fn good() -> Color32 {
    if LIGHT.load(std::sync::atomic::Ordering::Relaxed) {
        Color32::from_rgb(14, 128, 62)
    } else {
        Color32::from_rgb(70, 220, 110)
    }
}

/// Selected buttons and toggles: a solid, darker shade of the accent with white text, so the
/// text stands out on any accent (a see-through orange or yellow under light text can't be read).
pub fn strong_selection(v: &mut egui::Visuals, accent: Color32) {
    // very bright accents (yellow) are darkened more
    let lum = 0.3 * f32::from(accent.r()) + 0.59 * f32::from(accent.g()) + 0.11 * f32::from(accent.b());
    let f = (110.0 / lum.max(1.0)).min(0.62);
    let k = |x: u8| (f32::from(x) * f) as u8;
    v.selection.bg_fill = Color32::from_rgb(k(accent.r()), k(accent.g()), k(accent.b()));
    v.selection.stroke = egui::Stroke::new(1.0_f32, Color32::WHITE);
}

pub fn apply(ctx: &egui::Context, th: &Theme) {
    LIGHT.store(!th.dark, std::sync::atomic::Ordering::Relaxed);
    let mut v = if th.dark { egui::Visuals::dark() } else { egui::Visuals::light() };
    v.panel_fill = th.panel;
    v.window_fill = th.window;
    v.extreme_bg_color = th.extreme;
    v.faint_bg_color = th.roll_white;
    if th.dark {
        strong_selection(&mut v, th.accent);
    } else {
        v.selection.bg_fill = th.accent.linear_multiply(0.75);
    }
    v.hyperlink_color = th.accent;
    v.override_text_color = Some(th.text);
    // the app chooses its own theme: don't follow the system's light/dark setting
    // (on Windows it would mix light widgets into a dark theme)
    ctx.set_visuals_of(egui::Theme::Dark, v.clone());
    ctx.set_visuals_of(egui::Theme::Light, v);
    ctx.set_theme(if th.dark { egui::ThemePreference::Dark } else { egui::ThemePreference::Light });
}

/// Fonts of the system with Japanese and Korean letters (one covering both if there is one;
/// on Windows one for each). (file bytes, index inside a .ttc collection)
pub fn cjk_fonts() -> Vec<(Vec<u8>, u32)> {
    // (the tests see only the fonts of the program, the same on every computer)
    if cfg!(test) {
        return vec![];
    }
    let groups: Vec<Vec<std::path::PathBuf>> = if cfg!(windows) {
        let fonts = std::path::PathBuf::from(std::env::var("WINDIR").unwrap_or_else(|_| "C:\\Windows".into())).join("Fonts");
        let f = |names: &[&str]| names.iter().map(|n| fonts.join(n)).collect();
        vec![f(&["YuGothM.ttc", "meiryo.ttc", "msgothic.ttc"]), f(&["malgun.ttf", "gulim.ttc"])]
    } else if cfg!(target_os = "macos") {
        vec![
            vec!["/System/Library/Fonts/ヒラギノ角ゴシック W3.ttc".into(), "/System/Library/Fonts/Hiragino Sans GB.ttc".into()],
            vec!["/System/Library/Fonts/AppleSDGothicNeo.ttc".into()],
        ]
    } else {
        vec![[
            "/usr/share/fonts/google-noto-sans-cjk-fonts/NotoSansCJK-Regular.ttc",
            "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc",
            "/usr/share/fonts/noto-cjk/NotoSansCJK-Regular.ttc",
            "/usr/share/fonts/noto-cjk/NotoSansCJKjp-Regular.otf",
            "/usr/share/fonts/opentype/noto/NotoSansCJKjp-Regular.otf",
            "/usr/share/fonts/google-droid-sans-fonts/DroidSansFallbackFull.ttf",
            "/usr/share/fonts/truetype/droid/DroidSansFallbackFull.ttf",
            "/usr/share/fonts/wenquanyi/wqy-microhei/wqy-microhei.ttc",
            "/usr/share/fonts/truetype/wqy/wqy-microhei.ttc",
        ]
        .iter()
        .map(std::convert::Into::into)
        .collect()]
    };
    groups.iter().filter_map(|g| g.iter().find_map(|p| std::fs::read(p).ok().filter(|d| d.len() > 1000)).map(|d| (d, 0))).collect()
}
