// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.

//! Pure integration helpers mirroring:
//! - `src/zen/integrations/providers/GoogleIntegration.sys.mjs`
//! - `src/zen/integrations/providers/GoogleCalendarIntegration.sys.mjs`
//! - `src/zen/integrations/providers/ZenGoogleCalendarAgenda.sys.mjs`
//! - `src/zen/integrations/providers/ZenGmailFeed.sys.mjs`
//! - `src/zen/integrations/providers/ZenGithubPulls.sys.mjs`
//! - `src/zen/integrations/providers/ZenFigmaApi.sys.mjs`
//! - `src/zen/integrations/providers/ZenNotionApi.sys.mjs`
//! - `src/zen/integrations/providers/NotionIntegration.sys.mjs`

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Value, json};

use crate::crypto::sha1_hex;
use crate::live_folders::is_http_or_https_url;

// ---------------------------------------------------------------------------
// Date/time parsing (Howard Hinnant civil-from-days / days-from-civil)
// ---------------------------------------------------------------------------

fn is_leap_year(y: i64) -> bool {
    (y % 4 == 0 && y % 100 != 0) || y % 400 == 0
}

fn days_in_month(y: i64, m: u32) -> u32 {
    match m {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if is_leap_year(y) => 29,
        2 => 28,
        _ => 0,
    }
}

fn days_from_civil(y: i64, m: u32, d: u32) -> i64 {
    let y_adj = y - if m <= 2 { 1 } else { 0 };
    let era = y_adj.div_euclid(400);
    let yoe = (y_adj - era * 400) as u64;
    let m_u = m as u64;
    let d_u = d as u64;
    let doy = (153 * (if m_u > 2 { m_u - 3 } else { m_u + 9 }) + 2) / 5 + d_u - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe as i64 - 719_468
}

fn parse_ascii_digits(s: &str, count: usize) -> Option<(u32, &str)> {
    if s.len() < count || !s.as_bytes()[..count].iter().all(u8::is_ascii_digit) {
        return None;
    }
    let val = s[..count].parse::<u32>().ok()?;
    Some((val, &s[count..]))
}

/// Parses an ISO 8601 date (`YYYY-MM-DD`, UTC midnight) or timestamp with an
/// explicit timezone (`Z` or `[+-]HH:?MM`) into Unix milliseconds.
pub fn parse_iso8601_ms(raw: &str) -> Option<i64> {
    let s = raw.trim();
    let (year_neg, rest) = if let Some(after) = s.strip_prefix('-') {
        (true, after)
    } else if let Some(after) = s.strip_prefix('+') {
        (false, after)
    } else {
        (false, s)
    };
    let (year_u, rest) = parse_ascii_digits(rest, 4)?;
    let year = if year_neg {
        -(year_u as i64)
    } else {
        year_u as i64
    };
    let rest = rest.strip_prefix('-')?;
    let (month, rest) = parse_ascii_digits(rest, 2)?;
    let rest = rest.strip_prefix('-')?;
    let (day, rest) = parse_ascii_digits(rest, 2)?;
    if !(1..=12).contains(&month) || day == 0 || day > days_in_month(year, month) {
        return None;
    }
    let date_days = days_from_civil(year, month, day);
    if rest.is_empty() {
        return date_days.checked_mul(86_400_000);
    }

    let first = rest.as_bytes()[0];
    if !matches!(first, b'T' | b't' | b' ') {
        return None;
    }
    let rest = &rest[1..];
    let (hour, rest) = parse_ascii_digits(rest, 2)?;
    let rest = rest.strip_prefix(':')?;
    let (minute, rest) = parse_ascii_digits(rest, 2)?;
    if minute >= 60 {
        return None;
    }

    let (second, rest) = if let Some(after_colon) = rest.strip_prefix(':') {
        let (sec, r) = parse_ascii_digits(after_colon, 2)?;
        if sec >= 60 {
            return None;
        }
        (sec, r)
    } else {
        (0, rest)
    };

    let (millis, rest) = if let Some(after_dot) = rest.strip_prefix('.') {
        let end = after_dot
            .bytes()
            .position(|b| !b.is_ascii_digit())
            .unwrap_or(after_dot.len());
        if end == 0 {
            return None;
        }
        let frac = &after_dot[..end];
        let mut ms = 0_u32;
        for i in 0..3 {
            let d = frac.as_bytes().get(i).map_or(0, |b| (b - b'0') as u32);
            ms = ms * 10 + d;
        }
        (ms, &after_dot[end..])
    } else {
        (0, rest)
    };

    if hour > 24 || (hour == 24 && (minute != 0 || second != 0 || millis != 0)) {
        return None;
    }

    let offset_ms: i64 = if matches!(rest, "Z" | "z") {
        0
    } else if let Some(tz_rest) = rest.strip_prefix('+') {
        parse_tz_offset_ms(tz_rest)?
    } else if let Some(tz_rest) = rest.strip_prefix('-') {
        -parse_tz_offset_ms(tz_rest)?
    } else {
        // Explicit timezone required so local-time strings are resolved by JS.
        return None;
    };

    let day_ms = date_days.checked_mul(86_400_000)?;
    let time_ms = (hour as i64) * 3_600_000
        + (minute as i64) * 60_000
        + (second as i64) * 1_000
        + millis as i64;
    day_ms.checked_add(time_ms)?.checked_sub(offset_ms)
}

fn parse_tz_offset_ms(s: &str) -> Option<i64> {
    let (tz_h, rest) = parse_ascii_digits(s, 2)?;
    let tz_m = if rest.is_empty() {
        0
    } else {
        let rest = rest.strip_prefix(':').unwrap_or(rest);
        let (m, after) = parse_ascii_digits(rest, 2)?;
        if !after.is_empty() {
            return None;
        }
        m
    };
    if tz_h > 23 || tz_m > 59 {
        return None;
    }
    Some((tz_h as i64) * 3_600_000 + (tz_m as i64) * 60_000)
}

// ---------------------------------------------------------------------------
// Google Integration & Google Calendar
// ---------------------------------------------------------------------------

/// Builds the `SAPISIDHASH` / `SAPISID1PHASH` / `SAPISID3PHASH` header value.
pub fn google_sapisid_auth(
    ts_ms: i64,
    origin: &str,
    sapisid: Option<&str>,
    sapisid_1p: Option<&str>,
    sapisid_3p: Option<&str>,
) -> String {
    let mut parts = Vec::with_capacity(3);
    for (scheme, cookie) in [
        ("SAPISIDHASH", sapisid),
        ("SAPISID1PHASH", sapisid_1p),
        ("SAPISID3PHASH", sapisid_3p),
    ] {
        if let Some(value) = cookie.filter(|v| !v.is_empty()) {
            let input = format!("{ts_ms} {value} {origin}");
            parts.push(format!("{scheme} {ts_ms}_{}", sha1_hex(input.as_bytes())));
        }
    }
    parts.join(" ")
}

/// Returns `""` when `key` is a build placeholder (`no-...-key`), else `key`.
pub fn google_calendar_usable_key(key: &str) -> String {
    if key.starts_with("no-") && key.ends_with("-key") {
        String::new()
    } else {
        key.to_owned()
    }
}

fn json_truthy(value: Option<&Value>) -> bool {
    match value {
        None | Some(Value::Null | Value::Bool(false)) => false,
        Some(Value::Bool(true) | Value::Array(_) | Value::Object(_)) => true,
        Some(Value::Number(n)) => n.as_f64().is_some_and(|x| x != 0.0 && !x.is_nan()),
        Some(Value::String(s)) => !s.is_empty(),
    }
}

/// Selects visible calendars (`selected && !hidden`), falling back to the primary email.
pub fn google_calendar_select_calendars(
    items: &[Value],
    fallback_email: Option<&str>,
) -> Vec<Value> {
    let mut shown: Vec<Value> = items
        .iter()
        .filter(|cal| json_truthy(cal.get("selected")) && !json_truthy(cal.get("hidden")))
        .cloned()
        .collect();
    if shown.is_empty() {
        return match fallback_email {
            Some(email) => vec![json!({
                "id": email,
                "primary": true,
            })],
            None => Vec::new(),
        };
    }
    shown.sort_by_key(|cal| !json_truthy(cal.get("primary")));
    shown
}

/// Flattens per-calendar event lists, deduplicates by `id`, filters to active window,
/// and sorts all-day events first then ascending by `start`.
pub fn google_calendar_merge_events(lists: &[Vec<Value>], now_ms: f64, end_ms: f64) -> Vec<Value> {
    let mut seen: BTreeSet<String> = BTreeSet::new();
    let mut merged: Vec<Value> = Vec::new();
    for list in lists {
        for item in list {
            let id_key = item
                .get("id")
                .map(|v| v.to_string())
                .unwrap_or_else(|| "null".to_owned());
            if !seen.insert(id_key) {
                continue;
            }
            let all_day = json_truthy(item.get("allDay"));
            let keep = if all_day {
                item.get("end")
                    .and_then(Value::as_f64)
                    .is_some_and(|e| e > now_ms)
            } else {
                item.get("start")
                    .and_then(Value::as_f64)
                    .is_some_and(|s| s < end_ms)
            };
            if keep {
                merged.push(item.clone());
            }
        }
    }
    merged.sort_by(|a, b| {
        let a_all = i32::from(json_truthy(a.get("allDay")));
        let b_all = i32::from(json_truthy(b.get("allDay")));
        b_all.cmp(&a_all).then_with(|| {
            let a_start = a.get("start").and_then(Value::as_f64).unwrap_or(0.0);
            let b_start = b.get("start").and_then(Value::as_f64).unwrap_or(0.0);
            a_start.total_cmp(&b_start)
        })
    });
    merged
}

/// Returns whether `url` is an `http:` or `https:` URL.
pub fn calendar_is_web_url(url: &str) -> bool {
    is_http_or_https_url(url)
}

fn collapse_whitespace(raw: &str) -> String {
    raw.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn is_ascii_word(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

fn is_email_local_byte(b: u8) -> bool {
    is_ascii_word(b) || matches!(b, b'.' | b'+' | b'-')
}

fn is_email_domain_byte(b: u8) -> bool {
    is_ascii_word(b) || b == b'-'
}

fn is_valid_aria_email(s: &str) -> bool {
    if s.is_empty()
        || s.bytes()
            .any(|b| matches!(b, b')' | b'"' | b' ' | b'\t' | b'\r' | b'\n'))
    {
        return false;
    }
    let Some((local, domain)) = s.split_once('@') else {
        return false;
    };
    !local.is_empty() && !domain.is_empty() && !domain.contains('@')
}

/// Extracts the signed-in Google account email from a Google Calendar page HTML.
pub fn calendar_find_account_email(html: &str) -> String {
    let mut search = html;
    while let Some(pos) = search.find("aria-label=\"") {
        let after = &search[pos + "aria-label=\"".len()..];
        let Some(end_quote) = after.find('"') else {
            break;
        };
        let label = &after[..end_quote];
        let mut inner = label;
        while let Some(open) = inner.find('(') {
            let after_open = &inner[open + 1..];
            if let Some(close) = after_open.find(')') {
                let candidate = &after_open[..close];
                if is_valid_aria_email(candidate) {
                    return candidate.to_owned();
                }
                inner = after_open;
            } else {
                break;
            }
        }
        search = &after[end_quote + 1..];
    }

    let bytes = html.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if !is_email_local_byte(bytes[i]) {
            i += 1;
            continue;
        }
        let start = i;
        while i < bytes.len() && is_email_local_byte(bytes[i]) {
            i += 1;
        }
        if i >= bytes.len() || bytes[i] != b'@' {
            continue;
        }
        let at = i;
        i += 1;
        let dom_start = i;
        while i < bytes.len() && is_email_domain_byte(bytes[i]) {
            i += 1;
        }
        if i == dom_start {
            continue;
        }
        let mut dot_count = 0;
        let mut last_ok = i;
        while i < bytes.len() && bytes[i] == b'.' {
            let seg_start = i + 1;
            let mut j = seg_start;
            while j < bytes.len() && is_email_domain_byte(bytes[j]) {
                j += 1;
            }
            if j == seg_start {
                break;
            }
            dot_count += 1;
            last_ok = j;
            i = j;
        }
        if dot_count > 0 && at > start {
            let candidate = &html[start..last_ok];
            let lower = candidate.to_ascii_lowercase();
            if !lower.contains("gstatic.")
                && !lower.contains("googleusercontent.")
                && !lower.contains("schema.")
                && !lower.contains("w3.")
            {
                return candidate.to_owned();
            }
        }
    }
    String::new()
}

fn event_time_ms(part: Option<&Value>, local_times: &BTreeMap<String, f64>) -> f64 {
    let Some(part) = part else {
        return f64::NAN;
    };
    if let Some(dt) = part
        .get("dateTime")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
    {
        if let Some(ms) = parse_iso8601_ms(dt) {
            return ms as f64;
        }
        if let Some(&ms) = local_times.get(dt) {
            return ms;
        }
        return f64::NAN;
    }
    if let Some(date) = part
        .get("date")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
    {
        let midnight = format!("{date}T00:00:00");
        if let Some(&ms) = local_times.get(&midnight).or_else(|| local_times.get(date)) {
            return ms;
        }
        if let Some(ms) = parse_iso8601_ms(date) {
            return ms as f64;
        }
    }
    f64::NAN
}

fn f64_to_json(val: f64) -> Value {
    if !val.is_finite() {
        return Value::Null;
    }
    if val.fract() == 0.0 && val.abs() < (1_i64 << 53) as f64 {
        json!(val as i64)
    } else {
        json!(val)
    }
}

/// Parses a Google Calendar `events.list` payload into sorted agenda items.
pub fn calendar_parse_events(payload: &Value, local_times: &BTreeMap<String, f64>) -> Vec<Value> {
    let Some(raw_items) = payload.get("items").and_then(Value::as_array) else {
        return Vec::new();
    };
    let mut items = Vec::new();
    for event in raw_items {
        if event.get("status").and_then(Value::as_str) == Some("cancelled") {
            continue;
        }
        let title = collapse_whitespace(event.get("summary").and_then(Value::as_str).unwrap_or(""));
        if title.is_empty() {
            continue;
        }
        let start_part = event.get("start");
        let end_part = event.get("end");
        let has_date = start_part
            .and_then(|s| s.get("date"))
            .is_some_and(|v| json_truthy(Some(v)));
        let has_date_time = start_part
            .and_then(|s| s.get("dateTime"))
            .is_some_and(|v| json_truthy(Some(v)));
        let all_day = has_date && !has_date_time;

        let video = event
            .get("hangoutLink")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .or_else(|| {
                event
                    .get("conferenceData")
                    .and_then(|c| c.get("entryPoints"))
                    .and_then(Value::as_array)
                    .and_then(|eps| {
                        eps.iter().find(|p| {
                            p.get("entryPointType").and_then(Value::as_str) == Some("video")
                        })
                    })
                    .and_then(|p| p.get("uri"))
                    .and_then(Value::as_str)
            })
            .unwrap_or("");
        let meet_url = if calendar_is_web_url(video) {
            video
        } else {
            ""
        };
        let location =
            collapse_whitespace(event.get("location").and_then(Value::as_str).unwrap_or(""));
        let html_link = event.get("htmlLink").and_then(Value::as_str).unwrap_or("");

        let mut obj = serde_json::Map::new();
        if let Some(id) = event.get("id") {
            obj.insert("id".to_owned(), id.clone());
        }
        obj.insert("title".to_owned(), Value::String(title));
        obj.insert("allDay".to_owned(), Value::Bool(all_day));
        obj.insert(
            "start".to_owned(),
            f64_to_json(event_time_ms(start_part, local_times)),
        );
        obj.insert(
            "end".to_owned(),
            f64_to_json(event_time_ms(end_part, local_times)),
        );
        obj.insert("htmlLink".to_owned(), Value::String(html_link.to_owned()));
        obj.insert("meetUrl".to_owned(), Value::String(meet_url.to_owned()));
        obj.insert("location".to_owned(), Value::String(location));
        obj.insert("color".to_owned(), Value::String(String::new()));
        items.push(Value::Object(obj));
    }
    items.sort_by(|a, b| {
        let a_all = i32::from(json_truthy(a.get("allDay")));
        let b_all = i32::from(json_truthy(b.get("allDay")));
        b_all.cmp(&a_all).then_with(|| {
            let a_start = a.get("start").and_then(Value::as_f64).unwrap_or(f64::NAN);
            let b_start = b.get("start").and_then(Value::as_f64).unwrap_or(f64::NAN);
            if a_start.is_nan() || b_start.is_nan() {
                std::cmp::Ordering::Equal
            } else {
                a_start.total_cmp(&b_start)
            }
        })
    });
    items
}

fn percent_decode(raw: &str) -> String {
    let bytes = raw.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            let hi = (bytes[i + 1] as char).to_digit(16);
            let lo = (bytes[i + 2] as char).to_digit(16);
            if let (Some(h), Some(l)) = (hi, lo) {
                out.push(((h << 4) | l) as u8);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8(out).unwrap_or_else(|_| raw.to_owned())
}

/// Resolves the Google account slot/email scope from `/{app}/u/{slot}` or `?authuser=`.
pub fn google_integration_scope(app: &str, file_path: &str, query: &str) -> String {
    let needle = format!("/{app}/u/");
    let in_path = file_path.find(&needle).and_then(|pos| {
        let rest = &file_path[pos + needle.len()..];
        let end = rest.find('/').unwrap_or(rest.len());
        let seg = &rest[..end];
        (!seg.is_empty()).then_some(seg)
    });
    let chosen = in_path.map(str::to_owned).or_else(|| {
        let q = query.strip_prefix('?').unwrap_or(query);
        for pair in q.split('&') {
            if pair.is_empty() {
                continue;
            }
            let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
            let key_dec = percent_decode(&k.replace('+', " "));
            if key_dec == "authuser" {
                let val_dec = percent_decode(&v.replace('+', " "));
                if !val_dec.is_empty() {
                    return Some(val_dec);
                }
                return None;
            }
        }
        None
    });
    match chosen {
        Some(raw) => {
            if in_path.is_some() {
                percent_decode(&raw).to_lowercase()
            } else {
                raw.to_lowercase()
            }
        }
        None => "0".to_owned(),
    }
}

// ---------------------------------------------------------------------------
// Gmail Atom feed (zero-dependency namespace-aware XML parser)
// ---------------------------------------------------------------------------

/// Extracts the `message_id` query parameter from a Gmail entry href.
pub fn gmail_message_id_of(href: &str) -> String {
    let bytes = href.as_bytes();
    let needle = b"message_id=";
    let mut i = 0;
    while i + needle.len() < bytes.len() {
        if matches!(bytes[i], b'?' | b'&') && bytes[i + 1..].starts_with(needle) {
            let start = i + 1 + needle.len();
            let end = bytes[start..]
                .iter()
                .position(|&b| b == b'&' || b == b'#')
                .map_or(bytes.len(), |off| start + off);
            return if end > start {
                href[start..end].to_owned()
            } else {
                String::new()
            };
        }
        i += 1;
    }
    String::new()
}

#[derive(Debug)]
struct XmlElement {
    local_name: String,
    attrs: Vec<(String, String)>,
    children: Vec<XmlNode>,
}

#[derive(Debug)]
enum XmlNode {
    Element(XmlElement),
    Text(String),
}

impl XmlElement {
    fn text_content(&self) -> String {
        let mut out = String::new();
        self.append_text(&mut out);
        out
    }

    fn append_text(&self, out: &mut String) {
        for child in &self.children {
            match child {
                XmlNode::Text(t) => out.push_str(t),
                XmlNode::Element(el) => el.append_text(out),
            }
        }
    }

    fn first_descendant(&self, local_name: &str) -> Option<&XmlElement> {
        for child in &self.children {
            if let XmlNode::Element(el) = child {
                if el.local_name == local_name {
                    return Some(el);
                }
                if let Some(found) = el.first_descendant(local_name) {
                    return Some(found);
                }
            }
        }
        None
    }

    fn collect_descendants<'a>(&'a self, local_name: &str, out: &mut Vec<&'a XmlElement>) {
        for child in &self.children {
            if let XmlNode::Element(el) = child {
                if el.local_name == local_name {
                    out.push(el);
                }
                el.collect_descendants(local_name, out);
            }
        }
    }

    fn attr(&self, name: &str) -> Option<&str> {
        self.attrs
            .iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.as_str())
    }
}

fn local_name_of(qname: &str) -> String {
    qname
        .rsplit_once(':')
        .map_or(qname, |(_, local)| local)
        .to_owned()
}

fn decode_xml_entities(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut rest = raw;
    while let Some(amp) = rest.find('&') {
        out.push_str(&rest[..amp]);
        let after_amp = &rest[amp + 1..];
        let Some(semi) = after_amp.find(';') else {
            out.push('&');
            rest = after_amp;
            continue;
        };
        let entity = &after_amp[..semi];
        let decoded = match entity {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            _ if entity.starts_with("#x") || entity.starts_with("#X") => {
                u32::from_str_radix(&entity[2..], 16)
                    .ok()
                    .and_then(char::from_u32)
            }
            _ if entity.starts_with('#') => {
                entity[1..].parse::<u32>().ok().and_then(char::from_u32)
            }
            _ => None,
        };
        if let Some(ch) = decoded {
            out.push(ch);
            rest = &after_amp[semi + 1..];
        } else {
            out.push('&');
            rest = after_amp;
        }
    }
    out.push_str(rest);
    out
}

fn skip_doctype(s: &str) -> Option<&str> {
    let mut depth = 0usize;
    let mut in_quote: Option<u8> = None;
    let bytes = s.as_bytes();
    for (i, &b) in bytes.iter().enumerate() {
        if let Some(q) = in_quote {
            if b == q {
                in_quote = None;
            }
            continue;
        }
        match b {
            b'"' | b'\'' => in_quote = Some(b),
            b'[' => depth += 1,
            b']' => depth = depth.saturating_sub(1),
            b'>' if depth == 0 => return Some(&s[i + 1..]),
            _ => {}
        }
    }
    None
}

fn is_xml_ws(c: char) -> bool {
    matches!(c, ' ' | '\t' | '\r' | '\n')
}

fn is_xml_name_char(c: char) -> bool {
    c.is_alphanumeric() || matches!(c, '_' | '-' | '.' | ':')
}

fn parse_xml_document(xml: &str) -> Option<XmlElement> {
    let mut rest = xml.strip_prefix('\u{feff}').unwrap_or(xml);
    let mut stack: Vec<(String, XmlElement)> = Vec::new();
    let mut root: Option<XmlElement> = None;

    while !rest.is_empty() {
        if rest.starts_with('<') {
            if let Some(after) = rest.strip_prefix("<!--") {
                let end = after.find("-->")?;
                rest = &after[end + 3..];
            } else if let Some(after) = rest.strip_prefix("<![CDATA[") {
                let end = after.find("]]>")?;
                if let Some((_, parent)) = stack.last_mut() {
                    parent.children.push(XmlNode::Text(after[..end].to_owned()));
                } else if !after[..end].trim().is_empty() {
                    return None;
                }
                rest = &after[end + 3..];
            } else if let Some(after) = rest.strip_prefix("<?") {
                let end = after.find("?>")?;
                rest = &after[end + 2..];
            } else if let Some(after) = rest.strip_prefix("<!DOCTYPE") {
                rest = skip_doctype(after)?;
            } else if let Some(after) = rest.strip_prefix("</") {
                let end = after.find('>')?;
                let close_qname = after[..end].trim();
                let (open_qname, elem) = stack.pop()?;
                if open_qname != close_qname {
                    return None;
                }
                if let Some((_, parent)) = stack.last_mut() {
                    parent.children.push(XmlNode::Element(elem));
                } else if root.is_some() {
                    return None;
                } else {
                    root = Some(elem);
                }
                rest = &after[end + 1..];
            } else {
                // Start tag
                let after = &rest[1..];
                let name_end = after
                    .char_indices()
                    .find(|&(_, c)| !is_xml_name_char(c))
                    .map_or(after.len(), |(idx, _)| idx);
                if name_end == 0 {
                    return None;
                }
                let qname = after[..name_end].to_owned();
                let mut cursor = &after[name_end..];
                let mut attrs = Vec::new();
                let self_closing;
                loop {
                    cursor = cursor.trim_start_matches(is_xml_ws);
                    if let Some(after_sc) = cursor.strip_prefix("/>") {
                        self_closing = true;
                        rest = after_sc;
                        break;
                    }
                    if let Some(after_gt) = cursor.strip_prefix('>') {
                        self_closing = false;
                        rest = after_gt;
                        break;
                    }
                    let attr_end = cursor
                        .char_indices()
                        .find(|&(_, c)| !is_xml_name_char(c))
                        .map_or(cursor.len(), |(idx, _)| idx);
                    if attr_end == 0 {
                        return None;
                    }
                    let attr_name = cursor[..attr_end].to_owned();
                    cursor = cursor[attr_end..].trim_start_matches(is_xml_ws);
                    cursor = cursor.strip_prefix('=')?.trim_start_matches(is_xml_ws);
                    let quote = cursor.chars().next()?;
                    if quote != '"' && quote != '\'' {
                        return None;
                    }
                    let val_after = &cursor[1..];
                    let val_end = val_after.find(quote)?;
                    let attr_val = decode_xml_entities(&val_after[..val_end]);
                    attrs.push((attr_name, attr_val));
                    cursor = &val_after[val_end + 1..];
                }
                if root.is_some() && stack.is_empty() {
                    return None;
                }
                let elem = XmlElement {
                    local_name: local_name_of(&qname),
                    attrs,
                    children: Vec::new(),
                };
                if self_closing {
                    if let Some((_, parent)) = stack.last_mut() {
                        parent.children.push(XmlNode::Element(elem));
                    } else if root.is_some() {
                        return None;
                    } else {
                        root = Some(elem);
                    }
                } else {
                    stack.push((qname, elem));
                }
            }
        } else {
            let next_lt = rest.find('<').unwrap_or(rest.len());
            let chunk = &rest[..next_lt];
            if let Some((_, parent)) = stack.last_mut() {
                parent
                    .children
                    .push(XmlNode::Text(decode_xml_entities(chunk)));
            } else if !chunk.trim().is_empty() {
                return None;
            }
            rest = &rest[next_lt..];
        }
    }

    if !stack.is_empty() {
        return None;
    }
    root
}

fn find_feed_email(title: &str) -> Option<String> {
    let bytes = title.as_bytes();
    let mut i = 0;
    while i + 4 <= bytes.len() {
        let word_boundary = i == 0 || !is_ascii_word(bytes[i - 1]);
        if word_boundary
            && bytes[i..].starts_with(b"for")
            && bytes.get(i + 3).is_some_and(|b| b.is_ascii_whitespace())
        {
            let rest = title[i + 3..].trim_start();
            let token = rest.split_whitespace().next().unwrap_or("");
            if let Some(at) = token.find('@')
                && at > 0
                && at + 1 < token.len()
            {
                return Some(token.to_owned());
            }
        }
        i += 1;
    }
    None
}

fn text_of(parent: &XmlElement, name: &str) -> String {
    parent
        .first_descendant(name)
        .map(|el| el.text_content().trim().to_owned())
        .unwrap_or_default()
}

/// Parses a Gmail Atom inbox feed XML document into `{ email, messages }`.
pub fn gmail_parse_inbox_feed(xml: &str) -> Option<Value> {
    let feed = parse_xml_document(xml)?;
    if feed.local_name != "feed" {
        return None;
    }
    let email = find_feed_email(&text_of(&feed, "title"));
    let mut entries = Vec::new();
    feed.collect_descendants("entry", &mut entries);
    let mut messages: Vec<Value> = entries
        .into_iter()
        .map(|entry| {
            let author = entry.first_descendant("author");
            let href = entry
                .first_descendant("link")
                .and_then(|link| link.attr("href"))
                .unwrap_or("");
            let modified = text_of(entry, "modified");
            let date_str = if modified.is_empty() {
                text_of(entry, "issued")
            } else {
                modified
            };
            let time = parse_iso8601_ms(&date_str).unwrap_or(0);
            json!({
                "id": gmail_message_id_of(href),
                "title": text_of(entry, "title"),
                "snippet": text_of(entry, "summary"),
                "sender": author.map(|a| text_of(a, "name")).unwrap_or_default(),
                "senderEmail": author.map(|a| text_of(a, "email")).unwrap_or_default(),
                "time": time,
            })
        })
        .collect();
    messages.sort_by(|a, b| {
        let bt = b.get("time").and_then(Value::as_i64).unwrap_or(0);
        let at = a.get("time").and_then(Value::as_i64).unwrap_or(0);
        bt.cmp(&at)
    });
    Some(json!({
        "email": email,
        "messages": messages,
    }))
}

// ---------------------------------------------------------------------------
// GitHub Pulls
// ---------------------------------------------------------------------------

/// Parses `/{owner}/{repo}/pull/{number}(?:/|$)` into `{ repo, number }`.
pub fn github_parse_pull_url(file_path: &str) -> Option<Value> {
    let rest = file_path.strip_prefix('/')?;
    let mut parts = rest.split('/');
    let owner = parts.next().filter(|s| !s.is_empty())?;
    let repo = parts.next().filter(|s| !s.is_empty())?;
    if parts.next()? != "pull" {
        return None;
    }
    let num_str = parts
        .next()
        .filter(|s| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit()))?;
    let number = num_str.parse::<u64>().ok()?;
    Some(json!({
        "repo": format!("{owner}/{repo}"),
        "number": number,
    }))
}

/// Strips a trailing `[bot]` suffix from a GitHub login.
pub fn github_author_name(login: Option<&str>) -> String {
    let raw = login.unwrap_or("");
    raw.strip_suffix("[bot]").unwrap_or(raw).to_owned()
}

/// Converts a GitHub dashboard pull-request JSON entry into the panel item model.
pub fn github_pull_item(pr: &Value) -> Value {
    let display_login = pr
        .get("author")
        .and_then(|a| a.get("displayLogin"))
        .and_then(Value::as_str);
    let author = github_author_name(display_login);
    let repo_val = pr.get("repoNameWithOwner").cloned().unwrap_or(Value::Null);
    let num_val = pr.get("number").cloned().unwrap_or(Value::Null);
    let id = match pr.get("id") {
        Some(v) if !v.is_null() => v.clone(),
        _ => {
            let repo_str = repo_val.as_str().unwrap_or("undefined");
            let num_str = match &num_val {
                Value::Number(n) => n.to_string(),
                Value::String(s) => s.clone(),
                _ => "undefined".to_owned(),
            };
            Value::String(format!("{repo_str}#{num_str}"))
        }
    };
    let avatar_url = if author.is_empty() {
        String::new()
    } else {
        format!("https://github.com/{author}.png?size=40")
    };
    let state = pr
        .get("displayState")
        .filter(|v| !v.is_null())
        .or_else(|| pr.get("state").filter(|v| !v.is_null()))
        .cloned()
        .unwrap_or_else(|| Value::String("OPEN".to_owned()));
    let updated_at = pr
        .get("updatedAt")
        .and_then(Value::as_str)
        .and_then(parse_iso8601_ms)
        .unwrap_or(0);

    let mut obj = serde_json::Map::new();
    obj.insert("id".to_owned(), id);
    obj.insert("repo".to_owned(), repo_val);
    obj.insert("number".to_owned(), num_val);
    obj.insert(
        "title".to_owned(),
        pr.get("title")
            .filter(|v| !v.is_null())
            .cloned()
            .unwrap_or_else(|| Value::String(String::new())),
    );
    obj.insert("author".to_owned(), Value::String(author));
    obj.insert("avatarUrl".to_owned(), Value::String(avatar_url));
    if let Some(url) = pr.get("permalink") {
        obj.insert("url".to_owned(), url.clone());
    }
    obj.insert("state".to_owned(), state);
    obj.insert(
        "isDraft".to_owned(),
        Value::Bool(json_truthy(pr.get("isDraft"))),
    );
    obj.insert(
        "commentCount".to_owned(),
        pr.get("commentCount")
            .filter(|v| !v.is_null())
            .cloned()
            .unwrap_or_else(|| json!(0)),
    );
    obj.insert("updatedAt".to_owned(), json!(updated_at));
    Value::Object(obj)
}

// ---------------------------------------------------------------------------
// Figma API
// ---------------------------------------------------------------------------

/// Parses a Figma `recent_files` response into items sorted most recently touched first.
pub fn figma_parse_recent_files(json_val: &Value) -> Option<Vec<Value>> {
    let files = json_val
        .get("meta")
        .and_then(|m| m.get("recent_files"))
        .and_then(Value::as_array)?;
    let mut out: Vec<Value> = files
        .iter()
        .filter(|file| json_truthy(file.get("key")))
        .map(|file| {
            let ts = file
                .get("touched_at")
                .filter(|v| !v.is_null())
                .or_else(|| file.get("updated_at"))
                .and_then(Value::as_str)
                .and_then(parse_iso8601_ms)
                .unwrap_or(0);
            json!({
                "id": file.get("key").cloned().unwrap_or(Value::Null),
                "title": file.get("name").filter(|v| !v.is_null()).cloned().unwrap_or_else(|| Value::String(String::new())),
                "icon": null,
                "time": ts,
            })
        })
        .collect();
    out.sort_by(|a, b| {
        let bt = b.get("time").and_then(Value::as_i64).unwrap_or(0);
        let at = a.get("time").and_then(Value::as_i64).unwrap_or(0);
        bt.cmp(&at)
    });
    Some(out)
}

// ---------------------------------------------------------------------------
// Notion API & Integration
// ---------------------------------------------------------------------------

fn notion_unwrap(record: Option<&Value>) -> Option<&Value> {
    let value = record?.get("value")?;
    if let Some(obj) = value.as_object()
        && obj.contains_key("value")
        && obj.contains_key("role")
    {
        obj.get("value")
    } else {
        Some(value)
    }
}

/// Lists Notion workspaces from `loadUserContent`, preserving sidebar `space_view` order.
pub fn notion_workspaces_of(json_val: &Value) -> Vec<Value> {
    let Some(spaces) = json_val
        .get("recordMap")
        .and_then(|r| r.get("space"))
        .and_then(Value::as_object)
    else {
        return Vec::new();
    };
    let mut seen: BTreeSet<String> = BTreeSet::new();
    let mut ids: Vec<String> = Vec::new();
    if let Some(views) = json_val
        .get("recordMap")
        .and_then(|r| r.get("space_view"))
        .and_then(Value::as_object)
    {
        for view in views.values() {
            if let Some(id) = notion_unwrap(Some(view))
                .and_then(|v| v.get("space_id"))
                .and_then(Value::as_str)
                && spaces.contains_key(id)
                && seen.insert(id.to_owned())
            {
                ids.push(id.to_owned());
            }
        }
    }
    for key in spaces.keys() {
        if seen.insert(key.clone()) {
            ids.push(key.clone());
        }
    }
    ids.into_iter()
        .map(|id| {
            let name = notion_unwrap(spaces.get(&id))
                .and_then(|v| v.get("name"))
                .filter(|v| !v.is_null())
                .cloned()
                .unwrap_or_else(|| Value::String(String::new()));
            json!({ "id": id, "name": name })
        })
        .collect()
}

/// Parses Notion `getRecentPageVisits` items sorted most recently visited first.
pub fn notion_parse_recent_pages(json_val: &Value) -> Vec<Value> {
    let Some(pages) = json_val.get("pages").and_then(Value::as_array) else {
        return Vec::new();
    };
    let mut out: Vec<Value> = pages
        .iter()
        .filter(|page| json_truthy(page.get("id")))
        .map(|page| {
            let time = page
                .get("visitedAt")
                .and_then(|v| match v {
                    Value::Number(n) => n.as_f64(),
                    Value::String(s) => s.trim().parse::<f64>().ok(),
                    _ => None,
                })
                .filter(|t| t.is_finite())
                .unwrap_or(0.0);
            json!({
                "id": page.get("id").cloned().unwrap_or(Value::Null),
                "title": page.get("name").filter(|v| !v.is_null()).cloned().unwrap_or_else(|| Value::String(String::new())),
                "icon": page.get("iconEmoji").filter(|v| !v.is_null()).cloned().unwrap_or_else(|| Value::String(String::new())),
                "time": f64_to_json(time),
            })
        })
        .collect();
    out.sort_by(|a, b| {
        let bt = b.get("time").and_then(Value::as_f64).unwrap_or(0.0);
        let at = a.get("time").and_then(Value::as_f64).unwrap_or(0.0);
        bt.total_cmp(&at)
    });
    out
}

/// Builds a Notion page URL using the tab's origin, Unicode slug, and hyphen-stripped page ID.
pub fn notion_item_url(origin: &str, id: Option<&str>, title: Option<&str>) -> String {
    let Some(raw_id) = id.filter(|s| !s.is_empty()) else {
        return format!("{origin}/");
    };
    let mut slug = String::new();
    let mut in_dash = false;
    for ch in title.unwrap_or("").chars() {
        if ch.is_alphabetic() || ch.is_numeric() {
            slug.push(ch);
            in_dash = false;
        } else if !in_dash {
            slug.push('-');
            in_dash = true;
        }
    }
    let slug = slug.trim_matches('-');
    let compact_id: String = raw_id.chars().filter(|&c| c != '-').collect();
    if slug.is_empty() {
        format!("{origin}/p/{compact_id}")
    } else {
        format!("{origin}/p/{slug}-{compact_id}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn iso8601_and_sapisid_auth() {
        assert_eq!(parse_iso8601_ms("1970-01-01"), Some(0));
        assert_eq!(
            parse_iso8601_ms("2026-12-09T10:00:00.25Z"),
            Some(parse_iso8601_ms("2026-12-09T12:00:00.250+02:00").unwrap())
        );
        assert_eq!(parse_iso8601_ms("2026-02-29"), None);
        assert!(parse_iso8601_ms("2024-02-29T00:00:00Z").is_some());
        assert_eq!(parse_iso8601_ms("2026-12-09T10:00:00"), None);

        let auth = google_sapisid_auth(
            1234,
            "https://calendar.google.com",
            Some("a"),
            None,
            Some("c"),
        );
        let expected_a = sha1_hex(b"1234 a https://calendar.google.com");
        let expected_c = sha1_hex(b"1234 c https://calendar.google.com");
        assert_eq!(
            auth,
            format!("SAPISIDHASH 1234_{expected_a} SAPISID3PHASH 1234_{expected_c}")
        );
        assert_eq!(google_calendar_usable_key("no-calendar-key"), "");
        assert_eq!(google_calendar_usable_key("real-key"), "real-key");
    }

    #[test]
    fn calendar_gmail_github_figma_and_notion_helpers() {
        assert_eq!(
            calendar_find_account_email(
                r#"<a aria-label="Google Account: Ada (ada@example.com)"></a>"#
            ),
            "ada@example.com"
        );
        assert_eq!(
            calendar_find_account_email(
                r#"<a aria-label="Account (Work (nested@example.com))"></a>"#
            ),
            "nested@example.com"
        );
        assert_eq!(
            calendar_find_account_email(
                r#"<img src="x.gstatic.com/a@b.gstatic.com"/>hi@example.org"#
            ),
            "hi@example.org"
        );
        assert_eq!(
            google_integration_scope("mail", "/mail/u/2/#inbox", ""),
            "2"
        );
        assert_eq!(
            google_integration_scope("mail", "/mail/", "?authuser=User%40Example.com"),
            "user@example.com"
        );
        assert_eq!(google_integration_scope("mail", "/mail/", ""), "0");

        let feed = gmail_parse_inbox_feed(
            r#"<?xml version="1.0"?><!DOCTYPE feed [<!ELEMENT feed ANY>]><!--c--><feed xmlns="http://purl.org/atom/ns#"><title>Gmail - Inbox for me@example.com</title><entry Ġ="x"><title>First &amp; best</title><summary><![CDATA[Hi <you>]]></summary><link href="https://mail.google.com/mail?account_id=x&amp;message_id=m1&amp;view=conv"/><modified>2026-12-09T10:00:00Z</modified><author><name>Alice</name><email>a@example.com</email></author></entry></feed>"#,
        )
        .unwrap();
        assert_eq!(feed["email"], "me@example.com");
        assert_eq!(feed["messages"][0]["id"], "m1");
        assert_eq!(feed["messages"][0]["title"], "First & best");
        assert_eq!(feed["messages"][0]["snippet"], "Hi <you>");
        // A bare non-ASCII character (U+0120 'Ġ', low byte 0x20) is NOT XML whitespace.
        assert!(gmail_parse_inbox_feed(r#"<feedĠ="x"></feed>"#).is_none());
        assert!(gmail_parse_inbox_feed("<html><body>Sign in</body></html>").is_none());

        assert_eq!(
            github_parse_pull_url("/o/r/pull/42/files"),
            Some(json!({ "repo": "o/r", "number": 42 }))
        );
        assert!(github_parse_pull_url("/o/r/issues/42").is_none());
        assert_eq!(github_author_name(Some("dependabot[bot]")), "dependabot");

        let files = figma_parse_recent_files(&json!({
            "meta": { "recent_files": [{ "key": "a", "name": "Old", "touched_at": "2026-01-01T00:00:00Z" }, { "key": "b", "name": "New", "updated_at": "2026-02-01T00:00:00Z" }] }
        }))
        .unwrap();
        assert_eq!(files[0]["id"], "b");
        assert!(files[0]["icon"].is_null());

        let ws = notion_workspaces_of(&json!({
            "recordMap": {
                "space": { "a": { "value": { "value": { "name": "Main" }, "role": "editor" } }, "b": { "value": { "name": "Side" } } },
                "space_view": { "v1": { "value": { "value": { "space_id": "b" }, "role": "editor" } } }
            }
        }));
        assert_eq!(
            ws,
            vec![
                json!({ "id": "b", "name": "Side" }),
                json!({ "id": "a", "name": "Main" })
            ]
        );
        assert_eq!(
            notion_item_url(
                "https://app.notion.com",
                Some("422245c5-3d78-8041-9e5a-e36592f6151b"),
                Some("Today's Reminders")
            ),
            "https://app.notion.com/p/Today-s-Reminders-422245c53d7880419e5ae36592f6151b"
        );
        assert_eq!(
            notion_item_url("https://app.notion.com", Some("ab-cd"), Some("Café & Tea")),
            "https://app.notion.com/p/Café-Tea-abcd"
        );
        assert_eq!(
            notion_item_url("https://app.notion.com", None, Some("Nope")),
            "https://app.notion.com/"
        );
    }

    #[test]
    fn calendar_select_merge_and_parse() {
        let cals = google_calendar_select_calendars(
            &[
                json!({ "id": "sec", "selected": true, "primary": false }),
                json!({ "id": "hid", "selected": true, "hidden": true, "primary": true }),
                json!({ "id": "pri", "selected": true, "primary": true }),
            ],
            Some("fallback@example.com"),
        );
        assert_eq!(cals[0]["id"], "pri");
        assert_eq!(cals.len(), 2);

        let fallback = google_calendar_select_calendars(&[], Some("fb@example.com"));
        assert_eq!(
            fallback,
            vec![json!({ "id": "fb@example.com", "primary": true })]
        );
        assert!(google_calendar_select_calendars(&[], None).is_empty());

        let merged = google_calendar_merge_events(
            &[
                vec![json!({ "id": "1", "allDay": false, "start": 50.0, "end": 60.0 })],
                vec![
                    json!({ "id": "1", "allDay": false, "start": 50.0, "end": 60.0 }),
                    json!({ "id": "2", "allDay": true, "start": 10.0, "end": 200.0 }),
                    json!({ "id": "3", "allDay": true, "start": 10.0, "end": 50.0 }),
                ],
            ],
            100.0,
            150.0,
        );
        assert_eq!(merged.len(), 2);
        assert_eq!(merged[0]["id"], "2");
        assert_eq!(merged[1]["id"], "1");

        let mut local = BTreeMap::new();
        local.insert("2026-12-10T00:00:00".to_owned(), 1000.0);
        local.insert("2026-12-11T00:00:00".to_owned(), 2000.0);
        let parsed = calendar_parse_events(
            &json!({
                "items": [
                    { "id": "a", "summary": "  Hi  there ", "start": { "date": "2026-12-10" }, "end": { "date": "2026-12-11" }, "hangoutLink": "javascript:alert(1)" }
                ]
            }),
            &local,
        );
        assert_eq!(parsed.len(), 1);
        assert_eq!(parsed[0]["title"], "Hi there");
        assert_eq!(parsed[0]["start"], 1000);
        assert_eq!(parsed[0]["meetUrl"], "");
    }
}
