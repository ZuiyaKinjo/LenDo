//! When LenDo breaks, leave a trail: a crash report with what went wrong, and a short startup
//! log that shows how far opening the app got. Both sit in %APPDATA%\LenDo, ready to send.

use std::io::Write;
use std::sync::atomic::{AtomicU32, Ordering};

fn startup_file() -> std::path::PathBuf {
    crate::data::data_dir().join("startup.log")
}

pub fn report_file() -> std::path::PathBuf {
    crate::data::data_dir().join("crash.log")
}

/// Note a step of opening the app. Only the first few frames are logged.
pub fn step(what: &str) {
    let _ = std::fs::create_dir_all(crate::data::data_dir());
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(startup_file()) {
        let _ = writeln!(f, "{} {}", chrono::Local::now().format("%H:%M:%S%.3f"), what);
    }
}

/// Call once per frame: logs the first frames, so a freeze shows where it happened.
pub fn frame_done() {
    static N: AtomicU32 = AtomicU32::new(0);
    let n = N.fetch_add(1, Ordering::Relaxed);
    if n < 3 {
        step(&format!("frame {} drawn", n + 1));
    }
}

static LAST_FAILED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// The previous start never drew its first frame: open more carefully this time.
pub fn last_start_failed() -> bool {
    LAST_FAILED.load(Ordering::Relaxed)
}

/// Start a fresh startup log and catch panics on the main thread.
pub fn install() {
    if let Ok(old) = std::fs::read_to_string(startup_file()) {
        LAST_FAILED.store(!old.contains("frame 1 drawn"), Ordering::Relaxed);
    }
    let _ = std::fs::create_dir_all(crate::data::data_dir());
    let _ = std::fs::write(startup_file(), format!("LenDo {} on {}\n", env!("CARGO_PKG_VERSION"), std::env::consts::OS));
    step("starting");
    std::panic::set_hook(Box::new(|info| {
        let thread = std::thread::current();
        let name = thread.name().unwrap_or("unnamed").to_string();
        let bt = std::backtrace::Backtrace::force_capture();
        let text = format!("LenDo {} crashed at {}\nthread: {}\n{}\n\n{}\n", env!("CARGO_PKG_VERSION"), chrono::Local::now().format("%Y-%m-%d %H:%M:%S"), name, info, bt);
        let _ = std::fs::write(report_file(), &text);
        step(&format!("crash on {name}: {info}"));
        // background work fails quietly; the window itself going down gets a message
        if name == "main" {
            tell(&format!(
                "LenDo ran into a problem and has to close.\n\nA report was saved to:\n{}\n\nPlease send that file (and startup.log next to it) to Zuiya.",
                report_file().display()
            ));
        }
    }));
}

/// A plain message box.
pub fn tell(text: &str) {
    let _ = rfd::MessageDialog::new().set_title("LenDo").set_description(text).set_level(rfd::MessageLevel::Error).set_buttons(rfd::MessageButtons::Ok).show();
}
