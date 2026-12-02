//! Shared boards and designs.
//!
//! A shared board or deck is split into small pieces ("entities"): one per item, arrow or slide,
//! plus one for the name and background. Each piece is one row online. LenDo keeps the last
//! version it agreed on with the server (the snapshot) and every moment:
//!   * pushes pieces that changed here,
//!   * pulls pieces that changed elsewhere since the last pull.
//! A piece you are editing right now always wins over an incoming one; the incoming one is
//! applied once yours is sent. When two people change the same piece, the later write wins.
//!
//! Images on shared boards are uploaded to the "docs" bucket and downloaded by everyone else.

use crate::account::Account;
use crate::data::{CloudRef, Db, Deck, IdeaBoard, media_dir};
use crate::media::Media;
use eframe::egui;
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};

pub const BOARD: &str = "board";
pub const DECK: &str = "deck";

type Ents = BTreeMap<String, Value>;

fn agent() -> ureq::Agent {
    ureq::AgentBuilder::new().timeout_connect(Duration::from_secs(10)).timeout(Duration::from_secs(60)).user_agent("LenDo").build()
}

fn err_text(e: ureq::Error) -> String {
    match e {
        ureq::Error::Status(code, r) => {
            let v: Value = r.into_json().unwrap_or_default();
            let msg = ["message", "msg", "error", "hint"].iter().find_map(|k| v[*k].as_str()).unwrap_or("").to_string();
            if msg.is_empty() { format!("server said {code}") } else { msg }
        }
        ureq::Error::Transport(_) => crate::i18n::tr("Can't reach LenDo's server. Check your internet connection.").to_string(),
    }
}

// ---------- turning boards and decks into pieces and back ----------

fn board_ents(b: &IdeaBoard) -> Ents {
    let mut out = Ents::new();
    out.insert("meta".into(), json!({ "name": b.name, "bg": b.bg, "grid": b.grid }));
    for (z, it) in b.items.iter().enumerate() {
        let mut v = serde_json::to_value(it).unwrap_or_default();
        v["z"] = json!(z);
        out.insert(format!("i:{}", it.id), v);
    }
    for l in &b.links {
        out.insert(format!("l:{}:{}", l.from, l.to), serde_json::to_value(l).unwrap_or_default());
    }
    out
}

fn apply_board(b: &mut IdeaBoard, ents: &Ents) {
    if let Some(m) = ents.get("meta") {
        if let Some(n) = m["name"].as_str() {
            b.name = n.to_string();
        }
        b.bg = serde_json::from_value(m["bg"].clone()).unwrap_or(None);
        b.grid = m["grid"].as_u64().unwrap_or(0) as u8;
    }
    let mut items: Vec<(u64, crate::data::Item)> = ents
        .iter()
        .filter(|(k, _)| k.starts_with("i:"))
        .filter_map(|(_, v)| Some((v["z"].as_u64().unwrap_or(u64::MAX), serde_json::from_value(v.clone()).ok()?)))
        .collect();
    items.sort_by_key(|(z, it)| (*z, it.id));
    b.items = items.into_iter().map(|(_, it)| it).collect();
    b.links = ents.iter().filter(|(k, _)| k.starts_with("l:")).filter_map(|(_, v)| serde_json::from_value(v.clone()).ok()).collect();
}

fn deck_ents(d: &Deck) -> Ents {
    let mut out = Ents::new();
    out.insert("meta".into(), json!({ "name": d.name }));
    for (z, s) in d.slides.iter().enumerate() {
        let mut v = serde_json::to_value(s).unwrap_or_default();
        v["z"] = json!(z);
        out.insert(format!("s:{}", s.id), v);
    }
    out
}

fn apply_deck(d: &mut Deck, ents: &Ents) {
    if let Some(n) = ents.get("meta").and_then(|m| m["name"].as_str()) {
        d.name = n.to_string();
    }
    let mut slides: Vec<(u64, crate::data::Slide)> = ents
        .iter()
        .filter(|(k, _)| k.starts_with("s:"))
        .filter_map(|(_, v)| Some((v["z"].as_u64().unwrap_or(u64::MAX), serde_json::from_value(v.clone()).ok()?)))
        .collect();
    slides.sort_by_key(|(z, s)| (*z, s.id));
    d.slides = slides.into_iter().map(|(_, s)| s).collect();
}

/// Image files a set of pieces points at.
fn media_of(ents: &Ents) -> HashSet<String> {
    let mut out = HashSet::new();
    for v in ents.values() {
        if let Some(n) = v["image"].as_str() {
            out.insert(n.to_string());
        }
        if let Some(els) = v["elements"].as_array() {
            for e in els {
                if let Some(n) = e["image"].as_str() {
                    out.insert(n.to_string());
                }
            }
        }
    }
    out
}

// ---------- the engine ----------

#[derive(Deserialize, Clone, Debug)]
struct Row {
    id: String,
    data: Value,
    deleted: bool,
    updated_at: String,
}

#[derive(Deserialize, Clone, Debug)]
pub struct ListedDoc {
    pub id: String,
    pub kind: String,
    pub title: String,
    pub owner: String,
    #[serde(default)]
    pub profiles: Option<OwnerName>,
}
#[derive(Deserialize, Clone, Debug, Default)]
pub struct OwnerName {
    #[serde(default)]
    pub display_name: String,
}

#[derive(Deserialize, Clone, Debug)]
pub struct Person {
    pub email: String,
    #[serde(default)]
    pub display_name: String,
    #[serde(default)]
    pub avatar_url: Option<String>,
    pub role: String,
}

enum Msg {
    Pulled { doc: String, rows: Vec<Row> },
    Pushed { doc: String, sent: Vec<(String, Option<Value>)> },
    Uploaded { doc: String, name: String },
    Downloaded { name: String },
    Listed(Vec<ListedDoc>, HashMap<String, usize>, HashMap<String, String>),
    Created { kind: &'static str, local: u64, doc: String },
    People { doc: String, people: Vec<Person> },
    Done(String),
    Failed(String),
}

#[derive(Default)]
struct DocState {
    snapshot: Ents,
    cursor: Option<String>,
    pulling: bool,
    pushing: bool,
    last_pull: Option<Instant>,
    last_push: Option<Instant>,
    uploaded: HashSet<String>,
    downloading: HashSet<String>,
}

/// The share window for one board or deck.
pub struct ShareDialog {
    pub kind: &'static str,
    pub local: u64,
    pub email: String,
    pub role: String,
    pub people: Vec<Person>,
    pub loading: bool,
    pub confirm_stop: bool,
    /// the last thing that went wrong, shown in the window until the next try
    pub error: Option<String>,
}

pub struct Cloud {
    tx: Sender<Msg>,
    rx: Receiver<Msg>,
    docs: HashMap<String, DocState>,
    listing: bool,
    last_list: Option<Instant>,
    pub dialog: Option<ShareDialog>,
    pub error: Option<String>,
    pub notice: Option<String>,
    creating: HashSet<u64>,
}

impl Default for Cloud {
    fn default() -> Self {
        let (tx, rx) = channel();
        Self { tx, rx, docs: HashMap::new(), listing: false, last_list: None, dialog: None, error: None, notice: None, creating: HashSet::new() }
    }
}

struct Req {
    url: String,
    key: String,
    token: String,
}
impl Req {
    fn of(account: &Account) -> Option<Self> {
        let (s, token) = account.auth()?;
        Some(Self { url: s.url, key: s.anon_key, token })
    }
    fn get(&self, path: &str) -> ureq::Request {
        agent().get(&format!("{}{}", self.url, path)).set("apikey", &self.key).set("Authorization", &format!("Bearer {}", self.token))
    }
    fn call(&self, method: &str, path: &str) -> ureq::Request {
        agent().request(method, &format!("{}{}", self.url, path)).set("apikey", &self.key).set("Authorization", &format!("Bearer {}", self.token))
    }
}

fn enc(s: &str) -> String {
    s.replace('%', "%25").replace('+', "%2B").replace(':', "%3A").replace(' ', "%20").replace('@', "%40")
}

/// Read pulls from a few seconds before the last one, so rows written in the same moment as
/// the last pull are never missed. Pieces already seen are skipped when they arrive again.
fn back_off(cursor: &str) -> String {
    chrono::DateTime::parse_from_rfc3339(cursor).map(|t| (t - chrono::Duration::seconds(3)).to_rfc3339()).unwrap_or_else(|_| cursor.to_string())
}

fn spawn_with(tx: &Sender<Msg>, ctx: &egui::Context, job: impl FnOnce() -> Msg + Send + 'static) {
    let tx = tx.clone();
    let ctx = ctx.clone();
    std::thread::spawn(move || {
        let _ = tx.send(job());
        ctx.request_repaint();
    });
}

impl Cloud {
    fn spawn(&self, ctx: &egui::Context, job: impl FnOnce() -> Msg + Send + 'static) {
        spawn_with(&self.tx, ctx, job);
    }

    /// Run once per frame.
    pub fn tick(&mut self, ctx: &egui::Context, db: &mut Db, media: &mut Media, account: &Account) {
        while let Ok(m) = self.rx.try_recv() {
            self.handle(ctx, m, db, media);
        }
        let Some(req) = Req::of(account) else { return };
        let req = std::sync::Arc::new(req);

        // what has been shared with me, every 15 seconds
        if !self.listing && self.last_list.is_none_or(|t| t.elapsed() > Duration::from_secs(15)) {
            self.listing = true;
            self.last_list = Some(Instant::now());
            let r = req.clone();
            let me = account.email().to_lowercase();
            self.spawn(ctx, move || {
                let docs = r.get("/rest/v1/docs?select=id,kind,title,owner,profiles(display_name)").call().and_then(|x| Ok(x.into_json::<Vec<ListedDoc>>()?));
                let members = r.get("/rest/v1/doc_members?select=doc_id,email,role").call().and_then(|x| Ok(x.into_json::<Vec<Value>>()?));
                match docs {
                    Ok(d) => {
                        let mut c = HashMap::new();
                        let mut roles = HashMap::new();
                        for row in members.unwrap_or_default() {
                            if let Some(id) = row["doc_id"].as_str() {
                                *c.entry(id.to_string()).or_insert(0) += 1;
                                if row["email"].as_str().is_some_and(|e| e.to_lowercase() == me) {
                                    roles.insert(id.to_string(), row["role"].as_str().unwrap_or("edit").to_string());
                                }
                            }
                        }
                        Msg::Listed(d, c, roles)
                    }
                    Err(e) => Msg::Failed(err_text(e)),
                }
            });
        }

        // push and pull every shared board and deck
        let mut work: Vec<(String, &'static str, u64)> = vec![];
        for b in &db.boards {
            if let Some(c) = &b.cloud {
                work.push((c.doc.clone(), BOARD, b.id));
            }
        }
        for d in &db.decks {
            if let Some(c) = &d.cloud {
                work.push((c.doc.clone(), DECK, d.id));
            }
        }
        for (doc, kind, local) in work {
            self.sync_one(ctx, db, &req, &doc, kind, local);
        }
        if !self.docs.is_empty() {
            ctx.request_repaint_after(Duration::from_millis(500));
        }
    }

    fn sync_one(&mut self, ctx: &egui::Context, db: &mut Db, req: &std::sync::Arc<Req>, doc: &str, kind: &'static str, local: u64) {
        let (ents, role) = match kind {
            BOARD => match db.boards.iter().find(|b| b.id == local) {
                Some(b) => (board_ents(b), b.cloud.as_ref().map(|c| c.role.clone()).unwrap_or_default()),
                None => return,
            },
            _ => match db.decks.iter().find(|d| d.id == local) {
                Some(d) => (deck_ents(d), d.cloud.as_ref().map(|c| c.role.clone()).unwrap_or_default()),
                None => return,
            },
        };
        let tx = self.tx.clone();
        let st = self.docs.entry(doc.to_string()).or_default();
        // pieces that differ from what the server last agreed on
        let mut changed: Vec<(String, Option<Value>)> = vec![];
        for (k, v) in &ents {
            if st.snapshot.get(k) != Some(v) {
                changed.push((k.clone(), Some(v.clone())));
            }
        }
        for k in st.snapshot.keys() {
            if !ents.contains_key(k) {
                changed.push((k.clone(), None));
            }
        }
        let synced_once = st.cursor.is_some();
        if role == "view" {
            // view only: anything changed here goes back to the shared version
            if !changed.is_empty() && synced_once {
                let snap = st.snapshot.clone();
                match kind {
                    BOARD => {
                        if let Some(b) = db.boards.iter_mut().find(|b| b.id == local) {
                            apply_board(b, &snap);
                        }
                    }
                    _ => {
                        if let Some(d) = db.decks.iter_mut().find(|d| d.id == local) {
                            apply_deck(d, &snap);
                        }
                    }
                }
            }
        } else if !changed.is_empty() && !st.pushing && synced_once && st.last_push.is_none_or(|t| t.elapsed() > Duration::from_millis(250)) {
            st.pushing = true;
            st.last_push = Some(Instant::now());
            // images in the changed pieces that are not online yet
            let mut need: Vec<String> = vec![];
            let fresh: Ents = changed.iter().filter_map(|(k, v)| v.clone().map(|v| (k.clone(), v))).collect();
            for n in media_of(&fresh) {
                if !st.uploaded.contains(&n) {
                    need.push(n);
                }
            }
            let meta_title = changed.iter().find(|(k, _)| k == "meta").and_then(|(_, v)| v.as_ref()).and_then(|v| v["name"].as_str()).map(String::from);
            let r = req.clone();
            let doc_s = doc.to_string();
            let tx2 = tx.clone();
            spawn_with(&tx, ctx, move || {
                for name in need {
                    let path = media_dir().join(&name);
                    if let Ok(bytes) = std::fs::read(&path) {
                        let ct = match path.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase().as_str() {
                            "png" => "image/png",
                            "jpg" | "jpeg" => "image/jpeg",
                            "gif" => "image/gif",
                            "bmp" => "image/bmp",
                            _ => "image/webp",
                        };
                        let up = r.call("POST", &format!("/storage/v1/object/docs/{doc_s}/{}", enc(&name))).set("Content-Type", ct).set("x-upsert", "true").send_bytes(&bytes);
                        if up.is_ok() {
                            let _ = tx2.send(Msg::Uploaded { doc: doc_s.clone(), name });
                        }
                    }
                }
                let rows: Vec<Value> = changed
                    .iter()
                    .map(|(k, v)| match v {
                        Some(v) => json!({ "doc_id": doc_s, "id": k, "data": v, "deleted": false }),
                        None => json!({ "doc_id": doc_s, "id": k, "data": {}, "deleted": true }),
                    })
                    .collect();
                let res = r.call("POST", "/rest/v1/doc_items?on_conflict=doc_id,id").set("Prefer", "resolution=merge-duplicates,return=minimal").send_json(Value::Array(rows));
                if let Some(t) = meta_title {
                    let _ = r.call("PATCH", &format!("/rest/v1/docs?id=eq.{doc_s}")).set("Prefer", "return=minimal").send_json(json!({ "title": t }));
                }
                match res {
                    Ok(_) => Msg::Pushed { doc: doc_s, sent: changed },
                    Err(e) => Msg::Failed(err_text(e)),
                }
            });
        }

        // pull what others changed
        let interval = if st.cursor.is_none() { Duration::ZERO } else { Duration::from_millis(1000) };
        if !st.pulling && st.last_pull.is_none_or(|t| t.elapsed() > interval) {
            st.pulling = true;
            st.last_pull = Some(Instant::now());
            let since = st.cursor.as_deref().map(back_off);
            let r = req.clone();
            let doc_s = doc.to_string();
            spawn_with(&tx, ctx, move || {
                let mut path = format!("/rest/v1/doc_items?doc_id=eq.{doc_s}&select=id,data,deleted,updated_at&order=updated_at.asc&limit=2000");
                if let Some(s) = since {
                    path.push_str(&format!("&updated_at=gt.{}", enc(&s)));
                }
                match r.get(&path).call().and_then(|x| Ok(x.into_json::<Vec<Row>>()?)) {
                    Ok(rows) => Msg::Pulled { doc: doc_s, rows },
                    Err(e) => Msg::Failed(err_text(e)),
                }
            });
        }
    }

    fn handle(&mut self, ctx: &egui::Context, m: Msg, db: &mut Db, media: &mut Media) {
        match m {
            Msg::Pushed { doc, sent } => {
                if let Some(st) = self.docs.get_mut(&doc) {
                    st.pushing = false;
                    for (k, v) in sent {
                        match v {
                            Some(v) => {
                                st.snapshot.insert(k, v);
                            }
                            None => {
                                st.snapshot.remove(&k);
                            }
                        }
                    }
                }
                self.error = None;
            }
            Msg::Pulled { doc, rows } => {
                let Some(st) = self.docs.get_mut(&doc) else { return };
                st.pulling = false;
                let first = st.cursor.is_none();
                if let Some(last) = rows.last() {
                    st.cursor = Some(last.updated_at.clone());
                } else if first {
                    st.cursor = Some(chrono::Utc::now().to_rfc3339());
                }
                // find the local document
                let (kind, local_ents) = if let Some(b) = db.boards.iter().find(|b| b.cloud.as_ref().is_some_and(|c| c.doc == doc)) {
                    (BOARD, board_ents(b))
                } else if let Some(d) = db.decks.iter().find(|d| d.cloud.as_ref().is_some_and(|c| c.doc == doc)) {
                    (DECK, deck_ents(d))
                } else {
                    return;
                };
                let mut merged = local_ents.clone();
                let mut applied = false;
                for row in rows {
                    let remote = if row.deleted { None } else { Some(row.data) };
                    let snap = st.snapshot.get(&row.id).cloned();
                    if remote == snap {
                        continue;
                    }
                    // a piece being edited here wins until it is sent
                    let mine = local_ents.get(&row.id).cloned();
                    if mine != snap && !first {
                        continue;
                    }
                    match &remote {
                        Some(v) => {
                            merged.insert(row.id.clone(), v.clone());
                            st.snapshot.insert(row.id, v.clone());
                        }
                        None => {
                            merged.remove(&row.id);
                            st.snapshot.remove(&row.id);
                        }
                    }
                    applied = true;
                }
                if applied {
                    match kind {
                        BOARD => {
                            if let Some(b) = db.boards.iter_mut().find(|b| b.cloud.as_ref().is_some_and(|c| c.doc == doc)) {
                                apply_board(b, &merged);
                            }
                        }
                        _ => {
                            if let Some(d) = db.decks.iter_mut().find(|d| d.cloud.as_ref().is_some_and(|c| c.doc == doc)) {
                                apply_deck(d, &merged);
                            }
                        }
                    }
                }
                // images others added that are not here yet
                let mut missing = vec![];
                for n in media_of(&merged) {
                    if !media_dir().join(&n).exists() && !st.downloading.contains(&n) {
                        st.downloading.insert(n.clone());
                        missing.push(n);
                    }
                }
                if !missing.is_empty() {
                    if let Some(req) = CURRENT.with(|c| c.borrow().clone()) {
                        for n in missing {
                            let (url, key, token, doc_s) = (req.0.clone(), req.1.clone(), req.2.clone(), doc.clone());
                            spawn_with(&self.tx, ctx, move || {
                                let r = agent()
                                    .get(&format!("{url}/storage/v1/object/authenticated/docs/{doc_s}/{}", enc(&n)))
                                    .set("apikey", &key)
                                    .set("Authorization", &format!("Bearer {token}"))
                                    .call();
                                if let Ok(resp) = r {
                                    let mut bytes = vec![];
                                    if std::io::Read::read_to_end(&mut resp.into_reader(), &mut bytes).is_ok() {
                                        let _ = std::fs::create_dir_all(media_dir());
                                        let _ = std::fs::write(media_dir().join(&n), bytes);
                                    }
                                }
                                Msg::Downloaded { name: n }
                            });
                        }
                    }
                }
            }
            Msg::Uploaded { doc, name } => {
                if let Some(st) = self.docs.get_mut(&doc) {
                    st.uploaded.insert(name);
                }
            }
            Msg::Downloaded { name } => {
                media.forget(&name);
                for st in self.docs.values_mut() {
                    st.downloading.remove(&name);
                }
            }
            Msg::Listed(list, counts, roles) => {
                self.listing = false;
                self.join_and_drop(db, &list, &counts, &roles);
            }
            Msg::Created { kind, local, doc } => {
                self.creating.remove(&local);
                let cref = CloudRef { doc: doc.clone(), role: "owner".into(), owner_name: String::new(), members: 0 };
                match kind {
                    BOARD => {
                        if let Some(b) = db.boards.iter_mut().find(|b| b.id == local) {
                            b.cloud = Some(cref);
                        }
                    }
                    _ => {
                        if let Some(d) = db.decks.iter_mut().find(|d| d.id == local) {
                            d.cloud = Some(cref);
                        }
                    }
                }
                // nothing is online yet, so the first pull finds nothing and everything is pushed
                let st = self.docs.entry(doc.clone()).or_default();
                st.cursor = Some("1970-01-01T00:00:00+00:00".into());
                if let Some(d) = self.dialog.as_mut() {
                    d.loading = false;
                }
                self.invite_pending(ctx, &doc);
                self.last_list = None;
            }
            Msg::People { doc, people } => {
                if let Some(d) = self.dialog.as_mut() {
                    d.loading = false;
                    d.people = people;
                }
                let n = self.dialog.as_ref().map(|d| d.people.iter().filter(|p| p.role != "owner").count()).unwrap_or(0);
                for b in db.boards.iter_mut() {
                    if let Some(c) = b.cloud.as_mut().filter(|c| c.doc == doc) {
                        c.members = n;
                    }
                }
                for d in db.decks.iter_mut() {
                    if let Some(c) = d.cloud.as_mut().filter(|c| c.doc == doc) {
                        c.members = n;
                    }
                }
            }
            Msg::Done(text) => {
                if let Some(d) = self.dialog.as_mut() {
                    d.loading = false;
                }
                self.notice = Some(text);
                self.last_list = None;
            }
            Msg::Failed(e) => {
                for st in self.docs.values_mut() {
                    st.pulling = false;
                    st.pushing = false;
                }
                self.listing = false;
                if let Some(d) = self.dialog.as_mut() {
                    d.loading = false;
                    d.error = Some(e.clone());
                }
                self.error = Some(e);
            }
        }
    }

    fn req_snapshot(&self) -> Option<(String, String, String)> {
        CURRENT.with(|c| c.borrow().clone())
    }

    /// Docs shared with me that are not here yet get a local copy; docs I lost access to become plain local copies.
    fn join_and_drop(&mut self, db: &mut Db, list: &[ListedDoc], counts: &HashMap<String, usize>, roles: &HashMap<String, String>) {
        let me = MY_ID.with(|m| m.borrow().clone());
        let online: HashSet<&str> = list.iter().map(|d| d.id.as_str()).collect();
        for d in list {
            let owner_name = d.profiles.clone().unwrap_or_default().display_name;
            let role = if d.owner == me { "owner".to_string() } else { roles.get(&d.id).cloned().unwrap_or_else(|| "edit".into()) };
            let members = counts.get(&d.id).copied().unwrap_or(0);
            let here = db.boards.iter().any(|b| b.cloud.as_ref().is_some_and(|c| c.doc == d.id)) || db.decks.iter().any(|x| x.cloud.as_ref().is_some_and(|c| c.doc == d.id));
            if !here && d.owner != me {
                let id = db.id();
                let cref = Some(CloudRef { doc: d.id.clone(), role, owner_name: owner_name.clone(), members });
                if d.kind == BOARD {
                    db.boards.push(IdeaBoard { id, name: d.title.clone(), cloud: cref, ..Default::default() });
                } else {
                    db.decks.push(Deck { id, name: d.title.clone(), cloud: cref, created: crate::data::now_ts(), updated: crate::data::now_ts(), ..Default::default() });
                }
                self.notice = Some(crate::i18n::fmt(crate::i18n::tr("{} shared “{}” with you"), &[&owner_name, &d.title]));
            } else {
                for c in db.boards.iter_mut().filter_map(|b| b.cloud.as_mut()).chain(db.decks.iter_mut().filter_map(|x| x.cloud.as_mut())) {
                    if c.doc == d.id {
                        c.members = members;
                        if !owner_name.is_empty() {
                            c.owner_name = owner_name.clone();
                        }
                        if d.owner != me {
                            if let Some(r) = roles.get(&d.id).cloned() {
                                c.role = r;
                            }
                        }
                    }
                }
            }
        }
        // lost access: keep what is here as a normal local copy
        let mut dropped = vec![];
        for b in db.boards.iter_mut() {
            if b.cloud.as_ref().is_some_and(|c| !online.contains(c.doc.as_str()) && !self.creating.contains(&b.id)) {
                dropped.push(b.name.clone());
                if let Some(c) = b.cloud.take() {
                    self.docs.remove(&c.doc);
                }
            }
        }
        for d in db.decks.iter_mut() {
            if d.cloud.as_ref().is_some_and(|c| !online.contains(c.doc.as_str()) && !self.creating.contains(&d.id)) {
                dropped.push(d.name.clone());
                if let Some(c) = d.cloud.take() {
                    self.docs.remove(&c.doc);
                }
            }
        }
        if let Some(n) = dropped.first() {
            self.notice = Some(crate::i18n::fmt(crate::i18n::tr("“{}” is no longer shared. Your copy stays here."), &[n]));
        }
    }

    // ---------- the share window ----------

    pub fn open_dialog(&mut self, ctx: &egui::Context, kind: &'static str, local: u64, db: &Db) {
        self.dialog = Some(ShareDialog { kind, local, email: String::new(), role: "edit".into(), people: vec![], loading: false, confirm_stop: false, error: None });
        if let Some(doc) = self.doc_of(db, kind, local) {
            self.load_people(ctx, &doc);
        }
    }

    fn doc_of(&self, db: &Db, kind: &str, local: u64) -> Option<String> {
        match kind {
            BOARD => db.boards.iter().find(|b| b.id == local).and_then(|b| b.cloud.as_ref().map(|c| c.doc.clone())),
            _ => db.decks.iter().find(|d| d.id == local).and_then(|d| d.cloud.as_ref().map(|c| c.doc.clone())),
        }
    }

    fn load_people(&mut self, ctx: &egui::Context, doc: &str) {
        let Some((url, key, token)) = self.req_snapshot() else { return };
        if let Some(d) = self.dialog.as_mut() {
            d.loading = true;
        }
        let doc = doc.to_string();
        self.spawn(ctx, move || {
            let r = agent()
                .post(&format!("{url}/rest/v1/rpc/doc_people"))
                .set("apikey", &key)
                .set("Authorization", &format!("Bearer {token}"))
                .send_json(json!({ "did": doc }));
            match r.and_then(|x| Ok(x.into_json::<Vec<Person>>()?)) {
                Ok(people) => Msg::People { doc, people },
                Err(e) => Msg::Failed(err_text(e)),
            }
        });
    }

    /// Invite whoever is typed in the dialog once the document exists online.
    fn invite_pending(&mut self, ctx: &egui::Context, doc: &str) {
        let Some(d) = self.dialog.as_mut() else { return };
        let email = d.email.trim().to_lowercase();
        if !email.contains('@') {
            return;
        }
        let role = d.role.clone();
        d.email.clear();
        d.loading = true;
        let Some((url, key, token)) = self.req_snapshot() else { return };
        let doc = doc.to_string();
        let tx = self.tx.clone();
        let ctx2 = ctx.clone();
        self.spawn(ctx, move || {
            let r = agent()
                .post(&format!("{url}/rest/v1/doc_members?on_conflict=doc_id,email"))
                .set("apikey", &key)
                .set("Authorization", &format!("Bearer {token}"))
                .set("Prefer", "resolution=merge-duplicates,return=minimal")
                .send_json(json!({ "doc_id": doc, "email": email, "role": role }));
            match r {
                Ok(_) => {
                    // refresh the list of people
                    let p = agent()
                        .post(&format!("{url}/rest/v1/rpc/doc_people"))
                        .set("apikey", &key)
                        .set("Authorization", &format!("Bearer {token}"))
                        .send_json(json!({ "did": doc }))
                        .and_then(|x| Ok(x.into_json::<Vec<Person>>()?));
                    if let Ok(people) = p {
                        let _ = tx.send(Msg::People { doc: doc.clone(), people });
                        ctx2.request_repaint();
                    }
                    Msg::Done(crate::i18n::fmt(crate::i18n::tr("Shared with {}"), &[&email]))
                }
                Err(e) => Msg::Failed(err_text(e)),
            }
        });
    }

    /// Invite button: makes the document online first if needed.
    pub fn invite(&mut self, ctx: &egui::Context, db: &Db) {
        if let Some(d) = self.dialog.as_mut() {
            d.error = None;
        }
        let Some(d) = self.dialog.as_ref() else { return };
        let (kind, local) = (d.kind, d.local);
        if let Some(doc) = self.doc_of(db, kind, local) {
            self.invite_pending(ctx, &doc);
            return;
        }
        // not online yet: create it, then invite
        let Some((url, key, token)) = self.req_snapshot() else { return };
        let title = match kind {
            BOARD => db.boards.iter().find(|b| b.id == local).map(|b| b.name.clone()),
            _ => db.decks.iter().find(|x| x.id == local).map(|x| x.name.clone()),
        }
        .unwrap_or_default();
        if let Some(d) = self.dialog.as_mut() {
            d.loading = true;
        }
        self.creating.insert(local);
        self.spawn(ctx, move || {
            let r = agent()
                .post(&format!("{url}/rest/v1/docs"))
                .set("apikey", &key)
                .set("Authorization", &format!("Bearer {token}"))
                .set("Prefer", "return=representation")
                .send_json(json!({ "kind": kind, "title": title }));
            match r.and_then(|x| Ok(x.into_json::<Vec<Value>>()?)) {
                Ok(rows) => match rows.first().and_then(|r| r["id"].as_str()) {
                    Some(id) => Msg::Created { kind, local, doc: id.to_string() },
                    None => Msg::Failed("No document id came back".into()),
                },
                Err(e) => Msg::Failed(err_text(e)),
            }
        });
    }

    pub fn set_role(&mut self, ctx: &egui::Context, doc: &str, email: &str, role: &str) {
        let Some((url, key, token)) = self.req_snapshot() else { return };
        if let Some(d) = self.dialog.as_mut() {
            if let Some(p) = d.people.iter_mut().find(|p| p.email == email) {
                p.role = role.to_string();
            }
        }
        let (doc, email, role) = (doc.to_string(), email.to_string(), role.to_string());
        let tx = self.tx.clone();
        self.spawn(ctx, move || {
            let r = agent()
                .request("PATCH", &format!("{url}/rest/v1/doc_members?doc_id=eq.{doc}&email=eq.{}", enc(&email)))
                .set("apikey", &key)
                .set("Authorization", &format!("Bearer {token}"))
                .set("Prefer", "return=minimal")
                .send_json(json!({ "role": role }));
            let _ = tx;
            match r {
                Ok(_) => Msg::Done(crate::i18n::tr("Access changed").to_string()),
                Err(e) => Msg::Failed(err_text(e)),
            }
        });
    }

    pub fn remove_person(&mut self, ctx: &egui::Context, doc: &str, email: &str) {
        let Some((url, key, token)) = self.req_snapshot() else { return };
        let (doc, email) = (doc.to_string(), email.to_string());
        if let Some(d) = self.dialog.as_mut() {
            d.people.retain(|p| p.email != email);
        }
        self.spawn(ctx, move || {
            let r = agent()
                .request("DELETE", &format!("{url}/rest/v1/doc_members?doc_id=eq.{doc}&email=eq.{}", enc(&email)))
                .set("apikey", &key)
                .set("Authorization", &format!("Bearer {token}"))
                .call();
            match r {
                Ok(_) => Msg::Done(crate::i18n::fmt(crate::i18n::tr("{} no longer has access"), &[&email])),
                Err(e) => Msg::Failed(err_text(e)),
            }
        });
    }

    /// Owner: delete the online copy for everyone. Member: leave. Either way the local copy stays.
    pub fn stop(&mut self, ctx: &egui::Context, db: &mut Db, kind: &str, local: u64, my_email: &str) {
        let Some(doc) = self.doc_of(db, kind, local) else { return };
        let owner = match kind {
            BOARD => db.boards.iter().find(|b| b.id == local).and_then(|b| b.cloud.as_ref()).is_some_and(|c| c.role == "owner"),
            _ => db.decks.iter().find(|d| d.id == local).and_then(|d| d.cloud.as_ref()).is_some_and(|c| c.role == "owner"),
        };
        match kind {
            BOARD => {
                if let Some(b) = db.boards.iter_mut().find(|b| b.id == local) {
                    b.cloud = None;
                }
            }
            _ => {
                if let Some(d) = db.decks.iter_mut().find(|d| d.id == local) {
                    d.cloud = None;
                }
            }
        }
        self.docs.remove(&doc);
        self.dialog = None;
        let Some((url, key, token)) = self.req_snapshot() else { return };
        let email = my_email.to_lowercase();
        self.spawn(ctx, move || {
            let r = if owner {
                agent().request("DELETE", &format!("{url}/rest/v1/docs?id=eq.{doc}")).set("apikey", &key).set("Authorization", &format!("Bearer {token}")).call()
            } else {
                agent()
                    .request("DELETE", &format!("{url}/rest/v1/doc_members?doc_id=eq.{doc}&email=eq.{}", enc(&email)))
                    .set("apikey", &key)
                    .set("Authorization", &format!("Bearer {token}"))
                    .call()
            };
            match r {
                Ok(_) => Msg::Done(if owner { crate::i18n::tr("Stopped sharing. Your copy stays here.") } else { crate::i18n::tr("You left. Your copy stays here.") }.to_string()),
                Err(e) => Msg::Failed(err_text(e)),
            }
        });
    }
}

// The current sign-in, refreshed every frame, so worker threads can use it.
thread_local! {
    static CURRENT: std::cell::RefCell<Option<(String, String, String)>> = const { std::cell::RefCell::new(None) };
    static MY_ID: std::cell::RefCell<String> = const { std::cell::RefCell::new(String::new()) };
}

/// Remember who is signed in for this frame.
pub fn set_current(account: &Account) {
    let v = account.auth().map(|(s, t)| (s.url, s.anon_key, t));
    CURRENT.with(|c| *c.borrow_mut() = v);
    MY_ID.with(|m| *m.borrow_mut() = account.user_id());
}
