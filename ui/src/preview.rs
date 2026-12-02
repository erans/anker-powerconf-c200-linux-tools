//! The live preview: a thread that captures and decodes frames for the window.

use std::io;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use eframe::egui::ColorImage;

use crate::capture::Capture;

const WIDTH: u32 = 1280;
const HEIGHT: u32 = 720;
const FPS: u32 = 30;
/// How long the thread waits for a frame before checking whether to stop.
const WAIT_MS: i32 = 100;
/// With no frame for this long the stream is considered lost.
const STALLED: Duration = Duration::from_secs(3);

#[derive(Default)]
struct Shared {
    /// The newest frame the window has not taken yet.
    frame: Option<ColorImage>,
    fps: f32,
    error: Option<String>,
}

pub struct Preview {
    device: String,
    shared: Arc<Mutex<Shared>>,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Preview {
    /// Starts capturing from `device`; `wake` is called whenever there is news.
    pub fn start(device: &str, wake: impl Fn() + Send + 'static) -> Self {
        let shared = Arc::new(Mutex::new(Shared::default()));
        let stop = Arc::new(AtomicBool::new(false));

        let thread = {
            let (device, shared, stop) = (device.to_owned(), Arc::clone(&shared), Arc::clone(&stop));
            thread::spawn(move || {
                if let Err(error) = run(&device, &shared, &stop, &wake) {
                    shared.lock().unwrap().error = Some(describe(&error));
                    wake();
                }
            })
        };

        Self {
            device: device.to_owned(),
            shared,
            stop,
            thread: Some(thread),
        }
    }

    pub fn device(&self) -> &str {
        &self.device
    }

    pub fn take_frame(&self) -> Option<ColorImage> {
        self.shared.lock().unwrap().frame.take()
    }

    pub fn fps(&self) -> f32 {
        self.shared.lock().unwrap().fps
    }

    pub fn error(&self) -> Option<String> {
        self.shared.lock().unwrap().error.clone()
    }
}

impl Drop for Preview {
    /// Stops the thread and waits for it, so the camera is free on return.
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

fn run(device: &str, shared: &Mutex<Shared>, stop: &AtomicBool, wake: &dyn Fn()) -> io::Result<()> {
    let mut capture = Capture::start(device, WIDTH, HEIGHT, FPS)?;

    let mut last_frame = Instant::now();
    let mut counted_since = Instant::now();
    let mut counted = 0u32;

    while !stop.load(Ordering::Relaxed) {
        let mut decoded = None;
        let arrived = capture.next_frame(WAIT_MS, |data| decoded = decode(data))?;

        if !arrived {
            if last_frame.elapsed() > STALLED {
                return Err(io::Error::new(
                    io::ErrorKind::TimedOut,
                    "the camera sends no video",
                ));
            }
            continue;
        }
        last_frame = Instant::now();

        // A damaged frame is skipped: the next one replaces it.
        let Some(image) = decoded else { continue };

        counted += 1;
        let elapsed = counted_since.elapsed();
        let mut state = shared.lock().unwrap();
        if elapsed >= Duration::from_secs(1) {
            state.fps = counted as f32 / elapsed.as_secs_f32();
            counted = 0;
            counted_since = Instant::now();
        }
        state.frame = Some(image);
        drop(state);
        wake();
    }
    Ok(())
}

fn decode(data: &[u8]) -> Option<ColorImage> {
    let picture = image::load_from_memory_with_format(data, image::ImageFormat::Jpeg).ok()?;
    let picture = picture.into_rgb8();
    let size = [picture.width() as usize, picture.height() as usize];
    Some(ColorImage::from_rgb(size, picture.as_raw()))
}

fn describe(error: &io::Error) -> String {
    match error.raw_os_error() {
        Some(libc::EBUSY) => "The camera is in use by another application.".into(),
        Some(libc::ENODEV) => "The camera was disconnected.".into(),
        Some(libc::EACCES) => "No permission to open the camera.".into(),
        _ => format!("Cannot show the video: {error}."),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_a_jpeg_frame() {
        let picture = image::RgbImage::from_pixel(16, 8, image::Rgb([200, 40, 40]));
        let mut data = Vec::new();
        picture
            .write_to(&mut std::io::Cursor::new(&mut data), image::ImageFormat::Jpeg)
            .unwrap();

        let frame = decode(&data).unwrap();
        assert_eq!(frame.resolution(), [16, 8]);
    }

    #[test]
    fn skips_a_damaged_frame() {
        assert!(decode(b"not a picture").is_none());
    }

    #[test]
    fn explains_a_busy_camera() {
        let error = io::Error::from_raw_os_error(libc::EBUSY);
        assert!(describe(&error).contains("in use"));
    }
}
