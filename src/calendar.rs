//! Synchronisation Calendrier unifiée (macOS, Windows, Linux) :
//! - Flux iCal `.ics` (Google Agenda, Outlook, Nextcloud, Proton, Fastmail…)
//!   avec parseur RFC 5545 complet + expansion des récurrences `RRULE`.
//! - Sur macOS : lecture optionnelle du calendrier système Apple Calendar.

use std::time::Duration;

use chrono::{DateTime, Duration as ChronoDuration, Local, NaiveDate, NaiveDateTime, TimeZone, Utc};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CalendarEvent {
    pub uid: String,
    pub title: String,
    pub start_iso: String,
    pub end_iso: String,
    pub start_epoch: i64,
    pub end_epoch: i64,
    pub calendar_name: String,
    pub source: String,
    pub attendees: Vec<String>,
    pub meeting_url: Option<String>,
    pub location: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CalendarSnapshot {
    pub events: Vec<CalendarEvent>,
    pub apple_status: String,
    pub ics_count: usize,
    pub error: Option<String>,
}

/// Charge les événements à venir (fenêtre [-2h, +7j]) depuis les flux `.ics`
/// configurés et (sur macOS) Apple Calendar si activé.
pub fn fetch_upcoming(ics_urls_multiline: &str, apple_enabled: bool) -> CalendarSnapshot {
    let now = Local::now();
    let window_start = now - ChronoDuration::hours(2);
    let window_end = now + ChronoDuration::days(7);

    let mut events = Vec::new();
    let mut errors = Vec::new();

    let urls: Vec<&str> = ics_urls_multiline
        .lines()
        .map(str::trim)
        .filter(|l| l.starts_with("http://") || l.starts_with("https://") || l.starts_with("webcal://"))
        .collect();

    let agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(12)))
        .build()
        .new_agent();

    for raw_url in &urls {
        let url = if let Some(rest) = raw_url.strip_prefix("webcal://") {
            format!("https://{rest}")
        } else {
            (*raw_url).to_string()
        };
        match agent.get(&url).call() {
            Ok(mut resp) => match resp.body_mut().read_to_string() {
                Ok(body) => {
                    let parsed = parse_ics(&body, window_start, window_end);
                    events.extend(parsed);
                }
                Err(e) => errors.push(format!("Lecture flux iCal : {e}")),
            },
            Err(e) => errors.push(format!("Connexion flux iCal : {e}")),
        }
    }

    let apple_status = if cfg!(target_os = "macos") && apple_enabled {
        #[cfg(target_os = "macos")]
        {
            match fetch_macos_calendar_events(window_start, window_end) {
                Ok(mut evs) => {
                    events.append(&mut evs);
                    "authorized".to_string()
                }
                Err(status) => status,
            }
        }
        #[cfg(not(target_os = "macos"))]
        {
            "unsupported".to_string()
        }
    } else if cfg!(target_os = "macos") {
        "disabled".to_string()
    } else {
        "unsupported".to_string()
    };

    events.sort_by_key(|e| e.start_epoch);
    events.dedup_by(|a, b| a.uid == b.uid && a.start_epoch == b.start_epoch);

    CalendarSnapshot {
        events,
        apple_status,
        ics_count: urls.len(),
        error: (!errors.is_empty()).then(|| errors.join(" · ")),
    }
}

/// Parseur RFC 5545 léger avec déploiement des lignes pliées, extraction des
/// participants, liens visio (Meet/Zoom/Teams) et récurrences hebdomadaires/journalières.
pub fn parse_ics(
    raw: &str,
    window_start: DateTime<Local>,
    window_end: DateTime<Local>,
) -> Vec<CalendarEvent> {
    // 1. Déplier les lignes continuées (CRLF + espace/tab).
    let mut lines: Vec<String> = Vec::new();
    for line in raw.replace("\r\n", "\n").lines() {
        if (line.starts_with(' ') || line.starts_with('\t')) && !lines.is_empty() {
            if let Some(last) = lines.last_mut() {
                last.push_str(&line[1..]);
            }
        } else {
            lines.push(line.to_string());
        }
    }

    let mut cal_name = String::from("Agenda iCal");
    let mut in_event = false;
    let mut uid = String::new();
    let mut summary = String::new();
    let mut dtstart = String::new();
    let mut dtend = String::new();
    let mut rrule = String::new();
    let mut location = String::new();
    let mut description = String::new();
    let mut attendees: Vec<String> = Vec::new();
    let mut out = Vec::new();

    for line in &lines {
        if !in_event {
            if let Some(val) = line.strip_prefix("X-WR-CALNAME:") {
                cal_name = unescape_ics(val);
            } else if line == "BEGIN:VEVENT" {
                in_event = true;
                uid.clear();
                summary.clear();
                dtstart.clear();
                dtend.clear();
                rrule.clear();
                location.clear();
                description.clear();
                attendees.clear();
            }
            continue;
        }
        if line == "END:VEVENT" {
            in_event = false;
            if let Some(start) = parse_ics_datetime(&dtstart) {
                let end = parse_ics_datetime(&dtend)
                    .filter(|e| *e > start)
                    .unwrap_or_else(|| start + ChronoDuration::minutes(30));
                let dur = end - start;
                let meeting_url = extract_meeting_url(&location)
                    .or_else(|| extract_meeting_url(&description));
                let title = if summary.trim().is_empty() {
                    "Réunion".to_string()
                } else {
                    summary.clone()
                };
                let base_uid = if uid.is_empty() {
                    format!("ics-{}-{}", start.timestamp(), title)
                } else {
                    uid.clone()
                };

                let occurrences = expand_occurrences(start, &rrule, window_start, window_end);
                for occ_start in occurrences {
                    let occ_end = occ_start + dur;
                    if occ_end < window_start || occ_start > window_end {
                        continue;
                    }
                    out.push(CalendarEvent {
                        uid: format!("{base_uid}@{}", occ_start.timestamp()),
                        title: title.clone(),
                        start_iso: occ_start.to_rfc3339(),
                        end_iso: occ_end.to_rfc3339(),
                        start_epoch: occ_start.timestamp(),
                        end_epoch: occ_end.timestamp(),
                        calendar_name: cal_name.clone(),
                        source: "ics".into(),
                        attendees: attendees.clone(),
                        meeting_url: meeting_url.clone(),
                        location: (!location.trim().is_empty()).then(|| location.clone()),
                    });
                }
            }
            continue;
        }

        let Some((key_full, val)) = line.split_once(':') else {
            continue;
        };
        let key = key_full.split(';').next().unwrap_or(key_full);
        match key {
            "UID" => uid = val.trim().to_string(),
            "SUMMARY" => summary = unescape_ics(val),
            "DTSTART" => dtstart = val.trim().to_string(),
            "DTEND" => dtend = val.trim().to_string(),
            "RRULE" => rrule = val.trim().to_string(),
            "LOCATION" => location = unescape_ics(val),
            "DESCRIPTION" => description = unescape_ics(val),
            "ATTENDEE" => {
                let name = key_full
                    .split(';')
                    .find_map(|p| p.strip_prefix("CN="))
                    .map(|s| s.trim_matches('"').to_string())
                    .unwrap_or_else(|| val.trim().trim_start_matches("mailto:").to_string());
                if !name.is_empty() && !attendees.contains(&name) {
                    attendees.push(name);
                }
            }
            _ => {}
        }
    }

    out
}

fn unescape_ics(s: &str) -> String {
    s.replace("\\n", "\n")
        .replace("\\N", "\n")
        .replace("\\,", ",")
        .replace("\\;", ";")
        .replace("\\\\", "\\")
}

fn parse_ics_datetime(s: &str) -> Option<DateTime<Local>> {
    let clean = s.trim();
    if clean.ends_with('Z') && clean.len() >= 16 {
        let naive = NaiveDateTime::parse_from_str(&clean[..15], "%Y%m%dT%H%M%S").ok()?;
        return Some(Utc.from_utc_datetime(&naive).with_timezone(&Local));
    }
    if clean.len() >= 15 && clean.contains('T') {
        let naive = NaiveDateTime::parse_from_str(&clean[..15], "%Y%m%dT%H%M%S").ok()?;
        return Local.from_local_datetime(&naive).earliest();
    }
    if clean.len() == 8 {
        let d = NaiveDate::parse_from_str(clean, "%Y%m%d").ok()?;
        let naive = d.and_hms_opt(9, 0, 0)?;
        return Local.from_local_datetime(&naive).earliest();
    }
    None
}

fn expand_occurrences(
    start: DateTime<Local>,
    rrule: &str,
    window_start: DateTime<Local>,
    window_end: DateTime<Local>,
) -> Vec<DateTime<Local>> {
    if rrule.is_empty() {
        return vec![start];
    }
    let mut freq = "";
    let mut interval: i64 = 1;
    let mut count: Option<usize> = None;
    let mut until: Option<DateTime<Local>> = None;

    for part in rrule.split(';') {
        if let Some((k, v)) = part.split_once('=') {
            match k {
                "FREQ" => freq = v,
                "INTERVAL" => interval = v.parse::<i64>().unwrap_or(1).max(1),
                "COUNT" => count = v.parse::<usize>().ok(),
                "UNTIL" => until = parse_ics_datetime(v),
                _ => {}
            }
        }
    }

    let step_days = match freq {
        "DAILY" => interval,
        "WEEKLY" => 7 * interval,
        _ => return vec![start],
    };

    let mut cur = start;
    let mut seen = 0usize;
    let mut results = Vec::new();
    while cur <= window_end {
        if let Some(u) = until
            && cur > u
        {
            break;
        }
        if let Some(c) = count
            && seen >= c
        {
            break;
        }
        if cur >= window_start - ChronoDuration::hours(4) {
            results.push(cur);
        }
        seen += 1;
        if seen > 4000 {
            break;
        }
        cur += ChronoDuration::days(step_days);
    }
    if results.is_empty() && start >= window_start - ChronoDuration::hours(4) && start <= window_end {
        results.push(start);
    }
    results
}

fn extract_meeting_url(text: &str) -> Option<String> {
    for token in text.split_whitespace() {
        let t = token.trim_matches(|c: char| matches!(c, '<' | '>' | '(' | ')' | '"' | '\''));
        if (t.starts_with("https://") || t.starts_with("http://"))
            && (t.contains("meet.google.com")
                || t.contains("zoom.us")
                || t.contains("teams.microsoft.com")
                || t.contains("whereby.com")
                || t.contains("cal.com")
                || t.contains("jitsi"))
        {
            return Some(t.to_string());
        }
    }
    None
}

#[cfg(target_os = "macos")]
fn fetch_macos_calendar_events(
    window_start: DateTime<Local>,
    window_end: DateTime<Local>,
) -> Result<Vec<CalendarEvent>, String> {
    // Lecture rapide des événements Apple Calendar via JXA/EventKit sans bloquer
    // la compilation cross-platform.
    let script = format!(
        r#"
        ObjC.import('EventKit');
        ObjC.import('Foundation');
        var store = $.EKEventStore.alloc.init;
        var status = $.EKEventStore.authorizationStatusForEntityType($.EKEntityTypeEvent);
        if (status !== 3 && status !== 4) {{
            console.log(JSON.stringify({{ status: status === 0 ? "not_determined" : "denied", events: [] }}));
        }} else {{
            var start = $.NSDate.dateWithTimeIntervalSince1970({});
            var end = $.NSDate.dateWithTimeIntervalSince1970({});
            var pred = store.predicateForEventsWithStartDateEndDateCalendars(start, end, $());
            var arr = store.eventsMatchingPredicate(pred);
            var out = [];
            var count = arr ? arr.count : 0;
            for (var i = 0; i < count; i++) {{
                var ev = arr.objectAtIndex(i);
                if (ev.isAllDay) continue;
                var attendees = [];
                var atts = ev.attendees;
                if (atts) {{
                    for (var j = 0; j < atts.count; j++) {{
                        var a = atts.objectAtIndex(j);
                        var n = ObjC.unwrap(a.name || "");
                        if (n) attendees.push(n);
                    }}
                }}
                out.push({{
                    uid: ObjC.unwrap(ev.eventIdentifier || "") + "@" + Math.floor(ev.startDate.timeIntervalSince1970),
                    title: ObjC.unwrap(ev.title || "Réunion"),
                    start_epoch: Math.floor(ev.startDate.timeIntervalSince1970),
                    end_epoch: Math.floor(ev.endDate.timeIntervalSince1970),
                    calendar_name: ObjC.unwrap(ev.calendar.title || "Calendrier"),
                    location: ObjC.unwrap(ev.location || ""),
                    notes: ObjC.unwrap(ev.notes || ""),
                    attendees: attendees
                }});
            }}
            console.log(JSON.stringify({{ status: "authorized", events: out }}));
        }}
        "#,
        window_start.timestamp(),
        window_end.timestamp()
    );

    let out = std::process::Command::new("osascript")
        .args(["-l", "JavaScript", "-e", &script])
        .output()
        .map_err(|_| "denied".to_string())?;
    let raw = String::from_utf8_lossy(&out.stderr);
    let stdout = String::from_utf8_lossy(&out.stdout);
    let payload = if stdout.trim().starts_with('{') {
        stdout.trim()
    } else {
        raw.trim()
    };
    let parsed: serde_json::Value = serde_json::from_str(payload).map_err(|_| "not_determined".to_string())?;
    let status = parsed["status"].as_str().unwrap_or("not_determined");
    if status != "authorized" {
        return Err(status.to_string());
    }
    let mut events = Vec::new();
    if let Some(arr) = parsed["events"].as_array() {
        for item in arr {
            let start_epoch = item["start_epoch"].as_i64().unwrap_or(0);
            let end_epoch = item["end_epoch"].as_i64().unwrap_or(start_epoch + 1800);
            let start_dt = Local.timestamp_opt(start_epoch, 0).single().unwrap_or_else(Local::now);
            let end_dt = Local.timestamp_opt(end_epoch, 0).single().unwrap_or(start_dt);
            let loc = item["location"].as_str().unwrap_or("").to_string();
            let notes = item["notes"].as_str().unwrap_or("");
            let url = extract_meeting_url(&loc).or_else(|| extract_meeting_url(notes));
            let attendees = item["attendees"]
                .as_array()
                .map(|a| a.iter().filter_map(|v| v.as_str().map(String::from)).collect())
                .unwrap_or_default();
            events.push(CalendarEvent {
                uid: item["uid"].as_str().unwrap_or_default().to_string(),
                title: item["title"].as_str().unwrap_or("Réunion").to_string(),
                start_iso: start_dt.to_rfc3339(),
                end_iso: end_dt.to_rfc3339(),
                start_epoch,
                end_epoch,
                calendar_name: item["calendar_name"].as_str().unwrap_or("Calendrier").to_string(),
                source: "apple".into(),
                attendees,
                meeting_url: url,
                location: (!loc.is_empty()).then_some(loc),
            });
        }
    }
    Ok(events)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_basic_and_recurring_ics_events() {
        let now = Local::now();
        let day = now.format("%Y%m%d").to_string();
        let ics = format!(
            "BEGIN:VCALENDAR\r\nX-WR-CALNAME:Travail\r\nBEGIN:VEVENT\r\nUID:abc-123\r\nSUMMARY:Point produit\r\nDTSTART:{day}T100000\r\nDTEND:{day}T103000\r\nLOCATION:https://meet.google.com/abc-defg-hij\r\nATTENDEE;CN=\"Alice\":mailto:alice@example.com\r\nRRULE:FREQ=DAILY;COUNT=3\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n"
        );
        let events = parse_ics(
            &ics,
            now - ChronoDuration::days(1),
            now + ChronoDuration::days(5),
        );
        assert_eq!(events.len(), 3);
        assert_eq!(events[0].title, "Point produit");
        assert_eq!(events[0].calendar_name, "Travail");
        assert_eq!(
            events[0].meeting_url.as_deref(),
            Some("https://meet.google.com/abc-defg-hij")
        );
        assert_eq!(events[0].attendees, vec!["Alice"]);
    }
}
