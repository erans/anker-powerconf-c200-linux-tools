use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime};

use eframe::egui::{self, Align, Color32, Layout, RichText, Ui};

use crate::backend::{Backend, Control, ControlType, Device, Dump, Event, Problem, Request, Write};
use crate::preview::Preview;
use crate::profiles::{self, Profile};
use crate::settings::{self, Settings};
use crate::widgets::{self, Axis};
use crate::window::Geometry;
use crate::{layout, theme};

/// How often the settings file is checked for changes made from the tray.
const SETTINGS_CHECK: Duration = Duration::from_secs(1);
/// How long a confirmation stays in the status bar.
const NOTICE_TIME: Duration = Duration::from_secs(4);
/// A write slower than this shows the activity indicator.
const SLOW_WRITE: Duration = Duration::from_millis(400);
/// How long the window is given to take a new size, and to settle on one.
const RESIZE_TIME: Duration = Duration::from_millis(600);

const SAVE: egui::KeyboardShortcut = egui::KeyboardShortcut::new(egui::Modifiers::COMMAND, egui::Key::S);
const PREVIEW: egui::KeyboardShortcut = egui::KeyboardShortcut::new(egui::Modifiers::COMMAND, egui::Key::P);
const SETTINGS: egui::KeyboardShortcut =
    egui::KeyboardShortcut::new(egui::Modifiers::COMMAND, egui::Key::Comma);

/// The V4L2 menu value for manual exposure, the only one the C200 accepts.
const MANUAL_EXPOSURE: i32 = 1;

enum Level {
    Info,
    Warning,
    Error,
}

struct Status {
    level: Level,
    text: String,
    /// When the text gives way to the connection state again.
    expires: Option<Instant>,
}

#[derive(PartialEq)]
enum Confirm {
    None,
    ManualExposure,
    ResetAll,
}

pub struct App {
    backend: Backend,
    devices: Vec<Device>,
    dump: Option<Dump>,
    /// Values chosen in the window that the camera has not confirmed yet.
    /// They are shown instead of the camera's so a slider does not jump back
    /// while it is being dragged.
    edits: HashMap<String, i32>,
    /// The last value written to controls the camera cannot report back.
    remembered: HashMap<String, i32>,
    /// Since when a write has been waiting for the camera.
    writing_since: Option<Instant>,
    /// What keeps the camera out of reach, shown in place of the controls.
    problem: Option<Problem>,
    status: Status,
    confirm: Confirm,
    profile_directory: PathBuf,
    profiles: Vec<String>,
    /// The profile last applied or saved; the settings are compared against it.
    active: Option<Profile>,
    /// A profile to apply as soon as the camera answers.
    apply_on_connect: Option<String>,
    name_dialog: Option<NameDialog>,
    /// The profile whose deletion is being confirmed.
    delete_dialog: Option<String>,
    /// The profile chosen while the one in use has unsaved changes.
    switch_dialog: Option<String>,
    manage_dialog: bool,
    settings: Settings,
    settings_seen: Option<SystemTime>,
    settings_checked: Instant,
    settings_dialog: bool,
    start_at_login: bool,
    /// The answer awaited from the desktop, inside Flatpak.
    login_request: Option<std::sync::mpsc::Receiver<Result<bool, String>>>,
    /// Whether the user wants the video shown.
    preview_on: bool,
    /// The size of the window, with one width for each state of the preview.
    geometry: Geometry,
    geometry_saved: Geometry,
    /// The size being waited on to settle before it is written down.
    geometry_changed: Option<(Geometry, Instant)>,
    /// Until when the size of the window is not to be trusted.
    geometry_hold: Instant,
    remember_geometry: bool,
    /// The running capture; absent while the preview is off or no camera is connected.
    preview: Option<Preview>,
    texture: Option<egui::TextureHandle>,
    /// The video fills the screen, without the controls.
    fullscreen: bool,
    /// The lines of the rule of thirds are drawn over the video.
    grid: bool,
    /// The video is flipped in this window, whatever the camera does.
    mirrored: bool,
    screenshot: Option<Screenshot>,
}

/// Asks for a profile name, to save a new one or rename an existing one.
struct NameDialog {
    /// The profile being renamed; none when saving a new one.
    target: Option<String>,
    text: String,
    error: Option<String>,
    opened: bool,
}

impl NameDialog {
    fn new(target: Option<String>) -> Self {
        Self {
            text: target.clone().unwrap_or_default(),
            target,
            error: None,
            opened: false,
        }
    }
}

/// Saves a picture of the window and quits; used to check the interface.
struct Screenshot {
    path: PathBuf,
    frames: u32,
    done: Arc<AtomicBool>,
}

impl App {
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        screenshot: Option<PathBuf>,
        geometry: Geometry,
        profile: Option<String>,
    ) -> Self {
        theme::apply(&cc.egui_ctx);

        let profile_directory = profiles::directory();
        let settings = settings::load();
        cc.egui_ctx.set_theme(theme_preference(settings.theme));
        // The remembered profile is only marked as the one in use; applying
        // happens when it is asked for on the command line.
        let active = settings
            .active_profile
            .as_ref()
            .filter(|_| profile.is_none())
            .and_then(|name| profiles::load(&profile_directory, name).ok());

        let ctx = cc.egui_ctx.clone();
        Self {
            backend: Backend::start(move || ctx.request_repaint()),
            devices: Vec::new(),
            dump: None,
            edits: HashMap::new(),
            remembered: HashMap::new(),
            writing_since: None,
            problem: None,
            status: Status {
                level: Level::Info,
                text: "Looking for the camera…".into(),
                expires: None,
            },
            confirm: Confirm::None,
            profiles: profiles::list(&profile_directory),
            profile_directory,
            active,
            apply_on_connect: profile,
            name_dialog: None,
            delete_dialog: None,
            switch_dialog: None,
            manage_dialog: false,
            settings,
            settings_seen: settings::modified(),
            settings_checked: Instant::now(),
            settings_dialog: false,
            start_at_login: settings::starts_at_login(),
            login_request: None,
            preview_on: geometry.preview,
            geometry,
            geometry_saved: geometry,
            geometry_changed: None,
            geometry_hold: Instant::now() + RESIZE_TIME,
            remember_geometry: screenshot.is_none(),
            preview: None,
            texture: None,
            fullscreen: false,
            grid: false,
            mirrored: false,
            screenshot: screenshot.map(|path| Screenshot {
                path,
                frames: 0,
                done: Arc::default(),
            }),
        }
    }

    fn handle_events(&mut self) {
        while let Ok(event) = self.backend.events.try_recv() {
            match event {
                Event::Devices(devices) => self.devices = devices,
                Event::NoCamera => {
                    self.dump = None;
                    self.problem = None;
                    self.edits.clear();
                    self.remembered.clear();
                    self.rest();
                }
                Event::Error(problem) => {
                    // Nothing sent so far can be checked: show what the camera last reported.
                    self.edits.clear();
                    self.fail(problem.text());
                    self.problem = Some(problem);
                }
                Event::WriteFailed { write, error } => self.reject_write(&write, &error),
                Event::State { dump, applied } => self.accept_state(dump, &applied),
            }
        }

        if self.edits.is_empty() {
            self.writing_since = None;
        } else if self.writing_since.is_none() {
            self.writing_since = Some(Instant::now());
        }
    }

    /// The camera refused a value: the control goes back to what it reports.
    fn reject_write(&mut self, write: &Write, error: &str) {
        if self.edits.get(&write.name) == Some(&write.value) {
            self.edits.remove(&write.name);
        }
        let label = layout::label(&write.name);
        if layout::needs_streaming(&write.name) && !self.preview_on {
            self.fail(format!(
                "Could not set {label}: it only changes while the camera is in use. Turn on Preview and try again"
            ));
        } else {
            // The tool names the control and the device before the reason.
            let reason = error.rsplit_once(": ").map_or(error, |(_, reason)| reason);
            self.fail(format!("Could not set {label}: {reason}"));
        }
    }

    fn accept_state(&mut self, dump: Dump, applied: &[Write]) {
        let recovered = self.dump.is_none() || self.problem.is_some();
        let mut confirmed = false;
        let mut kept = None;

        for write in applied {
            // A newer edit for the same control may already be on its way.
            if self.edits.get(&write.name) != Some(&write.value) {
                continue;
            }
            self.edits.remove(&write.name);

            if layout::is_write_only(&write.name) {
                self.remembered.insert(write.name.clone(), write.value);
                continue;
            }
            let actual = dump.control(&write.name).and_then(|control| control.value);
            if actual == Some(write.value) {
                confirmed = true;
            } else {
                kept = Some(layout::not_applied_hint(&write.name));
            }
        }

        self.dump = Some(dump);
        self.problem = None;
        if let Some(hint) = kept {
            self.warn(hint.into());
        } else if recovered || (confirmed && !matches!(self.status.level, Level::Info)) {
            self.rest();
        }

        if let Some(name) = self.apply_on_connect.take() {
            self.apply_profile(&name);
        }
    }

    fn shown_value(&self, control: &Control) -> i32 {
        self.known_value(control).or(control.value).unwrap_or(0)
    }

    fn set(&mut self, control: &Control, value: i32) {
        self.write(Write {
            name: control.name.clone(),
            value,
            is_bool: control.kind == ControlType::Bool,
        });
    }

    fn write(&mut self, write: Write) {
        self.edits.insert(write.name.clone(), write.value);
        self.backend.send(Request::Set(write));
    }

    /// The value of a control as a profile should see it: what the window
    /// shows, or nothing for controls the camera cannot report and the user
    /// has not set yet.
    fn known_value(&self, control: &Control) -> Option<i32> {
        let edited = self.edits.get(&control.name).copied();
        if layout::is_write_only(&control.name) {
            edited.or_else(|| self.remembered.get(&control.name).copied())
        } else {
            edited.or(control.value)
        }
    }

    fn fail(&mut self, text: String) {
        self.status = Status {
            level: Level::Error,
            text,
            expires: None,
        };
    }

    fn warn(&mut self, text: String) {
        self.status = Status {
            level: Level::Warning,
            text,
            expires: None,
        };
    }

    /// Confirms something the user did, for a few seconds.
    fn notice(&mut self, text: String) {
        self.status = Status {
            level: Level::Info,
            text,
            expires: Some(Instant::now() + NOTICE_TIME),
        };
    }

    /// Puts the connection state back in the status bar.
    fn rest(&mut self) {
        if let (None, Some(problem)) = (&self.dump, &self.problem) {
            self.fail(problem.text());
            return;
        }
        let text = match &self.dump {
            Some(dump) => match self.devices.iter().find(|device| device.path == dump.device) {
                Some(device) => format!("Connected: {} · {}", device.short_name(), dump.device),
                None => format!("Connected: {}", dump.device),
            },
            None => "No camera connected".into(),
        };
        self.status = Status {
            level: Level::Info,
            text,
            expires: None,
        };
    }

    fn expire_status(&mut self, ctx: &egui::Context) {
        if let Some(expires) = self.status.expires {
            match expires.checked_duration_since(Instant::now()) {
                Some(left) if !left.is_zero() => ctx.request_repaint_after(left),
                _ => self.rest(),
            }
        }
    }

    fn apply_profile(&mut self, name: &str) {
        let Some(dump) = self.dump.take() else {
            return;
        };
        match profiles::load(&self.profile_directory, name) {
            Ok(profile) => {
                let plan = profiles::plan(&profile, &dump);
                for write in plan.writes {
                    self.write(write);
                }
                if plan.skipped.is_empty() {
                    self.notice(format!("Profile “{name}” applied"));
                } else {
                    self.warn(format!(
                        "Profile “{name}” applied, except: {}",
                        plan.skipped.join(", ")
                    ));
                }
                self.active = Some(profile);
            }
            Err(error) => {
                self.fail(error);
                self.profiles = profiles::list(&self.profile_directory);
            }
        }
        self.dump = Some(dump);
    }

    /// Stores the current settings under `name`, which becomes the profile in use.
    fn save_profile(&mut self, name: &str) -> Result<(), String> {
        let Some(dump) = &self.dump else {
            return Err("No camera connected".into());
        };
        let profile = profiles::capture(name, dump, |control| self.known_value(control));
        profiles::save(&self.profile_directory, &profile)?;
        self.profiles = profiles::list(&self.profile_directory);
        self.notice(format!("Profile “{name}” saved"));
        self.active = Some(profile);
        Ok(())
    }

    fn profile_modified(&self) -> bool {
        match (&self.active, &self.dump) {
            (Some(profile), Some(dump)) => {
                profiles::differs(profile, dump, |control| self.known_value(control))
            }
            _ => false,
        }
    }

    fn profile_bar(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.label("Profile");

            let connected = self.dump.is_some();
            let modified = self.profile_modified();
            let active = self.active.as_ref().map(|profile| profile.name.clone());
            let shown = active.clone().unwrap_or_else(|| "None".into());

            let mut chosen = None;
            ui.add_enabled_ui(connected, |ui| {
                egui::ComboBox::from_id_salt("profile")
                    .width(170.0)
                    .selected_text(shown)
                    .show_ui(ui, |ui| {
                        if self.profiles.is_empty() {
                            ui.weak("No saved profiles");
                        }
                        for name in &self.profiles {
                            if ui.selectable_label(active.as_ref() == Some(name), name).clicked() {
                                chosen = Some(name.clone());
                            }
                        }
                    });
            });
            if modified {
                let size = egui::vec2(8.0, ui.spacing().interact_size.y);
                let (rect, response) = ui.allocate_exact_size(size, egui::Sense::hover());
                ui.painter().circle_filled(rect.center(), 3.5, theme::ACCENT);
                response.on_hover_text("Unsaved changes");
            }
            if let Some(name) = chosen {
                // Choosing the profile in use again is a way to go back to it.
                if modified && active.as_ref() != Some(&name) {
                    self.switch_dialog = Some(name);
                } else {
                    self.apply_profile(&name);
                }
            }

            let button = if connected && modified {
                widgets::primary_button("Save")
            } else {
                egui::Button::new("Save")
            };
            let save = ui.add_enabled(connected && modified, button);
            if save
                .on_hover_text(format!(
                    "Store the current settings in this profile ({})",
                    ui.ctx().format_shortcut(&SAVE)
                ))
                .clicked()
            {
                if let Some(name) = &active {
                    if let Err(error) = self.save_profile(name) {
                        self.fail(error);
                    }
                }
            }

            ui.menu_button("More", |ui| {
                if ui.add_enabled(connected, egui::Button::new("Save as…")).clicked() {
                    self.name_dialog = Some(NameDialog::new(None));
                }
                let revert = ui.add_enabled(connected && modified, egui::Button::new("Revert"));
                if revert
                    .on_hover_text("Go back to the profile as it was saved")
                    .clicked()
                {
                    if let Some(name) = &active {
                        self.apply_profile(name);
                    }
                }
                if ui
                    .add_enabled(active.is_some(), egui::Button::new("Rename…"))
                    .clicked()
                {
                    self.name_dialog = Some(NameDialog::new(active.clone()));
                }
                if ui
                    .add_enabled(active.is_some(), egui::Button::new("Delete…"))
                    .clicked()
                {
                    self.delete_dialog.clone_from(&active);
                }
                ui.separator();
                if ui
                    .add_enabled(!self.profiles.is_empty(), egui::Button::new("Manage profiles…"))
                    .clicked()
                {
                    self.manage_dialog = true;
                }
                ui.separator();
                let reset = ui.add_enabled(connected, egui::Button::new("Reset all controls…"));
                if reset.on_hover_text("Restore the factory values").clicked() {
                    self.confirm = Confirm::ResetAll;
                }
            });
        });
    }

    fn profile_dialogs(&mut self, ui: &mut Ui) {
        // The list comes first so the dialogs it opens are drawn above it.
        self.manage_dialog(ui);
        self.switch_dialog(ui);
        self.name_dialog(ui);
        self.delete_dialog(ui);
        self.settings_dialog(ui);
    }

    /// Asks what to do with unsaved changes before another profile replaces them.
    fn switch_dialog(&mut self, ui: &mut Ui) {
        let Some(target) = self.switch_dialog.clone() else {
            return;
        };
        let Some(current) = self.active.as_ref().map(|profile| profile.name.clone()) else {
            self.switch_dialog = None;
            self.apply_profile(&target);
            return;
        };

        #[derive(Clone, Copy)]
        enum Answer {
            Save,
            Discard,
            Cancel,
        }

        let modal = egui::Modal::new(egui::Id::unique("profile-switch")).show(ui.ctx(), |ui| {
            ui.set_width(theme::WIDE_DIALOG_WIDTH);
            ui.label(
                RichText::new(format!("Save the changes to “{current}”?"))
                    .strong()
                    .size(theme::TITLE_SIZE),
            );
            ui.label(format!(
                "The settings no longer match the profile. Switching to “{target}” replaces them."
            ));
            ui.add_space(theme::DIALOG_GAP);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let save = widgets::primary_button("Save and switch");
                if ui.add(save).clicked() {
                    Some(Answer::Save)
                } else if ui.button("Discard").clicked() {
                    Some(Answer::Discard)
                } else if ui.button("Cancel").clicked() {
                    Some(Answer::Cancel)
                } else {
                    None
                }
            })
            .inner
        });

        let answer = modal
            .inner
            .or_else(|| modal.should_close().then_some(Answer::Cancel));
        match answer {
            None => return,
            Some(Answer::Cancel) => {}
            Some(Answer::Discard) => self.apply_profile(&target),
            Some(Answer::Save) => match self.save_profile(&current) {
                Ok(()) => self.apply_profile(&target),
                Err(error) => self.fail(error),
            },
        }
        self.switch_dialog = None;
    }

    /// Lists every profile, to rename or delete one that is not in use.
    fn manage_dialog(&mut self, ui: &mut Ui) {
        if !self.manage_dialog {
            return;
        }
        let active = self.active.as_ref().map(|profile| profile.name.as_str());
        let mut rename = None;
        let mut delete = None;

        let modal = egui::Modal::new(egui::Id::unique("profile-manage")).show(ui.ctx(), |ui| {
            ui.set_width(theme::WIDE_DIALOG_WIDTH);
            ui.label(RichText::new("Profiles").strong().size(theme::TITLE_SIZE));
            ui.add_space(4.0);

            if self.profiles.is_empty() {
                ui.weak("No saved profiles");
            }
            egui::ScrollArea::vertical().max_height(260.0).show(ui, |ui| {
                for name in &self.profiles {
                    ui.horizontal(|ui| {
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if ui.button("Delete…").clicked() {
                                delete = Some(name.clone());
                            }
                            if ui.button("Rename…").clicked() {
                                rename = Some(name.clone());
                            }
                            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                                if active == Some(name.as_str()) {
                                    ui.add(egui::Label::new(RichText::new(name).strong()).truncate())
                                        .on_hover_text("The profile in use");
                                } else {
                                    ui.add(egui::Label::new(name).truncate());
                                }
                            });
                        });
                    });
                }
            });

            ui.add_space(theme::DIALOG_GAP);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.button("Close").clicked()
            })
            .inner
        });

        if rename.is_some() {
            self.name_dialog = Some(NameDialog::new(rename));
        }
        if delete.is_some() {
            self.delete_dialog = delete;
        }
        // While a dialog is open above the list, closing applies to that one.
        let covered = self.name_dialog.is_some() || self.delete_dialog.is_some();
        if modal.inner || (modal.should_close() && !covered) {
            self.manage_dialog = false;
        }
    }

    /// Keeps the settings file and the window in step, in both directions.
    fn sync_settings(&mut self) {
        // Changes made from the tray: another profile was applied there.
        if self.settings_checked.elapsed() >= SETTINGS_CHECK {
            self.settings_checked = Instant::now();
            let modified = settings::modified();
            if modified != self.settings_seen {
                self.settings_seen = modified;
                self.settings = settings::load();
                let name = self.settings.active_profile.clone();
                if name != self.active.as_ref().map(|profile| profile.name.clone()) {
                    self.active = name.and_then(|name| profiles::load(&self.profile_directory, &name).ok());
                    self.profiles = profiles::list(&self.profile_directory);
                }
            }
        }

        // Changes made here: the profile in use is recorded for the tray.
        let name = self.active.as_ref().map(|profile| profile.name.clone());
        if name != self.settings.active_profile {
            self.settings.active_profile = name;
            self.save_settings();
        }
    }

    fn save_settings(&mut self) {
        if let Err(error) = settings::save(&self.settings) {
            self.fail(error);
        }
        self.settings_seen = settings::modified();
    }

    fn settings_dialog(&mut self, ui: &mut Ui) {
        self.finish_login_request();
        if !self.settings_dialog {
            return;
        }
        let before = self.settings.clone();
        let mut start_at_login = self.start_at_login;

        let modal = egui::Modal::new(egui::Id::unique("settings")).show(ui.ctx(), |ui| {
            ui.set_width(theme::WIDE_DIALOG_WIDTH);
            ui.label(RichText::new("Settings").strong().size(theme::TITLE_SIZE));
            ui.add_space(4.0);

            ui.horizontal(|ui| {
                ui.label("Theme");
                let themes = [
                    settings::Theme::System,
                    settings::Theme::Light,
                    settings::Theme::Dark,
                ];
                let selected = themes.iter().position(|&theme| theme == self.settings.theme);
                if let Some(index) = widgets::segmented(ui, &["System", "Light", "Dark"], selected) {
                    self.settings.theme = themes[index];
                }
            });
            ui.checkbox(
                &mut self.settings.close_to_tray,
                "Keep running in the tray when the window is closed",
            );
            ui.checkbox(
                &mut self.settings.auto_restore,
                "Apply the profile in use when the camera is connected",
            );
            ui.add_enabled(
                self.login_request.is_none(),
                egui::Checkbox::new(&mut start_at_login, "Start in the tray at login"),
            );

            ui.add_space(theme::DIALOG_GAP);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.button("Close").clicked()
            })
            .inner
        });

        if self.settings != before {
            ui.ctx().set_theme(theme_preference(self.settings.theme));
            self.save_settings();
        }
        if start_at_login != self.start_at_login && self.login_request.is_none() {
            if crate::flatpak::app_id().is_some() {
                // The desktop may ask the user first, so the answer is awaited
                // on a thread and picked up by `finish_login_request`.
                let (sender, receiver) = std::sync::mpsc::channel();
                let ctx = ui.ctx().clone();
                std::thread::spawn(move || {
                    let _ = sender.send(crate::flatpak::request_autostart(start_at_login));
                    ctx.request_repaint();
                });
                self.login_request = Some(receiver);
                self.start_at_login = start_at_login;
            } else {
                match settings::set_start_at_login(start_at_login) {
                    Ok(()) => self.start_at_login = start_at_login,
                    Err(error) => self.fail(error),
                }
            }
        }
        if modal.inner || modal.should_close() {
            self.settings_dialog = false;
        }
    }

    /// Records the desktop's answer to a request to start at login.
    fn finish_login_request(&mut self) {
        let Some(receiver) = &self.login_request else {
            return;
        };
        let answer = match receiver.try_recv() {
            Ok(answer) => answer,
            Err(std::sync::mpsc::TryRecvError::Empty) => return,
            Err(std::sync::mpsc::TryRecvError::Disconnected) => Err("The request was lost.".to_owned()),
        };
        self.login_request = None;
        match answer {
            Ok(granted) => {
                self.start_at_login = granted;
                self.settings.start_at_login = granted;
                self.save_settings();
            }
            Err(error) => {
                self.start_at_login = self.settings.start_at_login;
                self.fail(error);
            }
        }
    }

    fn name_dialog(&mut self, ui: &mut Ui) {
        let Some(mut dialog) = self.name_dialog.take() else {
            return;
        };
        let (title, action) = match &dialog.target {
            Some(old) => (format!("Rename “{old}”"), "Rename"),
            None => ("Save as a new profile".to_owned(), "Save"),
        };

        let modal = egui::Modal::new(egui::Id::unique("profile-name")).show(ui.ctx(), |ui| {
            ui.set_width(theme::DIALOG_WIDTH);
            ui.label(RichText::new(title).strong().size(theme::TITLE_SIZE));
            let field = ui.add(
                egui::TextEdit::singleline(&mut dialog.text)
                    .hint_text("Profile name")
                    .desired_width(f32::INFINITY),
            );
            if !dialog.opened {
                dialog.opened = true;
                field.request_focus();
            }
            let entered = field.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter));
            if let Some(error) = &dialog.error {
                ui.label(RichText::new(error).color(theme::ERROR).small());
            }
            ui.add_space(theme::DIALOG_GAP);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let confirmed = ui.add(widgets::primary_button(action)).clicked();
                let cancelled = ui.button("Cancel").clicked();
                (confirmed || entered, cancelled)
            })
            .inner
        });

        let (confirmed, cancelled) = modal.inner;
        if cancelled || modal.should_close() {
            return;
        }
        if confirmed {
            let name = dialog.text.trim().to_owned();
            let current = self.active.as_ref().map(|profile| profile.name.clone());
            let result = match (profiles::check_name(&name), &dialog.target) {
                (Err(error), _) => Err(error.to_owned()),
                (Ok(()), Some(old)) if *old == name => Ok(()),
                (Ok(()), Some(old)) => profiles::rename(&self.profile_directory, old, &name).map(|()| {
                    self.profiles = profiles::list(&self.profile_directory);
                    if let Some(profile) = self.active.as_mut().filter(|profile| profile.name == *old) {
                        profile.name.clone_from(&name);
                    }
                    self.notice(format!("Profile “{old}” renamed to “{name}”"));
                }),
                (Ok(()), None) if self.profiles.contains(&name) && current.as_ref() != Some(&name) => {
                    Err(format!("A profile named “{name}” already exists"))
                }
                (Ok(()), None) => self.save_profile(&name),
            };
            match result {
                Ok(()) => return,
                Err(error) => dialog.error = Some(error),
            }
        }
        self.name_dialog = Some(dialog);
    }

    fn delete_dialog(&mut self, ui: &mut Ui) {
        let Some(name) = self.delete_dialog.clone() else {
            return;
        };
        let in_use = self.active.as_ref().is_some_and(|profile| profile.name == name);

        let Some(confirmed) = widgets::confirm(
            ui.ctx(),
            "profile-delete",
            &format!("Delete profile “{name}”?"),
            "The camera keeps its current settings.",
            widgets::danger_button("Delete"),
        ) else {
            return;
        };
        if confirmed {
            match profiles::delete(&self.profile_directory, &name) {
                Ok(()) => {
                    if in_use {
                        self.active = None;
                    }
                    self.notice(format!("Profile “{name}” deleted"));
                }
                Err(error) => self.fail(error),
            }
            self.profiles = profiles::list(&self.profile_directory);
        }
        self.delete_dialog = None;
    }

    fn reset_all(&mut self, dump: &Dump) {
        // Automatic modes go first: their manual counterparts are skipped
        // because the camera refuses them while the automatic mode is on.
        let resettable = |control: &&Control| {
            control.available
                && control.default.is_some()
                && control.name != "auto_exposure"
                && !layout::is_manual_only(&control.name)
        };
        let (switches, others): (Vec<_>, Vec<_>) = dump
            .controls
            .iter()
            .filter(resettable)
            .partition(|control| control.kind == ControlType::Bool);

        for control in switches.into_iter().chain(others) {
            if let Some(default) = control.default {
                if self.shown_value(control) != default {
                    self.set(control, default);
                }
            }
        }
    }

    fn open_settings(&mut self) {
        self.start_at_login = settings::starts_at_login();
        self.settings_dialog = true;
    }

    /// The keys that work anywhere in the window while no dialog is open.
    fn shortcuts(&mut self, ui: &mut Ui) {
        let dialog_open = self.settings_dialog
            || self.manage_dialog
            || self.name_dialog.is_some()
            || self.delete_dialog.is_some()
            || self.switch_dialog.is_some()
            || self.confirm != Confirm::None;
        if dialog_open {
            return;
        }
        let pressed = |shortcut| ui.input_mut(|input| input.consume_shortcut(shortcut));

        if pressed(&SAVE) && self.dump.is_some() {
            match self.active.as_ref().map(|profile| profile.name.clone()) {
                Some(name) if self.profile_modified() => {
                    if let Err(error) = self.save_profile(&name) {
                        self.fail(error);
                    }
                }
                Some(_) => {}
                None => self.name_dialog = Some(NameDialog::new(None)),
            }
        }
        if pressed(&PREVIEW) {
            self.toggle_preview(ui.ctx());
        }

        // Plain keys, so only while nothing is being typed.
        if self.preview_on && !ui.ctx().egui_wants_keyboard_input() {
            let (toggle, leave) = ui.input(|input| {
                (
                    input.key_pressed(egui::Key::F),
                    input.key_pressed(egui::Key::Escape),
                )
            });
            if toggle {
                self.set_fullscreen(ui.ctx(), !self.fullscreen);
            } else if leave {
                self.set_fullscreen(ui.ctx(), false);
            }
        }
        if pressed(&SETTINGS) {
            self.open_settings();
        }
    }

    fn top_bar(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.label(RichText::new("PowerConf C200").strong().size(theme::TITLE_SIZE));

            if self.devices.len() > 1 {
                let current = self
                    .dump
                    .as_ref()
                    .map(|dump| dump.device.clone())
                    .unwrap_or_default();
                // Two cameras of the same model are told apart by their device.
                let label = |device: &Device| {
                    let name = device.short_name();
                    let twins = self.devices.iter().filter(|other| other.short_name() == name);
                    if twins.count() > 1 {
                        format!("{name} · {}", device.path)
                    } else {
                        name.to_owned()
                    }
                };
                let selected = self
                    .devices
                    .iter()
                    .find(|device| device.path == current)
                    .map_or_else(|| current.clone(), label);
                egui::ComboBox::from_id_salt("device")
                    .selected_text(selected)
                    .show_ui(ui, |ui| {
                        for device in &self.devices {
                            if ui
                                .selectable_label(device.path == current, label(device))
                                .on_hover_text(&device.path)
                                .clicked()
                            {
                                self.backend.send(Request::SelectDevice(device.path.clone()));
                            }
                        }
                    });
            }

            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let hint = format!("Settings ({})", ui.ctx().format_shortcut(&SETTINGS));
                if ui.button("⚙ Settings").on_hover_text(hint).clicked() {
                    self.open_settings();
                }

                let hint = if self.preview_on {
                    "Hide the video and release the camera"
                } else {
                    "Show the video from the camera"
                };
                let hint = format!("{hint} ({})", ui.ctx().format_shortcut(&PREVIEW));
                let button = egui::Button::new("▶ Preview").selected(self.preview_on);
                if ui.add(button).on_hover_text(hint).clicked() {
                    self.toggle_preview(ui.ctx());
                }
            });
        });
    }

    fn status_bar(&self, ui: &mut Ui) {
        let colour = match self.status.level {
            Level::Info => ui.visuals().weak_text_color(),
            Level::Warning => theme::WARNING,
            Level::Error => theme::ERROR,
        };
        ui.horizontal(|ui| {
            ui.label(RichText::new(&self.status.text).color(colour).small());

            // Quick writes pass unnoticed; only a camera that takes its time shows.
            if let Some(since) = self.writing_since {
                match SLOW_WRITE.checked_sub(since.elapsed()) {
                    Some(left) => ui.ctx().request_repaint_after(left),
                    None => {
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.add(egui::Spinner::new().size(10.0))
                                .on_hover_text("Sending the changes to the camera");
                        });
                    }
                }
            }
        });
    }

    /// Shown in place of the controls: what is wrong and how to put it right.
    fn no_camera(&self, ui: &mut Ui) {
        ui.vertical_centered(|ui| {
            ui.add_space(ui.available_height() * 0.3);
            let title =
                |ui: &mut Ui, text: &str| ui.label(RichText::new(text).size(theme::HEADLINE_SIZE).strong());

            match &self.problem {
                None => {
                    title(ui, "No camera found");
                    ui.label("Connect your Anker PowerConf C200.");
                    ui.add_space(8.0);
                    ui.spinner();
                }
                Some(Problem::PermissionDenied(_)) => {
                    title(ui, "No permission to use the camera");
                    ui.label("The camera is connected, but your user may not open it.");
                    ui.label("Add yourself to the video group, then log out and back in:");
                    ui.add_space(4.0);
                    copyable(ui, "sudo usermod -aG video $USER");
                    ui.add_space(8.0);
                    ui.weak("The window keeps checking on its own.");
                }
                Some(Problem::ToolMissing { path, error }) => {
                    title(ui, "The camera tool cannot be started");
                    ui.label("The window talks to the camera through a command-line tool:");
                    ui.add_space(4.0);
                    ui.label(RichText::new(path.display().to_string()).monospace());
                    ui.label(RichText::new(error).color(theme::ERROR).small());
                    ui.add_space(4.0);
                    ui.label("Install the application again, or set C200_CLI to where the tool is.");
                }
                Some(Problem::Other(error)) => {
                    title(ui, "The camera does not answer");
                    ui.label(RichText::new(error).color(theme::ERROR));
                    ui.add_space(8.0);
                    if ui.button("Try again").clicked() {
                        self.backend.send(Request::Refresh);
                    }
                }
            }
        });
    }

    /// What a closed section says about its settings.
    fn summary(&self, section: &layout::Section, dump: &Dump) -> String {
        let control = |name: &str| dump.control(name).filter(|control| control.available);
        let value = |name: &str| control(name).map(|control| self.shown_value(control));
        let text =
            |name: &str| control(name).map(|control| layout::describe(control, self.shown_value(control)));
        let automatic_or = |automatic: bool, manual: Option<String>| {
            if automatic {
                "Auto".to_owned()
            } else {
                manual.unwrap_or_else(|| "Manual".to_owned())
            }
        };

        match section.title {
            "Framing" => [text("fov"), text("zoom_absolute")]
                .into_iter()
                .flatten()
                .collect::<Vec<_>>()
                .join(" · "),
            "Exposure" => automatic_or(
                value("auto_exposure") != Some(MANUAL_EXPOSURE),
                text("exposure_time_absolute"),
            ),
            "White balance" => automatic_or(
                value("white_balance_automatic") != Some(0),
                text("white_balance_temperature"),
            ),
            "Focus" => automatic_or(value("focus_automatic_continuous") != Some(0), None),
            "Flicker" => text("power_line_frequency").unwrap_or_default(),
            _ => {
                let changed = section
                    .controls
                    .iter()
                    .filter_map(|name| control(name))
                    .filter(|control| {
                        control
                            .default
                            .is_some_and(|default| self.shown_value(control) != default)
                    })
                    .count();
                match changed {
                    0 => "Default".to_owned(),
                    count => format!("{count} changed"),
                }
            }
        }
    }

    fn sections(&mut self, ui: &mut Ui, dump: &Dump) {
        let available = |name: &str| dump.control(name).is_some_and(|control| control.available);

        for section in layout::SECTIONS {
            let shown = section.controls.iter().any(|&name| match name {
                "pan_tilt" => available("pan_absolute") && available("tilt_absolute"),
                name => available(name),
            });
            if !shown {
                continue;
            }

            // The header is drawn here, not by egui, so it can show the summary
            // and so a click on the title opens and closes the section.
            let id = ui.make_persistent_id(section.title);
            let mut state =
                egui::collapsing_header::CollapsingState::load_with_default_open(ui.ctx(), id, true);
            let header = ui.horizontal(|ui| {
                state.show_toggle_button(ui, egui::collapsing_header::paint_default_icon);
                let title = egui::Label::new(RichText::new(section.title).strong())
                    .selectable(false)
                    .sense(egui::Sense::click());
                let clicked = ui.add(title).clicked();
                if !state.is_open() {
                    ui.weak(self.summary(section, dump));
                }
                clicked
            });
            if header.inner {
                state.toggle(ui);
            }
            state.show_body_indented(&header.response, ui, |ui| {
                for &name in section.controls {
                    if name == "pan_tilt" {
                        self.pan_tilt_row(ui, dump);
                    } else if let Some(control) = dump.control(name).filter(|control| control.available) {
                        self.control_row(ui, control);
                    }
                }
                ui.add_space(4.0);
            });
        }
    }

    fn control_row(&mut self, ui: &mut Ui, control: &Control) {
        let enabled = !control.inactive;
        let row = ui.horizontal(|ui| {
            row_label(ui, &control.name);
            ui.add_enabled_ui(enabled, |ui| {
                // The widgets share one width so the reset buttons form a column.
                let size = egui::vec2(theme::CONTROL_WIDTH, ui.spacing().interact_size.y);
                ui.allocate_ui_with_layout(size, Layout::left_to_right(Align::Center), |ui| {
                    ui.set_min_width(theme::CONTROL_WIDTH);
                    match control.name.as_str() {
                        "auto_exposure" => self.manual_exposure(ui, control),
                        "anti_flicker" => self.anti_flicker(ui, control),
                        _ => match control.kind {
                            ControlType::Bool => self.switch(ui, control),
                            ControlType::Int => self.slider(ui, control),
                            ControlType::Choice => self.choice(ui, control),
                        },
                    }
                });
                self.reset_button(ui, control);
            });
        });

        if !enabled {
            row.response.on_hover_text(layout::inactive_hint(&control.name));
        } else if layout::needs_streaming(&control.name) && !self.preview_on {
            // With the video on the camera is in use, and the control just works.
            ui.horizontal(|ui| {
                ui.add_space(theme::LABEL_WIDTH + ui.spacing().item_spacing.x);
                ui.label(RichText::new("Works while the camera is in use.").weak().small());
                if ui.link(RichText::new("Turn on preview").small()).clicked() {
                    self.toggle_preview(ui.ctx());
                }
            });
        }
    }

    /// Puts a control back to its factory value, where the camera tells it.
    fn reset_button(&mut self, ui: &mut Ui, control: &Control) {
        // Automatic exposure is the default, and the one value that cannot be written.
        let Some(default) = control.default.filter(|_| control.name != "auto_exposure") else {
            return;
        };
        let current = self.shown_value(control);
        let reset = ui.add_enabled(current != default, egui::Button::new("↩").frame(false));
        let hint = format!("Reset to {}", layout::describe(control, default));
        if reset.on_hover_text(hint).clicked() {
            self.set(control, default);
        }
    }

    fn anti_flicker(&mut self, ui: &mut Ui, control: &Control) {
        const FREQUENCIES: [i32; 2] = [50, 60];
        let current = self.shown_value(control);
        let selected = FREQUENCIES.iter().position(|&frequency| frequency == current);

        let labels = FREQUENCIES.map(|frequency| format!("{frequency} Hz"));
        if let Some(index) = widgets::segmented(ui, &labels, selected) {
            if selected != Some(index) {
                self.set(control, FREQUENCIES[index]);
            }
        }
        if selected.is_none() {
            ui.weak("not set here yet")
                .on_hover_text("The camera cannot tell which one it uses. Choose one to set it.");
        }
    }

    fn switch(&mut self, ui: &mut Ui, control: &Control) {
        let mut on = self.shown_value(control) != 0;
        if widgets::toggle(ui, &mut on).changed() {
            self.set(control, i32::from(on));
        }
    }

    fn slider(&mut self, ui: &mut Ui, control: &Control) {
        let (Some(min), Some(max)) = (control.min, control.max) else {
            return;
        };
        let step = control.step.unwrap_or(1).max(1);
        let current = self.shown_value(control);
        let mut value = current;

        ui.add(
            egui::Slider::new(&mut value, min..=max)
                .step_by(f64::from(step))
                .show_value(false),
        );
        ui.add(
            egui::DragValue::new(&mut value)
                .range(min..=max)
                .speed(f64::from(step))
                .custom_formatter(|number, _| layout::format_value(&control.name, number.round() as i32))
                .custom_parser(|text| layout::parse_value(&control.name, text)),
        );

        if value != current {
            self.set(control, value);
        }
    }

    /// A few choices sit side by side; a long list goes in a menu.
    fn choice(&mut self, ui: &mut Ui, control: &Control) {
        if control.choices.len() > 4 {
            self.combo(ui, control);
            return;
        }
        let current = self.shown_value(control);
        let selected = control.choices.iter().position(|choice| choice.value == current);
        let labels: Vec<String> = control
            .choices
            .iter()
            .map(|choice| layout::choice_label(&control.name, choice))
            .collect();

        if let Some(index) = widgets::segmented(ui, &labels, selected) {
            if selected != Some(index) {
                self.set(control, control.choices[index].value);
            }
        }
    }

    fn combo(&mut self, ui: &mut Ui, control: &Control) {
        let current = self.shown_value(control);
        egui::ComboBox::from_id_salt(&control.name)
            .selected_text(layout::describe(control, current))
            .show_ui(ui, |ui| {
                for choice in &control.choices {
                    let label = layout::choice_label(&control.name, choice);
                    if ui.selectable_label(choice.value == current, label).clicked()
                        && choice.value != current
                    {
                        self.set(control, choice.value);
                    }
                }
            });
    }

    /// The C200 can be switched to manual exposure but not back: only
    /// reconnecting it restores automatic exposure.
    fn manual_exposure(&mut self, ui: &mut Ui, control: &Control) {
        let manual = self.shown_value(control) == MANUAL_EXPOSURE;
        let mut on = manual;

        ui.add_enabled_ui(!manual, |ui| {
            if widgets::toggle(ui, &mut on).changed() && on {
                self.confirm = Confirm::ManualExposure;
            }
        });
        if manual {
            ui.weak("Reconnect the camera for automatic");
        }
    }

    fn pan_tilt_row(&mut self, ui: &mut Ui, dump: &Dump) {
        let available = |name| dump.control(name).filter(|control: &&Control| control.available);
        let (Some(pan), Some(tilt)) = (available("pan_absolute"), available("tilt_absolute")) else {
            return;
        };
        let axis = |control: &Control, value| {
            Some(Axis {
                value,
                min: control.min?,
                max: control.max?,
                step: control.step.unwrap_or(1),
            })
        };
        let (Some(pan_axis), Some(tilt_axis)) = (
            axis(pan, self.shown_value(pan)),
            axis(tilt, self.shown_value(tilt)),
        ) else {
            return;
        };

        // Pan and tilt move a crop of the sensor, so there is nothing to move
        // until the picture is zoomed in.
        let zoomed = dump
            .control("zoom_absolute")
            .is_none_or(|zoom| zoom.min.is_none_or(|min| self.shown_value(zoom) > min));

        let row = ui.horizontal(|ui| {
            row_label(ui, "pan_tilt");
            ui.add_enabled_ui(zoomed, |ui| {
                ui.vertical(|ui| {
                    if let Some((new_pan, new_tilt)) = widgets::pan_tilt_pad(ui, pan_axis, tilt_axis) {
                        if new_pan != pan_axis.value {
                            self.set(pan, new_pan);
                        }
                        if new_tilt != tilt_axis.value {
                            self.set(tilt, new_tilt);
                        }
                    }

                    let centred = pan_axis.value == 0 && tilt_axis.value == 0;
                    if ui.add_enabled(!centred, egui::Button::new("Center")).clicked() {
                        self.set(pan, 0);
                        self.set(tilt, 0);
                    }
                });
            });
        });

        if !zoomed {
            row.response.on_hover_text("Zoom in to move the picture");
        }
    }

    fn dialogs(&mut self, ui: &mut Ui, dump: &Dump) {
        let (title, body, action) = match self.confirm {
            Confirm::None => return,
            Confirm::ManualExposure => (
                "Switch to manual exposure?",
                "The camera cannot be switched back to automatic exposure from here. \
                 To return to automatic you will have to unplug it and plug it in again.",
                "Use manual exposure",
            ),
            Confirm::ResetAll => (
                "Reset all controls?",
                "Picture, focus, white balance and zoom return to their factory values. \
                 Field of view and exposure mode are not changed.",
                "Reset all",
            ),
        };

        let Some(confirmed) =
            widgets::confirm(ui.ctx(), "confirm", title, body, widgets::primary_button(action))
        else {
            return;
        };
        if confirmed {
            match self.confirm {
                Confirm::ManualExposure => {
                    if let Some(control) = dump.control("auto_exposure") {
                        self.set(control, MANUAL_EXPOSURE);
                    }
                }
                Confirm::ResetAll => self.reset_all(dump),
                Confirm::None => {}
            }
        }
        self.confirm = Confirm::None;
    }

    fn toggle_preview(&mut self, ctx: &egui::Context) {
        self.set_fullscreen(ctx, false);
        self.preview_on = !self.preview_on;
        self.geometry.preview = self.preview_on;
        // Until the window has its new width, the old one belongs to the other state.
        self.geometry_hold = Instant::now() + RESIZE_TIME;
        ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(self.geometry.size().into()));
    }

    /// Follows the size of the window and writes it down once it stops changing.
    fn track_geometry(&mut self, ctx: &egui::Context) {
        if !self.remember_geometry {
            return;
        }
        // A maximised window says nothing about the size to open with.
        let filling = ctx.input(|input| {
            let viewport = input.viewport();
            viewport.maximized == Some(true) || viewport.fullscreen == Some(true)
        });
        if !filling && Instant::now() >= self.geometry_hold {
            let size = ctx.content_rect().size();
            self.geometry.height = size.y;
            if self.preview_on {
                self.geometry.preview_width = size.x;
            } else {
                self.geometry.width = size.x;
            }
        }

        if self.geometry == self.geometry_saved {
            self.geometry_changed = None;
            return;
        }
        match self.geometry_changed {
            Some((geometry, since)) if geometry == self.geometry => {
                match RESIZE_TIME.checked_sub(since.elapsed()) {
                    Some(left) => ctx.request_repaint_after(left),
                    None => self.save_geometry(),
                }
            }
            _ => {
                self.geometry_changed = Some((self.geometry, Instant::now()));
                ctx.request_repaint_after(RESIZE_TIME);
            }
        }
    }

    fn save_geometry(&mut self) {
        self.geometry_changed = None;
        if self.remember_geometry && self.geometry != self.geometry_saved {
            // Not worth a message: the window only opens at its usual size next time.
            if let Err(error) = crate::window::save(&self.geometry) {
                eprintln!("{error}");
            }
            self.geometry_saved = self.geometry;
        }
    }

    /// Starts, restarts or stops the capture so it follows the switch and the camera.
    fn sync_preview(&mut self, ctx: &egui::Context) {
        let device = self.dump.as_ref().map(|dump| dump.device.as_str());
        let wanted = if self.preview_on { device } else { None };

        if self.preview.as_ref().map(Preview::device) != wanted {
            // Dropping the old capture releases the camera before the new one opens it.
            self.preview = None;
            self.texture = None;
            if let Some(device) = wanted {
                let ctx = ctx.clone();
                self.preview = Some(Preview::start(device, move || ctx.request_repaint()));
            }
        }

        if let Some(frame) = self.preview.as_ref().and_then(Preview::take_frame) {
            match &mut self.texture {
                Some(texture) => texture.set(frame, egui::TextureOptions::LINEAR),
                None => self.texture = Some(ctx.load_texture("preview", frame, egui::TextureOptions::LINEAR)),
            }
        }
    }

    fn set_fullscreen(&mut self, ctx: &egui::Context, on: bool) {
        if self.fullscreen != on {
            self.fullscreen = on;
            // The size of the screen is not one to remember.
            self.geometry_hold = Instant::now() + RESIZE_TIME;
            ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(on));
        }
    }

    fn video(&mut self, ui: &mut Ui) {
        let area = ui.max_rect();
        ui.painter().rect_filled(area, 0.0, Color32::BLACK);

        // Declared first, so the buttons drawn over the video take their own clicks.
        let surface = ui.interact(area, ui.scope_id().with("video"), egui::Sense::click());
        if surface.double_clicked() {
            self.set_fullscreen(ui.ctx(), !self.fullscreen);
        }
        let pointed = ui.rect_contains_pointer(area);

        let error = self.preview.as_ref().and_then(Preview::error);
        if let Some(error) = error {
            ui.vertical_centered(|ui| {
                ui.add_space(area.height() * 0.4);
                ui.label(RichText::new(error).color(Color32::WHITE));
                ui.label(RichText::new("The controls keep working without the video.").color(Color32::GRAY));
                if ui.button("Try again").clicked() {
                    self.preview = None;
                }
            });
            return;
        }

        let Some(texture) = &self.texture else {
            ui.vertical_centered(|ui| {
                ui.add_space(area.height() * 0.4);
                if self.dump.is_some() {
                    ui.spinner();
                } else {
                    ui.label(RichText::new("No camera connected").color(Color32::GRAY));
                }
            });
            return;
        };

        // The largest rectangle with the video's proportions that fits the area.
        let size = texture.resolution_vec2();
        let scale = (area.width() / size.x).min(area.height() / size.y);
        let rect = egui::Rect::from_center_size(area.center(), size * scale);
        let mut picture = egui::Image::new(texture);
        if self.mirrored {
            picture = picture.uv(egui::Rect::from_min_max(
                egui::pos2(1.0, 0.0),
                egui::pos2(0.0, 1.0),
            ));
        }
        picture.paint_at(ui, rect);

        if self.grid {
            let line = egui::Stroke::new(1.0, Color32::from_white_alpha(110));
            for third in [1.0 / 3.0, 2.0 / 3.0] {
                let x = egui::lerp(rect.left()..=rect.right(), third);
                let y = egui::lerp(rect.top()..=rect.bottom(), third);
                ui.painter()
                    .line_segment([egui::pos2(x, rect.top()), egui::pos2(x, rect.bottom())], line);
                ui.painter()
                    .line_segment([egui::pos2(rect.left(), y), egui::pos2(rect.right(), y)], line);
            }
        }

        if let Some(preview) = &self.preview {
            let text = format!("{}×{} · {:.0} fps", size.x, size.y, preview.fps());
            ui.painter().text(
                rect.left_bottom() + egui::vec2(8.0, -6.0),
                egui::Align2::LEFT_BOTTOM,
                text,
                egui::FontId::proportional(11.0),
                Color32::from_white_alpha(170),
            );
        }

        if pointed {
            self.video_tools(ui, area);
        }
    }

    /// The buttons that appear over the video while the pointer is on it.
    fn video_tools(&mut self, ui: &mut Ui, area: egui::Rect) {
        let corner = area.right_top() + egui::vec2(-8.0, 8.0);
        let strip = egui::Rect::from_min_max(
            egui::pos2(area.left() + 8.0, corner.y),
            egui::pos2(corner.x, corner.y + ui.spacing().interact_size.y),
        );
        let mut tools = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(strip)
                .layout(Layout::right_to_left(Align::Center)),
        );

        let label = if self.fullscreen {
            "Exit full screen"
        } else {
            "Full screen"
        };
        if tools
            .button(label)
            .on_hover_text("Double-click the video or press F")
            .clicked()
        {
            self.set_fullscreen(ui.ctx(), !self.fullscreen);
        }
        let mirror = egui::Button::new("Mirror").selected(self.mirrored);
        if tools
            .add(mirror)
            .on_hover_text("Flip the picture in this window only, like a mirror")
            .clicked()
        {
            self.mirrored = !self.mirrored;
        }
        let grid = egui::Button::new("Grid").selected(self.grid);
        if tools
            .add(grid)
            .on_hover_text("Show the lines of the rule of thirds")
            .clicked()
        {
            self.grid = !self.grid;
        }
    }

    fn take_screenshot(&mut self, ctx: &egui::Context) {
        let Some(shot) = &mut self.screenshot else {
            return;
        };

        // With the video on, wait longer so the frame rate has been measured.
        shot.frames += 1;
        if shot.done.load(Ordering::Relaxed) {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        } else if shot.frames == if self.preview_on { 240 } else { 60 } {
            let (path, done, wake) = (shot.path.clone(), Arc::clone(&shot.done), ctx.clone());
            ctx.request_screenshot(move |picture| {
                let [width, height] = picture.resolution();
                if let Err(error) = image::save_buffer(
                    &path,
                    picture.as_raw(),
                    width as u32,
                    height as u32,
                    image::ExtendedColorType::Rgba8,
                ) {
                    eprintln!("cannot save {}: {error}", path.display());
                }
                done.store(true, Ordering::Relaxed);
                wake.request_repaint();
            });
        }
        ctx.request_repaint();
    }
}

fn theme_preference(theme: settings::Theme) -> egui::ThemePreference {
    match theme {
        settings::Theme::System => egui::ThemePreference::System,
        settings::Theme::Light => egui::ThemePreference::Light,
        settings::Theme::Dark => egui::ThemePreference::Dark,
    }
}

fn row_label(ui: &mut Ui, name: &str) {
    let height = ui.spacing().interact_size.y;
    ui.allocate_ui_with_layout(
        egui::vec2(theme::LABEL_WIDTH, height),
        Layout::left_to_right(Align::Center),
        |ui| {
            ui.set_min_width(theme::LABEL_WIDTH);
            ui.label(layout::label(name));
        },
    );
}

/// A command in a box, with a button that puts it on the clipboard.
fn copyable(ui: &mut Ui, command: &str) {
    ui.label(RichText::new(command).monospace());
    if ui.button("Copy").clicked() {
        ui.ctx().copy_text(command.to_owned());
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        self.handle_events();
        self.sync_settings();
        self.track_geometry(ui.ctx());
        self.shortcuts(ui);
        self.expire_status(ui.ctx());

        // In full screen the video is all there is.
        let fullscreen = self.fullscreen && self.preview_on;
        let padded =
            |ui: &Ui| egui::Frame::side_top_panel(ui.style()).inner_margin(egui::Margin::symmetric(12, 8));
        if !fullscreen {
            egui::Panel::top("top").frame(padded(ui)).show(ui, |ui| {
                self.top_bar(ui);
                self.profile_bar(ui);
            });
        }
        self.profile_dialogs(ui);
        if !fullscreen {
            egui::Panel::bottom("status")
                .frame(padded(ui))
                .show(ui, |ui| self.status_bar(ui));
        }

        let ctx = ui.ctx().clone();
        self.sync_preview(&ctx);

        // Taken out while drawing so the rows can borrow it and still record edits.
        let dump = self.dump.take();
        let controls = |app: &mut Self, ui: &mut Ui| match &dump {
            None => app.no_camera(ui),
            Some(dump) => {
                egui::ScrollArea::vertical()
                    .auto_shrink(false)
                    .show(ui, |ui| app.sections(ui, dump));
            }
        };
        let width = ui.available_width();
        if fullscreen {
            egui::CentralPanel::default()
                .frame(egui::Frame::NONE)
                .show(ui, |ui| self.video(ui));
        } else if !self.preview_on {
            egui::CentralPanel::default().show(ui, |ui| controls(self, ui));
        } else if width >= theme::PANEL_WIDTH + theme::MIN_VIDEO_WIDTH {
            // The controls can be widened; the video takes what is left.
            egui::Panel::right("controls")
                .resizable(true)
                .default_size(theme::PANEL_WIDTH)
                .size_range(theme::PANEL_WIDTH..=width - theme::MIN_VIDEO_WIDTH)
                .show(ui, |ui| controls(self, ui));
            egui::CentralPanel::default()
                .frame(egui::Frame::NONE)
                .show(ui, |ui| self.video(ui));
        } else {
            // Too narrow for both side by side: the video goes above the controls.
            let height = (width * 9.0 / 16.0).min(ui.available_height() * 0.5);
            egui::Panel::top("video")
                .exact_size(height)
                .resizable(false)
                .frame(egui::Frame::NONE)
                .show(ui, |ui| self.video(ui));
            egui::CentralPanel::default().show(ui, |ui| controls(self, ui));
        }
        if let Some(dump) = &dump {
            self.dialogs(ui, dump);
        }
        self.dump = dump;

        self.take_screenshot(&ctx);
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.save_geometry();
    }
}
