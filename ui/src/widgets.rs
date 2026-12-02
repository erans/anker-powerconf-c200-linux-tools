//! Widgets egui does not provide out of the box.

use eframe::egui::{self, pos2, vec2, Color32, Response, Sense, Stroke, StrokeKind, Ui};

use crate::theme;

/// An on/off switch.
pub fn toggle(ui: &mut Ui, on: &mut bool) -> Response {
    let size = vec2(38.0, 20.0);
    let (rect, mut response) = ui.allocate_exact_size(size, Sense::click());

    if response.clicked() {
        *on = !*on;
        response.mark_changed();
    }

    if ui.is_rect_visible(rect) {
        let how_on = ui.ctx().animate_bool_responsive(response.id, *on);
        let visuals = ui.visuals();
        let off_colour = visuals.widgets.inactive.bg_fill;
        let mut track = lerp_colour(off_colour, theme::ACCENT, how_on);
        let mut knob = Color32::WHITE;
        if !ui.is_enabled() {
            track = track.gamma_multiply(0.4);
            knob = knob.gamma_multiply(0.6);
        }

        let radius = rect.height() / 2.0;
        ui.painter().rect_filled(rect, radius, track);
        if response.hovered() || response.has_focus() {
            ui.painter().rect_stroke(
                rect,
                radius,
                visuals.widgets.hovered.bg_stroke,
                StrokeKind::Outside,
            );
        }
        let x = egui::lerp((rect.left() + radius)..=(rect.right() - radius), how_on);
        ui.painter()
            .circle_filled(pos2(x, rect.center().y), radius - 3.0, knob);
    }

    response
}

fn lerp_colour(from: Color32, to: Color32, t: f32) -> Color32 {
    let mix = |a: u8, b: u8| (f32::from(a) + (f32::from(b) - f32::from(a)) * t).round() as u8;
    Color32::from_rgb(
        mix(from.r(), to.r()),
        mix(from.g(), to.g()),
        mix(from.b(), to.b()),
    )
}

/// One axis of the pan/tilt pad.
#[derive(Clone, Copy)]
pub struct Axis {
    pub value: i32,
    pub min: i32,
    pub max: i32,
    pub step: i32,
}

impl Axis {
    fn fraction(&self) -> f32 {
        if self.max == self.min {
            return 0.5;
        }
        (self.value - self.min) as f32 / (self.max - self.min) as f32
    }

    /// The value at `fraction` of the range, snapped to the control's step.
    pub fn snapped(&self, fraction: f32) -> i32 {
        let raw = self.min as f32 + fraction.clamp(0.0, 1.0) * (self.max - self.min) as f32;
        let step = self.step.max(1);
        let steps = ((raw - self.min as f32) / step as f32).round() as i32;
        (self.min + steps * step).clamp(self.min, self.max)
    }
}

/// A rectangle with a draggable dot: horizontal position is pan, vertical is
/// tilt. Returns the new values while the dot is being moved.
pub fn pan_tilt_pad(ui: &mut Ui, pan: Axis, tilt: Axis) -> Option<(i32, i32)> {
    let width = ui.spacing().slider_width + 60.0;
    let (rect, response) = ui.allocate_exact_size(vec2(width, width * 9.0 / 16.0), Sense::click_and_drag());
    let enabled = ui.is_enabled();
    let visuals = ui.visuals();

    let fill = visuals.extreme_bg_color;
    let line = visuals.widgets.noninteractive.bg_stroke.color;
    let painter = ui.painter_at(rect);
    painter.rect(rect, 6.0, fill, Stroke::new(1.0, line), StrokeKind::Inside);
    painter.line_segment([rect.center_top(), rect.center_bottom()], Stroke::new(1.0, line));
    painter.line_segment([rect.left_center(), rect.right_center()], Stroke::new(1.0, line));

    let inner = rect.shrink(8.0);
    let dot = pos2(
        egui::lerp(inner.left()..=inner.right(), pan.fraction()),
        // Tilt grows upwards, screen coordinates grow downwards.
        egui::lerp(inner.bottom()..=inner.top(), tilt.fraction()),
    );
    let colour = if enabled { theme::ACCENT } else { line };
    painter.circle_filled(dot, 7.0, colour);
    painter.circle_stroke(dot, 7.0, Stroke::new(1.5, Color32::WHITE));

    if !enabled {
        return None;
    }

    let pointer = response.interact_pointer_pos()?;
    let new_pan = pan.snapped((pointer.x - inner.left()) / inner.width());
    let new_tilt = tilt.snapped((inner.bottom() - pointer.y) / inner.height());
    ((new_pan, new_tilt) != (pan.value, tilt.value)).then_some((new_pan, new_tilt))
}

#[cfg(test)]
mod tests {
    use super::Axis;

    #[test]
    fn snaps_to_the_step() {
        let axis = Axis {
            value: 0,
            min: -36000,
            max: 36000,
            step: 3600,
        };
        assert_eq!(axis.snapped(0.0), -36000);
        assert_eq!(axis.snapped(1.0), 36000);
        assert_eq!(axis.snapped(0.5), 0);
        assert_eq!(axis.snapped(0.52), 0);
        assert_eq!(axis.snapped(0.54), 3600);
        assert_eq!(axis.snapped(7.0), 36000);
    }
}
