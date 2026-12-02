mod app;
mod backend;
mod capture;
mod layout;
mod preview;
mod profiles;
mod theme;
mod widgets;

use std::path::PathBuf;

use eframe::egui;

fn main() -> eframe::Result {
    // `--screenshot <file>` saves a picture of the window and exits;
    // `--preview` starts with the video shown; `--profile <name>` applies a
    // profile at start; `--apply <name>` applies it without opening a window.
    let mut arguments = std::env::args().skip(1);
    let mut screenshot = None;
    let mut preview = false;
    let mut profile = None;
    let mut device = None;
    let mut apply = None;
    while let Some(argument) = arguments.next() {
        match argument.as_str() {
            "--screenshot" => screenshot = arguments.next().map(PathBuf::from),
            "--preview" => preview = true,
            "--profile" => profile = arguments.next(),
            "--apply" => apply = arguments.next(),
            "--device" => device = arguments.next(),
            _ => {}
        }
    }

    if let Some(name) = apply {
        apply_and_exit(&name, device.as_deref());
    }

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Anker PowerConf C200")
            .with_app_id("anker-c200-ui")
            .with_inner_size([app::window_width(preview), 760.0])
            .with_min_inner_size([400.0, 320.0]),
        // The width follows the preview switch, so it is not remembered.
        persist_window: false,
        ..Default::default()
    };

    eframe::run_native(
        "anker-c200-ui",
        options,
        Box::new(move |cc| Ok(Box::new(app::App::new(cc, screenshot, preview, profile)))),
    )
}

fn apply_and_exit(name: &str, device: Option<&str>) -> ! {
    let result = profiles::load(&profiles::directory(), name)
        .and_then(|profile| backend::apply_profile(&profile, device));
    match result {
        Ok(skipped) => {
            for label in skipped {
                eprintln!("skipped: {label}");
            }
            std::process::exit(0)
        }
        Err(error) => {
            eprintln!("{error}");
            std::process::exit(1)
        }
    }
}
