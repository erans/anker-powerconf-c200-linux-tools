//! What changes when the program runs inside a Flatpak sandbox.

use std::collections::HashMap;

use zbus::blocking::{Connection, Proxy};
use zbus::zvariant::{OwnedObjectPath, OwnedValue, Value};

const PORTAL: &str = "org.freedesktop.portal.Desktop";
const PORTAL_PATH: &str = "/org/freedesktop/portal/desktop";

/// The application id, when running inside Flatpak.
pub fn app_id() -> Option<String> {
    std::env::var("FLATPAK_ID").ok().filter(|id| !id.is_empty())
}

/// Asks the desktop to start the tray icon at login, or to stop doing so.
///
/// The sandbox cannot write the autostart entry itself, so the background
/// portal does it. Returns what the desktop granted. This waits for the
/// answer, which may involve a question to the user.
pub fn request_autostart(enabled: bool) -> Result<bool, String> {
    autostart(enabled).map_err(|error| format!("Cannot change the login setting: {error}"))
}

fn autostart(enabled: bool) -> zbus::Result<bool> {
    let connection = Connection::session()?;

    // The answer arrives as a signal on an object whose path follows from
    // our bus name and a token; listening first avoids missing it.
    let token = format!("ankerc200{}", std::process::id());
    let sender = connection
        .unique_name()
        .map(|name| name.trim_start_matches(':').replace('.', "_"))
        .unwrap_or_default();
    let request_path = format!("{PORTAL_PATH}/request/{sender}/{token}");
    let request = Proxy::new(
        &connection,
        PORTAL,
        request_path,
        "org.freedesktop.portal.Request",
    )?;
    let mut responses = request.receive_signal("Response")?;

    let mut options: HashMap<&str, Value> = HashMap::new();
    options.insert("handle_token", Value::from(token));
    options.insert(
        "reason",
        Value::from("Show the camera controls in the system tray"),
    );
    options.insert("autostart", Value::from(enabled));
    options.insert("commandline", Value::from(vec!["anker-c200-ui", "--hidden"]));

    let background = Proxy::new(
        &connection,
        PORTAL,
        PORTAL_PATH,
        "org.freedesktop.portal.Background",
    )?;
    let _: OwnedObjectPath = background.call("RequestBackground", &("", options))?;

    let Some(message) = responses.next() else {
        return Err(zbus::Error::Failure("the desktop did not answer".into()));
    };
    let (code, results): (u32, HashMap<String, OwnedValue>) = message.body().deserialize()?;
    if code != 0 {
        return Err(zbus::Error::Failure("the desktop refused the request".into()));
    }
    Ok(results
        .get("autostart")
        .and_then(|value| bool::try_from(value).ok())
        .unwrap_or(false))
}
