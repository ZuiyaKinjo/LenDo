//! Everything LenDo stores. One JSON file in %APPDATA%\LenDo\data.json,
//! imported images live next to it in %APPDATA%\LenDo\media.

use chrono::{Datelike, Local, NaiveDate};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

pub fn today() -> NaiveDate {
    Local::now().date_naive()
}
pub fn now_ts() -> i64 {
    Local::now().timestamp()
}

/// %APPDATA%\LenDo on Windows, ~/Library/Application Support/LenDo on a Mac.
pub fn data_dir() -> PathBuf {
    let base = if cfg!(target_os = "macos") {
        std::env::var_os("HOME").map(|h| PathBuf::from(h).join("Library").join("Application Support"))
    } else {
        std::env::var_os("APPDATA").map(PathBuf::from)
    };
    base.unwrap_or_else(|| PathBuf::from(".")).join("LenDo")
}
pub fn data_file() -> PathBuf {
    data_dir().join("data.json")
}
pub fn media_dir() -> PathBuf {
    data_dir().join("media")
}
pub fn backup_dir() -> PathBuf {
    data_dir().join("backups")
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default, Hash)]
pub enum Status {
    Inquiry,
    #[default]
    Queued,
    InProgress,
    Review,
    Delivered,
}
impl Status {
    pub const ALL: [Status; 5] = [Status::Inquiry, Status::Queued, Status::InProgress, Status::Review, Status::Delivered];
    pub fn label(self) -> &'static str {
        match self {
            Status::Inquiry => crate::i18n::tr("Inquiry"),
            Status::Queued => crate::i18n::tr("Queued"),
            Status::InProgress => crate::i18n::tr("In progress"),
            Status::Review => crate::i18n::tr("Client review"),
            Status::Delivered => crate::i18n::tr("Delivered"),
        }
    }
    pub fn active(self) -> bool {
        matches!(self, Status::Queued | Status::InProgress | Status::Review)
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Kind {
    #[default]
    MV,
    PV,
    Animation,
    Teaser,
    Lyric,
    Thumbnail,
    Other,
}
impl Kind {
    pub const ALL: [Kind; 7] = [Kind::MV, Kind::PV, Kind::Animation, Kind::Teaser, Kind::Lyric, Kind::Thumbnail, Kind::Other];
    pub fn label(self) -> &'static str {
        match self {
            Kind::MV => "MV",
            Kind::PV => "PV",
            Kind::Animation => crate::i18n::tr("Animation"),
            Kind::Teaser => crate::i18n::tr("Teaser"),
            Kind::Lyric => crate::i18n::tr("Lyric video"),
            Kind::Thumbnail => crate::i18n::tr("Thumbnail"),
            Kind::Other => crate::i18n::tr("Other"),
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(default)]
pub struct Project {
    pub id: u64,
    pub title: String,
    pub client_id: Option<u64>,
    pub kind: Kind,
    pub status: Status,
    pub song: String,
    pub length_sec: u32,
    pub start: NaiveDate,
    pub deadline: NaiveDate,
    pub price: f64,
    /// "฿" or "$"; empty means the main currency from Settings
    pub currency: String,
    pub paid: bool,
    pub paid_on: Option<NaiveDate>,
    pub progress: u8,
    pub revisions: u8,
    pub color: u8,
    pub notes: String,
    pub folder: String,
    pub created: i64,
}
impl Default for Project {
    fn default() -> Self {
        let t = today();
        Self {
            id: 0,
            title: "Untitled project".into(),
            client_id: None,
            kind: Kind::MV,
            status: Status::Queued,
            song: String::new(),
            length_sec: 0,
            start: t,
            deadline: t + chrono::Duration::days(14),
            price: 0.0,
            currency: String::new(),
            paid: false,
            paid_on: None,
            progress: 0,
            revisions: 0,
            color: 0,
            notes: String::new(),
            folder: String::new(),
            created: now_ts(),
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(default)]
pub struct Client {
    pub id: u64,
    pub name: String,
    pub agency: String,
    pub youtube: String,
    pub twitter: String,
    pub email: String,
    pub discord: String,
    pub rate: String,
    pub notes: String,
    pub color: u8,
    /// profile picture in the media folder
    pub avatar: Option<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(default)]
pub struct Todo {
    pub id: u64,
    pub text: String,
    pub done: bool,
    pub done_on: Option<NaiveDate>,
    pub due: Option<NaiveDate>,
    pub project_id: Option<u64>,
    /// 0 none, 1 low, 2 medium, 3 high
    pub priority: u8,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(default)]
pub struct Event {
    pub id: u64,
    pub title: String,
    pub date: Option<NaiveDate>,
    pub time: String,
    pub color: u8,
    pub note: String,
}

// ---------- storyboard ----------

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(default)]
pub struct Clip {
    pub id: u64,
    /// index into the storyboard's layers
    pub track: usize,
    pub start: f32,
    pub dur: f32,
    pub title: String,
    pub image: Option<String>,
    pub note: String,
    pub camera: String,
    pub color: u8,
    /// audio file in the media folder, for clips on audio layers
    pub audio: Option<String>,
    /// where in the audio file this clip starts, in seconds
    pub src_in: f32,
    pub volume: f32,
    /// length still has to be read from the audio file
    pub fit: bool,
}
impl Default for Clip {
    fn default() -> Self {
        Self {
            id: 0,
            track: 0,
            start: 0.0,
            dur: 2.0,
            title: String::new(),
            image: None,
            note: String::new(),
            camera: String::new(),
            color: 0,
            audio: None,
            src_in: 0.0,
            volume: 1.0,
            fit: false,
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum LayerKind {
    #[default]
    Shots,
    Text,
    Audio,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(default)]
pub struct Layer {
    pub id: u64,
    pub name: String,
    pub kind: LayerKind,
    pub muted: bool,
    pub hidden: bool,
    pub volume: f32,
}
impl Default for Layer {
    fn default() -> Self {
        Self { id: 0, name: String::new(), kind: LayerKind::Shots, muted: false, hidden: false, volume: 1.0 }
    }
}
impl Layer {
    pub fn new(id: u64, name: &str, kind: LayerKind) -> Self {
        Self { id, name: name.into(), kind, ..Default::default() }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(default)]
pub struct Storyboard {
    pub id: u64,
    pub name: String,
    pub project_id: Option<u64>,
    pub fps: u32,
    pub bpm: f32,
    pub offset: f32,
    pub length: f32,
    /// layers, top first. Replaces `tracks` and `audio` from older files.
    pub layers: Vec<Layer>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub tracks: Vec<String>,
    pub clips: Vec<Clip>,
    pub zoom: f32,
    /// song file in the media folder
    pub audio: Option<String>,
    pub audio_name: String,
    /// where the song starts on the timeline, in seconds
    pub audio_offset: f32,
    pub volume: f32,
    pub muted: bool,
    pub created: i64,
    pub updated: i64,
}
impl Default for Storyboard {
    fn default() -> Self {
        Self {
            id: 0,
            name: "New storyboard".into(),
            project_id: None,
            fps: 30,
            bpm: 120.0,
            offset: 0.0,
            length: 60.0,
            layers: vec![Layer::new(1, "Shots", LayerKind::Shots), Layer::new(2, "Lyrics", LayerKind::Text), Layer::new(3, "Notes", LayerKind::Text)],
            tracks: vec![],
            clips: vec![],
            zoom: 60.0,
            audio: None,
            audio_name: String::new(),
            audio_offset: 0.0,
            volume: 1.0,
            muted: false,
            created: now_ts(),
            updated: now_ts(),
        }
    }
}

// ---------- design (slides) ----------

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum ElKind {
    #[default]
    Text,
    Rect,
    Ellipse,
    Image,
    Line,
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum HAlign {
    #[default]
    Left,
    Center,
    Right,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(default)]
pub struct Element {
    pub id: u64,
    pub kind: ElKind,
    /// slide units, the slide is 1920 x 1080
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub fill: [u8; 4],
    pub stroke: [u8; 4],
    pub stroke_w: f32,
    pub radius: f32,
    pub text: String,
    pub size: f32,
    pub bold: bool,
    pub align: HAlign,
    pub image: Option<String>,
}
impl Default for Element {
    fn default() -> Self {
        Self {
            id: 0,
            kind: ElKind::Text,
            x: 160.0,
            y: 160.0,
            w: 600.0,
            h: 120.0,
            fill: [237, 237, 237, 255],
            stroke: [0, 0, 0, 0],
            stroke_w: 0.0,
            radius: 0.0,
            text: String::new(),
            size: 64.0,
            bold: false,
            align: HAlign::Left,
            image: None,
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(default)]
pub struct Slide {
    pub id: u64,
    pub bg: [u8; 3],
    pub elements: Vec<Element>,
    pub notes: String,
}
impl Default for Slide {
    fn default() -> Self {
        Self { id: 0, bg: [24, 24, 27], elements: vec![], notes: String::new() }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(default)]
pub struct Deck {
    pub id: u64,
    pub name: String,
    pub project_id: Option<u64>,
    pub slides: Vec<Slide>,
    pub created: i64,
    pub updated: i64,
    /// set while this deck is shared online
    pub cloud: Option<CloudRef>,
    /// what the client wants, filled in here or on the shared link
    pub brief: Vec<BriefField>,
}

/// One line of a brief: "Deadline" → "March 3".
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct BriefField {
    pub label: String,
    pub value: String,
}

/// The questions a new brief starts with. Stored in English, shown translated.
pub const BRIEF_FIELDS: [&str; 7] = ["What it is", "Song or audio", "Length", "Deadline", "Budget", "Style and mood", "Notes"];

pub fn default_brief() -> Vec<BriefField> {
    BRIEF_FIELDS.iter().map(|l| BriefField { label: l.to_string(), value: String::new() }).collect()
}

/// A board or deck that lives online too, shared by email.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct CloudRef {
    /// the shared document's id on the server
    pub doc: String,
    /// "owner", "edit" or "view"
    pub role: String,
    /// who shared it, for "Shared by ..."
    pub owner_name: String,
    /// how many people besides the owner
    pub members: usize,
}

// ---------- idea board ----------

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum ItemKind {
    #[default]
    Sticky,
    Text,
    Rect,
    Ellipse,
    Image,
    Section,
    /// a freehand pen or highlighter stroke
    Draw,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(default)]
pub struct Item {
    pub id: u64,
    pub kind: ItemKind,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub color: u8,
    pub text: String,
    pub image: Option<String>,
    /// degrees, clockwise, around the item's center
    pub rot: f32,
    pub flip_x: bool,
    pub flip_y: bool,
    /// pen strokes: points inside the item, at the size in `base`, so resizing scales them
    pub pts: Vec<[f32; 2]>,
    pub base: [f32; 2],
    /// pen width in board units
    pub stroke: f32,
    /// pen color with opacity
    pub ink: [u8; 4],
    // Style. Every field's zero or None means "the kind's own look", so old boards are unchanged.
    /// text size in board units
    pub font: f32,
    /// 1 regular, 2 bold
    pub weight: u8,
    pub italic: bool,
    pub underline: bool,
    /// 1 left, 2 center, 3 right
    pub align: u8,
    pub text_color: Option<[u8; 4]>,
    pub fill: Option<[u8; 4]>,
    pub line: Option<[u8; 4]>,
    pub line_w: Option<f32>,
    pub round: Option<f32>,
    /// 0 solid to 1 invisible
    pub fade: f32,
    /// the whole text opens this address when clicked (empty: none)
    pub link: String,
    /// a YouTube address: this picture item is a video that plays on the board
    pub video: String,
    /// the part of the picture shown, in picture coordinates 0 to 1: [left, top, right, bottom].
    /// None fills the item and trims what does not fit.
    pub crop: Option<[f32; 4]>,
    /// fields from newer versions of LenDo, kept as they are so syncing never strips them
    #[serde(flatten)]
    pub extra: serde_json::Map<String, serde_json::Value>,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(default)]
pub struct Link {
    pub from: u64,
    pub to: u64,
    /// 0 straight, 1 curved, 2 elbow
    pub style: u8,
    pub dashed: bool,
    /// None follows the board's arrow color
    pub color: Option<[u8; 3]>,
    /// line width; 0 is the usual 1.5
    pub width: f32,
    /// 0 a head at the end, 1 both ends, 2 none
    pub heads: u8,
    #[serde(flatten)]
    pub extra: serde_json::Map<String, serde_json::Value>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(default)]
pub struct IdeaBoard {
    pub id: u64,
    pub name: String,
    pub project_id: Option<u64>,
    pub items: Vec<Item>,
    pub links: Vec<Link>,
    pub pan: [f32; 2],
    pub zoom: f32,
    pub created: i64,
    pub updated: i64,
    /// the board's own background; None follows the app theme
    pub bg: Option<[u8; 3]>,
    /// 0 dots, 1 lines, 2 nothing
    pub grid: u8,
    /// set while this board is shared online
    pub cloud: Option<CloudRef>,
    pub brief: Vec<BriefField>,
}
impl Default for IdeaBoard {
    fn default() -> Self {
        Self { id: 0, name: "New board".into(), project_id: None, items: vec![], links: vec![], pan: [0.0, 0.0], zoom: 1.0, created: now_ts(), updated: now_ts(), bg: None, grid: 0, cloud: None, brief: vec![] }
    }
}

// ---------- library, time, settings ----------

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(default)]
pub struct LibItem {
    pub id: u64,
    pub title: String,
    /// a link, or the full path of a file
    pub target: String,
    /// the old tab name, kept so older data still sorts itself
    pub tag: String,
    pub note: String,
    /// which tab it lives in
    pub tab: u64,
    /// a category inside that tab, e.g. "Abstract" under "MV/PV"
    pub category: String,
    pub tags: Vec<String>,
    /// unix seconds
    pub added: i64,
}

/// A Library tab. Files added to it are copied into its folder.
#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(default)]
pub struct LibTab {
    pub id: u64,
    pub name: String,
    /// where files go; empty means %APPDATA%\LenDo\library\<name>
    pub folder: String,
    pub categories: Vec<String>,
}

impl LibTab {
    /// The folder files dropped into this tab are copied to.
    pub fn dir(&self) -> PathBuf {
        if !self.folder.trim().is_empty() {
            return PathBuf::from(self.folder.trim());
        }
        let safe: String = self.name.chars().map(|c| if c.is_alphanumeric() || c == ' ' || c == '-' { c } else { '_' }).collect();
        data_dir().join("library").join(if safe.trim().is_empty() { format!("tab-{}", self.id) } else { safe.trim().to_string() })
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(default)]
pub struct TimeLog {
    pub project_id: u64,
    pub start: i64,
    pub secs: i64,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(default)]
pub struct Settings {
    pub name: String,
    pub currency: String,
    pub default_fps: u32,
    pub week_starts_monday: bool,
    /// "en" or "th"
    pub language: String,
    pub motion: bool,
    pub todo_done_top: bool,
    /// baht per US dollar, for totals that mix currencies
    pub usd_rate: f64,
    pub check_updates: bool,
    pub theme: Theme,
    /// spending limit per month in the main currency, 0 = none
    pub monthly_budget: f64,
    /// floating reference windows, reopened where they were left
    pub refs: Vec<RefSpec>,
    /// width of the Library's side preview
    pub lib_pane_w: f32,
    /// open Library previews in a big window in the middle instead of on the side
    pub lib_center: bool,
    /// moving and resizing on boards and designs does not line things up
    pub no_snap: bool,
}

/// A small always-on-top window that shows a storyboard, deck or board while you work elsewhere.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct RefSpec {
    pub id: u64,
    /// 0 storyboard, 1 deck, 2 idea board
    pub kind: u8,
    pub doc: u64,
    pub pinned: bool,
    pub hud: bool,
    /// slide or shot shown
    pub index: usize,
    pub zoom: f32,
    pub pan: [f32; 2],
    pub pos: Option<[f32; 2]>,
    pub size: [f32; 2],
}
impl Default for RefSpec {
    fn default() -> Self {
        Self { id: 0, kind: 0, doc: 0, pinned: true, hud: true, index: 0, zoom: 0.0, pan: [0.0, 0.0], pos: None, size: [520.0, 340.0] }
    }
}

/// Something bought: gear, software, assets, bills.
#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(default)]
pub struct Expense {
    pub id: u64,
    pub date: NaiveDate,
    pub title: String,
    pub amount: f64,
    /// "฿" or "$"; empty means the main currency
    pub currency: String,
    pub category: String,
    pub note: String,
}
impl Default for Expense {
    fn default() -> Self {
        Self { id: 0, date: today(), title: String::new(), amount: 0.0, currency: String::new(), category: "Other".into(), note: String::new() }
    }
}

/// Something to pay later: a subscription or bill that repeats, or a purchase you plan to make.
/// When its day comes LenDo asks whether you paid; a yes goes into spending.
#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(default)]
pub struct Upcoming {
    pub id: u64,
    pub title: String,
    pub amount: f64,
    /// "฿" or "$"; empty means the main currency
    pub currency: String,
    pub category: String,
    /// next time it is due; a planned purchase may have no date
    pub due: Option<NaiveDate>,
    /// months between payments: 1 monthly, 12 yearly, 0 once
    pub every: u32,
    /// day of the month it falls on, so short months do not shift it for good
    pub day: u32,
    pub paused: bool,
    /// "not yet" was answered on this day; ask again the day after
    pub snoozed: Option<NaiveDate>,
    pub note: String,
}
impl Default for Upcoming {
    fn default() -> Self {
        Self { id: 0, title: String::new(), amount: 0.0, currency: String::new(), category: "Bills".into(), due: Some(today()), every: 1, day: today().day(), paused: false, snoozed: None, note: String::new() }
    }
}
impl Upcoming {
    /// The next due date after this one, keeping the original day of the month.
    pub fn next_due(&self) -> Option<NaiveDate> {
        let d = self.due?;
        if self.every == 0 {
            return None;
        }
        let m = d.year() * 12 + d.month0() as i32 + self.every as i32;
        let (y, mo) = (m.div_euclid(12), m.rem_euclid(12) as u32 + 1);
        let last = (28..=31).rev().find(|dd| NaiveDate::from_ymd_opt(y, mo, *dd).is_some()).unwrap_or(28);
        NaiveDate::from_ymd_opt(y, mo, self.day.clamp(1, last))
    }
    /// Due now and not waved off for today.
    pub fn asking(&self, t: NaiveDate) -> bool {
        !self.paused && self.due.is_some_and(|d| d <= t) && self.snoozed != Some(t)
    }
}

/// A bigger goal broken into steps: a channel relaunch, a portfolio reel, learning a tool.
#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(default)]
pub struct Plan {
    pub id: u64,
    pub title: String,
    pub note: String,
    pub color: u8,
    pub target: Option<NaiveDate>,
    pub project_id: Option<u64>,
    pub steps: Vec<PlanStep>,
    /// 0 active, 1 paused, 2 done
    pub status: u8,
    pub created: i64,
}
impl Default for Plan {
    fn default() -> Self {
        Self { id: 0, title: String::new(), note: String::new(), color: 0, target: None, project_id: None, steps: vec![], status: 0, created: now_ts() }
    }
}
impl Plan {
    pub fn progress(&self) -> f32 {
        if self.steps.is_empty() {
            return if self.status == 2 { 1.0 } else { 0.0 };
        }
        self.steps.iter().filter(|s| s.done).count() as f32 / self.steps.len() as f32
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(default)]
pub struct PlanStep {
    pub id: u64,
    pub text: String,
    pub done: bool,
    pub due: Option<NaiveDate>,
}

/// How LenDo looks: the accent and what sits behind the pages.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct Theme {
    pub accent: [u8; 3],
    /// "solid", "gradient" or "image" (an image or an animated GIF)
    pub kind: String,
    pub color1: [u8; 3],
    pub color2: [u8; 3],
    /// gradient direction in degrees, 0 = left to right
    pub angle: f32,
    /// stored name in the media folder
    pub image: Option<String>,
    /// blur radius in pixels at 1080p
    pub blur: f32,
    /// black laid over the image so text stays readable, 0..1
    pub darken: f32,
    /// how much of the graphite page surface covers the backdrop, 0..1
    pub cover: f32,
    /// opacity of cards, panels and toolbars, 0..1
    pub boxes: f32,
    /// blur of what shows through see-through boxes, px at 1080p
    pub glass: f32,
}
impl Default for Theme {
    fn default() -> Self {
        Self {
            accent: crate::theme::ACCENT_DEFAULT,
            kind: "solid".into(),
            color1: [0x14, 0x14, 0x15],
            color2: [0x2a, 0x1c, 0x16],
            angle: 135.0,
            image: None,
            blur: 0.0,
            darken: 0.35,
            cover: 1.0,
            boxes: 1.0,
            glass: 24.0,
        }
    }
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            name: String::new(),
            currency: "฿".into(),
            default_fps: 30,
            week_starts_monday: true,
            language: "en".into(),
            motion: true,
            todo_done_top: false,
            usd_rate: 33.0,
            check_updates: true,
            theme: Theme::default(),
            monthly_budget: 0.0,
            refs: vec![],
            lib_pane_w: 400.0,
            lib_center: false,
            no_snap: false,
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(default)]
pub struct Db {
    pub version: u32,
    pub next_id: u64,
    pub projects: Vec<Project>,
    pub clients: Vec<Client>,
    pub todos: Vec<Todo>,
    pub events: Vec<Event>,
    pub storyboards: Vec<Storyboard>,
    pub decks: Vec<Deck>,
    pub boards: Vec<IdeaBoard>,
    pub library: Vec<LibItem>,
    pub lib_tabs: Vec<LibTab>,
    pub expenses: Vec<Expense>,
    pub upcoming: Vec<Upcoming>,
    pub plans: Vec<Plan>,
    pub time_logs: Vec<TimeLog>,
    /// (project id, start timestamp) while a timer runs
    pub timer: Option<(u64, i64)>,
    pub settings: Settings,
}

impl Db {
    /// A new id. Ids come from the clock plus a per-run salt, so two people adding items to the
    /// same shared board never pick the same one. They stay under 2^53 so web pages hold them exactly.
    pub fn id(&mut self) -> u64 {
        static SALT: std::sync::OnceLock<u64> = std::sync::OnceLock::new();
        let salt = *SALT.get_or_init(|| {
            let n = chrono::Utc::now().timestamp_subsec_nanos() as u64;
            (n ^ (std::process::id() as u64).wrapping_mul(2654435761)) & 0x3ff
        });
        let ms = chrono::Utc::now().timestamp_millis().max(0) as u64;
        self.next_id = (self.next_id + 1).max((ms << 10) | salt);
        self.next_id
    }

    pub fn project(&self, id: Option<u64>) -> Option<&Project> {
        id.and_then(|id| self.projects.iter().find(|p| p.id == id))
    }
    pub fn client(&self, id: Option<u64>) -> Option<&Client> {
        id.and_then(|id| self.clients.iter().find(|c| c.id == id))
    }
    pub fn client_name(&self, id: Option<u64>) -> String {
        self.client(id).map(|c| c.name.clone()).unwrap_or_else(|| crate::i18n::tr("No client").into())
    }
    pub fn project_title(&self, id: Option<u64>) -> String {
        self.project(id).map(|p| p.title.clone()).unwrap_or_default()
    }

    /// Currency symbol a project is priced in.
    pub fn cur_of(&self, p: &Project) -> String {
        if p.currency.is_empty() { self.settings.currency.clone() } else { p.currency.clone() }
    }

    /// Pay an upcoming item: record it as spending today and move it to its next date.
    /// A one-time purchase leaves the list.
    pub fn pay_upcoming(&mut self, id: u64) {
        let Some(i) = self.upcoming.iter().position(|u| u.id == id) else { return };
        let u = self.upcoming[i].clone();
        let eid = self.id();
        self.expenses.push(Expense { id: eid, date: today(), title: u.title.clone(), amount: u.amount, currency: u.currency.clone(), category: u.category.clone(), note: String::new() });
        self.skip_upcoming(id);
    }

    /// Move to the next date without spending anything (or drop a one-time item).
    pub fn skip_upcoming(&mut self, id: u64) {
        let Some(i) = self.upcoming.iter().position(|u| u.id == id) else { return };
        match self.upcoming[i].next_due() {
            Some(n) => {
                self.upcoming[i].due = Some(n);
                self.upcoming[i].snoozed = None;
            }
            None => {
                self.upcoming.remove(i);
            }
        }
    }

    /// Any amount in the main currency.
    pub fn to_main(&self, amount: f64, cur: &str) -> f64 {
        let main = &self.settings.currency;
        let rate = if self.settings.usd_rate > 0.0 { self.settings.usd_rate } else { 33.0 };
        if cur.is_empty() || cur == main {
            amount
        } else if cur == "$" && main == "฿" {
            amount * rate
        } else if cur == "฿" && main == "$" {
            amount / rate
        } else {
            amount
        }
    }

    /// A project's price in the main currency, for totals.
    pub fn price_main(&self, p: &Project) -> f64 {
        let main = &self.settings.currency;
        let cur = self.cur_of(p);
        let rate = if self.settings.usd_rate > 0.0 { self.settings.usd_rate } else { 33.0 };
        if &cur == main {
            p.price
        } else if cur == "$" && main == "฿" {
            p.price * rate
        } else if cur == "฿" && main == "$" {
            p.price / rate
        } else {
            p.price
        }
    }

    /// Bring files written by older versions up to date.
    pub fn migrate(&mut self) {
        // Library tabs: the fixed list became tabs you can rename, reorder and give folders
        if self.lib_tabs.is_empty() {
            for name in ["Reference", "Fonts", "Music", "SFX", "Assets", "Tutorial", "Tools"] {
                let id = self.id();
                self.lib_tabs.push(LibTab { id, name: name.into(), ..Default::default() });
            }
        }
        let first = self.lib_tabs[0].id;
        let tabs = self.lib_tabs.clone();
        for it in self.library.iter_mut() {
            if it.tab == 0 || !tabs.iter().any(|t| t.id == it.tab) {
                it.tab = tabs.iter().find(|t| t.name.eq_ignore_ascii_case(&it.tag)).map(|t| t.id).unwrap_or(first);
            }
            if it.added == 0 {
                it.added = now_ts();
            }
        }
        if self.version < 2 {
            // LenDo now defaults to baht
            if self.settings.currency == "$" {
                self.settings.currency = "฿".into();
            }
            if self.settings.usd_rate <= 0.0 {
                self.settings.usd_rate = 33.0;
            }
            self.settings.check_updates = true;
        }
        let mut next = self.next_id;
        for sb in self.storyboards.iter_mut() {
            // older files have `tracks` and one `audio` song; missing `layers` come back as the defaults,
            // so look at the old fields themselves rather than at whether layers exist
            if !sb.tracks.is_empty() || sb.layers.is_empty() {
                let names = if sb.tracks.is_empty() { vec!["Shots".to_string(), "Lyrics".into(), "Notes".into()] } else { std::mem::take(&mut sb.tracks) };
                sb.layers.clear();
                for (i, n) in names.iter().enumerate() {
                    next += 1;
                    sb.layers.push(Layer::new(next, n, if i == 0 { LayerKind::Shots } else { LayerKind::Text }));
                }
            }
            {
                if let Some(a) = sb.audio.take() {
                    next += 1;
                    let mut layer = Layer::new(next, if sb.audio_name.is_empty() { "Song" } else { &sb.audio_name }, LayerKind::Audio);
                    layer.muted = sb.muted;
                    layer.volume = sb.volume;
                    let track = sb.layers.len();
                    sb.layers.push(layer);
                    next += 1;
                    let title = if sb.audio_name.is_empty() { "Song".to_string() } else { sb.audio_name.clone() };
                    sb.clips.push(Clip {
                        id: next,
                        track,
                        start: sb.audio_offset.max(0.0),
                        src_in: (-sb.audio_offset).max(0.0),
                        dur: (sb.length - sb.audio_offset.max(0.0)).max(1.0),
                        title,
                        audio: Some(a),
                        color: 3,
                        fit: true,
                        ..Default::default()
                    });
                }
            }
            sb.tracks.clear();
            for c in sb.clips.iter_mut() {
                if c.volume <= 0.0 && c.audio.is_some() {
                    c.volume = 1.0;
                }
            }
        }
        self.next_id = next;
        self.version = 2;
    }

    pub fn tracked_secs(&self, project: u64) -> i64 {
        let mut s: i64 = self.time_logs.iter().filter(|l| l.project_id == project).map(|l| l.secs).sum();
        if let Some((p, start)) = self.timer {
            if p == project {
                s += now_ts() - start;
            }
        }
        s
    }

    pub fn start_timer(&mut self, project: u64) {
        self.stop_timer();
        self.timer = Some((project, now_ts()));
    }
    pub fn stop_timer(&mut self) {
        if let Some((p, start)) = self.timer.take() {
            let secs = now_ts() - start;
            if secs > 0 {
                self.time_logs.push(TimeLog { project_id: p, start, secs });
            }
        }
    }

    pub fn load() -> (Db, Option<String>) {
        let path = data_file();
        match std::fs::read_to_string(&path) {
            Ok(text) => match serde_json::from_str::<Db>(&text) {
                Ok(mut db) => {
                    db.migrate();
                    // keep one copy of the last good file from each launch
                    let _ = std::fs::create_dir_all(backup_dir());
                    let _ = std::fs::write(backup_dir().join("last-launch.json"), &text);
                    (db, None)
                }
                Err(e) => {
                    let keep = data_dir().join(format!("data.broken-{}.json", now_ts()));
                    let _ = std::fs::copy(&path, &keep);
                    let mut db = Db::sample();
                    db.migrate();
                    (db, Some(format!("Could not read data.json ({e}). A copy was kept as {}", keep.display())))
                }
            },
            Err(_) => {
                let mut db = Db::sample();
                db.migrate();
                (db, None)
            }
        }
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).unwrap_or_default()
    }

    pub fn write(json: &str) -> std::io::Result<()> {
        std::fs::create_dir_all(data_dir())?;
        let tmp = data_dir().join("data.json.tmp");
        std::fs::write(&tmp, json)?;
        std::fs::rename(&tmp, data_file())
    }

    /// First launch: a small, believable studio so every page has something to show.
    pub fn sample() -> Db {
        let mut db = Db { version: 1, next_id: 10, ..Default::default() };
        let t = today();
        let d = |n: i64| t + chrono::Duration::days(n);

        let clients = [
            ("Hoshimiya Ruri", "Indie", 0u8, "@ruri_hoshimiya"),
            ("Kurone Mio", "Lumina Production", 4, "@kuronemio"),
            ("Aster Vale", "Indie", 3, "@astervale_ch"),
            ("Natsuha Rin", "Prism Live", 2, "@natsuha_rin"),
        ];
        let mut cids = vec![];
        for (name, agency, color, tw) in clients {
            let id = db.id();
            cids.push(id);
            db.clients.push(Client {
                id,
                name: name.into(),
                agency: agency.into(),
                twitter: tw.into(),
                color,
                rate: "Full MV from ฿28,000, PV from ฿14,000".into(),
                ..Default::default()
            });
        }

        let projects = [
            ("Starlit Letter — original song MV", 0, Kind::MV, Status::InProgress, -12, 9, 35000.0, 55u8, "Starlit Letter"),
            ("Kurone 3D debut PV", 1, Kind::PV, Status::Review, -20, 3, 18000.0, 90, ""),
            ("Aster birthday cover", 2, Kind::MV, Status::Queued, 2, 24, 24000.0, 0, "Yoru ni Kakeru (cover)"),
            ("Rin anniversary teaser", 3, Kind::Teaser, Status::InProgress, -4, 6, 9000.0, 35, ""),
            ("Ruri stream opening", 0, Kind::Animation, Status::Delivered, -40, -18, 13000.0, 100, ""),
            ("Mio lyric video", 1, Kind::Lyric, Status::Inquiry, 10, 38, 15000.0, 0, "Kagerou"),
        ];
        let mut pids = vec![];
        for (title, ci, kind, status, s, e, price, prog, song) in projects {
            let id = db.id();
            pids.push(id);
            let delivered = status == Status::Delivered;
            db.projects.push(Project {
                id,
                title: title.into(),
                client_id: Some(cids[ci]),
                kind,
                status,
                song: song.into(),
                start: d(s),
                deadline: d(e),
                price,
                paid: delivered,
                paid_on: if delivered { Some(d(e + 2)) } else { None },
                progress: prog,
                color: db.clients[ci].color,
                length_sec: 210,
                ..Default::default()
            });
        }

        let todos = [
            ("Send Starlit Letter animatic to client", Some(1), Some(0), 3),
            ("Clean up chorus lyric timing", Some(2), Some(0), 2),
            ("Export 3D debut PV v2 for review", Some(1), Some(1), 3),
            ("Ask Aster for model PSD and logo", Some(-0), Some(2), 2),
            ("Update rate sheet", None, None, 1),
        ];
        for (text, due, proj, pr) in todos {
            let id = db.id();
            db.todos.push(Todo {
                id,
                text: text.into(),
                due: due.map(|n: i64| d(n)),
                project_id: proj.map(|i: usize| pids[i]),
                priority: pr,
                ..Default::default()
            });
        }

        let id = db.id();
        db.events.push(Event { id, title: "Call with Lumina Production".into(), date: Some(d(2)), time: "20:00".into(), color: 4, note: String::new() });
        let id = db.id();
        db.events.push(Event { id, title: "Ruri live premiere".into(), date: Some(d(10)), time: "21:00".into(), color: 0, note: String::new() });

        // storyboard
        let sid = db.id();
        let mut sb = Storyboard { id: sid, name: "Starlit Letter — boards".into(), project_id: Some(pids[0]), bpm: 128.0, length: 90.0, updated: now_ts() - 3 * 3600, ..Default::default() };
        let shots = [
            (0.0, 3.75, "Night sky, slow push in", "Push in"),
            (3.75, 3.75, "Ruri at the window, letter in hand", "Medium"),
            (7.5, 1.875, "Close up: eyes open", "ECU"),
            (9.375, 5.625, "Title card, stars draw the logo", "Static"),
            (15.0, 7.5, "Verse 1: walk through the town", "Tracking"),
        ];
        for (s, du, title, cam) in shots {
            let id = db.id();
            sb.clips.push(Clip { id, track: 0, start: s, dur: du, title: title.into(), camera: cam.into(), color: 0, ..Default::default() });
        }
        for (s, du, title) in [(15.0, 3.75, "hoshi no kazu dake"), (18.75, 3.75, "tegami wo kaita")] {
            let id = db.id();
            sb.clips.push(Clip { id, track: 1, start: s, dur: du, title: title.into(), color: 7, ..Default::default() });
        }
        let id = db.id();
        sb.clips.push(Clip { id, track: 2, start: 9.375, dur: 1.0, title: "Hit: bass drop, flash".into(), color: 1, ..Default::default() });
        db.storyboards.push(sb);

        // a deck
        let did = db.id();
        let mut deck = Deck { id: did, name: "Starlit Letter — pitch".into(), project_id: Some(pids[0]), slides: vec![], created: now_ts() - 6 * 86_400, updated: now_ts() - 2 * 86_400, cloud: None, brief: vec![] };
        let s1 = db.id();
        let e1 = db.id();
        let e2 = db.id();
        let e3 = db.id();
        deck.slides.push(Slide {
            id: s1,
            bg: [20, 20, 22],
            notes: String::new(),
            elements: vec![
                Element { id: e3, kind: ElKind::Rect, x: 120.0, y: 120.0, w: 12.0, h: 220.0, fill: [255, 122, 69, 255], ..Default::default() },
                Element { id: e1, kind: ElKind::Text, x: 168.0, y: 120.0, w: 1400.0, h: 140.0, text: "Starlit Letter".into(), size: 120.0, bold: true, ..Default::default() },
                Element {
                    id: e2,
                    kind: ElKind::Text,
                    x: 168.0,
                    y: 280.0,
                    w: 1400.0,
                    h: 80.0,
                    text: "Music video concept for Hoshimiya Ruri · 3:30 · 128 BPM".into(),
                    size: 44.0,
                    fill: [161, 161, 166, 255],
                    ..Default::default()
                },
            ],
        });
        db.decks.push(deck);

        // idea board
        let bid = db.id();
        let mut board = IdeaBoard { id: bid, name: "Starlit Letter — ideas".into(), project_id: Some(pids[0]), updated: now_ts() - 26 * 3600, ..Default::default() };
        let notes = [
            (-260.0, -120.0, 2u8, "Letters turn into paper stars on the chorus"),
            (0.0, -120.0, 0, "Palette: midnight blue, warm window light"),
            (260.0, -120.0, 4, "Loop the window shot at the end"),
            (0.0, 120.0, 3, "Bridge: everything goes quiet, one star"),
        ];
        let mut ids = vec![];
        for (x, y, c, t) in notes {
            let id = db.id();
            ids.push(id);
            board.items.push(Item { id, kind: ItemKind::Sticky, x, y, w: 200.0, h: 200.0, color: c, text: t.into(), image: None, ..Default::default() });
        }
        let id = db.id();
        board.items.push(Item { id, kind: ItemKind::Text, x: -260.0, y: -220.0, w: 520.0, h: 48.0, color: 0, text: "Chorus moments".into(), image: None, ..Default::default() });
        board.links.push(Link { from: ids[0], to: ids[3], ..Default::default() });
        db.boards.push(board);

        for (title, target, tag) in [
            ("Free lyric fonts list", "https://fonts.google.com/?subset=japanese", "Fonts"),
            ("Ruri model sheet", "", "Reference"),
        ] {
            let id = db.id();
            db.library.push(LibItem { id, title: title.into(), target: target.into(), tag: tag.into(), note: String::new(), ..Default::default() });
        }

        db.time_logs.push(TimeLog { project_id: pids[0], start: now_ts() - 86_400, secs: 3 * 3600 + 40 * 60 });
        db.time_logs.push(TimeLog { project_id: pids[1], start: now_ts() - 2 * 86_400, secs: 6 * 3600 });
        let _ = t.year();
        db
    }
}

pub fn fmt_date(d: NaiveDate) -> String {
    crate::i18n::date(d, if crate::i18n::is_th() { "%-d %b" } else { "%b %-d" })
}

pub fn days_label(d: NaiveDate) -> String {
    use crate::i18n::{fmt, tr};
    let n = (d - today()).num_days();
    match n {
        0 => tr("today").into(),
        1 => tr("tomorrow").into(),
        -1 => tr("yesterday").into(),
        n if n < 0 => fmt(tr("{} days late"), &[&-n]),
        n => fmt(tr("in {} days"), &[&n]),
    }
}

pub fn parse_date(s: &str) -> Option<NaiveDate> {
    NaiveDate::parse_from_str(s.trim(), "%Y-%m-%d").ok()
}

pub fn fmt_hours(secs: i64) -> String {
    let h = secs / 3600;
    let m = (secs % 3600) / 60;
    format!("{h}h {m:02}m")
}

pub fn fmt_clock(secs: i64) -> String {
    let h = secs / 3600;
    let m = (secs % 3600) / 60;
    let s = secs % 60;
    format!("{h:02}:{m:02}:{s:02}")
}

/// Timecode like 00:01:23:12 at the given fps.
pub fn timecode(t: f32, fps: u32) -> String {
    let fps = fps.max(1);
    let total_frames = (t.max(0.0) * fps as f32).floor() as u32;
    let fr = total_frames % fps;
    let secs = total_frames / fps;
    format!("{:02}:{:02}:{:02}:{:02}", secs / 3600, (secs / 60) % 60, secs % 60, fr)
}
