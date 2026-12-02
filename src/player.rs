//! Plays video, audio and YouTube inside LenDo.
//!
//! A small Edge WebView2 window sits exactly over the Library's preview area. Local files open
//! straight in it (the built-in media player), YouTube runs in its embed player. The window
//! exists only while something is shown; closing the preview stops playback.

use crate::data::data_dir;
use eframe::egui;
use std::borrow::Cow;
use wry::dpi::{LogicalPosition, LogicalSize};
use wry::http::{Request, Response};
use wry::{Rect, WebContext, WebView, WebViewBuilder};

#[derive(Default)]
pub struct Player {
    context: Option<WebContext>,
    view: Option<WebView>,
    url: String,
    bounds: Option<egui::Rect>,
    pub error: Option<String>,
}

fn rect(r: egui::Rect) -> Rect {
    Rect { position: LogicalPosition::new(r.left() as f64, r.top() as f64).into(), size: LogicalSize::new(r.width().max(1.0) as f64, r.height().max(1.0) as f64).into() }
}

/// The one file the player may read: whatever is being watched right now.
static ALLOWED: std::sync::Mutex<Option<std::path::PathBuf>> = std::sync::Mutex::new(None);

fn mime(path: &std::path::Path) -> &'static str {
    match path.extension().map(|e| e.to_string_lossy().to_lowercase()).as_deref() {
        Some("mp4" | "m4v") => "video/mp4",
        Some("mov") => "video/quicktime",
        Some("webm") => "video/webm",
        Some("mkv") => "video/x-matroska",
        Some("avi") => "video/x-msvideo",
        Some("mp3") => "audio/mpeg",
        Some("wav") => "audio/wav",
        Some("ogg" | "opus") => "audio/ogg",
        Some("flac") => "audio/flac",
        Some("m4a" | "aac") => "audio/mp4",
        _ => "application/octet-stream",
    }
}

fn empty(code: u16) -> Response<Cow<'static, [u8]>> {
    Response::builder().status(code).body(Cow::Borrowed(&b""[..])).unwrap_or_else(|_| Response::new(Cow::Borrowed(&b""[..])))
}

/// Pieces of the file being watched, so seeking works on big videos without reading all of it.
fn serve_file(req: &Request<Vec<u8>>) -> Response<Cow<'static, [u8]>> {
    use std::io::{Read, Seek, SeekFrom};
    let Some(path) = ALLOWED.lock().ok().and_then(|a| a.clone()) else { return empty(404) };
    let Ok(mut f) = std::fs::File::open(&path) else { return empty(404) };
    let len = f.metadata().map(|m| m.len()).unwrap_or(0);
    let range = req.headers().get("range").and_then(|v| v.to_str().ok()).unwrap_or("bytes=0-");
    let spec = range.trim_start_matches("bytes=");
    let (a, b) = spec.split_once('-').unwrap_or(("0", ""));
    let start: u64 = a.parse().unwrap_or(0).min(len.saturating_sub(1));
    let end: u64 = b.parse().unwrap_or(len.saturating_sub(1)).min(len.saturating_sub(1)).min(start + 4 * 1024 * 1024 - 1);
    let mut buf = vec![0u8; (end + 1 - start) as usize];
    if f.seek(SeekFrom::Start(start)).is_err() || f.read_exact(&mut buf).is_err() {
        return empty(416);
    }
    Response::builder()
        .status(206)
        .header("Content-Type", mime(&path))
        .header("Accept-Ranges", "bytes")
        .header("Content-Range", format!("bytes {start}-{end}/{len}"))
        .header("Content-Length", buf.len().to_string())
        .body(Cow::Owned(buf))
        .unwrap_or_else(|_| empty(500))
}

/// The page LenDo serves itself: a player that fills the area, and YouTube's embed player
/// on a proper site address.
fn serve(req: Request<Vec<u8>>) -> Response<Cow<'static, [u8]>> {
    let path = req.uri().path().to_string();
    if path.starts_with("/file") {
        return serve_file(&req);
    }
    if path.starts_with("/media") {
        let audio = req.uri().query().unwrap_or("").contains("audio=1");
        let tag = if audio {
            r#"<div class="a"><audio src="/file" controls autoplay></audio></div>"#
        } else {
            r#"<video src="/file" controls autoplay playsinline></video>"#
        };
        let html = format!(
            r#"<!doctype html><html><head><meta charset="utf-8"><style>html,body{{margin:0;height:100%;background:#0f0f10;overflow:hidden}}video{{width:100%;height:100%;object-fit:contain;background:#0f0f10;display:block}}.a{{height:100%;display:flex;align-items:center;justify-content:center}}audio{{width:86%}}</style></head><body>{tag}</body></html>"#
        );
        return Response::builder().header("Content-Type", "text/html; charset=utf-8").body(Cow::Owned(html.into_bytes())).unwrap_or_else(|_| empty(500));
    }
    let q = req.uri().query().unwrap_or("");
    let get = |k: &str| q.split('&').find_map(|kv| kv.strip_prefix(&format!("{k}="))).unwrap_or("").chars().filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_').collect::<String>();
    let (v, list) = (get("v"), get("list"));
    let src = match (v.is_empty(), list.is_empty()) {
        (false, true) => format!("https://www.youtube.com/embed/{v}?autoplay=1&rel=0&playsinline=1"),
        (false, false) => format!("https://www.youtube.com/embed/{v}?autoplay=1&rel=0&playsinline=1&list={list}"),
        (true, false) => format!("https://www.youtube.com/embed/videoseries?list={list}&autoplay=1&rel=0"),
        _ => String::new(),
    };
    let html = format!(
        r#"<!doctype html><html><head><meta charset="utf-8"><meta name="referrer" content="strict-origin-when-cross-origin"><style>html,body{{margin:0;height:100%;background:#141415;overflow:hidden}}iframe{{border:0;width:100%;height:100%}}</style></head><body><iframe src="{src}" allow="autoplay; encrypted-media; picture-in-picture; fullscreen" allowfullscreen referrerpolicy="strict-origin-when-cross-origin"></iframe></body></html>"#
    );
    Response::builder().header("Content-Type", "text/html; charset=utf-8").body(Cow::Owned(html.into_bytes())).unwrap_or_else(|_| Response::new(Cow::Borrowed(&b""[..])))
}

/// The address to play a YouTube video or playlist.
pub fn youtube_url(video: &str, list: &str) -> String {
    format!("http://lendo.player/youtube?v={video}&list={list}")
}

/// The address to play a file on disk. Only this file can be read until the next one.
pub fn file_url(path: &std::path::Path) -> String {
    if let Ok(mut a) = ALLOWED.lock() {
        *a = Some(path.to_path_buf());
    }
    let audio = matches!(path.extension().map(|e| e.to_string_lossy().to_lowercase()).as_deref(), Some("mp3" | "wav" | "ogg" | "opus" | "flac" | "m4a" | "aac"));
    // the path only makes the address unique per file; the page reads the allowed file
    let tag: u64 = path.to_string_lossy().bytes().fold(5381u64, |h, b| h.wrapping_mul(33) ^ b as u64);
    format!("http://lendo.player/media?f={tag}{}", if audio { "&audio=1" } else { "" })
}

impl Player {
    /// Call once per frame with where to play and what, or None to close the player.
    pub fn show(&mut self, frame: &eframe::Frame, want: Option<(egui::Rect, String)>) {
        let Some((r, url)) = want else {
            // closing stops whatever was playing
            self.view = None;
            self.url.clear();
            self.bounds = None;
            return;
        };
        if self.view.is_none() && self.error.is_some() && self.url == url {
            return;
        }
        if self.view.is_none() || self.url != url {
            self.view = None;
            let context = self.context.get_or_insert_with(|| WebContext::new(Some(data_dir().join("webview"))));
            let built = WebViewBuilder::with_web_context(context)
                .with_bounds(rect(r))
                .with_url(&url)
                .with_autoplay(true)
                .with_background_color((20, 20, 21, 255))
                .with_custom_protocol("lendo".into(), |_id, req| serve(req))
                .build_as_child(frame);
            match built {
                Ok(v) => {
                    self.view = Some(v);
                    self.error = None;
                }
                Err(e) => self.error = Some(format!("{e}")),
            }
            self.url = url;
            self.bounds = Some(r);
        }
        if self.bounds != Some(r) {
            if let Some(v) = &self.view {
                let _ = v.set_bounds(rect(r));
            }
            self.bounds = Some(r);
        }
    }
}
