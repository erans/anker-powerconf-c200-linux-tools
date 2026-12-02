//! The process that stays in the system tray.
//!
//! It owns the tray icon, opens the window as a separate process, and applies
//! the profile in use when the camera is connected. Keeping the window in its
//! own process means closing it frees everything it used, and it sidesteps
//! Wayland compositors that cannot hide a window.

use std::io::Write as _;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;
use std::process::Command;
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::time::Duration;

use ksni::blocking::TrayMethods as _;

use crate::{backend, profiles, settings};

const POLL_INTERVAL: Duration = Duration::from_secs(2);
/// Time given to the camera to settle after it appears.
const SETTLE: Duration = Duration::from_millis(1500);
const FOV_PRESETS: [(&str, i32); 3] = [("Narrow 65°", 65), ("Medium 78°", 78), ("Wide 95°", 95)];

enum Message {
    ShowWindow,
    WindowClosed,
    ApplyProfile(String),
    SetFov(i32),
    Quit,
}

struct Tray {
    messages: Sender<Message>,
    profiles: Vec<String>,
    active: Option<String>,
    camera: bool,
}

impl Tray {
    fn send(&self, message: Message) {
        let _ = self.messages.send(message);
    }
}

impl ksni::Tray for Tray {
    fn id(&self) -> String {
        "anker-c200-ui".into()
    }

    fn title(&self) -> String {
        "Anker PowerConf C200".into()
    }

    fn icon_name(&self) -> String {
        "camera-web".into()
    }

    fn tool_tip(&self) -> ksni::ToolTip {
        let description = match (&self.active, self.camera) {
            (_, false) => "No camera connected".to_owned(),
            (Some(name), true) => format!("Profile: {name}"),
            (None, true) => "Camera connected".to_owned(),
        };
        ksni::ToolTip {
            title: self.title(),
            description,
            ..Default::default()
        }
    }

    fn activate(&mut self, _x: i32, _y: i32) {
        self.send(Message::ShowWindow);
    }

    fn menu(&self) -> Vec<ksni::MenuItem<Self>> {
        use ksni::menu::{CheckmarkItem, MenuItem, StandardItem, SubMenu};

        let profiles = self
            .profiles
            .iter()
            .map(|name| {
                let chosen = name.clone();
                CheckmarkItem {
                    label: name.clone(),
                    checked: self.active.as_ref() == Some(name),
                    activate: Box::new(move |tray: &mut Self| {
                        tray.send(Message::ApplyProfile(chosen.clone()))
                    }),
                    ..Default::default()
                }
                .into()
            })
            .collect::<Vec<MenuItem<Self>>>();

        let fields_of_view = FOV_PRESETS
            .iter()
            .map(|&(label, value)| {
                StandardItem {
                    label: label.into(),
                    activate: Box::new(move |tray: &mut Self| tray.send(Message::SetFov(value))),
                    ..Default::default()
                }
                .into()
            })
            .collect();

        vec![
            StandardItem {
                label: "Show window".into(),
                activate: Box::new(|tray: &mut Self| tray.send(Message::ShowWindow)),
                ..Default::default()
            }
            .into(),
            MenuItem::Separator,
            SubMenu {
                label: "Profile".into(),
                enabled: self.camera && !profiles.is_empty(),
                submenu: profiles,
                ..Default::default()
            }
            .into(),
            SubMenu {
                label: "Field of view".into(),
                enabled: self.camera,
                submenu: fields_of_view,
                ..Default::default()
            }
            .into(),
            MenuItem::Separator,
            StandardItem {
                label: "Quit".into(),
                icon_name: "application-exit".into(),
                activate: Box::new(|tray: &mut Self| tray.send(Message::Quit)),
                ..Default::default()
            }
            .into(),
        ]
    }
}

fn socket_path() -> PathBuf {
    let mut directory = std::env::var_os("XDG_RUNTIME_DIR")
        .filter(|value| !value.is_empty())
        .map_or_else(std::env::temp_dir, PathBuf::from);
    // In Flatpak only this folder is shared by the instances of the application.
    if let Some(id) = crate::flatpak::app_id() {
        directory = directory.join("app").join(id);
    }
    // SAFETY: `getuid` has no preconditions and cannot fail.
    let user = unsafe { libc::getuid() };
    directory.join(format!("anker-c200-ui-{user}.sock"))
}

/// Asks an instance that is already running to show its window.
fn ask_running_instance(hidden: bool) -> bool {
    let Ok(mut stream) = UnixStream::connect(socket_path()) else {
        return false;
    };
    if !hidden {
        let _ = stream.write_all(b"show\n");
    }
    true
}

/// The window, running as a child process.
struct Window {
    pid: Option<u32>,
    messages: Sender<Message>,
}

impl Window {
    fn open(&mut self, arguments: &[String]) {
        if self.pid.is_some() {
            return;
        }
        let program = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("anker-c200-ui"));
        match Command::new(program).arg("--window").args(arguments).spawn() {
            Ok(mut child) => {
                self.pid = Some(child.id());
                let messages = self.messages.clone();
                std::thread::spawn(move || {
                    let _ = child.wait();
                    let _ = messages.send(Message::WindowClosed);
                });
            }
            Err(error) => eprintln!("cannot open the window: {error}"),
        }
    }

    fn close(&mut self) {
        if let Some(pid) = self.pid.take() {
            // SAFETY: the process is our own child and has not been waited for
            // by anyone but the thread started in `open`.
            unsafe { libc::kill(pid as libc::pid_t, libc::SIGTERM) };
        }
    }
}

fn restore_profile() {
    let settings = settings::load();
    let Some(name) = settings.active_profile.filter(|_| settings.auto_restore) else {
        return;
    };
    std::thread::sleep(SETTLE);
    if let Err(error) = apply_profile(&name) {
        eprintln!("{error}");
    }
}

fn apply_profile(name: &str) -> Result<(), String> {
    let profile = profiles::load(&profiles::directory(), name)?;
    for label in backend::apply_profile(&profile, None)? {
        eprintln!("profile “{name}”: skipped {label}");
    }
    Ok(())
}

/// Runs until the user quits. `window_arguments` are passed to the first
/// window; with `hidden` no window is opened at start.
pub fn run(window_arguments: &[String], hidden: bool) {
    if ask_running_instance(hidden) {
        return;
    }

    let socket = socket_path();
    // Nobody answered, so a file left there belongs to an instance that died.
    let _ = std::fs::remove_file(&socket);
    let (messages, inbox) = mpsc::channel();

    match UnixListener::bind(&socket) {
        Ok(listener) => {
            let messages = messages.clone();
            std::thread::spawn(move || {
                for stream in listener.incoming().flatten() {
                    let mut request = String::new();
                    let _ = std::io::Read::read_to_string(&mut &stream, &mut request);
                    if request.trim() == "show" && messages.send(Message::ShowWindow).is_err() {
                        return;
                    }
                }
            });
        }
        Err(error) => eprintln!("cannot listen on {}: {error}", socket.display()),
    }

    let mut camera = backend::first_camera().is_some();
    let tray = Tray {
        messages: messages.clone(),
        profiles: profiles::list(&profiles::directory()),
        active: settings::load().active_profile,
        camera,
    };
    // Without a tray host there is no icon to come back from, so the process
    // then lives only as long as its window.
    // The sandbox may not take a bus name of its own; the icon works without.
    let tray = match tray.disable_dbus_name(crate::flatpak::app_id().is_some()).spawn() {
        Ok(handle) => Some(handle),
        Err(error) => {
            eprintln!("no system tray available: {error}");
            None
        }
    };

    let mut window = Window { pid: None, messages };
    if hidden && tray.is_some() {
        // Started at login: bring the camera to the profile in use.
        if camera {
            restore_profile();
        }
    } else {
        window.open(window_arguments);
    }

    loop {
        match inbox.recv_timeout(POLL_INTERVAL) {
            Ok(Message::ShowWindow) => window.open(&[]),
            Ok(Message::WindowClosed) => {
                window.pid = None;
                if tray.is_none() || !settings::load().close_to_tray {
                    break;
                }
            }
            Ok(Message::ApplyProfile(name)) => match apply_profile(&name) {
                Ok(()) => {
                    let mut settings = settings::load();
                    settings.active_profile = Some(name);
                    if let Err(error) = settings::save(&settings) {
                        eprintln!("{error}");
                    }
                }
                Err(error) => eprintln!("{error}"),
            },
            Ok(Message::SetFov(value)) => {
                if let Err(error) = backend::write_now("fov", value) {
                    eprintln!("{error}");
                }
            }
            Ok(Message::Quit) | Err(RecvTimeoutError::Disconnected) => break,
            Err(RecvTimeoutError::Timeout) => {}
        }

        let present = backend::first_camera().is_some();
        if present && !camera {
            restore_profile();
        }
        camera = present;

        if let Some(tray) = &tray {
            let profiles = profiles::list(&profiles::directory());
            let active = settings::load().active_profile;
            tray.update(|tray| {
                if tray.profiles != profiles || tray.active != active || tray.camera != camera {
                    tray.profiles = profiles;
                    tray.active = active;
                    tray.camera = camera;
                }
            });
        }
    }

    window.close();
    if let Some(tray) = tray {
        tray.shutdown().wait();
    }
    let _ = std::fs::remove_file(&socket);
}
