//! Web links on boards: finding them in text, and the preview shown when you hover one
//! (page title, description and picture), fetched once in the background and kept on disk.

use crate::data::data_dir;
use std::collections::HashMap;
use std::ops::Range;
use std::path::PathBuf;
use std::sync::Mutex;

/// Char ranges of the web addresses in a text, with the address to open.
pub fn find(text: &str) -> Vec<(Range<usize>, String)> {
    let chars: Vec<char> = text.chars().collect();
    let mut out = vec![];
    let mut i = 0;
    while i < chars.len() {
        if chars[i].is_whitespace() || (i > 0 && !chars[i - 1].is_whitespace() && !"([<\"'".contains(chars[i - 1])) {
            i += 1;
            continue;
        }
        let mut j = i;
        while j < chars.len() && !chars[j].is_whitespace() {
            j += 1;
        }
        let mut word: String = chars[i..j].iter().collect();
        // trailing punctuation belongs to the sentence, not the address
        let mut end = j;
        while let Some(c) = word.chars().last() {
            if ".,;:!?)]>\"'".contains(c) {
                word.pop();
                end -= 1;
            } else {
                break;
            }
        }
        let lower = word.to_lowercase();
        let url = if lower.starts_with("http://") || lower.starts_with("https://") {
            Some(word.clone())
        } else if lower.starts_with("www.") && word.len() > 6 && word[4..].contains('.') {
            Some(format!("https://{word}"))
        } else {
            None
        };
        if let Some(u) = url.filter(|u| url::Url::parse(u).is_ok_and(|p| p.host_str().is_some())) {
            out.push((i..end, u));
        }
        i = j;
    }
    out
}

/// An address someone typed for a link: adds https:// when it is missing.
pub fn normalize(s: &str) -> Option<String> {
    let s = s.trim();
    if s.is_empty() {
        return None;
    }
    let u = if s.contains("://") || s.starts_with("mailto:") { s.to_string() } else { format!("https://{s}") };
    url::Url::parse(&u).ok().filter(|p| p.scheme() == "mailto" || p.host_str().is_some_and(|h| h.contains('.') || h == "localhost")).map(|_| u)
}

pub fn site(url: &str) -> String {
    url::Url::parse(url).ok().and_then(|u| u.host_str().map(|h| h.trim_start_matches("www.").to_string())).unwrap_or_else(|| url.to_string())
}

#[derive(Clone, Default)]
pub struct Preview {
    pub title: String,
    pub desc: String,
    pub image: Option<PathBuf>,
    pub done: bool,
}

static CACHE: Mutex<Option<HashMap<String, Preview>>> = Mutex::new(None);

fn cache_dir() -> PathBuf {
    data_dir().join("links")
}

fn key(url: &str) -> String {
    format!("{:016x}", url.bytes().fold(0xcbf29ce484222325u64, |h, b| (h ^ b as u64).wrapping_mul(0x100000001b3)))
}

/// What a link points at. The first call starts fetching it; later calls get the result.
pub fn preview(ctx: &eframe::egui::Context, url: &str) -> Preview {
    let mut guard = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    let map = guard.get_or_insert_with(HashMap::new);
    if let Some(p) = map.get(url) {
        return p.clone();
    }
    // a preview fetched in an earlier session
    let k = key(url);
    let meta = cache_dir().join(format!("{k}.json"));
    if let Some(v) = std::fs::read(&meta).ok().and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok()) {
        let img = cache_dir().join(format!("{k}.img"));
        let p = Preview { title: v["title"].as_str().unwrap_or("").into(), desc: v["desc"].as_str().unwrap_or("").into(), image: img.exists().then_some(img), done: true };
        map.insert(url.to_string(), p.clone());
        return p;
    }
    map.insert(url.to_string(), Preview::default());
    drop(guard);
    let (url, ctx) = (url.to_string(), ctx.clone());
    std::thread::spawn(move || {
        let p = fetch(&url, &k);
        let _ = std::fs::create_dir_all(cache_dir());
        let _ = std::fs::write(cache_dir().join(format!("{k}.json")), serde_json::json!({ "title": p.title, "desc": p.desc }).to_string());
        if let Some(m) = CACHE.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
            m.insert(url, p);
        }
        ctx.request_repaint();
    });
    Preview::default()
}

/// A YouTube video's picture, kept on disk. None until it has arrived.
pub fn youtube_thumb(ctx: &eframe::egui::Context, url: &str) -> Option<PathBuf> {
    preview(ctx, url).image
}

fn agent() -> ureq::Agent {
    ureq::AgentBuilder::new()
        .timeout(std::time::Duration::from_secs(12))
        .redirects(6)
        .user_agent("Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/124.0 Safari/537.36 LenDo")
        .build()
}

fn save_image(a: &ureq::Agent, src: &str, k: &str) -> Option<PathBuf> {
    let r = a.get(src).call().ok()?;
    let mut b = vec![];
    std::io::Read::read_to_end(&mut std::io::Read::take(r.into_reader(), 8 * 1024 * 1024), &mut b).ok()?;
    // only keep it if it really is a picture
    image::guess_format(&b).ok()?;
    let _ = std::fs::create_dir_all(cache_dir());
    let path = cache_dir().join(format!("{k}.img"));
    std::fs::write(&path, b).ok()?;
    Some(path)
}

fn fetch(url: &str, k: &str) -> Preview {
    let a = agent();
    let mut p = Preview { done: true, ..Default::default() };
    if let Some((v, _)) = crate::pages::library::youtube_ids(url) {
        if let Some(o) = a.get("https://www.youtube.com/oembed").query("url", url).query("format", "json").call().ok().and_then(|r| r.into_json::<serde_json::Value>().ok()) {
            p.title = o["title"].as_str().unwrap_or("").into();
            p.desc = o["author_name"].as_str().unwrap_or("").into();
        }
        if !v.is_empty() {
            p.image = save_image(&a, &format!("https://i.ytimg.com/vi/{v}/hqdefault.jpg"), k);
        }
        return p;
    }
    let Ok(resp) = a.get(url).call() else { return p };
    let base = url::Url::parse(resp.get_url()).ok();
    let is_html = resp.content_type().contains("html");
    if resp.content_type().starts_with("image/") {
        p.image = save_image(&a, url, k);
        p.title = site(url);
        return p;
    }
    if !is_html {
        return p;
    }
    let mut body = vec![];
    let _ = std::io::Read::read_to_end(&mut std::io::Read::take(resp.into_reader(), 1024 * 1024), &mut body);
    let html = String::from_utf8_lossy(&body);
    let metas = meta_tags(&html);
    let get = |names: &[&str]| names.iter().find_map(|n| metas.get(*n).filter(|v| !v.trim().is_empty()).cloned()).unwrap_or_default();
    p.title = get(&["og:title", "twitter:title"]);
    if p.title.is_empty() {
        p.title = title_tag(&html);
    }
    p.desc = get(&["og:description", "twitter:description", "description"]);
    let img = get(&["og:image", "og:image:url", "twitter:image", "twitter:image:src"]);
    if !img.is_empty() {
        let abs = base.as_ref().and_then(|b| b.join(&img).ok()).map(|u| u.to_string()).unwrap_or(img);
        p.image = save_image(&a, &abs, k);
    }
    p
}

fn entities(s: &str) -> String {
    let mut out = s.replace("&amp;", "&").replace("&quot;", "\"").replace("&#39;", "'").replace("&#x27;", "'").replace("&apos;", "'").replace("&lt;", "<").replace("&gt;", ">").replace("&nbsp;", " ");
    // numeric ones
    while let Some(i) = out.find("&#") {
        let Some(j) = out[i..].find(';').map(|j| i + j) else { break };
        let num = &out[i + 2..j];
        let c = if let Some(h) = num.strip_prefix('x').or_else(|| num.strip_prefix('X')) { u32::from_str_radix(h, 16).ok() } else { num.parse().ok() }.and_then(char::from_u32);
        match c {
            Some(c) => out.replace_range(i..=j, &c.to_string()),
            None => break,
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn title_tag(html: &str) -> String {
    let lower = html.to_lowercase();
    let Some(a) = lower.find("<title") else { return String::new() };
    let Some(b) = lower[a..].find('>').map(|b| a + b + 1) else { return String::new() };
    let Some(c) = lower[b..].find("</title").map(|c| b + c) else { return String::new() };
    entities(&html[b..c])
}

/// property/name -> content of every <meta> tag.
fn meta_tags(html: &str) -> HashMap<String, String> {
    let mut out = HashMap::new();
    let lower = html.to_lowercase();
    let mut at = 0;
    while let Some(i) = lower[at..].find("<meta").map(|i| at + i) {
        let Some(j) = lower[i..].find('>').map(|j| i + j) else { break };
        let tag = &html[i + 5..j];
        let attrs = attributes(tag);
        let name = attrs.get("property").or_else(|| attrs.get("name")).map(|s| s.to_lowercase());
        if let (Some(n), Some(c)) = (name, attrs.get("content")) {
            out.entry(n).or_insert_with(|| entities(c));
        }
        at = j;
    }
    out
}

fn attributes(tag: &str) -> HashMap<String, String> {
    let mut out = HashMap::new();
    let b = tag.as_bytes();
    let mut i = 0;
    while i < b.len() {
        while i < b.len() && (b[i].is_ascii_whitespace() || b[i] == b'/') {
            i += 1;
        }
        let s = i;
        while i < b.len() && !b[i].is_ascii_whitespace() && b[i] != b'=' && b[i] != b'/' {
            i += 1;
        }
        let name = tag[s..i].to_lowercase();
        while i < b.len() && b[i].is_ascii_whitespace() {
            i += 1;
        }
        if i < b.len() && b[i] == b'=' {
            i += 1;
            while i < b.len() && b[i].is_ascii_whitespace() {
                i += 1;
            }
            let val = if i < b.len() && (b[i] == b'"' || b[i] == b'\'') {
                let q = b[i];
                i += 1;
                let s = i;
                while i < b.len() && b[i] != q {
                    i += 1;
                }
                let v = &tag[s..i.min(b.len())];
                i += 1;
                v
            } else {
                let s = i;
                while i < b.len() && !b[i].is_ascii_whitespace() {
                    i += 1;
                }
                &tag[s..i]
            };
            if !name.is_empty() {
                out.insert(name, val.to_string());
            }
        } else if name.is_empty() {
            i += 1;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_links() {
        let f = find("see https://www.youtube.com/watch?v=abc, and www.example.com.");
        assert_eq!(f.len(), 2);
        assert_eq!(f[0].1, "https://www.youtube.com/watch?v=abc");
        assert_eq!(f[1].1, "https://www.example.com");
        assert!(find("no links here a.b").is_empty());
    }

    #[test]
    fn reads_meta() {
        let m = meta_tags(r#"<head><meta property="og:title" content="Hi &amp; bye"><meta name=description content='x'></head>"#);
        assert_eq!(m.get("og:title").map(|s| s.as_str()), Some("Hi & bye"));
        assert_eq!(m.get("description").map(|s| s.as_str()), Some("x"));
    }
}

#[cfg(test)]
mod keep_fields {
    #[test]
    fn items_keep_fields_they_do_not_know() {
        let v = serde_json::json!({ "id": 7, "kind": "Image", "video": "https://youtu.be/x", "future": { "a": 1 }, "z": 3 });
        let it: crate::data::Item = serde_json::from_value(v).unwrap();
        assert_eq!(it.video, "https://youtu.be/x");
        let back = serde_json::to_value(&it).unwrap();
        assert_eq!(back["future"]["a"], 1);
        assert_eq!(back["id"], 7);
    }
}
