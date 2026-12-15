//! App name and icon. On Linux (Wayland especially) the window icon comes from a
//! desktop entry whose name matches the window's app id, so we keep one up to date
//! in the user's application menu.

pub const APP_NAME: &str = "UltraStarT";
pub const APP_ID: &str = "ultrastart";

pub const ICON_512: &[u8] = include_bytes!("../assets/ultrastart-512.png");

#[cfg(target_os = "linux")]
const ICONS: [(u32, &[u8]); 5] = [
    (512, ICON_512),
    (256, include_bytes!("../assets/ultrastart-256.png")),
    (128, include_bytes!("../assets/ultrastart-128.png")),
    (64, include_bytes!("../assets/ultrastart-64.png")),
    (32, include_bytes!("../assets/ultrastart-32.png")),
];

/// Window icon for systems that take it from the window (Windows, X11, macOS dock).
pub fn icon() -> Option<egui::IconData> {
    eframe::icon_data::from_png_bytes(ICON_512).ok()
}

/// Write the icon and the menu entry (only when something changed).
#[cfg(target_os = "linux")]
pub fn install_desktop_entry() {
    let Some(home) = std::env::var_os("HOME").map(std::path::PathBuf::from) else { return };
    let data = std::env::var_os("XDG_DATA_HOME").map(std::path::PathBuf::from).unwrap_or_else(|| home.join(".local/share"));
    // inside an AppImage the binary lives in a temporary mount: point the menu at the AppImage itself
    let exe = match std::env::var_os("APPIMAGE").map(std::path::PathBuf::from).filter(|p| p.is_file()) {
        Some(p) => p,
        None => match std::env::current_exe() {
            Ok(p) => p,
            Err(_) => return,
        },
    };
    let write_if_changed = |path: &std::path::Path, bytes: &[u8]| {
        if std::fs::read(path).map(|old| old == bytes).unwrap_or(false) {
            return;
        }
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let _ = std::fs::write(path, bytes);
    };
    for (size, png) in ICONS {
        write_if_changed(&data.join(format!("icons/hicolor/{size}x{size}/apps/{APP_ID}.png")), png);
    }
    let exe = exe.display().to_string().replace('"', "\\\"");
    let entry = format!(
        "[Desktop Entry]\nType=Application\nName={APP_NAME}\nGenericName=Karaoke song maker\nGenericName[es]=Creador de canciones de karaoke\n\
Comment=Create UltraStar karaoke songs from any audio\nComment[es]=Crea canciones de karaoke UltraStar a partir de cualquier audio\n\
Exec=\"{exe}\" %f\nIcon={APP_ID}\nStartupWMClass={APP_ID}\nTerminal=false\nCategories=AudioVideo;Audio;Music;\n\
Keywords=karaoke;ultrastar;lyrics;pitch;\n"
    );
    write_if_changed(&data.join(format!("applications/{APP_ID}.desktop")), entry.as_bytes());
}
