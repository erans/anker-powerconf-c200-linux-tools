use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use eframe::egui::{self, Align, Color32, Layout, RichText, Ui};

use crate::backend::{Backend, Control, ControlType, Device, Dump, Event, Request, Write};
use crate::preview::Preview;
use crate::widgets::{self, Axis};
use crate::{layout, theme};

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
    status: Status,
    confirm: Confirm,
    /// Whether the user wants the video shown.
    preview_on: bool,
    /// The running capture; absent while the preview is off or no camera is connected.
    preview: Option<Preview>,
    texture: Option<egui::TextureHandle>,
    screenshot: Option<Screenshot>,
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
    pub fn new(cc: &eframe::CreationContext<'_>, screenshot: Option<PathBuf>, preview: bool) -> Self {
        theme::apply(&cc.egui_ctx);

        let ctx = cc.egui_ctx.clone();
        Self {
            backend: Backend::start(move || ctx.request_repaint()),
            devices: Vec::new(),
            dump: None,
            edits: HashMap::new(),
            remembered: HashMap::new(),
            status: Status {
                level: Level::Info,
                text: "Looking for the camera…".into(),
            },
            confirm: Confirm::None,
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
                    self.edits.clear();
                    self.remembered.clear();
                    self.status = Status {
                        level: Level::Info,
                        text: "No camera connected".into(),
                    };
                }
                Event::Error(text) => {
                    self.status = Status {
                        level: Level::Error,
                        text,
                    }
                }
                Event::State { dump, applied } => self.accept_state(dump, &applied),
            }
        }
    }

    fn accept_state(&mut self, dump: Dump, applied: &[Write]) {
        let was_connected = self.dump.is_some();

        for write in applied {
            // A newer edit for the same control may already be on its way.
            if self.edits.get(&write.name) != Some(&write.value) {
                continue;
            }
            self.edits.remove(&write.name);

            let actual = dump.control(&write.name).and_then(|control| control.value);
            if layout::is_write_only(&write.name) {
                continue;
            }
            if actual != Some(write.value) {
                self.status = Status {
                    level: Level::Warning,
                    text: layout::not_applied_hint(&write.name).into(),
                };
            } else if !matches!(self.status.level, Level::Info) {
                self.status = Status {
                    level: Level::Info,
                    text: format!("Connected: {}", dump.device),
                };
            }
        }

        if !was_connected {
            self.status = Status {
                level: Level::Info,
                text: format!("Connected: {}", dump.device),
            };
        }
        self.dump = Some(dump);
    }

    fn shown_value(&self, control: &Control) -> i32 {
        self.edits
            .get(&control.name)
            .copied()
            .or(control.value)
            .unwrap_or(0)
    }

    fn set(&mut self, control: &Control, value: i32) {
        self.edits.insert(control.name.clone(), value);
        if layout::is_write_only(&control.name) {
            self.remembered.insert(control.name.clone(), value);
        }
        self.backend.send(Request::Set(Write {
            name: control.name.clone(),
            value,
            is_bool: control.kind == ControlType::Bool,
        }));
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
                egui::ComboBox::from_id_salt("device")
                    .selected_text(current.clone())
                    .show_ui(ui, |ui| {
                        for device in &self.devices {
                            if ui
                                .selectable_label(device.path == current, &device.path)
                                .clicked()
                            {
                                self.backend.send(Request::SelectDevice(device.path.clone()));
                            }
                        }
                    });
            }

            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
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
        ui.label(RichText::new(&self.status.text).color(colour).small());
    }

    fn no_camera(ui: &mut Ui) {
        ui.vertical_centered(|ui| {
            ui.add_space(ui.available_height() * 0.35);
            ui.label(RichText::new("No camera found").size(18.0).strong());
            ui.label("Connect your Anker PowerConf C200.");
            ui.add_space(8.0);
            ui.spinner();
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

fn capitalised(text: &str) -> String {
    let mut characters = text.chars();
    characters.next().map_or_else(String::new, |first| {
        first.to_uppercase().chain(characters).collect()
    })
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        self.handle_events();

        let padded =
            |ui: &Ui| egui::Frame::side_top_panel(ui.style()).inner_margin(egui::Margin::symmetric(12, 8));
        egui::Panel::top("top")
            .frame(padded(ui))
            .show(ui, |ui| self.top_bar(ui));
        egui::Panel::bottom("status")
            .frame(padded(ui))
            .show(ui, |ui| self.status_bar(ui));

        let ctx = ui.ctx().clone();
        self.sync_preview(&ctx);

        // Taken out while drawing so the rows can borrow it and still record edits.
        let dump = self.dump.take();
        let controls = |app: &mut Self, ui: &mut Ui| match &dump {
            None => Self::no_camera(ui),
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
