#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod analysis;
mod app;
mod audio;
mod player;
mod song;
mod aimodels;
mod tools;
mod config;
mod i18n;
mod i18n_table;
mod separate;
mod theme;
mod project;
mod manual;
mod desktop;
mod files;
mod midi;
mod mic;
mod check;
mod textenc;
mod spell;
mod pdf;
mod net;
mod video;
mod octave;
mod voice;
mod pad;
mod debug;
mod cli;
mod romanize;

use std::path::PathBuf;

fn main() -> eframe::Result<()> {
    debug::install_crash_report();
    // utilities without a window (--check, --analyze, --info…) end here
    let args = match cli::run(std::env::args().skip(1).collect()) {
        Ok(rest) => rest,
        Err(code) => std::process::exit(code),
    };
    if !debug::enabled() && config::Config::load().get("registro_depuracion") == Some("1") {
        debug::set_logging(true);
    }
    debug::log(format!("arranque: {} {}", std::env::consts::OS, std::env::consts::ARCH));
    let mut screenshot: Option<PathBuf> = None;
    let mut open_file: Option<PathBuf> = None;
    let mut i = 0;
    while i < args.len() {
        if args[i] == "--screenshot" && i + 1 < args.len() {
            screenshot = Some(PathBuf::from(&args[i + 1]));
            i += 2;
            continue;
        }
        open_file = Some(PathBuf::from(&args[i]));
        i += 1;
    }

    let mut viewport = egui::ViewportBuilder::default()
        .with_title(desktop::APP_NAME)
        .with_app_id(desktop::APP_ID)
        .with_inner_size([1440.0, 880.0])
        .with_min_inner_size([960.0, 600.0]);
    if let Some(icon) = desktop::icon() {
        viewport = viewport.with_icon(std::sync::Arc::new(icon));
    }
    #[cfg(target_os = "linux")]
    if screenshot.is_none() {
        desktop::install_desktop_entry();
    }
    if screenshot.is_some() {
        viewport = viewport.with_active(false);
        #[cfg(target_os = "windows")]
        {
            viewport = viewport.with_window_level(egui::WindowLevel::AlwaysOnBottom);
        }
    }
    let first = pick_renderer();
    let run = |renderer: eframe::Renderer| {
        let options = eframe::NativeOptions { viewport: viewport.clone(), renderer, wgpu_options: wgpu_options(), ..Default::default() };
        let (shot, open) = (screenshot.clone(), open_file.clone());
        eframe::run_native(desktop::APP_NAME, options, Box::new(move |cc| Ok(Box::new(app::App::new(cc, shot, open)))))
    };
    debug::log(format!("ventana: dibujo {first:?}"));
    let mut result = run(first);
    // the graphics could not start (a virtual machine without a graphics card, an old driver…):
    // try the other way of drawing before giving up
    if let Err(e) = &result {
        let other = if first == eframe::Renderer::Wgpu { eframe::Renderer::Glow } else { eframe::Renderer::Wgpu };
        let first_error = e.to_string();
        debug::log(format!("no se pudo dibujar con {first:?}: {first_error}; se prueba con {other:?}"));
        result = run(other);
        if let Err(e) = &result {
            startup_failed(&format!("{first_error}\n{e}"));
        }
    }
    files::clean_temp();
    result
}

/// wgpu may draw with any graphics card it finds, and when there is none (virtual machines,
/// remote desktops) with the software one Windows brings (WARP), slower but it works.
fn wgpu_options() -> eframe::egui_wgpu::WgpuConfiguration {
    use eframe::egui_wgpu::{wgpu, WgpuConfiguration, WgpuSetup, WgpuSetupCreateNew};
    let selector = |adapters: &[wgpu::Adapter], surface: Option<&wgpu::Surface<'_>>| -> Result<wgpu::Adapter, String> {
        let rank = |a: &wgpu::Adapter| {
            let i = a.get_info();
            let kind = match i.device_type {
                wgpu::DeviceType::DiscreteGpu => 0,
                wgpu::DeviceType::IntegratedGpu => 1,
                wgpu::DeviceType::VirtualGpu => 2,
                wgpu::DeviceType::Other => 3,
                wgpu::DeviceType::Cpu => 4,
            };
            let backend = match i.backend {
                wgpu::Backend::Dx12 | wgpu::Backend::Metal => 0,
                wgpu::Backend::Vulkan => 1,
                _ => 2,
            };
            (kind, backend)
        };
        adapters
            .iter()
            .filter(|a| surface.map(|s| a.is_surface_supported(s)).unwrap_or(true))
            .min_by_key(|a| rank(a))
            .cloned()
            .ok_or_else(|| format!("ninguna GPU sirve ({} encontradas)", adapters.len()))
    };
    let setup = WgpuSetupCreateNew { native_adapter_selector: Some(std::sync::Arc::new(selector)), ..Default::default() };
    WgpuConfiguration { wgpu_setup: WgpuSetup::CreateNew(setup), ..Default::default() }
}

/// The window could not open at all: say why (on Windows there is no console to read it from)
/// and keep it in a file to send along when asking for help.
fn startup_failed(error: &str) {
    let dir = config::data_dir();
    let _ = std::fs::create_dir_all(&dir);
    let log = dir.join("error_al_arrancar.txt");
    let _ = std::fs::write(&log, format!("{} {}\n{error}\n", desktop::APP_NAME, env!("CARGO_PKG_VERSION")));
    eprintln!("{error}");
    // the app never opened, so its language isn't set yet
    let config = config::Config::load();
    i18n::set_lang(config.get("idioma").and_then(i18n::lang_from_code).unwrap_or_else(i18n::system_lang));
    let text = i18n::tf(
        "No se pudo abrir la ventana: el equipo no tiene una GPU que se pueda usar (pasa en algunas máquinas virtuales). En QEMU / VirtualBox, activa la aceleración 3D o usa el controlador VirGL / VMware SVGA, o instala los controladores de vídeo.\n\nDetalle guardado en:\n{}\n\n{}",
        &[log.display().to_string(), error.to_string()],
    );
    rfd::MessageDialog::new().set_level(rfd::MessageLevel::Error).set_title(desktop::APP_NAME).set_description(text).set_buttons(rfd::MessageButtons::Ok).show();
}

/// Windows and macOS draw with wgpu (DirectX 12 / Vulkan / Metal, falling back to OpenGL by
/// itself): plain OpenGL fails on some PCs, virtual machines and Wine. Linux keeps OpenGL.
/// ULTRASTART_RENDERER=glow or =wgpu overrides it.
fn pick_renderer() -> eframe::Renderer {
    match std::env::var("ULTRASTART_RENDERER").unwrap_or_default().to_lowercase().as_str() {
        "glow" | "opengl" | "gl" => eframe::Renderer::Glow,
        "wgpu" => eframe::Renderer::Wgpu,
        _ if cfg!(any(target_os = "windows", target_os = "macos")) => eframe::Renderer::Wgpu,
        _ => eframe::Renderer::Glow,
    }
}
