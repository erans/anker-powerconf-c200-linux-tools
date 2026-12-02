mod app;
mod backend;
mod capture;
mod daemon;
mod flatpak;
mod layout;
mod preview;
mod profiles;
mod settings;
mod theme;
mod widgets;
mod window;

use std::path::PathBuf;

use eframe::egui;

fn main() -> eframe::Result {
    // `--screenshot <file>` saves a picture of the window and exits;
    // `--preview` starts with the video shown; `--profile <name>` applies a
    // profile at start; `--apply <name>` applies it without opening a window;
    // `--hidden` starts in the tray only. `--window` is used internally by the
    // tray process to open the window itself.
    let mut arguments = std::env::args().skip(1);
    let mut screenshot = None;
    let mut preview = false;
    let mut profile = None;
    let mut device = None;
    let mut apply = None;
    let mut start_at_login = None;
    let mut hidden = false;
    let mut window = false;
    while let Some(argument) = arguments.next() {
        match argument.as_str() {
            "--screenshot" => screenshot = arguments.next().map(PathBuf::from),
            "--preview" => preview = true,
            "--profile" => profile = arguments.next(),
            "--apply" => apply = arguments.next(),
            "--start-at-login" => start_at_login = arguments.next(),
            "--device" => device = arguments.next(),
            "--hidden" => hidden = true,
            "--window" => window = true,
            _ => {}
        }
    }

    if let Some(value) = start_at_login {
        start_at_login_and_exit(&value);
    }
    if let Some(name) = apply {
        apply_and_exit(&name, device.as_deref());
    }

    // Normally this process becomes the tray icon and opens the window as a
    // child. A screenshot is taken by a window on its own.
    if !window && screenshot.is_none() {
        let mut passed = Vec::new();
        if preview {
            passed.push("--preview".to_owned());
        }
        if let Some(name) = profile {
            passed.extend(["--profile".to_owned(), name]);
        }
        daemon::run(&passed, hidden);
        return Ok(());
    }

    // A picture of the window always shows it at the same size.
    let mut geometry = if screenshot.is_some() {
        window::Geometry::default()
    } else {
        window::load()
    };
    geometry.preview |= preview;

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Anker PowerConf C200")
            // The id ties the window to its desktop entry, which Flatpak renames.
            .with_app_id(flatpak::app_id().unwrap_or_else(|| "anker-c200-ui".to_owned()))
            .with_inner_size(geometry.size())
            .with_min_inner_size(window::MIN_SIZE),
        // The window keeps its own record: one width for each state of the preview.
        persist_window: false,
        ..Default::default()
    };

    eframe::run_native(
        "anker-c200-ui",
        options,
        Box::new(move |cc| Ok(Box::new(app::App::new(cc, screenshot, geometry, profile)))),
    )
}

/// Turns the start at login on or off without opening anything.
fn start_at_login_and_exit(value: &str) -> ! {
    let enabled = match value {
        "on" => true,
        "off" => false,
        _ => {
            eprintln!("--start-at-login takes on or off");
            std::process::exit(2);
        }
    };
    let result = if flatpak::app_id().is_some() {
        flatpak::request_autostart(enabled).and_then(|granted| {
            let mut settings = settings::load();
            settings.start_at_login = granted;
            settings::save(&settings).map(|()| granted)
        })
    } else {
        settings::set_start_at_login(enabled).map(|()| enabled)
    };
    match result {
        Ok(state) => {
            println!("start at login: {}", if state { "on" } else { "off" });
            std::process::exit(0);
        }
        Err(error) => {
            eprintln!("{error}");
            std::process::exit(1);
        }
    }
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
