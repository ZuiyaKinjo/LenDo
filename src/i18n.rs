//! English / Thai. Interface strings are written in English and looked up in
//! `i18n_th.tsv` (one `English<TAB>Thai` pair per line) when Thai is on.

use chrono::NaiveDate;
use std::collections::HashMap;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU8, Ordering};

static LANG: AtomicU8 = AtomicU8::new(0);
static TH: OnceLock<HashMap<&'static str, &'static str>> = OnceLock::new();

pub fn set_lang(code: &str) {
    LANG.store(if code == "th" { 1 } else { 0 }, Ordering::Relaxed);
}
pub fn is_th() -> bool {
    LANG.load(Ordering::Relaxed) == 1
}

fn table() -> &'static HashMap<&'static str, &'static str> {
    TH.get_or_init(|| {
        include_str!("i18n_th.tsv")
            .lines()
            .filter(|l| !l.trim().is_empty() && !l.starts_with('#'))
            .filter_map(|l| l.split_once('\t'))
            .map(|(en, th)| (en, th.trim_end_matches('\r')))
            .collect()
    })
}

/// Translate a UI string. Unknown strings stay English.
pub fn tr(s: &'static str) -> &'static str {
    if !is_th() {
        return s;
    }
    table().get(s).copied().unwrap_or(s)
}

/// Fill `{}` slots in a translated template, in order.
pub fn fmt(template: &str, args: &[&dyn std::fmt::Display]) -> String {
    let mut out = String::with_capacity(template.len() + 16);
    let mut it = args.iter();
    let mut rest = template;
    while let Some(i) = rest.find("{}") {
        out.push_str(&rest[..i]);
        if let Some(a) = it.next() {
            out.push_str(&a.to_string());
        }
        rest = &rest[i + 2..];
    }
    out.push_str(rest);
    out
}

/// Dates in the current language.
pub fn date(d: NaiveDate, pattern: &str) -> String {
    if is_th() {
        d.format_localized(pattern, chrono::Locale::th_TH).to_string()
    } else {
        d.format(pattern).to_string()
    }
}

/// "3 days ago", "just now"
pub fn ago(ts: i64) -> String {
    let secs = (crate::data::now_ts() - ts).max(0);
    let (n, unit) = if secs < 60 {
        return tr("just now").to_string();
    } else if secs < 3600 {
        (secs / 60, if secs / 60 == 1 { "minute" } else { "minutes" })
    } else if secs < 86_400 {
        (secs / 3600, if secs / 3600 == 1 { "hour" } else { "hours" })
    } else if secs < 86_400 * 30 {
        (secs / 86_400, if secs / 86_400 == 1 { "day" } else { "days" })
    } else if secs < 86_400 * 365 {
        (secs / (86_400 * 30), if secs / (86_400 * 30) == 1 { "month" } else { "months" })
    } else {
        (secs / (86_400 * 365), if secs / (86_400 * 365) == 1 { "year" } else { "years" })
    };
    if is_th() {
        let th = match unit {
            "minute" | "minutes" => "นาที",
            "hour" | "hours" => "ชั่วโมง",
            "day" | "days" => "วัน",
            "month" | "months" => "เดือน",
            _ => "ปี",
        };
        format!("{n} {th}ที่แล้ว")
    } else {
        format!("{n} {unit} ago")
    }
}
