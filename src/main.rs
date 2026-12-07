#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")] // no console window in release

//! Pier: desktop cockpit for Pi. Starts eframe only.
//! Usage: `pier [pi args…]`, e.g. `pier --model openrouter/deepseek/deepseek-v4.1-flash`.

mod app;

use eframe::Renderer;

fn main() -> eframe::Result {
    let pi_args: Vec<String> = std::env::args().skip(1).collect();
    let (settings, settings_error) = pier::settings::load(&pier::settings::path());
    settings.publish();
    let run = |renderer| {
        // run_and_return: the event loop survives a failed start, so another renderer can be tried.
        // Pier draws its own title bar (app/window.rs).
        let viewport = eframe::egui::ViewportBuilder::default().with_decorations(false);
        let options = eframe::NativeOptions { renderer, viewport, run_and_return: true, ..Default::default() };
        let args = pi_args.clone();
        let (settings, error) = (settings.clone(), settings_error.clone());
        eframe::run_native(
            "Pier",
            options,
            Box::new(move |cc| {
                app::style::apply(&cc.egui_ctx, &settings);
                Ok(Box::new(app::PierApp::new(args, settings, error)))
            }),
        )
    };
    // OpenGL uses less RAM but froze a whole PC on resize (Intel Arc driver): fallback, the setting, or PIER_RENDERER=glow.
    let glow = settings.renderer == pier::settings::Renderer::OpenGl;
    if glow || std::env::var("PIER_RENDERER").is_ok_and(|r| r.eq_ignore_ascii_case("glow")) {
        return run(Renderer::Glow);
    }
    // wgpu is built with DirectX 12 only; GPUs without it fall back to egui's OpenGL 2.0 renderer.
    run(Renderer::Wgpu).or_else(|e| {
        eprintln!("wgpu renderer failed ({e}); falling back to OpenGL");
        run(Renderer::Glow)
    })
}
