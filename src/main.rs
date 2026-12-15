#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod analysis;
mod app;
mod audio;
mod player;
mod song;
mod tools;
mod config;
mod i18n;
mod i18n_table;
mod separate;
mod theme;
mod project;
mod manual;
mod desktop;
mod midi;
mod mic;
mod check;
mod textenc;
mod spell;
mod pdf;
mod net;
mod video;

use std::path::PathBuf;

fn main() -> eframe::Result<()> {
    let args: Vec<String> = std::env::args().collect();
    let mut screenshot: Option<PathBuf> = None;
    let mut open_file: Option<PathBuf> = None;
    let mut i = 1;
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
    #[allow(unused_mut)]
    let mut options = eframe::NativeOptions { viewport, renderer: pick_renderer(), ..Default::default() };
    #[cfg(target_os = "macos")]
    if screenshot.is_some() {
        options.event_loop_builder = Some(Box::new(|b| {
            use eframe::egui_winit::winit::platform::macos::EventLoopBuilderExtMacOS;
            b.with_activate_ignoring_other_apps(false);
        }));
    }
    eframe::run_native(
        desktop::APP_NAME,
        options,
        Box::new(move |cc| Ok(Box::new(app::App::new(cc, screenshot, open_file)))),
    )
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
