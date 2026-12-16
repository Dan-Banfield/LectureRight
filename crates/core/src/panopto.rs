//! Cookie-authenticated Panopto ReCap client for Newcastle University (`recap.cloud.panopto.eu`)
//! and other Panopto Cloud tenants.

use std::collections::{BTreeMap, HashSet};
use std::sync::OnceLock;
use std::time::Duration;

use regex::Regex;
use reqwest::header::{ACCEPT, CONTENT_TYPE, COOKIE, HeaderMap, HeaderValue, USER_AGENT};
use reqwest::redirect::Policy;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use thiserror::Error;

pub const DEFAULT_PANOPTO_HOST: &str = "recap.cloud.panopto.eu";

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct SavedCookie {
    pub name: String,
    pub value: String,
    #[serde(default)]
    pub domain: String,
    #[serde(default)]
    pub path: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct PanoptoSession {
    pub host: String,
    pub cookie_header: String,
    #[serde(default)]
    pub cookies: Vec<SavedCookie>,
    #[serde(default)]
    pub captured_at: String,
}

impl PanoptoSession {
    pub fn from_cookie_header(host: impl Into<String>, raw_cookie: impl Into<String>) -> Self {
        let host = sanitize_host(&host.into());
        let cleaned = raw_cookie
            .into()
            .trim()
            .trim_start_matches("Cookie:")
            .trim_start_matches("cookie:")
            .trim()
            .to_string();
        let cookies = cleaned
            .split(';')
            .filter_map(|part| {
                let (k, v) = part.trim().split_once('=')?;
                Some(SavedCookie {
                    name: k.trim().to_string(),
                    value: v.trim().to_string(),
                    domain: host.clone(),
                    path: "/".to_string(),
                })
            })
            .collect();
        Self {
            host,
            cookie_header: cleaned,
            cookies,
            captured_at: chrono::Utc::now().to_rfc3339(),
        }
    }

    pub fn csrf_token(&self) -> Option<String> {
        for c in &self.cookies {
            if c.name.eq_ignore_ascii_case("csrfToken") {
                return Some(c.value.clone());
            }
        }
        self.cookie_header.split(';').find_map(|pair| {
            let (k, v) = pair.trim().split_once('=')?;
            if k.trim().eq_ignore_ascii_case("csrfToken") {
                Some(v.trim().to_string())
            } else {
                None
            }
        })
    }

    pub fn cookie_names(&self) -> Vec<String> {
        if !self.cookies.is_empty() {
            return self.cookies.iter().map(|c| c.name.clone()).collect();
        }
        self.cookie_header
            .split(';')
            .filter_map(|pair| pair.trim().split_once('=').map(|(k, _)| k.trim().to_string()))
            .collect()
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct RecapFolder {
    pub id: String,
    pub raw_name: String,
    pub module_code: Option<String>,
    pub display_name: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct RecapLecture {
    pub id: String,
    pub title: String,
    pub folder_id: String,
    pub folder_raw_name: String,
    pub module_code: Option<String>,
    pub module_name: String,
    pub start_time: Option<String>,
    pub duration_seconds: Option<u64>,
    pub viewer_url: String,
    pub has_captions_hint: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct TranscriptSegment {
    pub start_seconds: u64,
    pub text: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Transcript {
    pub raw: String,
    pub segments: Vec<TranscriptSegment>,
    pub plain_text: String,
}

#[derive(Debug, Error)]
pub enum PanoptoError {
    #[error("Panopto session expired or not signed in — please sign in again")]
    SessionExpired,
    #[error("No transcript or captions are available for this lecture on Panopto")]
    NoTranscriptAvailable,
    #[error("Network error contacting Panopto: {0}")]
    Network(String),
    #[error("Unexpected Panopto response: {0}")]
    Parse(String),
}

pub struct PanoptoClient {
    http: reqwest::Client,
    session: PanoptoSession,
}

impl PanoptoClient {
    pub fn new(session: PanoptoSession) -> Result<Self, PanoptoError> {
        let http = reqwest::Client::builder()
            .redirect(Policy::none())
            .timeout(Duration::from_secs(30))
            .build()
            .map_err(|e| PanoptoError::Network(e.to_string()))?;
        Ok(Self { http, session })
    }

    pub fn host(&self) -> &str {
        &self.session.host
    }

    fn base_headers(&self) -> Result<HeaderMap, PanoptoError> {
        let mut headers = HeaderMap::new();
        headers.insert(
            USER_AGENT,
            HeaderValue::from_static(
                "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) LectureRight/0.1",
            ),
        );
        let cookie_val = HeaderValue::from_str(&self.session.cookie_header)
            .map_err(|e| PanoptoError::Parse(format!("Invalid cookie header: {e}")))?;
        headers.insert(COOKIE, cookie_val);
        headers.insert(ACCEPT, HeaderValue::from_static("application/json, text/plain, */*"));
        if let Some(csrf) = self.session.csrf_token() {
            if let Ok(val) = HeaderValue::from_str(&csrf) {
                headers.insert("X-CSRF-Token", val);
            }
        }
        Ok(headers)
    }

    /// Validate that the captured cookies can query Panopto's Data.svc without an SSO redirect.
    pub async fn verify_session(&self) -> Result<usize, PanoptoError> {
        let (lectures, _) = self.list_lectures(None, None, 0, 5).await?;
        Ok(lectures.len())
    }

    /// Fetch lectures and normalized module folders accessible to the signed-in student.
    pub async fn list_lectures(
        &self,
        query: Option<&str>,
        folder_id: Option<&str>,
        page: u32,
        max_results: u32,
    ) -> Result<(Vec<RecapLecture>, Vec<RecapFolder>), PanoptoError> {
        let url = format!(
            "https://{}/Panopto/Services/Data.svc/GetSessions",
            self.session.host
        );
        let payload = json!({
            "queryParameters": {
                "query": query.filter(|q| !q.trim().is_empty()),
                "bookmarked": false,
                "getFolderData": true,
                "isSharedWithMe": false,
                "isSubscriptionsPage": false,
                "includePlaylists": false,
                "folderID": folder_id,
                "sortColumn": 1,
                "sortAscending": false,
                "maxResults": max_results,
                "page": page,
            }
        });

        let mut headers = self.base_headers()?;
        headers.insert(CONTENT_TYPE, HeaderValue::from_static("application/json; charset=utf-8"));

        let resp = self
            .http
            .post(&url)
            .headers(headers)
            .json(&payload)
            .send()
            .await
            .map_err(|e| PanoptoError::Network(e.to_string()))?;

        if resp.status().is_redirection()
            || resp.status().as_u16() == 401
            || resp.status().as_u16() == 403
        {
            return Err(PanoptoError::SessionExpired);
        }
        if !resp.status().is_success() {
            return Err(PanoptoError::Network(format!(
                "GetSessions returned HTTP {}",
                resp.status()
            )));
        }

        let body = resp
            .text()
            .await
            .map_err(|e| PanoptoError::Network(e.to_string()))?;

        if body.trim_start().starts_with("<!DOCTYPE") || body.trim_start().starts_with("<html") {
            return Err(PanoptoError::SessionExpired);
        }

        let parsed: Value =
            serde_json::from_str(&body).map_err(|e| PanoptoError::Parse(e.to_string()))?;

        let results = parsed
            .pointer("/d/Results")
            .and_then(Value::as_array)
            .or_else(|| parsed.get("Results").and_then(Value::as_array))
            .ok_or_else(|| {
                PanoptoError::Parse("GetSessions JSON missing d.Results array".to_string())
            })?;

        let mut folders_map: BTreeMap<String, RecapFolder> = BTreeMap::new();
        let mut lectures = Vec::with_capacity(results.len());

        for item in results {
            let id = json_str(item, "DeliveryID")
                .or_else(|| json_str(item, "SessionID"))
                .unwrap_or_default();
            if id.is_empty() {
                continue;
            }
            let title = json_str(item, "SessionName").unwrap_or_else(|| "Untitled Lecture".into());
            let fid = json_str(item, "FolderID").unwrap_or_else(|| "general".into());
            let raw_folder = json_str(item, "FolderName").unwrap_or_else(|| "General".into());
            let (module_code, module_name) = normalize_module_name(&raw_folder);
            let duration_seconds = item
                .get("Duration")
                .and_then(|v| v.as_f64().or_else(|| v.as_u64().map(|n| n as f64)))
                .map(|d| d.round().max(0.0) as u64);
            let start_time = json_str(item, "StartTime").and_then(|s| parse_panopto_date(&s));
            let viewer_url = json_str(item, "ViewerUrl").unwrap_or_else(|| {
                format!(
                    "https://{}/Panopto/Pages/Viewer.aspx?id={id}",
                    self.session.host
                )
            });
            let has_captions_hint = item
                .get("MostRecentCaptions")
                .map(|v| !v.is_null())
                .unwrap_or(true);

            folders_map
                .entry(fid.clone())
                .or_insert_with(|| RecapFolder {
                    id: fid.clone(),
                    raw_name: raw_folder.clone(),
                    module_code: module_code.clone(),
                    display_name: module_name.clone(),
                });

            lectures.push(RecapLecture {
                id,
                title,
                folder_id: fid,
                folder_raw_name: raw_folder,
                module_code,
                module_name,
                start_time,
                duration_seconds,
                viewer_url,
                has_captions_hint,
            });
        }

        // Supplement with GetFoldersWithPermissions (best-effort; ignore if restricted).
        if let Ok(extra_folders) = self.fetch_folders_best_effort().await {
            for f in extra_folders {
                folders_map.entry(f.id.clone()).or_insert(f);
            }
        }

        let mut folders: Vec<RecapFolder> = folders_map.into_values().collect();
        folders.sort_by(|a, b| a.display_name.cmp(&b.display_name));

        Ok((lectures, folders))
    }

    async fn fetch_folders_best_effort(&self) -> Result<Vec<RecapFolder>, PanoptoError> {
        let url = format!(
            "https://{}/Panopto/Services/Data.svc/GetFoldersWithPermissions",
            self.session.host
        );
        let mut headers = self.base_headers()?;
        headers.insert(CONTENT_TYPE, HeaderValue::from_static("application/json; charset=utf-8"));
        let resp = self
            .http
            .post(&url)
            .headers(headers)
            .json(&json!({}))
            .send()
            .await
            .map_err(|e| PanoptoError::Network(e.to_string()))?;
        if !resp.status().is_success() {
            return Ok(Vec::new());
        }
        let parsed: Value = resp
            .json()
            .await
            .map_err(|e| PanoptoError::Parse(e.to_string()))?;
        let arr = parsed
            .get("d")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        let mut out = Vec::new();
        for item in arr {
            if let (Some(id), Some(name)) = (json_str(&item, "Id"), json_str(&item, "Name")) {
                let (module_code, display_name) = normalize_module_name(&name);
                out.push(RecapFolder {
                    id,
                    raw_name: name,
                    module_code,
                    display_name,
                });
            }
        }
        Ok(out)
    }

    /// Download and clean the transcript for a Panopto session using authenticated cookies.
    pub async fn download_transcript(&self, session_id: &str) -> Result<Transcript, PanoptoError> {
        let candidates = [
            format!(
                "https://{}/Panopto/Pages/Transcription/GenerateSRT.ashx?id={session_id}&language=0",
                self.session.host
            ),
            format!(
                "https://{}/Panopto/Pages/Transcription/GenerateSRT.ashx?id={session_id}",
                self.session.host
            ),
            format!(
                "https://{}/Panopto/Pages/Transcription/GenerateSRT.ashx?id={session_id}&language=1",
                self.session.host
            ),
        ];

        for url in &candidates {
            let headers = self.base_headers()?;
            let resp = self
                .http
                .get(url)
                .headers(headers)
                .send()
                .await
                .map_err(|e| PanoptoError::Network(e.to_string()))?;

            if resp.status().is_redirection() || resp.status().as_u16() == 401 {
                return Err(PanoptoError::SessionExpired);
            }
            if !resp.status().is_success() {
                continue;
            }
            let text = resp
                .text()
                .await
                .map_err(|e| PanoptoError::Network(e.to_string()))?;
            let trimmed = text.trim();
            if trimmed.is_empty()
                || trimmed.starts_with("<!DOCTYPE")
                || trimmed.starts_with("<html")
            {
                continue;
            }
            let transcript = parse_transcript_text(trimmed);
            if !transcript.plain_text.is_empty() {
                return Ok(transcript);
            }
        }

        // Fallback: DeliveryInfo.aspx JSON captions payload.
        if let Some(transcript) = self.fetch_delivery_info_captions(session_id).await? {
            if !transcript.plain_text.is_empty() {
                return Ok(transcript);
            }
        }

        Err(PanoptoError::NoTranscriptAvailable)
    }

    async fn fetch_delivery_info_captions(
        &self,
        session_id: &str,
    ) -> Result<Option<Transcript>, PanoptoError> {
        let url = format!(
            "https://{}/Panopto/Pages/Viewer/DeliveryInfo.aspx",
            self.session.host
        );
        let mut headers = self.base_headers()?;
        headers.insert(
            CONTENT_TYPE,
            HeaderValue::from_static("application/x-www-form-urlencoded"),
        );

        let form = format!(
            "deliveryId={session_id}&invocationId=&isLiveNotes=false&refreshAuthCookie=true&isActiveBroadcast=false&isEditing=false&isKollectiveAgentInstalled=false&isEmbed=false&responseType=json&getCaptions=true"
        );
        let resp = self
            .http
            .post(&url)
            .headers(headers)
            .body(form)
            .send()
            .await
            .map_err(|e| PanoptoError::Network(e.to_string()))?;

        if resp.status().is_redirection() || resp.status().as_u16() == 401 {
            return Err(PanoptoError::SessionExpired);
        }
        if !resp.status().is_success() {
            return Ok(None);
        }
        let parsed: Value = match resp.json().await {
            Ok(v) => v,
            Err(_) => return Ok(None),
        };

        // Check inline Captions array or AvailableCaptions download URL.
        if let Some(arr) = parsed
            .pointer("/Delivery/Captions")
            .or_else(|| parsed.get("Captions"))
            .and_then(Value::as_array)
        {
            let mut segments = Vec::new();
            for item in arr {
                let text = json_str(item, "Caption")
                    .or_else(|| json_str(item, "Text"))
                    .unwrap_or_default();
                let start = item
                    .get("Time")
                    .and_then(Value::as_f64)
                    .map(|t| t.max(0.0) as u64)
                    .unwrap_or(0);
                let clean = clean_caption_line(&text);
                if !clean.is_empty() {
                    segments.push(TranscriptSegment {
                        start_seconds: start,
                        text: clean,
                    });
                }
            }
            if !segments.is_empty() {
                let plain = merge_segments(&segments);
                return Ok(Some(Transcript {
                    raw: serde_json::to_string(&arr).unwrap_or_default(),
                    segments,
                    plain_text: plain,
                }));
            }
        }

        Ok(None)
    }

    /// Build a cookie-redacted diagnostic report safe to copy or share when debugging a tenant.
    pub async fn diagnostic_report(&self) -> String {
        let mut lines = vec![
            format!("Panopto Host: {}", self.session.host),
            format!("Captured At: {}", self.session.captured_at),
            format!("Cookie Names: {}", self.session.cookie_names().join(", ")),
            format!(
                "Has .ASPXAUTH: {}",
                self.session
                    .cookie_names()
                    .iter()
                    .any(|n| n.eq_ignore_ascii_case(".ASPXAUTH"))
            ),
            format!("Has csrfToken: {}", self.session.csrf_token().is_some()),
        ];

        match self.list_lectures(None, None, 0, 3).await {
            Ok((lectures, folders)) => {
                lines.push(format!(
                    "GetSessions Probe: OK ({} sample lectures, {} modules)",
                    lectures.len(),
                    folders.len()
                ));
            }
            Err(e) => {
                lines.push(format!("GetSessions Probe: ERROR — {e}"));
            }
        }
        lines.join("\n")
    }
}

pub fn sanitize_host(raw: &str) -> String {
    let trimmed = raw
        .trim()
        .trim_start_matches("https://")
        .trim_start_matches("http://")
        .trim_end_matches('/');
    let host = trimmed.split('/').next().unwrap_or(DEFAULT_PANOPTO_HOST);
    if host.is_empty() {
        DEFAULT_PANOPTO_HOST.to_string()
    } else {
        host.to_string()
    }
}

/// Extract university module codes (e.g. `CSC2031`, `MAS1605`, `EEE2004`) from messy Panopto
/// folder titles like `"2025-26 CSC2031 - Security and Programming Paradigms (Semester 1)"`.
pub fn normalize_module_name(raw: &str) -> (Option<String>, String) {
    static CODE_RE: OnceLock<Regex> = OnceLock::new();
    let re = CODE_RE.get_or_init(|| Regex::new(r"(?i)\b([A-Z]{2,4}\d{3,4}[A-Z]?)\b").unwrap());

    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return (None, "General".to_string());
    }

    if let Some(caps) = re.captures(trimmed) {
        let code = caps[1].to_uppercase();
        let after = trimmed[caps.get(0).unwrap().end()..]
            .trim()
            .trim_start_matches(['-', '–', '—', ':', '|', '/', ' '])
            .trim();
        let cleaned_title = strip_academic_year_suffix(after);
        let display = if cleaned_title.is_empty() {
            code.clone()
        } else {
            format!("{code} — {cleaned_title}")
        };
        (Some(code), display)
    } else {
        let cleaned = strip_academic_year_prefix(trimmed);
        let display = if cleaned.is_empty() {
            trimmed.to_string()
        } else {
            cleaned
        };
        (None, display)
    }
}

fn strip_academic_year_prefix(s: &str) -> String {
    static YEAR_PREFIX: OnceLock<Regex> = OnceLock::new();
    let re = YEAR_PREFIX
        .get_or_init(|| Regex::new(r"^\s*\d{4}[-/]\d{2,4}\s*[-–—:]?\s*").unwrap());
    re.replace(s, "").trim().to_string()
}

fn strip_academic_year_suffix(s: &str) -> String {
    static YEAR_SUFFIX: OnceLock<Regex> = OnceLock::new();
    let re = YEAR_SUFFIX
        .get_or_init(|| Regex::new(r"\s*\(?\s*\d{4}[-/]\d{2,4}\s*\)?\s*$").unwrap());
    re.replace(s, "").trim().to_string()
}

/// Parse SRT, WebVTT, or plain transcript text into cleaned segments + deduplicated prose.
pub fn parse_transcript_text(raw: &str) -> Transcript {
    static TIMESTAMP_RE: OnceLock<Regex> = OnceLock::new();
    let ts_re = TIMESTAMP_RE.get_or_init(|| {
        Regex::new(r"(?m)^(\d{1,2}:)?(\d{2}):(\d{2})[.,]\d{3}\s*-->\s*").unwrap()
    });

    if !ts_re.is_match(raw) {
        let cleaned = raw
            .lines()
            .map(clean_caption_line)
            .filter(|l| !l.is_empty())
            .collect::<Vec<_>>()
            .join("\n");
        let segments = if cleaned.is_empty() {
            Vec::new()
        } else {
            vec![TranscriptSegment {
                start_seconds: 0,
                text: cleaned.clone(),
            }]
        };
        return Transcript {
            raw: raw.to_string(),
            segments,
            plain_text: cleaned,
        };
    }

    let mut segments = Vec::new();
    let mut current_start: Option<u64> = None;
    let mut current_lines: Vec<String> = Vec::new();

    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            if let Some(start) = current_start.take() {
                let text = clean_caption_line(&current_lines.join(" "));
                if !text.is_empty() {
                    segments.push(TranscriptSegment {
                        start_seconds: start,
                        text,
                    });
                }
                current_lines.clear();
            }
            continue;
        }
        if trimmed.eq_ignore_ascii_case("WEBVTT")
            || trimmed.starts_with("NOTE")
            || trimmed.chars().all(|c| c.is_ascii_digit())
        {
            continue;
        }
        if let Some(caps) = ts_re.captures(trimmed) {
            if let Some(start) = current_start.take() {
                let text = clean_caption_line(&current_lines.join(" "));
                if !text.is_empty() {
                    segments.push(TranscriptSegment {
                        start_seconds: start,
                        text,
                    });
                }
                current_lines.clear();
            }
            let hours: u64 = caps
                .get(1)
                .and_then(|m| m.as_str().trim_end_matches(':').parse().ok())
                .unwrap_or(0);
            let mins: u64 = caps
                .get(2)
                .and_then(|m| m.as_str().parse().ok())
                .unwrap_or(0);
            let secs: u64 = caps
                .get(3)
                .and_then(|m| m.as_str().parse().ok())
                .unwrap_or(0);
            current_start = Some(hours * 3600 + mins * 60 + secs);
        } else if current_start.is_some() {
            current_lines.push(trimmed.to_string());
        }
    }

    if let Some(start) = current_start.take() {
        let text = clean_caption_line(&current_lines.join(" "));
        if !text.is_empty() {
            segments.push(TranscriptSegment {
                start_seconds: start,
                text,
            });
        }
    }

    let plain_text = merge_segments(&segments);
    Transcript {
        raw: raw.to_string(),
        segments,
        plain_text,
    }
}

fn clean_caption_line(input: &str) -> String {
    static TAG_RE: OnceLock<Regex> = OnceLock::new();
    let tag_re = TAG_RE.get_or_init(|| Regex::new(r"<[^>]+>").unwrap());
    let no_tags = tag_re.replace_all(input, "");
    no_tags
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// Merge caption segments into readable paragraphs while stripping repeated ASR lines.
fn merge_segments(segments: &[TranscriptSegment]) -> String {
    let mut out = String::new();
    let mut prev_norm = String::new();
    let mut last_ts = 0u64;
    let mut seen_recent: HashSet<String> = HashSet::new();

    for seg in segments {
        let norm = seg.text.to_lowercase();
        if norm == prev_norm || seen_recent.contains(&norm) {
            continue;
        }
        if !out.is_empty() {
            if seg.start_seconds.saturating_sub(last_ts) > 12 {
                out.push_str("\n\n");
                seen_recent.clear();
            } else {
                out.push(' ');
            }
        }
        out.push_str(&seg.text);
        last_ts = seg.start_seconds;
        prev_norm = norm.clone();
        seen_recent.insert(norm);
        if seen_recent.len() > 8 {
            seen_recent.clear();
        }
    }
    out
}

fn json_str(v: &Value, key: &str) -> Option<String> {
    v.get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string)
}

/// Parse Panopto's `/Date(1728900000000)/` WCF JSON timestamp or ISO-8601 date.
fn parse_panopto_date(raw: &str) -> Option<String> {
    if let Some(inner) = raw
        .strip_prefix("/Date(")
        .and_then(|s| s.strip_suffix(")/"))
    {
        let millis_str = inner.split(['+', '-']).next()?;
        let millis: i64 = millis_str.parse().ok()?;
        let dt = chrono::DateTime::from_timestamp_millis(millis)?;
        return Some(dt.format("%Y-%m-%d").to_string());
    }
    if raw.len() >= 10 {
        Some(raw[..10].to_string())
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_newcastle_module_folders() {
        let (code, name) =
            normalize_module_name("2025-26 CSC2031 - Security and Programming Paradigms (2025-26)");
        assert_eq!(code.as_deref(), Some("CSC2031"));
        assert_eq!(name, "CSC2031 — Security and Programming Paradigms");

        let (code2, name2) = normalize_module_name("2025-26 General Computing Seminars");
        assert_eq!(code2, None);
        assert_eq!(name2, "General Computing Seminars");
    }

    #[test]
    fn parses_srt_and_deduplicates_asr_lines() {
        let srt = "\
1
00:00:01,000 --> 00:00:04,000
Today we cover <b>Dijkstra's</b> algorithm.

2
00:00:04,100 --> 00:00:06,500
Today we cover Dijkstra's algorithm.

3
00:00:25,000 --> 00:00:29,000
Edge weights must be non-negative.
";
        let tr = parse_transcript_text(srt);
        assert_eq!(tr.segments.len(), 3);
        assert!(tr.plain_text.contains("Today we cover Dijkstra's algorithm."));
        assert_eq!(
            tr.plain_text.matches("Dijkstra's algorithm").count(),
            1
        );
        assert!(tr.plain_text.contains("\n\nEdge weights must be non-negative."));
    }

    #[test]
    fn parses_wcf_date_format() {
        assert_eq!(
            parse_panopto_date("/Date(1728900000000)/").as_deref(),
            Some("2024-10-14")
        );
    }

    #[test]
    fn extracts_csrf_from_cookie_header() {
        let s = PanoptoSession::from_cookie_header(
            "https://recap.cloud.panopto.eu/",
            "Cookie: .ASPXAUTH=secret123; csrfToken=tok_abc",
        );
        assert_eq!(s.host, "recap.cloud.panopto.eu");
        assert_eq!(s.csrf_token().as_deref(), Some("tok_abc"));
    }
}
