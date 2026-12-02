//! Your LenDo account: sign in with a 6-digit email code, stay signed in, and keep a profile
//! (display name, picture) that others see on shared boards.
//!
//! The server address comes from the LenDo website (`/api/config`), so the app never has keys
//! built in. Everything is cached in `%APPDATA%\LenDo\account.json`, so LenDo still opens offline
//! once you have signed in.

use crate::data::data_dir;
use eframe::egui::{self, ColorImage, TextureHandle, TextureOptions};
use serde::{Deserialize, Serialize};
use std::sync::{Arc, Mutex};

const CONFIG_URL: &str = "https://lendo-web-delta.vercel.app/api/config";

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct Server {
    pub url: String,
    #[serde(rename = "anonKey")]
    pub anon_key: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct Session {
    pub access_token: String,
    pub refresh_token: String,
    /// unix seconds
    pub expires_at: i64,
    pub user_id: String,
    pub email: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct Profile {
    pub display_name: String,
    pub avatar_url: Option<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
struct Saved {
    server: Option<Server>,
    session: Option<Session>,
    profile: Option<Profile>,
}

/// Where the sign-in screen is.
#[derive(Clone, Debug, PartialEq)]
pub enum Step {
    /// ask for the email
    Email,
    /// a code was sent to this email
    Code(String),
    /// signed in but no display name yet
    Name,
    /// all set
    Ready,
}

#[derive(Default)]
struct Inner {
    saved: Saved,
    busy: bool,
    error: Option<String>,
    code_for: Option<String>,
    /// LenDo could not reach the server at start
    offline: bool,
    avatar_bytes: Option<Vec<u8>>,
    avatar_dirty: bool,
}

#[derive(Clone, Default)]
pub struct Account {
    inner: Arc<Mutex<Inner>>,
    avatar: Arc<Mutex<Option<TextureHandle>>>,
}

fn file() -> std::path::PathBuf {
    data_dir().join("account.json")
}

fn avatar_file() -> std::path::PathBuf {
    data_dir().join("avatar.jpg")
}

fn now() -> i64 {
    chrono::Utc::now().timestamp()
}

fn agent() -> ureq::Agent {
    ureq::AgentBuilder::new().timeout_connect(std::time::Duration::from_secs(10)).timeout(std::time::Duration::from_secs(30)).user_agent("LenDo").build()
}

/// Turn a server error into a sentence for people.
fn explain(e: ureq::Error) -> String {
    match e {
        ureq::Error::Status(code, resp) => {
            let body: serde_json::Value = resp.into_json().unwrap_or_default();
            let msg = ["msg", "error_description", "message", "error"].iter().find_map(|k| body[*k].as_str()).unwrap_or("").to_string();
            let lower = msg.to_lowercase();
            if lower.contains("rate limit") {
                crate::i18n::tr("Too many sign-in emails were sent in the last hour. Please try again a bit later.").to_string()
            } else if lower.contains("expired") || lower.contains("invalid") || code == 403 {
                crate::i18n::tr("That code did not work. Check it or ask for a new one.").to_string()
            } else if msg.is_empty() {
                format!("{} ({code})", crate::i18n::tr("The server said no"))
            } else {
                msg
            }
        }
        ureq::Error::Transport(_) => crate::i18n::tr("Can't reach LenDo's server. Check your internet connection.").to_string(),
    }
}

impl Account {
    pub fn load(ctx: &egui::Context) -> Self {
        let saved: Saved = std::fs::read_to_string(file()).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
        let me = Self { inner: Arc::new(Mutex::new(Inner { saved, ..Default::default() })), avatar: Default::default() };
        if let Ok(bytes) = std::fs::read(avatar_file()) {
            me.set_avatar_bytes(ctx, bytes);
        }
        me.start(ctx);
        me
    }

    fn with<R>(&self, f: impl FnOnce(&mut Inner) -> R) -> R {
        let mut g = self.inner.lock().unwrap_or_else(|p| p.into_inner());
        f(&mut g)
    }

    fn persist(&self) {
        let json = self.with(|i| serde_json::to_string_pretty(&i.saved).unwrap_or_default());
        let _ = std::fs::create_dir_all(data_dir());
        let tmp = file().with_extension("json.tmp");
        if std::fs::write(&tmp, json).is_ok() {
            let _ = std::fs::rename(&tmp, file());
        }
    }

    pub fn step(&self) -> Step {
        self.with(|i| match (&i.saved.session, &i.saved.profile, &i.code_for) {
            (Some(_), Some(p), _) if !p.display_name.trim().is_empty() => Step::Ready,
            (Some(_), _, _) => Step::Name,
            (None, _, Some(e)) => Step::Code(e.clone()),
            _ => Step::Email,
        })
    }
    pub fn busy(&self) -> bool {
        self.with(|i| i.busy)
    }
    pub fn error(&self) -> Option<String> {
        self.with(|i| i.error.clone())
    }
    pub fn clear_error(&self) {
        self.with(|i| i.error = None);
    }
    pub fn offline(&self) -> bool {
        self.with(|i| i.offline)
    }
    pub fn email(&self) -> String {
        self.with(|i| i.saved.session.as_ref().map(|s| s.email.clone()).unwrap_or_default())
    }
    pub fn user_id(&self) -> String {
        self.with(|i| i.saved.session.as_ref().map(|s| s.user_id.clone()).unwrap_or_default())
    }
    pub fn name(&self) -> String {
        self.with(|i| i.saved.profile.as_ref().map(|p| p.display_name.clone()).unwrap_or_default())
    }
    pub fn avatar(&self) -> Option<TextureHandle> {
        self.avatar.lock().ok().and_then(|a| a.clone())
    }
    pub fn back_to_email(&self) {
        self.with(|i| {
            i.code_for = None;
            i.error = None;
        });
    }

    /// Fetch the server address, refresh the session and the profile, all in the background.
    fn start(&self, ctx: &egui::Context) {
        let me = self.clone();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            match agent().get(CONFIG_URL).call().and_then(|r| Ok(r.into_json::<Server>()?)) {
                Ok(s) if !s.url.is_empty() && !s.anon_key.is_empty() => me.with(|i| i.saved.server = Some(s)),
                _ => me.with(|i| i.offline = true),
            }
            if me.with(|i| i.saved.session.is_some()) {
                me.refresh_now();
                me.fetch_profile(&ctx);
            }
            me.persist();
            ctx.request_repaint();
        });
    }

    fn server(&self) -> Result<Server, String> {
        self.with(|i| i.saved.server.clone()).ok_or_else(|| crate::i18n::tr("Can't reach LenDo's server. Check your internet connection.").to_string())
    }

    fn run(&self, ctx: &egui::Context, job: impl FnOnce(&Account) -> Result<(), String> + Send + 'static) {
        if self.busy() {
            return;
        }
        self.with(|i| {
            i.busy = true;
            i.error = None;
        });
        let me = self.clone();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            // the server address may still be loading on a cold start
            if me.with(|i| i.saved.server.is_none()) {
                if let Ok(s) = agent().get(CONFIG_URL).call().and_then(|r| Ok(r.into_json::<Server>()?)) {
                    me.with(|i| {
                        i.saved.server = Some(s);
                        i.offline = false;
                    });
                }
            }
            let result = job(&me);
            me.with(|i| {
                i.busy = false;
                if let Err(e) = result {
                    i.error = Some(e);
                }
            });
            me.persist();
            ctx.request_repaint();
        });
    }

    /// Email a 6-digit code. New emails get an account automatically.
    pub fn send_code(&self, ctx: &egui::Context, email: String) {
        let email = email.trim().to_lowercase();
        if !email.contains('@') {
            self.with(|i| i.error = Some(crate::i18n::tr("Enter your email address").to_string()));
            return;
        }
        self.run(ctx, move |me| {
            let s = me.server()?;
            agent()
                .post(&format!("{}/auth/v1/otp", s.url))
                .set("apikey", &s.anon_key)
                .send_json(serde_json::json!({ "email": email, "create_user": true }))
                .map_err(explain)?;
            me.with(|i| i.code_for = Some(email));
            Ok(())
        });
    }

    pub fn verify(&self, ctx: &egui::Context, code: String) {
        let Some(email) = self.with(|i| i.code_for.clone()) else { return };
        let code: String = code.chars().filter(|c| c.is_ascii_digit()).collect();
        let ctx2 = ctx.clone();
        self.run(ctx, move |me| {
            let s = me.server()?;
            let v: serde_json::Value = agent()
                .post(&format!("{}/auth/v1/verify", s.url))
                .set("apikey", &s.anon_key)
                .send_json(serde_json::json!({ "type": "email", "email": email, "token": code }))
                .map_err(explain)?
                .into_json()
                .map_err(|e| e.to_string())?;
            me.take_session(&v, &email)?;
            me.with(|i| i.code_for = None);
            me.fetch_profile(&ctx2);
            Ok(())
        });
    }

    fn take_session(&self, v: &serde_json::Value, email: &str) -> Result<(), String> {
        let access = v["access_token"].as_str().ok_or("No session in the reply")?.to_string();
        let refresh = v["refresh_token"].as_str().unwrap_or_default().to_string();
        let expires_at = v["expires_at"].as_i64().unwrap_or_else(|| now() + v["expires_in"].as_i64().unwrap_or(3600));
        let user_id = v["user"]["id"].as_str().unwrap_or_default().to_string();
        let email = v["user"]["email"].as_str().unwrap_or(email).to_string();
        self.with(|i| i.saved.session = Some(Session { access_token: access, refresh_token: refresh, expires_at, user_id, email }));
        Ok(())
    }

    /// Swap the refresh token for a fresh session. A rejected token signs you out.
    fn refresh_now(&self) {
        let (Ok(s), Some(sess)) = (self.server(), self.with(|i| i.saved.session.clone())) else { return };
        match agent()
            .post(&format!("{}/auth/v1/token?grant_type=refresh_token", s.url))
            .set("apikey", &s.anon_key)
            .send_json(serde_json::json!({ "refresh_token": sess.refresh_token }))
        {
            Ok(r) => {
                if let Ok(v) = r.into_json::<serde_json::Value>() {
                    let _ = self.take_session(&v, &sess.email);
                }
            }
            Err(ureq::Error::Status(400 | 401 | 403, _)) => {
                // the session was revoked or is too old: sign in again
                self.with(|i| {
                    i.saved.session = None;
                    i.error = Some(crate::i18n::tr("Please sign in again").to_string());
                });
            }
            Err(_) => self.with(|i| i.offline = true),
        }
    }

    /// Call every frame: refreshes the session a few minutes before it runs out.
    pub fn tick(&self) {
        let due = self.with(|i| !i.busy && i.saved.session.as_ref().is_some_and(|s| s.expires_at - now() < 300));
        if due {
            self.with(|i| i.busy = true);
            let me = self.clone();
            std::thread::spawn(move || {
                me.refresh_now();
                me.with(|i| i.busy = false);
                me.persist();
            });
        }
    }

    /// The headers for calls made as you.
    pub fn auth(&self) -> Option<(Server, String)> {
        let s = self.with(|i| i.saved.server.clone())?;
        let t = self.with(|i| i.saved.session.as_ref().map(|s| s.access_token.clone()))?;
        Some((s, t))
    }

    fn fetch_profile(&self, ctx: &egui::Context) {
        let Some((s, token)) = self.auth() else { return };
        let uid = self.with(|i| i.saved.session.as_ref().map(|s| s.user_id.clone())).unwrap_or_default();
        let r = agent()
            .get(&format!("{}/rest/v1/profiles?id=eq.{uid}&select=display_name,avatar_url", s.url))
            .set("apikey", &s.anon_key)
            .set("Authorization", &format!("Bearer {token}"))
            .call();
        if let Ok(r) = r {
            if let Ok(rows) = r.into_json::<Vec<Profile>>() {
                let p = rows.into_iter().next().unwrap_or_default();
                let url = p.avatar_url.clone();
                self.with(|i| i.saved.profile = Some(p));
                if let Some(url) = url {
                    if let Ok(resp) = agent().get(&url).call() {
                        let mut bytes = vec![];
                        if std::io::Read::read_to_end(&mut resp.into_reader(), &mut bytes).is_ok() && !bytes.is_empty() {
                            let _ = std::fs::write(avatar_file(), &bytes);
                            self.with(|i| {
                                i.avatar_bytes = Some(bytes);
                                i.avatar_dirty = true;
                            });
                        }
                    }
                }
            }
        }
        ctx.request_repaint();
    }

    /// Upload textures made on worker threads. Call once per frame.
    pub fn sync_avatar(&self, ctx: &egui::Context) {
        let bytes = self.with(|i| if i.avatar_dirty { i.avatar_dirty = false; i.avatar_bytes.take() } else { None });
        if let Some(b) = bytes {
            self.set_avatar_bytes(ctx, b);
        }
    }

    fn set_avatar_bytes(&self, ctx: &egui::Context, bytes: Vec<u8>) {
        if let Ok(img) = image::load_from_memory(&bytes) {
            let img = img.thumbnail(256, 256).to_rgba8();
            let ci = ColorImage::from_rgba_unmultiplied([img.width() as usize, img.height() as usize], img.as_raw());
            if let Ok(mut a) = self.avatar.lock() {
                *a = Some(ctx.load_texture("my-avatar", ci, TextureOptions::LINEAR));
            }
        }
    }

    /// Change the display name shown to clients and colleagues.
    pub fn set_name(&self, ctx: &egui::Context, name: String) {
        let name = name.trim().chars().take(40).collect::<String>();
        if name.is_empty() {
            return;
        }
        self.run(ctx, move |me| {
            let (s, token) = me.auth().ok_or("Not signed in")?;
            let uid = me.with(|i| i.saved.session.as_ref().map(|s| s.user_id.clone())).unwrap_or_default();
            agent()
                .request("PATCH", &format!("{}/rest/v1/profiles?id=eq.{uid}", s.url))
                .set("apikey", &s.anon_key)
                .set("Authorization", &format!("Bearer {token}"))
                .set("Prefer", "return=minimal")
                .send_json(serde_json::json!({ "display_name": name }))
                .map_err(explain)?;
            me.with(|i| i.saved.profile.get_or_insert_with(Default::default).display_name = name);
            Ok(())
        });
    }

    /// Pick a picture, shrink it to 256 px and upload it as your profile picture.
    pub fn set_avatar_from(&self, ctx: &egui::Context, path: std::path::PathBuf) {
        let ctx2 = ctx.clone();
        self.run(ctx, move |me| {
            let img = image::open(&path).map_err(|e| e.to_string())?;
            // square crop from the middle, then 256 px
            let side = img.width().min(img.height());
            let img = img.crop_imm((img.width() - side) / 2, (img.height() - side) / 2, side, side).resize_exact(256, 256, image::imageops::FilterType::Lanczos3);
            let mut bytes = vec![];
            image::codecs::jpeg::JpegEncoder::new_with_quality(&mut bytes, 88).encode_image(&img.to_rgb8()).map_err(|e| e.to_string())?;
            let (s, token) = me.auth().ok_or("Not signed in")?;
            let uid = me.with(|i| i.saved.session.as_ref().map(|s| s.user_id.clone())).unwrap_or_default();
            agent()
                .post(&format!("{}/storage/v1/object/avatars/{uid}.jpg", s.url))
                .set("apikey", &s.anon_key)
                .set("Authorization", &format!("Bearer {token}"))
                .set("Content-Type", "image/jpeg")
                .set("x-upsert", "true")
                .send_bytes(&bytes)
                .map_err(explain)?;
            // a new address each time so everyone's cached copy updates
            let url = format!("{}/storage/v1/object/public/avatars/{uid}.jpg?v={}", s.url, now());
            agent()
                .request("PATCH", &format!("{}/rest/v1/profiles?id=eq.{uid}", s.url))
                .set("apikey", &s.anon_key)
                .set("Authorization", &format!("Bearer {token}"))
                .set("Prefer", "return=minimal")
                .send_json(serde_json::json!({ "avatar_url": url }))
                .map_err(explain)?;
            let _ = std::fs::write(avatar_file(), &bytes);
            me.with(|i| {
                i.saved.profile.get_or_insert_with(Default::default).avatar_url = Some(url);
                i.avatar_bytes = Some(bytes);
                i.avatar_dirty = true;
            });
            ctx2.request_repaint();
            Ok(())
        });
    }

    pub fn sign_out(&self) {
        if let Some((s, token)) = self.auth() {
            std::thread::spawn(move || {
                let _ = agent().post(&format!("{}/auth/v1/logout", s.url)).set("apikey", &s.anon_key).set("Authorization", &format!("Bearer {token}")).call();
            });
        }
        self.with(|i| {
            i.saved.session = None;
            i.saved.profile = None;
            i.code_for = None;
            i.error = None;
        });
        let _ = std::fs::remove_file(avatar_file());
        if let Ok(mut a) = self.avatar.lock() {
            *a = None;
        }
        self.persist();
    }
}
