mod app;
mod backend;
mod layout;
mod theme;
mod widgets;

use std::path::PathBuf;

use eframe::egui;

fn main() -> eframe::Result {
    // `--screenshot <file>` saves a picture of the window and exits.
    let mut arguments = std::env::args().skip(1);
    let mut screenshot = None;
    while let Some(argument) = arguments.next() {
        if argument == "--screenshot" {
            screenshot = arguments.next().map(PathBuf::from);
        }
    }

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Anker PowerConf C200")
            .with_app_id("anker-c200-ui")
            .with_inner_size([theme::PANEL_WIDTH, 760.0])
            .with_min_inner_size([400.0, 320.0]),
        ..Default::default()
    };

    eframe::run_native(
        "anker-c200-ui",
        options,
        Box::new(move |cc| Ok(Box::new(app::App::new(cc, screenshot)))),
    )
}
