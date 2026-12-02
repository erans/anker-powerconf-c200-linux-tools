//! Talks to the camera through the command-line tool, on a worker thread so
//! the interface never waits on the device.

use std::collections::HashMap;
use std::path::PathBuf;
use std::process::Command;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::time::Duration;

use serde::{Deserialize, Deserializer};

const CLI_NAME: &str = "anker-powerconf-c200-linux-tools";
const POLL_INTERVAL: Duration = Duration::from_secs(2);

#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct Device {
    pub path: String,
    pub name: String,
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct Choice {
    pub value: i32,
    pub label: String,
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum ControlType {
    Bool,
    Int,
    Choice,
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct Control {
    pub name: String,
    pub source: String,
    #[serde(rename = "type")]
    pub kind: ControlType,
    pub available: bool,
    #[serde(default, deserialize_with = "number_or_bool")]
    pub value: Option<i32>,
    pub min: Option<i32>,
    pub max: Option<i32>,
    pub step: Option<i32>,
    #[serde(default, deserialize_with = "number_or_bool")]
    pub default: Option<i32>,
    #[serde(default)]
    pub inactive: bool,
    #[serde(default)]
    pub choices: Vec<Choice>,
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct Dump {
    pub device: String,
    pub controls: Vec<Control>,
}

impl Dump {
    pub fn control(&self, name: &str) -> Option<&Control> {
        self.controls.iter().find(|control| control.name == name)
    }
}

/// The tool prints booleans as `true`/`false` and everything else as integers.
fn number_or_bool<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<i32>, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Raw {
        Bool(bool),
        Number(i32),
    }

    Ok(Option::<Raw>::deserialize(deserializer)?.map(|raw| match raw {
        Raw::Bool(value) => i32::from(value),
        Raw::Number(value) => value,
    }))
}

#[derive(Clone, Debug)]
pub struct Write {
    pub name: String,
    pub value: i32,
    pub is_bool: bool,
}

pub enum Request {
    SelectDevice(String),
    Set(Write),
}

pub enum Event {
    Devices(Vec<Device>),
    /// The camera state, plus the writes that were sent just before reading it.
    State {
        dump: Dump,
        applied: Vec<Write>,
    },
    NoCamera,
    Error(String),
}

/// Looks for the tool next to this program, then in the source tree's build
/// directory, and finally leaves it to `PATH`.
fn find_cli() -> PathBuf {
    if let Some(path) = std::env::var_os("C200_CLI") {
        return PathBuf::from(path);
    }

    if let Ok(exe) = std::env::current_exe() {
        for dir in exe.ancestors().skip(1) {
            for candidate in [dir.join(CLI_NAME), dir.join("build").join(CLI_NAME)] {
                if candidate.is_file() {
                    return candidate;
                }
            }
        }
    }

    PathBuf::from(CLI_NAME)
}

struct Cli {
    path: PathBuf,
}

impl Cli {
    fn run(&self, args: &[&str]) -> Result<String, String> {
        let output = Command::new(&self.path)
            .args(args)
            .output()
            .map_err(|error| format!("cannot run {}: {error}", self.path.display()))?;

        if output.status.success() {
            Ok(String::from_utf8_lossy(&output.stdout).into_owned())
        } else {
            Err(String::from_utf8_lossy(&output.stderr).trim().to_owned())
        }
    }

    fn json<T: for<'de> Deserialize<'de>>(&self, args: &[&str]) -> Result<T, String> {
        let text = self.run(args)?;
        serde_json::from_str(&text).map_err(|error| format!("unexpected output from the tool: {error}"))
    }

    fn devices(&self) -> Result<Vec<Device>, String> {
        self.json(&["--json", "list-devices"])
    }

    fn dump(&self, device: &str) -> Result<Dump, String> {
        self.json(&["--device", device, "dump"])
    }

    fn set(&self, device: &str, write: &Write) -> Result<Dump, String> {
        let value = if write.is_bool {
            if write.value != 0 { "on" } else { "off" }.to_owned()
        } else {
            write.value.to_string()
        };
        self.json(&["--device", device, "--json", "set", &write.name, &value])
    }
}

/// Applies a profile without a window: reads the camera, sends the writes
/// and returns the labels of the settings that had to be skipped.
pub fn apply_profile(
    profile: &crate::profiles::Profile,
    device: Option<&str>,
) -> Result<Vec<String>, String> {
    let cli = Cli { path: find_cli() };
    let device = match device {
        Some(device) => device.to_owned(),
        None => cli
            .devices()?
            .into_iter()
            .next()
            .map(|device| device.path)
            .ok_or("no camera connected")?,
    };

    let plan = crate::profiles::plan(profile, &cli.dump(&device)?);
    for write in &plan.writes {
        cli.set(&device, write)?;
    }
    Ok(plan.skipped)
}

/// The first camera connected, if any.
pub fn first_camera() -> Option<String> {
    let cli = Cli { path: find_cli() };
    cli.devices().ok()?.into_iter().next().map(|device| device.path)
}

/// Writes one integer control on the first camera, without a window.
pub fn write_now(name: &str, value: i32) -> Result<(), String> {
    let cli = Cli { path: find_cli() };
    let device = first_camera().ok_or("no camera connected")?;
    let write = Write {
        name: name.to_owned(),
        value,
        is_bool: false,
    };
    cli.set(&device, &write).map(|_| ())
}

pub struct Backend {
    requests: Sender<Request>,
    pub events: Receiver<Event>,
}

impl Backend {
    /// `wake` is called after every event so the interface can repaint.
    pub fn start(wake: impl Fn() + Send + 'static) -> Self {
        let (request_tx, request_rx) = mpsc::channel();
        let (event_tx, event_rx) = mpsc::channel();

        std::thread::Builder::new()
            .name("c200-backend".into())
            .spawn(move || worker(&request_rx, &event_tx, &wake))
            .expect("failed to start the backend thread");

        Self {
            requests: request_tx,
            events: event_rx,
        }
    }

    pub fn send(&self, request: Request) {
        // The worker only stops when the application is closing.
        let _ = self.requests.send(request);
    }
}

fn worker(requests: &Receiver<Request>, events: &Sender<Event>, wake: &dyn Fn()) {
    let cli = Cli { path: find_cli() };
    let mut selected: Option<String> = None;
    let mut known_devices: Option<Vec<Device>> = None;
    let mut first_pass = true;

    loop {
        let mut pending = Vec::new();
        if first_pass {
            first_pass = false;
        } else {
            match requests.recv_timeout(POLL_INTERVAL) {
                Ok(request) => pending.push(request),
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return,
            }
        }
        pending.extend(requests.try_iter());

        // While a slider is dragged many writes queue up for the same control:
        // only the latest one matters.
        let mut writes: Vec<Write> = Vec::new();
        let mut positions: HashMap<String, usize> = HashMap::new();
        for request in pending {
            match request {
                Request::SelectDevice(path) => selected = Some(path),
                Request::Set(write) => {
                    if let Some(&index) = positions.get(&write.name) {
                        writes[index] = write;
                    } else {
                        positions.insert(write.name.clone(), writes.len());
                        writes.push(write);
                    }
                }
            }
        }

        let send = |event| {
            let delivered = events.send(event).is_ok();
            wake();
            delivered
        };

        let devices = match cli.devices() {
            Ok(devices) => devices,
            Err(error) => {
                if !send(Event::Error(error)) {
                    return;
                }
                continue;
            }
        };

        if selected
            .as_ref()
            .is_none_or(|path| devices.iter().all(|device| &device.path != path))
        {
            selected = devices.first().map(|device| device.path.clone());
        }

        if known_devices.as_ref() != Some(&devices) {
            known_devices = Some(devices.clone());
            if !send(Event::Devices(devices)) {
                return;
            }
        }

        let Some(device) = selected.clone() else {
            if !send(Event::NoCamera) {
                return;
            }
            continue;
        };

        let mut applied = Vec::new();
        for write in writes {
            match cli.set(&device, &write) {
                Ok(_) => applied.push(write),
                Err(error) => {
                    if !send(Event::Error(error)) {
                        return;
                    }
                }
            }
        }

        // Some vendor controls report the new value only on a later read, so
        // the state is always read again after the writes.
        let event = match cli.dump(&device) {
            Ok(dump) => Event::State { dump, applied },
            Err(error) => Event::Error(error),
        };
        if !send(event) {
            return;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_a_dump() {
        let text = r#"{"device":"/dev/video0","controls":[
            {"name":"hdr","source":"vendor","type":"bool","description":"x","available":true,"value":true},
            {"name":"vertical_screen","source":"vendor","type":"bool","description":"x","available":false},
            {"name":"zoom_absolute","source":"v4l2","type":"int","description":"x","available":true,
             "value":100,"min":100,"max":400,"step":1,"default":100,"inactive":false},
            {"name":"fov","source":"vendor","type":"choice","description":"x","available":true,"value":95,
             "choices":[{"value":65,"label":"narrow"}]}]}"#;
        let dump: Dump = serde_json::from_str(text).unwrap();

        assert_eq!(dump.control("hdr").unwrap().value, Some(1));
        assert!(!dump.control("vertical_screen").unwrap().available);
        assert_eq!(dump.control("vertical_screen").unwrap().value, None);

        let zoom = dump.control("zoom_absolute").unwrap();
        assert_eq!(
            (zoom.min, zoom.max, zoom.default),
            (Some(100), Some(400), Some(100))
        );
        assert_eq!(zoom.kind, ControlType::Int);

        assert_eq!(dump.control("fov").unwrap().choices[0].label, "narrow");
        assert!(dump.control("missing").is_none());
    }
}
