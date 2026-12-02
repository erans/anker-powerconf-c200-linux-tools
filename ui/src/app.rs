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
use crate::{layout, theme};

/// How often the settings file is checked for changes made from the tray.
const SETTINGS_CHECK: Duration = Duration::from_secs(1);
/// How long a confirmation stays in the status bar.
const NOTICE_TIME: Duration = Duration::from_secs(4);
/// A write slower than this shows the activity indicator.
const SLOW_WRITE: Duration = Duration::from_millis(400);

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
    /// The running capture; absent while the preview is off or no camera is connected.
    preview: Option<Preview>,
    texture: Option<egui::TextureHandle>,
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

/// The window width with and without the video.
pub fn window_width(preview: bool) -> f32 {
    if preview {
        theme::PANEL_WIDTH + theme::PREVIEW_WIDTH
    } else {
        theme::PANEL_WIDTH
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
        preview: bool,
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
            preview_on: preview,
            preview: None,
            texture: None,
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
                egui::Button::new(RichText::new("Save").color(Color32::WHITE)).fill(theme::ACCENT)
            } else {
                egui::Button::new("Save")
            };
            let save = ui.add_enabled(connected && modified, button);
            if save
                .on_hover_text("Store the current settings in this profile")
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
            ui.set_width(340.0);
            ui.label(
                RichText::new(format!("Save the changes to “{current}”?"))
                    .strong()
                    .size(15.0),
            );
            ui.label(format!(
                "The settings no longer match the profile. Switching to “{target}” replaces them."
            ));
            ui.add_space(6.0);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let save = egui::Button::new(RichText::new("Save and switch").color(Color32::WHITE))
                    .fill(theme::ACCENT);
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
            ui.set_width(340.0);
            ui.label(RichText::new("Profiles").strong().size(15.0));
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

            ui.add_space(6.0);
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
            ui.set_width(340.0);
            ui.label(RichText::new("Settings").strong().size(15.0));
            ui.add_space(4.0);

            ui.horizontal(|ui| {
                ui.label("Theme");
                for (label, theme) in [
                    ("System", settings::Theme::System),
                    ("Light", settings::Theme::Light),
                    ("Dark", settings::Theme::Dark),
                ] {
                    ui.selectable_value(&mut self.settings.theme, theme, label);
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

            ui.add_space(6.0);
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
            ui.set_width(320.0);
            ui.label(RichText::new(title).strong().size(15.0));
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
            ui.add_space(6.0);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let confirmed = ui
                    .add(egui::Button::new(RichText::new(action).color(Color32::WHITE)).fill(theme::ACCENT))
                    .clicked();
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

        let modal = egui::Modal::new(egui::Id::unique("profile-delete")).show(ui.ctx(), |ui| {
            ui.set_width(320.0);
            ui.label(
                RichText::new(format!("Delete profile “{name}”?"))
                    .strong()
                    .size(15.0),
            );
            ui.label("The camera keeps its current settings.");
            ui.add_space(6.0);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let confirmed = ui
                    .add(egui::Button::new(RichText::new("Delete").color(Color32::WHITE)).fill(theme::ERROR))
                    .clicked();
                let cancelled = ui.button("Cancel").clicked();
                (confirmed, cancelled)
            })
            .inner
        });

        let (confirmed, cancelled) = modal.inner;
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
        if confirmed || cancelled || modal.should_close() {
            self.delete_dialog = None;
        }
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

    fn top_bar(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.label(RichText::new("PowerConf C200").strong().size(15.0));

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
                if ui.button("Settings").clicked() {
                    self.start_at_login = settings::starts_at_login();
                    self.settings_dialog = true;
                }

                let button = ui.add_enabled(self.dump.is_some(), egui::Button::new("Reset all"));
                if button.on_hover_text("Restore the factory values").clicked() {
                    self.confirm = Confirm::ResetAll;
                }

                let hint = if self.preview_on {
                    "Hide the video and release the camera"
                } else {
                    "Show the video from the camera"
                };
                let button = egui::Button::new("Preview").selected(self.preview_on);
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
            let title = |ui: &mut Ui, text: &str| ui.label(RichText::new(text).size(18.0).strong());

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

    fn sections(&mut self, ui: &mut Ui, dump: &Dump) {
        for section in layout::SECTIONS {
            egui::CollapsingHeader::new(RichText::new(section.title).strong())
                .default_open(true)
                .show(ui, |ui| {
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
            ui.add_enabled_ui(enabled, |ui| match control.name.as_str() {
                "auto_exposure" => self.manual_exposure(ui, control),
                "anti_flicker" => self.anti_flicker(ui, control),
                "fov" => self.segmented(ui, control),
                _ => match control.kind {
                    ControlType::Bool => self.switch(ui, control),
                    ControlType::Int => self.slider(ui, control),
                    ControlType::Choice => self.combo(ui, control),
                },
            });
        });

        if !enabled {
            row.response.on_hover_text(layout::inactive_hint(&control.name));
        } else if control.source == "vendor" && control.name != "fov" {
            row.response
                .on_hover_text("Takes effect while the camera is in use by an application");
        }
    }

    fn anti_flicker(&mut self, ui: &mut Ui, control: &Control) {
        let current = self.shown_value(control);
        ui.spacing_mut().item_spacing.x = 4.0;
        for frequency in [50, 60] {
            let selected = frequency == current;
            if ui.selectable_label(selected, format!("{frequency} Hz")).clicked() && !selected {
                self.set(control, frequency);
            }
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
                .speed(f64::from(step)),
        );

        if let Some(default) = control.default {
            let reset = ui.add_enabled(current != default, egui::Button::new("↩").frame(false));
            if reset.on_hover_text(format!("Reset to {default}")).clicked() {
                value = default;
            }
        }

        if value != current {
            self.set(control, value);
        }
    }

    fn segmented(&mut self, ui: &mut Ui, control: &Control) {
        let current = self.shown_value(control);
        ui.spacing_mut().item_spacing.x = 4.0;
        for choice in &control.choices {
            let text = format!("{} {}°", capitalised(&choice.label), choice.value);
            if ui.selectable_label(choice.value == current, text).clicked() && choice.value != current {
                self.set(control, choice.value);
            }
        }
    }

    fn combo(&mut self, ui: &mut Ui, control: &Control) {
        let current = self.shown_value(control);
        let selected = control
            .choices
            .iter()
            .find(|choice| choice.value == current)
            .map_or_else(|| current.to_string(), |choice| choice.label.clone());

        egui::ComboBox::from_id_salt(&control.name)
            .selected_text(selected)
            .show_ui(ui, |ui| {
                for choice in &control.choices {
                    if ui
                        .selectable_label(choice.value == current, &choice.label)
                        .clicked()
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

        let modal = egui::Modal::new(egui::Id::unique("confirm")).show(ui.ctx(), |ui| {
            ui.set_width(320.0);
            ui.label(RichText::new(title).strong().size(15.0));
            ui.label(body);
            ui.add_space(6.0);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let confirmed = ui
                    .add(egui::Button::new(RichText::new(action).color(Color32::WHITE)).fill(theme::ACCENT))
                    .clicked();
                let cancelled = ui.button("Cancel").clicked();
                (confirmed, cancelled)
            })
            .inner
        });

        let (confirmed, cancelled) = modal.inner;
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
        if confirmed || cancelled || modal.should_close() {
            self.confirm = Confirm::None;
        }
    }

    fn toggle_preview(&mut self, ctx: &egui::Context) {
        self.preview_on = !self.preview_on;
        let height = ctx.content_rect().height();
        let size = egui::vec2(window_width(self.preview_on), height);
        ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(size));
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

    fn video(&mut self, ui: &mut Ui) {
        let area = ui.max_rect();
        ui.painter().rect_filled(area, 0.0, Color32::BLACK);

        let error = self.preview.as_ref().and_then(Preview::error);
        if let Some(error) = error {
            ui.vertical_centered(|ui| {
                ui.add_space(area.height() * 0.4);
                ui.label(RichText::new(error).color(Color32::WHITE));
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
        egui::Image::new(texture).paint_at(ui, rect);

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

fn capitalised(text: &str) -> String {
    let mut characters = text.chars();
    characters.next().map_or_else(String::new, |first| {
        first.to_uppercase().chain(characters).collect()
    })
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        self.handle_events();
        self.sync_settings();
        self.expire_status(ui.ctx());

        let padded =
            |ui: &Ui| egui::Frame::side_top_panel(ui.style()).inner_margin(egui::Margin::symmetric(12, 8));
        egui::Panel::top("top").frame(padded(ui)).show(ui, |ui| {
            self.top_bar(ui);
            self.profile_bar(ui);
        });
        self.profile_dialogs(ui);
        egui::Panel::bottom("status")
            .frame(padded(ui))
            .show(ui, |ui| self.status_bar(ui));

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
        if self.preview_on {
            // The controls keep their width; the video takes what is left.
            egui::Panel::right("controls")
                .exact_size(theme::PANEL_WIDTH)
                .resizable(false)
                .show(ui, |ui| controls(self, ui));
            egui::CentralPanel::default()
                .frame(egui::Frame::NONE)
                .show(ui, |ui| self.video(ui));
        } else {
            egui::CentralPanel::default().show(ui, |ui| controls(self, ui));
        }
        if let Some(dump) = &dump {
            self.dialogs(ui, dump);
        }
        self.dump = dump;

        self.take_screenshot(&ctx);
    }
}
