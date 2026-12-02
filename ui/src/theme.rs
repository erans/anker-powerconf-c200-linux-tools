//! The look of the application: neutral surfaces with a single accent colour.

use eframe::egui::{self, Color32, CornerRadius, Stroke, Theme};

pub const ACCENT: Color32 = Color32::from_rgb(0, 160, 233);
pub const WARNING: Color32 = Color32::from_rgb(214, 137, 16);
pub const ERROR: Color32 = Color32::from_rgb(214, 69, 65);

pub const LABEL_WIDTH: f32 = 132.0;
pub const PANEL_WIDTH: f32 = 440.0;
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
