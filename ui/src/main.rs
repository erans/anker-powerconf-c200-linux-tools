mod app;
mod backend;
mod capture;
mod layout;
mod preview;
mod theme;
mod widgets;

use std::path::PathBuf;

use eframe::egui;

fn main() -> eframe::Result {
    // `--screenshot <file>` saves a picture of the window and exits;
    // `--preview` starts with the video shown.
    let mut arguments = std::env::args().skip(1);
    let mut screenshot = None;
    let mut preview = false;
    while let Some(argument) = arguments.next() {
        match argument.as_str() {
            "--screenshot" => screenshot = arguments.next().map(PathBuf::from),
            "--preview" => preview = true,
            _ => {}
        }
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
        Box::new(move |cc| Ok(Box::new(app::App::new(cc, screenshot, preview)))),
    )
}
