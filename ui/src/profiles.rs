//! Saved sets of camera settings, one JSON file each.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::backend::{Control, ControlType, Dump, Write};
use crate::layout;

const MAX_NAME_LENGTH: usize = 40;
/// The V4L2 menu value for manual exposure, the only one the C200 accepts.
const MANUAL_EXPOSURE: i32 = 1;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Profile {
    pub name: String,
    pub controls: BTreeMap<String, i32>,
}

/// What applying a profile to a camera amounts to.
#[derive(Debug, Default)]
pub struct Plan {
    /// The writes, in the order they must be sent.
    pub writes: Vec<Write>,
    /// Labels of the settings that cannot be applied to this camera.
    pub skipped: Vec<String>,
}

/// `$XDG_CONFIG_HOME/anker-c200/profiles`, falling back to `~/.config`.
pub fn directory() -> PathBuf {
    let config = std::env::var_os("XDG_CONFIG_HOME")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".config")))
        .unwrap_or_else(|| PathBuf::from("."));
    config.join("anker-c200").join("profiles")
}

/// The name doubles as the file name, so it must be safe as one.
pub fn check_name(name: &str) -> Result<(), &'static str> {
    if name.is_empty() {
        Err("Type a name")
    } else if name.chars().count() > MAX_NAME_LENGTH {
        Err("The name is too long")
    } else if name.starts_with('.') || name.chars().any(|c| c == '/' || c == '\\' || c.is_control()) {
        Err("The name cannot start with a dot or contain slashes")
    } else {
        Ok(())
    }
}

fn file(directory: &Path, name: &str) -> PathBuf {
    directory.join(format!("{name}.json"))
}

/// The names of the saved profiles, sorted without regard to case.
pub fn list(directory: &Path) -> Vec<String> {
    let Ok(entries) = fs::read_dir(directory) else {
        return Vec::new();
    };
    let mut names: Vec<String> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|extension| extension == "json"))
        .filter_map(|path| Some(path.file_stem()?.to_str()?.to_owned()))
        .filter(|name| check_name(name).is_ok())
        .collect();
    names.sort_by_key(|name| name.to_lowercase());
    names
}

pub fn load(directory: &Path, name: &str) -> Result<Profile, String> {
    check_name(name)?;
    let path = file(directory, name);
    let text = fs::read_to_string(&path).map_err(|error| format!("Cannot read profile “{name}”: {error}"))?;
    let mut profile: Profile =
        serde_json::from_str(&text).map_err(|error| format!("Profile “{name}” is damaged: {error}"))?;
    // The file name is what the user sees and picks, so it wins.
    profile.name = name.to_owned();
    Ok(profile)
}

pub fn save(directory: &Path, profile: &Profile) -> Result<(), String> {
    check_name(&profile.name)?;
    let failed = |error| format!("Cannot save profile “{}”: {error}", profile.name);
    fs::create_dir_all(directory).map_err(failed)?;
    let text = serde_json::to_string_pretty(profile).map_err(|error| error.to_string())?;
    // Written beside the target and renamed, so a failure leaves the old file intact.
    let temporary = directory.join(format!(".{}.tmp", profile.name));
    fs::write(&temporary, text + "\n").map_err(failed)?;
    fs::rename(&temporary, file(directory, &profile.name)).map_err(failed)
}

pub fn delete(directory: &Path, name: &str) -> Result<(), String> {
    check_name(name)?;
    fs::remove_file(file(directory, name)).map_err(|error| format!("Cannot delete profile “{name}”: {error}"))
}

pub fn rename(directory: &Path, old: &str, new: &str) -> Result<(), String> {
    check_name(new)?;
    if file(directory, new).exists() {
        return Err(format!("A profile named “{new}” already exists"));
    }
    let mut profile = load(directory, old)?;
    profile.name = new.to_owned();
    save(directory, &profile)?;
    delete(directory, old)
}

/// The controls a profile stores: the ones the window shows.
fn stored_names() -> impl Iterator<Item = &'static str> {
    layout::SECTIONS
        .iter()
        .flat_map(|section| section.controls.iter().copied())
        .flat_map(|name| match name {
            "pan_tilt" => vec!["pan_absolute", "tilt_absolute"],
            other => vec![other],
        })
}

/// The automatic switch that decides whether a manual control can be written,
/// and the value of that switch that allows it.
fn manual_condition(name: &str) -> Option<(&'static str, i32)> {
    match name {
        "white_balance_temperature" => Some(("white_balance_automatic", 0)),
        "focus_absolute" => Some(("focus_automatic_continuous", 0)),
        "exposure_time_absolute" => Some(("auto_exposure", MANUAL_EXPOSURE)),
        _ => None,
    }
}

/// Collects the current settings. `value` gives what the window shows for a
/// control, or `None` when the value is not known.
pub fn capture(name: &str, dump: &Dump, value: impl Fn(&Control) -> Option<i32>) -> Profile {
    let controls = stored_names()
        .filter_map(|name| dump.control(name))
        .filter(|control| control.available)
        .filter_map(|control| Some((control.name.clone(), value(control)?)))
        .collect();
    Profile {
        name: name.to_owned(),
        controls,
    }
}

/// Whether the profile asks for this manual control to be in effect.
fn manual_wanted(profile: &Profile, name: &str) -> bool {
    manual_condition(name).is_none_or(|(switch, value)| profile.controls.get(switch) == Some(&value))
}

/// Works out the writes that bring the camera to the profile.
pub fn plan(profile: &Profile, dump: &Dump) -> Plan {
    let mut plan = Plan::default();
    let mut ranked = Vec::new();

    for (name, &wanted) in &profile.controls {
        let label = layout::label(name).to_owned();
        let Some(control) = dump.control(name).filter(|control| control.available) else {
            plan.skipped.push(label);
            continue;
        };
        if !manual_wanted(profile, name) {
            continue;
        }
        if name == "auto_exposure" && wanted != MANUAL_EXPOSURE {
            // The camera only returns to automatic exposure when it is reconnected.
            if control.value.is_some_and(|value| value != wanted) {
                plan.skipped.push("Automatic exposure".into());
            }
            continue;
        }

        let wanted = match (control.min, control.max) {
            (Some(min), Some(max)) if min <= max => wanted.clamp(min, max),
            _ => wanted,
        };
        if control.value == Some(wanted) && !layout::is_write_only(name) {
            continue;
        }

        // Switches and modes go first because they unlock the manual
        // controls; zoom goes before pan and tilt, which depend on it.
        let rank = match name.as_str() {
            "zoom_absolute" => 1,
            "pan_absolute" | "tilt_absolute" => 3,
            _ if control.kind != ControlType::Int || name == "auto_exposure" => 0,
            _ => 2,
        };
        let write = Write {
            name: name.clone(),
            value: wanted,
            is_bool: control.kind == ControlType::Bool,
        };
        ranked.push((rank, write));
    }

    ranked.sort_by_key(|(rank, _)| *rank);
    plan.writes = ranked.into_iter().map(|(_, write)| write).collect();
    plan
}

/// Whether the current settings differ from the profile. Manual values that
/// the camera is adjusting by itself are not compared.
pub fn differs(profile: &Profile, dump: &Dump, value: impl Fn(&Control) -> Option<i32>) -> bool {
    profile.controls.iter().any(|(name, wanted)| {
        manual_wanted(profile, name)
            && dump
                .control(name)
                .filter(|control| control.available)
                .and_then(&value)
                .is_some_and(|current| current != *wanted)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dump(values: &[(&str, &str, i32)]) -> Dump {
        let controls: Vec<String> = values
            .iter()
            .map(|(name, kind, value)| {
                let value = if *kind == "bool" {
                    (*value != 0).to_string()
                } else {
                    value.to_string()
                };
                format!(
                    r#"{{"name":"{name}","source":"v4l2","type":"{kind}","description":"x",
                        "available":true,"value":{value},"min":-36000,"max":36000}}"#
                )
            })
            .collect();
        let text = format!(
            r#"{{"device":"/dev/video0","controls":[{}]}}"#,
            controls.join(",")
        );
        serde_json::from_str(&text).unwrap()
    }

    fn profile(values: &[(&str, i32)]) -> Profile {
        Profile {
            name: "test".into(),
            controls: values
                .iter()
                .map(|(name, value)| ((*name).to_owned(), *value))
                .collect(),
        }
    }

    fn names(plan: &Plan) -> Vec<&str> {
        plan.writes.iter().map(|write| write.name.as_str()).collect()
    }

    #[test]
    fn rejects_unsafe_names() {
        assert!(check_name("Video call").is_ok());
        assert!(check_name("").is_err());
        assert!(check_name("../etc").is_err());
        assert!(check_name(".hidden").is_err());
        assert!(check_name(&"x".repeat(41)).is_err());
    }

    #[test]
    fn saves_lists_renames_and_deletes() {
        let directory = std::env::temp_dir().join(format!("c200-profiles-{}", std::process::id()));
        let _ = fs::remove_dir_all(&directory);

        let saved = profile(&[("brightness", 60)]);
        save(&directory, &saved).unwrap();
        assert_eq!(list(&directory), ["test"]);
        assert_eq!(load(&directory, "test").unwrap(), saved);

        rename(&directory, "test", "Desk").unwrap();
        assert_eq!(list(&directory), ["Desk"]);
        assert_eq!(load(&directory, "Desk").unwrap().controls, saved.controls);

        delete(&directory, "Desk").unwrap();
        assert!(list(&directory).is_empty());
        fs::remove_dir_all(&directory).unwrap();
    }

    #[test]
    fn writes_switches_before_manual_values_and_zoom_before_pan() {
        let dump = dump(&[
            ("pan_absolute", "int", 0),
            ("focus_absolute", "int", 300),
            ("focus_automatic_continuous", "bool", 1),
            ("zoom_absolute", "int", 100),
        ]);
        let profile = profile(&[
            ("pan_absolute", 3600),
            ("focus_absolute", 500),
            ("focus_automatic_continuous", 0),
            ("zoom_absolute", 200),
        ]);

        let plan = plan(&profile, &dump);
        assert_eq!(
            names(&plan),
            [
                "focus_automatic_continuous",
                "zoom_absolute",
                "focus_absolute",
                "pan_absolute"
            ]
        );
        assert!(plan.skipped.is_empty());
    }

    #[test]
    fn leaves_manual_values_alone_while_automatic() {
        let dump = dump(&[
            ("focus_absolute", "int", 300),
            ("focus_automatic_continuous", "bool", 1),
        ]);
        let profile = profile(&[("focus_absolute", 500), ("focus_automatic_continuous", 1)]);

        assert!(plan(&profile, &dump).writes.is_empty());
        assert!(!differs(&profile, &dump, |control| control.value));
    }

    #[test]
    fn skips_what_the_camera_cannot_do() {
        let dump = dump(&[("auto_exposure", "choice", 1), ("brightness", "int", 50)]);
        let profile = profile(&[("auto_exposure", 0), ("vertical_screen", 1), ("brightness", 70)]);

        let plan = plan(&profile, &dump);
        assert_eq!(names(&plan), ["brightness"]);
        assert_eq!(plan.skipped, ["Automatic exposure", "Portrait mode"]);
    }

    #[test]
    fn always_writes_controls_that_cannot_be_read_back() {
        let dump = dump(&[("hdr", "bool", 1), ("brightness", "int", 50)]);
        let profile = profile(&[("hdr", 1), ("brightness", 50)]);

        assert_eq!(names(&plan(&profile, &dump)), ["hdr"]);
    }

    #[test]
    fn notices_changes() {
        let dump = dump(&[("brightness", "int", 50)]);
        assert!(!differs(&profile(&[("brightness", 50)]), &dump, |control| {
            control.value
        }));
        assert!(differs(&profile(&[("brightness", 51)]), &dump, |control| control.value));
    }

    #[test]
    fn captures_only_known_values() {
        let dump = dump(&[
            ("brightness", "int", 50),
            ("hdr", "bool", 1),
            ("gamma", "int", 400),
        ]);
        let captured = capture("x", &dump, |control| {
            control.value.filter(|_| control.name != "hdr")
        });
        assert_eq!(captured.controls, profile(&[("brightness", 50)]).controls);
    }
}
