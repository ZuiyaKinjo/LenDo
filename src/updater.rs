//! Updates from GitHub Releases.
//!
//! On start (and from Settings) LenDo asks GitHub for the latest release. If it is newer,
//! the sidebar offers it. "Update" downloads the release's setup.exe, closes LenDo and
//! runs the installer silently; the installer replaces the program and opens it again.
//! Your data in %APPDATA%\LenDo is never touched by an update.

use eframe::egui;
use std::io::{Read, Write};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

pub const REPO: &str = "ZuiyaKinjo/LenDo";
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Clone, Debug)]
pub enum State {
    Idle,
    Checking,
    UpToDate,
    Available { version: String, url: String, notes: String },
    Downloading { version: String, progress: f32 },
    /// installer downloaded and ready to run
    Ready(PathBuf),
    Error(String),
}

#[derive(Clone)]
pub struct Updater {
    state: Arc<Mutex<State>>,
}

impl Default for Updater {
    fn default() -> Self {
        Self { state: Arc::new(Mutex::new(State::Idle)) }
    }
}

fn agent() -> ureq::Agent {
    ureq::AgentBuilder::new().timeout_connect(std::time::Duration::from_secs(10)).user_agent("LenDo-updater").build()
}

fn newer(remote: &str, local: &str) -> bool {
    let clean = |s: &str| s.trim().trim_start_matches('v').to_string();
    match (semver::Version::parse(&clean(remote)), semver::Version::parse(&clean(local))) {
        (Ok(r), Ok(l)) => r > l,
        _ => false,
    }
}

impl Updater {
    pub fn state(&self) -> State {
        self.state.lock().map(|s| s.clone()).unwrap_or(State::Idle)
    }

    fn set(&self, s: State) {
        if let Ok(mut g) = self.state.lock() {
            *g = s;
        }
    }

    pub fn busy(&self) -> bool {
        matches!(self.state(), State::Checking | State::Downloading { .. })
    }

    /// Ask GitHub for the latest release in the background.
    pub fn check(&self, ctx: &egui::Context) {
        if self.busy() {
            return;
        }
        self.set(State::Checking);
        let me = self.clone();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let url = format!("https://api.github.com/repos/{REPO}/releases/latest");
            let result = agent().get(&url).set("Accept", "application/vnd.github+json").call();
            let next = match result {
                Ok(resp) => match resp.into_json::<serde_json::Value>() {
                    Ok(v) => {
                        let tag = v["tag_name"].as_str().unwrap_or_default().to_string();
                        let notes = v["body"].as_str().unwrap_or_default().to_string();
                        let asset = v["assets"].as_array().and_then(|a| {
                            a.iter().find(|x| x["name"].as_str().is_some_and(|n| n.to_lowercase().ends_with("setup.exe"))).and_then(|x| x["browser_download_url"].as_str().map(String::from))
                        });
                        match asset {
                            Some(url) if newer(&tag, VERSION) => State::Available { version: tag.trim_start_matches('v').to_string(), url, notes },
                            _ => State::UpToDate,
                        }
                    }
                    Err(e) => State::Error(format!("Could not read the release info: {e}")),
                },
                // no releases yet
                Err(ureq::Error::Status(404, _)) => State::UpToDate,
                Err(e) => State::Error(format!("Could not reach GitHub: {e}")),
            };
            me.set(next);
            ctx.request_repaint();
        });
    }

    /// Download the installer for the available version.
    pub fn download(&self, ctx: &egui::Context) {
        let State::Available { version, url, .. } = self.state() else { return };
        self.set(State::Downloading { version: version.clone(), progress: 0.0 });
        let me = self.clone();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let run = || -> Result<PathBuf, String> {
                let resp = agent().get(&url).call().map_err(|e| e.to_string())?;
                let total: f32 = resp.header("Content-Length").and_then(|v| v.parse().ok()).unwrap_or(0.0);
                let dir = std::env::temp_dir().join("LenDo-update");
                std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
                let path = dir.join(format!("LenDo-{version}-setup.exe"));
                let mut file = std::fs::File::create(&path).map_err(|e| e.to_string())?;
                let mut reader = resp.into_reader();
                let mut buf = [0u8; 64 * 1024];
                let mut got = 0f32;
                loop {
                    let n = reader.read(&mut buf).map_err(|e| e.to_string())?;
                    if n == 0 {
                        break;
                    }
                    file.write_all(&buf[..n]).map_err(|e| e.to_string())?;
                    got += n as f32;
                    if total > 0.0 {
                        me.set(State::Downloading { version: version.clone(), progress: got / total });
                        ctx.request_repaint();
                    }
                }
                Ok(path)
            };
            match run() {
                Ok(p) => me.set(State::Ready(p)),
                Err(e) => me.set(State::Error(format!("Download failed: {e}"))),
            }
            ctx.request_repaint();
        });
    }

    /// Start the installer silently. The caller saves and closes LenDo right after.
    pub fn launch_installer(path: &PathBuf) -> bool {
        std::process::Command::new(path).arg("/S").arg("/UPDATE").spawn().is_ok()
    }
}
