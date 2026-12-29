#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
//! The recorder runs in its own thread. The window only looks at it, so nothing the window or the
//! graphics driver does can cost a recording.
mod app;
mod atlas;
mod board;
mod calls;
mod export;
mod flying;
mod fuels;
mod gauges;
mod gpu;
mod graphs;
mod kit;
mod pages;
mod scopes;
mod tablet;
mod trips;
mod video;
mod watch;

use eframe::egui;
use sortiescope::{diary, record, settings::Settings};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

fn main() {
    let settings = Settings::load();
    // The uninstaller asks for this, so nothing of ours stays in DCS.
    if std::env::args().nth(1).as_deref() == Some("--remove-from-dcs") {
        std::process::exit(sortiescope::install::uninstall(&settings.dcs).is_err() as i32);
    }
    diary::start(&settings);
    let recorder = Arc::new(Mutex::new(record::Recorder::new(&settings.recordings)));
    {
        let mut r = app::lock(&recorder);
        (r.auto, r.weapons) = (settings.auto, settings.weapons);
        if !settings.auto {
            r.stop();
        }
    }
    let shot = std::env::var_os("SORTIESCOPE_SHOT").is_some();
    // A screenshot run gets its packets from a file and leaves the port to the real app.
    let listening = if shot { Ok(()) } else { record::listen(recorder.clone()) };
    let port_error = listening.err().map(|e| if e.kind() == std::io::ErrorKind::AddrInUse { "Sortiescope is already open. Close the other window first.".to_string() } else { format!("Can't listen to DCS: {e}") });

    if let Some(e) = &port_error {
        log::error!(target: "app", "{e}");
    }

    let mut view = egui::ViewportBuilder::default().with_title("Sortiescope").with_inner_size([1240.0, 800.0]).with_min_inner_size([900.0, 600.0]);
    if let Ok(i) = eframe::icon_data::from_png_bytes(include_bytes!("../assets/icon.png")) {
        view = view.with_icon(i);
    }
    // Test runs stay off every monitor and never take focus.
    let hidden = shot || std::env::var_os("SORTIESCOPE_HIDDEN").is_some();
    if hidden {
        view = view.with_position([-20000.0, -20000.0]).with_active(false).with_taskbar(false);
    }
    let mut options = eframe::NativeOptions { viewport: view, renderer: eframe::Renderer::Wgpu, ..Default::default() };
    // Through Vulkan every step of a window resize can hang for 4 seconds. Every Windows 10 and 11 has DirectX 12.
    if let eframe::egui_wgpu::WgpuSetup::CreateNew(c) = &mut options.wgpu_options.wgpu_setup {
        c.instance_descriptor.backends = eframe::wgpu::Backends::from_env().unwrap_or(eframe::wgpu::Backends::DX12);
    }
    let for_window = recorder.clone();
    // A lost graphics device ends up here as an error or a panic.
    let ended = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        eframe::run_native("Sortiescope", options, Box::new(move |cc| Ok(Box::new(app::App::new(cc, settings, for_window, port_error)))))
    }));
    if matches!(ended, Ok(Ok(()))) || shot {
        app::lock(&recorder).finish();
        diary::end();
        return;
    }
    log::error!(target: "app", "The window stopped: {}", match &ended { Ok(Err(e)) => e.to_string(), _ => "panic, see above".into() });
    if !hidden {
        message("The window stopped, most likely because the graphics driver restarted.\n\nIf you are flying, the recording goes on. The window comes back by itself after the mission.");
    }
    let quiet = |r: &record::Recorder| r.status.file.is_none() || r.status.last_packet.is_none_or(|t| Instant::now().duration_since(t) > Duration::from_secs(20));
    while !quiet(&app::lock(&recorder)) {
        std::thread::sleep(Duration::from_millis(500));
    }
    app::lock(&recorder).finish();
    // A window can only be made once per program, so a fresh copy takes over. Two crashes in a row end it.
    if std::env::var_os("SORTIESCOPE_AGAIN").is_none() {
        if let Ok(exe) = std::env::current_exe() {
            let _ = std::process::Command::new(exe).env("SORTIESCOPE_AGAIN", "1").spawn();
        }
    }
    std::process::exit(1);
}

/// From its own thread, so recording and restarting don't wait for a click.
fn message(text: &str) {
    let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
    let (text, title) = (wide(text), wide("Sortiescope"));
    #[cfg(windows)]
    std::thread::spawn(move || unsafe {
        use windows_sys::Win32::UI::WindowsAndMessaging::{MessageBoxW, MB_ICONWARNING};
        MessageBoxW(std::ptr::null_mut(), text.as_ptr(), title.as_ptr(), MB_ICONWARNING);
    });
}
