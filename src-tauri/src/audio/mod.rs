mod capture;
#[cfg(target_os = "macos")]
mod macos_loopback;

pub use capture::{AudioCapture, AudioSegment, CaptureStatus};
