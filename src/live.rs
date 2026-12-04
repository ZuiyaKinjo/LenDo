//! Live cursors on shared boards and designs.
//!
//! While a shared board or deck is open, LenDo keeps a small live connection to the server's
//! broadcast channel for that document. Pointer positions go out about 15 times a second and
//! are never stored. Everyone else's pointer arrives the same way and is drawn with their name.

use serde_json::{Value, json};
use std::collections::HashMap;
use std::net::TcpStream;
use std::sync::mpsc::{Receiver, Sender, TryRecvError, channel};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};
use tungstenite::stream::MaybeTlsStream;
use tungstenite::{Message, WebSocket};

/// Someone else on the same document.
#[derive(Clone, Debug)]
pub struct Peer {
    /// the person's account
    pub id: String,
    /// this one open window: the same person on the website and in the app are two of these
    pub sid: String,
    pub name: String,
    /// board world position, or slide position on decks
    pub x: f32,
    pub y: f32,
    /// slide index on decks, -1 on boards
    pub slide: i64,
    /// the pointer is over the canvas right now
    pub inside: bool,
    /// what they have selected: board items, or design elements on `slide`
    pub sel: Vec<u64>,
    pub seen: Instant,
}

struct Live {
    tx: Sender<Value>,
    peers: Arc<Mutex<HashMap<String, Peer>>>,
    touched: Instant,
    last_send: Option<Instant>,
    last_sent: Option<(f32, f32, i64, bool, Vec<u64>)>,
}

static LIVE: OnceLock<Mutex<HashMap<String, Live>>> = OnceLock::new();
/// (server url, anon key, access token, my id, my name)
static ME: OnceLock<Mutex<Option<(String, String, String, String, String)>>> = OnceLock::new();

fn live() -> &'static Mutex<HashMap<String, Live>> {
    LIVE.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Who is signed in, refreshed every frame.
pub fn set_me(account: &crate::account::Account) {
    let v = account.auth().map(|(s, t)| (s.url, s.anon_key, t, account.user_id(), account.name()));
    if let Ok(mut m) = ME.get_or_init(|| Mutex::new(None)).lock() {
        *m = v;
    }
}

fn me() -> Option<(String, String, String, String, String)> {
    ME.get_or_init(|| Mutex::new(None)).lock().ok().and_then(|m| m.clone())
}

/// This window's own id, so your pointer on the website shows here even on the same account.
fn session_id() -> &'static str {
    static SID: OnceLock<String> = OnceLock::new();
    SID.get_or_init(|| {
        let n = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
        format!("app-{:x}-{:x}", n, std::process::id())
    })
}

/// A steady color per person, from the clip palette.
pub fn color_of(id: &str) -> eframe::egui::Color32 {
    let h = id.bytes().fold(7u32, |a, b| a.wrapping_mul(31).wrapping_add(b as u32));
    crate::theme::clip((h % 7) as u8)
}

/// Call every frame while a shared document is open, with the pointer's position on it
/// (or `None` when the pointer is elsewhere) and what is selected. Starts the connection the first time.
pub fn here(doc: &str, pos: Option<(f32, f32)>, slide: i64, sel: &[u64]) {
    let Ok(mut map) = live().lock() else { return };
    if !map.contains_key(doc) {
        let Some(me) = me() else { return };
        let (tx, rx) = channel();
        let peers = Arc::new(Mutex::new(HashMap::new()));
        let p2 = peers.clone();
        let doc_s = doc.to_string();
        std::thread::spawn(move || run(doc_s, me, rx, p2));
        map.insert(doc.to_string(), Live { tx, peers, touched: Instant::now(), last_send: None, last_sent: None });
    }
    let Some(l) = map.get_mut(doc) else { return };
    l.touched = Instant::now();
    // keep the last spot when the pointer leaves, so the selection stays where it was
    let last = l.last_sent.as_ref().map(|s| (s.0, s.1)).unwrap_or((0.0, 0.0));
    let now = (pos.map(|p| p.0).unwrap_or(last.0), pos.map(|p| p.1).unwrap_or(last.1), slide, pos.is_some(), sel.to_vec());
    let moved = l.last_sent.as_ref().is_none_or(|s| *s != now);
    let picked = l.last_sent.as_ref().is_some_and(|s| s.4 != now.4);
    // ~15 a second while moving, at once when the selection changes, and a heartbeat every 2 s
    let due = l.last_send.is_none_or(|t| picked || (moved && t.elapsed() > Duration::from_millis(66)) || t.elapsed() > Duration::from_secs(2));
    if due {
        l.last_send = Some(Instant::now());
        let _ = l.tx.send(json!({ "x": now.0, "y": now.1, "slide": slide, "inside": now.3, "sel": now.4 }));
        l.last_sent = Some(now);
    }
}

/// This document is open on screen right now.
pub fn is_open(doc: &str) -> bool {
    live().lock().is_ok_and(|map| map.get(doc).is_some_and(|l| l.touched.elapsed() < Duration::from_secs(3)))
}

/// Everyone else seen on this document in the last 10 seconds.
pub fn peers(doc: &str) -> Vec<Peer> {
    let Ok(map) = live().lock() else { return vec![] };
    let Some(l) = map.get(doc) else { return vec![] };
    let Ok(mut p) = l.peers.lock() else { return vec![] };
    p.retain(|_, v| v.seen.elapsed() < Duration::from_secs(10));
    let mut out: Vec<Peer> = p.values().cloned().collect();
    out.sort_by(|a, b| a.name.cmp(&b.name));
    out
}

/// Close connections for documents nobody has looked at for a few seconds.
pub fn sweep() {
    if let Ok(mut map) = live().lock() {
        map.retain(|_, l| l.touched.elapsed() < Duration::from_secs(5));
    }
}

type Sock = WebSocket<MaybeTlsStream<TcpStream>>;

fn set_timeout(ws: &mut Sock, d: Duration) {
    match ws.get_mut() {
        MaybeTlsStream::Plain(s) => {
            let _ = s.set_read_timeout(Some(d));
        }
        MaybeTlsStream::Rustls(s) => {
            let _ = s.get_mut().set_read_timeout(Some(d));
        }
        _ => {}
    }
}

/// The connection thread: join the document's channel, send my pointer, collect everyone else's.
/// It reconnects after a drop and ends when the document is closed.
fn run(doc: String, me: (String, String, String, String, String), rx: Receiver<Value>, peers: Arc<Mutex<HashMap<String, Peer>>>) {
    let (url, key, mut token, my_id, my_name) = me;
    let topic = format!("realtime:lendo-doc-{doc}");
    let ws_url = format!("{}/realtime/v1/websocket?apikey={}&vsn=1.0.0", url.replacen("https://", "wss://", 1), key);
    let mut reference = 0u64;
    let mut next_ref = || {
        reference += 1;
        reference.to_string()
    };
    let mut first = true;
    'connect: loop {
        if !first {
            // a dropped or refused channel: wait a moment, then rejoin
            for _ in 0..20 {
                std::thread::sleep(Duration::from_millis(100));
                if matches!(rx.try_recv(), Err(TryRecvError::Disconnected)) {
                    return;
                }
            }
        }
        first = false;
        // sign-in tokens renew about once an hour: always join with the newest one
        if let Some(m) = self::me() {
            token = m.2;
        }
        let Ok((mut ws, _)) = tungstenite::connect(ws_url.as_str()) else {
            // offline or blocked: try again shortly unless the document was closed
            for _ in 0..50 {
                std::thread::sleep(Duration::from_millis(100));
                if matches!(rx.try_recv(), Err(TryRecvError::Disconnected)) {
                    return;
                }
            }
            continue 'connect;
        };
        set_timeout(&mut ws, Duration::from_millis(40));
        let join = json!({
            "topic": topic,
            "event": "phx_join",
            "payload": { "config": { "broadcast": { "self": false, "ack": false }, "presence": { "key": "" }, "private": false }, "access_token": token },
            "ref": next_ref(),
        });
        if ws.send(Message::text(join.to_string())).is_err() {
            continue 'connect;
        }
        let mut last_beat = Instant::now();
        loop {
            // send the newest pointer only
            let mut latest = None;
            loop {
                match rx.try_recv() {
                    Ok(v) => latest = Some(v),
                    Err(TryRecvError::Empty) => break,
                    Err(TryRecvError::Disconnected) => {
                        let _ = ws.close(None);
                        return;
                    }
                }
            }
            if let Some(mut v) = latest {
                v["sid"] = json!(session_id());
                v["id"] = json!(my_id);
                v["name"] = json!(my_name);
                let msg = json!({ "topic": topic, "event": "broadcast", "payload": { "type": "broadcast", "event": "cursor", "payload": v }, "ref": next_ref() });
                if ws.send(Message::text(msg.to_string())).is_err() {
                    continue 'connect;
                }
            }
            if last_beat.elapsed() > Duration::from_secs(25) {
                last_beat = Instant::now();
                // hand the server the renewed token, or it closes the channel when the old one runs out
                if let Some(m) = self::me().filter(|m| m.2 != token) {
                    token = m.2;
                    let t = json!({ "topic": topic, "event": "access_token", "payload": { "access_token": token }, "ref": next_ref() });
                    if ws.send(Message::text(t.to_string())).is_err() {
                        continue 'connect;
                    }
                }
                let beat = json!({ "topic": "phoenix", "event": "heartbeat", "payload": {}, "ref": next_ref() });
                if ws.send(Message::text(beat.to_string())).is_err() {
                    continue 'connect;
                }
            }
            match ws.read() {
                Ok(Message::Text(t)) => {
                    let Ok(v) = serde_json::from_str::<Value>(&t) else { continue };
                    // the server closed or refused our channel (an expired token, a restart): join again
                    let refused = v["event"] == "phx_reply" && v["payload"]["status"] == "error";
                    if v["topic"] == topic && (v["event"] == "phx_close" || v["event"] == "phx_error" || refused || v["event"] == "system" && v["payload"]["status"] == "error") {
                        let _ = ws.close(None);
                        continue 'connect;
                    }
                    if v["event"] == "broadcast" {
                        let p = &v["payload"]["payload"];
                        let id = p["id"].as_str().unwrap_or("").to_string();
                        // older versions send no window id: they are one per person
                        let sid = p["sid"].as_str().map(str::to_string).unwrap_or_else(|| id.clone());
                        if id.is_empty() || sid == session_id() || (p["sid"].is_null() && id == my_id) {
                            continue;
                        }
                        let peer = Peer {
                            sid: sid.clone(),
                            sel: p["sel"].as_array().map(|a| a.iter().filter_map(|x| x.as_u64().or_else(|| x.as_f64().map(|f| f as u64))).collect()).unwrap_or_default(),
                            id: id.clone(),
                            name: p["name"].as_str().unwrap_or("").to_string(),
                            x: p["x"].as_f64().unwrap_or(0.0) as f32,
                            y: p["y"].as_f64().unwrap_or(0.0) as f32,
                            slide: p["slide"].as_i64().unwrap_or(-1),
                            inside: p["inside"].as_bool().unwrap_or(false),
                            seen: Instant::now(),
                        };
                        if let Ok(mut m) = peers.lock() {
                            m.insert(sid, peer);
                        }
                    }
                }
                Ok(Message::Close(_)) => continue 'connect,
                Ok(_) => {}
                Err(tungstenite::Error::Io(e)) if matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) => {}
                Err(_) => continue 'connect,
            }
        }
    }
}

/// A pointer arrow with a name tag, in the person's color.
pub fn draw_cursor(pa: &eframe::egui::Painter, at: eframe::egui::Pos2, name: &str, color: eframe::egui::Color32) {
    use eframe::egui::{Align2, Rect, Shape, Stroke, pos2, vec2};
    let pts = vec![at, at + vec2(0.0, 17.0), at + vec2(4.6, 12.8), at + vec2(11.5, 12.2)];
    pa.add(Shape::convex_polygon(pts, color, Stroke::new(1.5, eframe::egui::Color32::WHITE)));
    let g = pa.layout_no_wrap(name.to_string(), crate::theme::fm(12.0), crate::theme::ink_on(color));
    let tag = Rect::from_min_size(pos2(at.x + 10.0, at.y + 18.0), g.size() + vec2(12.0, 6.0));
    pa.rect_filled(tag, crate::theme::cr(6), color);
    pa.galley(tag.min + vec2(6.0, 3.0), g, crate::theme::ink_on(color));
    let _ = Align2::LEFT_TOP;
}

/// Outline what someone else has selected, in their color, with their name on top.
pub fn draw_selection(pa: &eframe::egui::Painter, r: eframe::egui::Rect, name: &str, color: eframe::egui::Color32) {
    use eframe::egui::{Rect, Stroke, StrokeKind, pos2, vec2};
    pa.rect_stroke(r.expand(3.0), crate::theme::cr(6), Stroke::new(2.0, color), StrokeKind::Outside);
    let g = pa.layout_no_wrap(name.to_string(), crate::theme::fm(11.0), crate::theme::ink_on(color));
    let tag = Rect::from_min_size(pos2(r.left() - 3.0, r.top() - 7.0 - g.size().y - 6.0), g.size() + vec2(10.0, 6.0));
    pa.rect_filled(tag, crate::theme::cr(4), color);
    pa.galley(tag.min + vec2(5.0, 3.0), g, crate::theme::ink_on(color));
}

/// Small faces of everyone else on the document, for a top bar. Hover shows their names.
pub fn faces(ui: &mut eframe::egui::Ui, doc: &str) {
    use eframe::egui::{Align2, Sense, Stroke, vec2};
    let mut people = peers(doc);
    people.dedup_by(|a, b| a.id == b.id);
    if people.is_empty() {
        return;
    }
    let n = people.len().min(4);
    let w = 24.0 + (n as f32 - 1.0) * 16.0;
    let (r, resp) = ui.allocate_exact_size(vec2(w, 28.0), Sense::hover());
    for (i, p) in people.iter().take(n).enumerate().rev() {
        let c = r.left_center() + vec2(12.0 + i as f32 * 16.0, 0.0);
        let col = color_of(&p.id);
        ui.painter().circle(c, 11.0, col, Stroke::new(2.0, crate::theme::CARD));
        let letter = p.name.chars().next().map(|ch| ch.to_uppercase().to_string()).unwrap_or_default();
        ui.painter().text(c, Align2::CENTER_CENTER, letter, crate::theme::fm(11.0), crate::theme::ink_on(col));
    }
    let names: Vec<String> = people.iter().map(|p| p.name.clone()).collect();
    resp.on_hover_text(crate::i18n::fmt(crate::i18n::tr("Here now: {}"), &[&names.join(", ")]));
}
