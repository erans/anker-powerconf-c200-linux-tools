//! How the camera controls are named and grouped in the window.

pub struct Section {
    pub title: &'static str,
    pub controls: &'static [&'static str],
}

pub const SECTIONS: &[Section] = &[
    Section {
        title: "Framing",
        controls: &[
            "fov",
            "zoom_absolute",
            "pan_tilt",
            "horizontal_flip",
            "vertical_screen",
        ],
    },
    Section {
        title: "Image",
        controls: &["brightness", "contrast", "saturation", "sharpness", "hdr"],
    },
    Section {
        title: "Exposure",
        controls: &["auto_exposure", "exposure_time_absolute"],
    },
    Section {
        title: "White balance",
        controls: &["white_balance_automatic", "white_balance_temperature"],
    },
    Section {
        title: "Focus",
        controls: &["focus_automatic_continuous", "focus_absolute"],
    },
    Section {
        title: "Flicker",
        controls: &["power_line_frequency", "anti_flicker"],
    },
];

pub fn label(name: &str) -> &str {
    match name {
        "fov" => "Field of view",
        "zoom_absolute" => "Zoom",
        "pan_tilt" => "Pan / Tilt",
        "pan_absolute" => "Pan",
        "tilt_absolute" => "Tilt",
        "horizontal_flip" => "Mirror",
        "vertical_screen" => "Portrait mode",
        "brightness" => "Brightness",
        "contrast" => "Contrast",
        "saturation" => "Saturation",
        "sharpness" => "Sharpness",
        "gamma" => "Gamma",
        "hue" => "Hue",
        "hdr" => "HDR",
        "auto_exposure" => "Manual exposure",
        "exposure_time_absolute" => "Exposure time",
        "white_balance_automatic" => "Auto white balance",
        "white_balance_temperature" => "Temperature",
        "focus_automatic_continuous" => "Autofocus",
        "focus_absolute" => "Focus distance",
        "power_line_frequency" => "Power line",
        "anti_flicker" => "Anti-flicker",
        other => other,
    }
}

/// Why a manual control is greyed out.
pub fn inactive_hint(name: &str) -> &'static str {
    match name {
        "white_balance_temperature" => "Turn off Auto white balance to set the temperature",
        "focus_absolute" => "Turn off Autofocus to set the focus distance",
        "exposure_time_absolute" => "Turn on Manual exposure to set the exposure time",
        _ => "Not adjustable right now",
    }
}

/// Manual controls that cannot be written while their automatic mode is on,
/// which is the factory default.
pub fn is_manual_only(name: &str) -> bool {
    matches!(
        name,
        "white_balance_temperature" | "focus_absolute" | "exposure_time_absolute"
    )
}

/// Controls whose value the camera does not report back: it answers with a
/// fixed or stale value, so the window keeps the last value it wrote.
pub fn is_write_only(name: &str) -> bool {
    matches!(name, "hdr" | "anti_flicker")
}

/// Controls the camera only changes while it is sending video.
pub fn needs_streaming(name: &str) -> bool {
    matches!(name, "hdr" | "horizontal_flip" | "anti_flicker")
}

/// Shown when the camera keeps its old value after a write.
pub fn not_applied_hint(name: &str) -> &'static str {
    match name {
        "horizontal_flip" => "Mirror only changes while the camera is in use by an application",
        _ => "The camera kept its previous value",
    }
}
