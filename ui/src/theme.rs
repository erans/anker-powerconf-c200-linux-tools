//! The look of the application: neutral surfaces with a single accent colour.

use eframe::egui::{self, Color32, CornerRadius, Stroke, Theme};

pub const ACCENT: Color32 = Color32::from_rgb(0, 160, 233);
pub const WARNING: Color32 = Color32::from_rgb(214, 137, 16);
pub const ERROR: Color32 = Color32::from_rgb(214, 69, 65);

pub const LABEL_WIDTH: f32 = 132.0;
/// Room for the widget of a control, so the reset buttons line up after it.
pub const CONTROL_WIDTH: f32 = 224.0;
/// Text size of dialog titles and of the application name.
pub const TITLE_SIZE: f32 = 15.0;
/// Text size of the message shown in place of the controls.
pub const HEADLINE_SIZE: f32 = 18.0;
pub const DIALOG_WIDTH: f32 = 320.0;
/// For dialogs with longer rows.
pub const WIDE_DIALOG_WIDTH: f32 = 340.0;
/// Space between the text of a dialog and its buttons.
pub const DIALOG_GAP: f32 = 6.0;
pub const PANEL_WIDTH: f32 = 440.0;
/// The narrowest the video may be beside the controls; below it goes above them.
pub const MIN_VIDEO_WIDTH: f32 = 320.0;
/// Width given to the video when the preview is turned on.
pub const PREVIEW_WIDTH: f32 = 860.0;

pub fn apply(ctx: &egui::Context) {
    for theme in [Theme::Light, Theme::Dark] {
        ctx.style_mut_of(theme, |style| {
            let radius = CornerRadius::same(6);

            style.spacing.item_spacing = egui::vec2(8.0, 8.0);
            style.spacing.button_padding = egui::vec2(10.0, 5.0);
            style.spacing.slider_width = 150.0;
            style.spacing.interact_size.y = 24.0;

            let visuals = &mut style.visuals;
            visuals.selection.bg_fill = ACCENT;
            visuals.selection.stroke = Stroke::new(1.0, Color32::WHITE);
            visuals.hyperlink_color = ACCENT;
            visuals.slider_trailing_fill = true;
            visuals.window_corner_radius = CornerRadius::same(10);
            visuals.menu_corner_radius = radius;
            for widget in [
                &mut visuals.widgets.noninteractive,
                &mut visuals.widgets.inactive,
                &mut visuals.widgets.hovered,
                &mut visuals.widgets.active,
                &mut visuals.widgets.open,
            ] {
                widget.corner_radius = radius;
            }
        });
    }
}
