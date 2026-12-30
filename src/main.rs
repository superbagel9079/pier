#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")] // no console window in release

//! Pier: desktop cockpit for Pi. Starts eframe only.
//! Usage: `pier [pi args…]`, e.g. `pier --model openrouter/deepseek/deepseek-v4.1-flash`.

mod app;

use eframe::Renderer;

fn main() -> eframe::Result {
    let pi_args: Vec<String> = std::env::args().skip(1).collect();
    if let Some(code) = pier::document::command(&pi_args) {
        // Without Windows' own cleaning: after a PDF was read, a graphics driver can fail in it, and all that was read
        // would pass for a failure.
        #[cfg(windows)]
        // SAFETY: ends this program, whose work is done and written.
        unsafe {
            use windows_sys::Win32::System::Threading::{GetCurrentProcess, TerminateProcess};
            let _ = std::io::Write::flush(&mut std::io::stdout());
            TerminateProcess(GetCurrentProcess(), code as u32);
        }
        std::process::exit(code);
    }
    let (settings, settings_error) = pier::settings::load(&pier::settings::path());
    settings.publish();
    pier::diag::info(pier::diag::Source::Pier, format!("Pier {} started", env!("CARGO_PKG_VERSION")));
    if let Some(e) = &settings_error {
        pier::diag::error(pier::diag::Source::Pier, e);
    }
    let days = settings.log_days;
    std::thread::spawn(move || pier::diag::prune(days));
    let run = |renderer| {
        // run_and_return: the event loop survives a failed start, so another renderer can be tried.
        // Pier draws its own title bar (app/window.rs).
        // A see-through window (Mica, Acrylic, the desktop) is DirectX 12's only: presented through DirectComposition,
        // the one DXGI swap chain with an alpha channel. Solid keeps the plain one, as before.
        // Without Windows' transparency effects, Windows would fill it with grey: opaque.
        let see_through = settings.material.see_through() && renderer == Renderer::Wgpu && app::window::transparency_effects();
        let viewport = eframe::egui::ViewportBuilder::default()
            .with_decorations(false)
            .with_transparent(see_through)
            // Not egui's: Pier sets its own, from pier.exe (app/window.rs).
            .with_icon(eframe::egui::IconData::default())
            .with_min_inner_size(app::MIN_SIZE);
        let mut options = eframe::NativeOptions { renderer, viewport, run_and_return: true, ..Default::default() };
        pier::diag::info(pier::diag::Source::Pier, format!("window: {renderer:?}, see-through {see_through}"));
        // One frame queued, not two: what the hand does shows a frame sooner (Pier's frames are light). Through
        // DirectComposition, Windows' compositor adds one more of its own.
        options.wgpu_options.surface = eframe::egui_wgpu::SurfaceConfig::LOW_LATENCY;
        if let eframe::egui_wgpu::WgpuSetup::CreateNew(setup) = &mut options.wgpu_options.wgpu_setup {
            if see_through {
                setup.instance_descriptor.backend_options.dx12.presentation_system = wgpu::Dx12SwapchainKind::DxgiFromVisual;
            }
            // Dual-source blending, when the GPU has it: text drawn per sub-pixel, as ClearType does (vendor/epaint).
            let egui_device = setup.device_descriptor.clone();
            setup.device_descriptor = std::sync::Arc::new(move |adapter| {
                let mut device = egui_device(adapter);
                device.required_features |= adapter.features() & wgpu::Features::DUAL_SOURCE_BLENDING;
                // Reserved in blocks of a few MB, not of hundreds: Pier went from 420 MB to 200, its frames as fast.
                device.memory_hints = wgpu::MemoryHints::MemoryUsage;
                // Room for this many pictures and buffers at once, taken from the start: 80 MB for wgpu's million. Pier has
                // a few hundreds.
                device.required_limits.max_non_sampler_bindings = 20_000;
                device
            });
        }
        let args = pi_args.clone();
        let (settings, error) = (settings.clone(), settings_error.clone());
        eframe::run_native(
            "Pier",
            options,
            Box::new(move |cc| {
                // Before any glyph is drawn: the atlas keeps what it drew.
                let dual =
                    cc.wgpu_render_state.as_ref().is_some_and(|r| r.device.features().contains(wgpu::Features::DUAL_SOURCE_BLENDING));
                app::window::set_subpixel_possible(dual);
                eframe::egui::epaint::text::set_subpixel_rgb(dual && settings.subpixel_text);
                // Drawn by Windows itself, as every other window's text; epaint's own sub-pixel glyphs otherwise.
                let windows_text = dual && settings.subpixel_text && app::dwrite::install();
                pier::diag::info(
                    pier::diag::Source::Pier,
                    format!("text: sub-pixel {}, drawn by Windows {windows_text}", dual && settings.subpixel_text),
                );
                app::style::apply(&cc.egui_ctx, &settings);
                Ok(Box::new(app::PierApp::new(args, settings, error, see_through)))
            }),
        )
    };
    // OpenGL uses less RAM but froze a whole PC on resize (Intel Arc driver): fallback, the setting, or PIER_RENDERER=glow.
    let glow = settings.renderer == pier::settings::Renderer::OpenGl;
    if glow || std::env::var("PIER_RENDERER").is_ok_and(|r| r.eq_ignore_ascii_case("glow")) {
        let closed = run(Renderer::Glow);
        pier::updates::at_exit();
        return closed;
    }
    // wgpu is built with DirectX 12 only; GPUs without it fall back to egui's OpenGL 2.0 renderer.
    let closed = run(Renderer::Wgpu).or_else(|e| {
        eprintln!("wgpu renderer failed ({e}); falling back to OpenGL");
        pier::diag::error(pier::diag::Source::Pier, format!("DirectX 12 did not start ({e}): OpenGL instead"));
        run(Renderer::Glow)
    });
    pier::updates::at_exit();
    closed
}
