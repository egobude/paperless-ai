//! Paperless-AI Standalone REST API client:
//! - `GET /health`, `GET /api/session`
//! - `POST /api/documents/upload`
//! - `GET /api/metadata`, `GET /api/documents`, `GET /api/documents/:id`
//! - `GET /api/documents/:id/thumb`, `GET /api/documents/:id/file`
//!
//! Uses pure-Rust `ureq` + `rustls` so HTTP and HTTPS work identically
//! on Linux, Windows, macOS, and Android without native OpenSSL dependencies.

use std::collections::HashMap;
use std::io::{BufRead, BufReader};
use std::time::Duration;

use rune_json::Value;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ServerConfig {
    pub base_url: String,
    pub api_key: String,
}

impl ServerConfig {
    pub fn normalized_base_url(&self) -> Result<String, String> {
        let mut trimmed = self.base_url.trim().trim_end_matches('/');
        if trimmed.is_empty() {
            return Err("Bitte zuerst eine Paperless-AI Server-URL angeben.".to_string());
        }
        if !trimmed.starts_with("http://") && !trimmed.starts_with("https://") {
            return Err("Server-URL muss mit http:// oder https:// beginnen.".to_string());
        }
        // Strip accidentally pasted API paths like `/api/webhook/document` or `/api/documents/upload`.
        if let Some(pos) = trimmed.find("/api/") {
            trimmed = &trimmed[..pos];
        } else if let Some(prefix) = trimmed.strip_suffix("/api") {
            trimmed = prefix;
        }
        Ok(trimmed.trim_end_matches('/').to_string())
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct UploadOptions {
    pub title: Option<String>,
    pub tags: Option<String>,
    pub correspondent: Option<String>,
    pub document_type: Option<String>,
    pub library: Option<String>,
    pub prompt: Option<String>,
    pub run_ai_analysis: bool,
    pub background: bool,
}

#[derive(Clone, Debug)]
pub struct UploadFile {
    pub filename: String,
    pub mime: String,
    pub bytes: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UploadItemResult {
    pub filename: String,
    pub status: String,
    pub document_id: Option<u64>,
    pub reason: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConnectionStatus {
    pub version: String,
    pub authenticated: bool,
    pub archive_mode: String,
    pub username: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NamedItem {
    pub id: u64,
    pub name: String,
    pub color: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MetadataCatalog {
    pub tags: HashMap<u64, NamedItem>,
    pub correspondents: HashMap<u64, NamedItem>,
    pub document_types: HashMap<u64, NamedItem>,
}

impl MetadataCatalog {
    pub fn tag_name(&self, id: u64) -> String {
        self.tags
            .get(&id)
            .map(|t| t.name.clone())
            .unwrap_or_else(|| format!("#{id}"))
    }

    pub fn correspondent_name(&self, id: u64) -> String {
        self.correspondents
            .get(&id)
            .map(|c| c.name.clone())
            .unwrap_or_else(|| format!("#{id}"))
    }

    pub fn document_type_name(&self, id: u64) -> String {
        self.document_types
            .get(&id)
            .map(|d| d.name.clone())
            .unwrap_or_else(|| format!("#{id}"))
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DocumentItem {
    pub id: u64,
    pub title: String,
    pub created: Option<String>,
    pub added: Option<String>,
    pub modified: Option<String>,
    pub correspondent: Option<u64>,
    pub document_type: Option<u64>,
    pub tags: Vec<u64>,
    pub original_file_name: Option<String>,
    pub mime_type: Option<String>,
    pub page_count: Option<u64>,
    pub status: Option<String>,
    pub snippet: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DocumentPage {
    pub count: Option<u64>,
    pub results: Vec<DocumentItem>,
    pub next_cursor: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DocumentDetail {
    pub item: DocumentItem,
    pub content: String,
    pub url: String,
    pub has_archive: bool,
    pub note_count: Option<u64>,
}

#[derive(Clone, Debug)]
pub struct DownloadedFile {
    pub filename: String,
    pub mime_type: String,
    pub bytes: Vec<u8>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DocumentUpdate {
    pub title: Option<String>,
    pub created: Option<String>,
    pub correspondent: Option<String>,
    pub document_type: Option<String>,
    pub tags: Vec<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChatRole {
    User,
    Assistant,
}

impl ChatRole {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::User => "user",
            Self::Assistant => "assistant",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChatTurn {
    pub role: ChatRole,
    pub content: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RagSource {
    pub n: u64,
    pub document_id: u64,
    pub title: String,
    pub correspondent: Option<String>,
    pub created: Option<String>,
    pub snippet: String,
    pub url: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ChatStreamEvent {
    Sources(Vec<RagSource>),
    Status(String),
    Delta(String),
    Done { model: Option<String> },
    Error(String),
}

fn is_private_or_loopback(base_url: &str) -> bool {
    let rest = base_url
        .strip_prefix("http://")
        .or_else(|| base_url.strip_prefix("https://"))
        .unwrap_or(base_url);
    let host_port = rest.split('/').next().unwrap_or("");
    let host = if let Some(bracketed) = host_port.strip_prefix('[') {
        bracketed.split(']').next().unwrap_or("")
    } else {
        host_port.split(':').next().unwrap_or("")
    };
    host.eq_ignore_ascii_case("localhost")
        || host == "::1"
        || host.starts_with("127.")
        || host.starts_with("192.168.")
        || host.starts_with("10.")
        || host.ends_with(".local")
}

fn build_agent(base_url: &str, timeout_secs: u64) -> ureq::Agent {
    #[allow(deprecated)]
    let _ = rustls::crypto::ring::default_provider().install_default();
    let mut builder = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(timeout_secs)))
        .http_status_as_error(false);
    if is_private_or_loopback(base_url) {
        builder = builder.proxy(None);
    }
    builder.build().into()
}

/// Guesses a sensible MIME type when the OS picker did not supply one.
pub fn guess_mime(filename: &str, provided: Option<&str>) -> String {
    if let Some(m) = provided.map(str::trim).filter(|m| !m.is_empty()) {
        return m.to_string();
    }
    let ext = filename
        .rsplit_once('.')
        .map(|(_, e)| e.to_ascii_lowercase())
        .unwrap_or_default();
    match ext.as_str() {
        "pdf" => "application/pdf",
        "jpg" | "jpeg" => "image/jpeg",
        "png" => "image/png",
        "webp" => "image/webp",
        "heic" | "heif" => "image/heic",
        "tif" | "tiff" => "image/tiff",
        "gif" => "image/gif",
        "txt" => "text/plain",
        "md" => "text/markdown",
        "docx" => "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
        "xlsx" => "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        "odt" => "application/vnd.oasis.opendocument.text",
        _ => "application/octet-stream",
    }
    .to_string()
}

fn sanitize_header_param(value: &str) -> String {
    value
        .chars()
        .filter(|&c| c != '\r' && c != '\n' && c != '"' && c != '\\')
        .collect()
}

/// Encodes an RFC 7578 `multipart/form-data` payload matching Paperless-AI's
/// `POST /api/documents/upload` schema (`file` field + optional metadata).
pub fn build_multipart_body(
    boundary: &str,
    files: &[UploadFile],
    opts: &UploadOptions,
) -> Vec<u8> {
    let mut body = Vec::new();

    let mut push_field = |name: &str, value: &str| {
        body.extend_from_slice(b"--");
        body.extend_from_slice(boundary.as_bytes());
        body.extend_from_slice(b"\r\nContent-Disposition: form-data; name=\"");
        body.extend_from_slice(name.as_bytes());
        body.extend_from_slice(b"\"\r\n\r\n");
        body.extend_from_slice(value.as_bytes());
        body.extend_from_slice(b"\r\n");
    };

    if let Some(title) = opts.title.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        push_field("title", title);
    }
    if let Some(tags) = opts.tags.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        push_field("tags", tags);
    }
    if let Some(corr) = opts
        .correspondent
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        push_field("correspondent", corr);
    }
    if let Some(doc_type) = opts
        .document_type
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        push_field("documentType", doc_type);
    }
    if let Some(library) = opts.library.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        push_field("library", library);
    }
    if let Some(prompt) = opts.prompt.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        push_field("prompt", prompt);
    }
    if !opts.run_ai_analysis {
        push_field("skipAnalysis", "true");
    }

    for file in files {
        let safe_name = sanitize_header_param(&file.filename);
        let safe_name = if safe_name.is_empty() {
            "document.bin".to_string()
        } else {
            safe_name
        };
        let safe_mime = sanitize_header_param(&file.mime);
        let safe_mime = if safe_mime.is_empty() {
            "application/octet-stream".to_string()
        } else {
            safe_mime
        };

        body.extend_from_slice(b"--");
        body.extend_from_slice(boundary.as_bytes());
        body.extend_from_slice(b"\r\nContent-Disposition: form-data; name=\"file\"; filename=\"");
        body.extend_from_slice(safe_name.as_bytes());
        body.extend_from_slice(b"\"\r\nContent-Type: ");
        body.extend_from_slice(safe_mime.as_bytes());
        body.extend_from_slice(b"\r\n\r\n");
        body.extend_from_slice(&file.bytes);
        body.extend_from_slice(b"\r\n");
    }

    body.extend_from_slice(b"--");
    body.extend_from_slice(boundary.as_bytes());
    body.extend_from_slice(b"--\r\n");
    body
}

/// Checks reachability (`/health`) and API-key authentication (`/api/session`).
pub fn test_connection(cfg: &ServerConfig) -> Result<ConnectionStatus, String> {
    let base = cfg.normalized_base_url()?;
    let agent = build_agent(&base, 15);

    let health_url = format!("{base}/health");
    let mut health_res = agent
        .get(&health_url)
        .call()
        .map_err(|e| format!("Server nicht erreichbar ({health_url}): {e}"))?;

    let health_status = health_res.status().as_u16();
    let health_body = health_res
        .body_mut()
        .read_to_string()
        .unwrap_or_default();
    if !(200..300).contains(&health_status) {
        return Err(format!("Health-Check fehlgeschlagen (HTTP {health_status}): {health_body}"));
    }

    let mut version = parse_json_str(&health_body, "version").unwrap_or_else(|| "unbekannt".into());

    let session_url = format!("{base}/api/session");
    let mut req = agent.get(&session_url).header("Accept", "application/json");
    let key = cfg.api_key.trim();
    if !key.is_empty() {
        req = req.header("x-api-key", key);
    }

    let mut session_res = req
        .call()
        .map_err(|e| format!("Session-Abfrage fehlgeschlagen: {e}"))?;
    let session_status = session_res.status().as_u16();
    let session_body = session_res
        .body_mut()
        .read_to_string()
        .unwrap_or_default();

    if session_status == 401 || session_status == 403 {
        return Err("API-Key wurde abgelehnt (HTTP 401/403). Bitte x-api-key prüfen.".to_string());
    }
    if session_status == 404 {
        return Err(format!(
            "Route /api/session nicht gefunden (HTTP 404 auf {base}). Prüfe, ob Paperless-AI v4+ (Standalone) läuft – ältere v3-Versionen unterstützen keinen direkten Standalone-Upload."
        ));
    }
    if !(200..300).contains(&session_status) {
        return Err(format!(
            "Session-Check fehlgeschlagen (HTTP {session_status}): {session_body}"
        ));
    }

    let parsed = rune_json::parse_owned(&session_body)
        .map_err(|e| format!("Ungültige JSON-Antwort von /api/session: {e}"))?;

    if let Some(v) = parsed.get("version").and_then(Value::as_str) {
        version = v.to_string();
    }
    let authenticated = matches!(parsed.get("authenticated"), Some(Value::Bool(true)));
    let archive_mode = parsed
        .get("archive")
        .and_then(|a| a.get("mode"))
        .and_then(Value::as_str)
        .unwrap_or("builtin")
        .to_string();
    let username = parsed
        .get("user")
        .and_then(|u| u.get("username"))
        .and_then(Value::as_str)
        .map(str::to_string);

    Ok(ConnectionStatus {
        version,
        authenticated,
        archive_mode,
        username,
    })
}

/// Uploads a single document to Paperless-AI Standalone (`POST /api/documents/upload`).
pub fn upload_document(
    cfg: &ServerConfig,
    file: UploadFile,
    opts: &UploadOptions,
    idempotency_key: &str,
) -> Result<UploadItemResult, String> {
    let base = cfg.normalized_base_url()?;
    let key = cfg.api_key.trim();
    if key.is_empty() {
        return Err("Bitte zuerst einen Paperless-AI API-Key in den Einstellungen hinterlegen.".to_string());
    }

    let endpoint = if opts.background {
        format!("{base}/api/documents/upload?background=true")
    } else {
        format!("{base}/api/documents/upload")
    };

    let boundary = format!("----RunePaperlessBoundary{}", idempotency_key.replace('-', ""));
    let fallback_name = file.filename.clone();
    let payload = build_multipart_body(&boundary, &[file], opts);

    let agent = build_agent(&base, 120);
    let mut res = agent
        .post(&endpoint)
        .header("x-api-key", key)
        .header("Idempotency-Key", idempotency_key)
        .header("Accept", "application/json")
        .header(
            "Content-Type",
            &format!("multipart/form-data; boundary={boundary}"),
        )
        .send(payload.as_slice())
        .map_err(|e| format!("Upload fehlgeschlagen: {e}"))?;

    let status_code = res.status().as_u16();
    let body = res.body_mut().read_to_string().unwrap_or_default();

    if status_code == 401 || status_code == 403 {
        return Err("Zugriff verweigert (HTTP 401/403). Prüfe API-Key & Upload-Berechtigung.".to_string());
    }
    if !(200..300).contains(&status_code) {
        let msg = parse_json_str(&body, "message")
            .or_else(|| parse_json_str(&body, "error"))
            .unwrap_or(body);
        return Err(format!("Server-Fehler (HTTP {status_code}): {msg}"));
    }

    parse_upload_response(&body, &fallback_name)
}

fn parse_json_str(raw: &str, key: &str) -> Option<String> {
    let val = rune_json::parse_owned(raw).ok()?;
    val.get(key)?.as_str().map(str::to_string)
}

pub fn parse_upload_response(raw: &str, fallback_filename: &str) -> Result<UploadItemResult, String> {
    let parsed = rune_json::parse_owned(raw)
        .map_err(|e| format!("Ungültige Server-Antwort: {e}"))?;
    let first = parsed
        .get("results")
        .and_then(Value::as_array)
        .and_then(|arr| arr.first())
        .ok_or_else(|| "Server-Antwort enthält kein 'results'-Array.".to_string())?;

    let filename = first
        .get("filename")
        .and_then(Value::as_str)
        .unwrap_or(fallback_filename)
        .to_string();
    let status = first
        .get("status")
        .and_then(Value::as_str)
        .unwrap_or("stored")
        .to_string();
    let document_id = first.get("documentId").and_then(Value::as_u64);
    let reason = first
        .get("reason")
        .and_then(Value::as_str)
        .map(str::to_string);

    Ok(UploadItemResult {
        filename,
        status,
        document_id,
        reason,
    })
}

pub fn encode_query_component(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for &b in input.as_bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else if b == b' ' {
            out.push_str("%20");
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

fn require_api_key(cfg: &ServerConfig) -> Result<&str, String> {
    let key = cfg.api_key.trim();
    if key.is_empty() {
        return Err(
            "Bitte zuerst einen Paperless-AI API-Key in den Einstellungen hinterlegen.".to_string(),
        );
    }
    Ok(key)
}

fn parse_named_items(arr: Option<&[Value]>) -> HashMap<u64, NamedItem> {
    let mut map = HashMap::new();
    let Some(items) = arr else {
        return map;
    };
    for v in items {
        let Some(id) = v.get("id").and_then(Value::as_u64) else {
            continue;
        };
        let Some(name) = v.get("name").and_then(Value::as_str) else {
            continue;
        };
        let color = v
            .get("color")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string);
        map.insert(
            id,
            NamedItem {
                id,
                name: name.to_string(),
                color,
            },
        );
    }
    map
}

fn parse_str_opt(v: &Value, key: &str) -> Option<String> {
    v.get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

fn parse_document_item(v: &Value) -> Option<DocumentItem> {
    let id = v.get("id").and_then(Value::as_u64)?;
    let title = parse_str_opt(v, "title").unwrap_or_else(|| format!("Dokument #{id}"));
    let tags = v
        .get("tags")
        .and_then(Value::as_array)
        .map(|arr| arr.iter().filter_map(Value::as_u64).collect())
        .unwrap_or_default();

    Some(DocumentItem {
        id,
        title,
        created: parse_str_opt(v, "created"),
        added: parse_str_opt(v, "added"),
        modified: parse_str_opt(v, "modified"),
        correspondent: v.get("correspondent").and_then(Value::as_u64),
        document_type: v.get("document_type").and_then(Value::as_u64),
        tags,
        original_file_name: parse_str_opt(v, "original_file_name"),
        mime_type: parse_str_opt(v, "mime_type"),
        page_count: v.get("page_count").and_then(Value::as_u64),
        status: parse_str_opt(v, "status"),
        snippet: parse_str_opt(v, "snippet"),
    })
}

pub fn parse_metadata_response(raw: &str) -> Result<MetadataCatalog, String> {
    let parsed = rune_json::parse_owned(raw)
        .map_err(|e| format!("Ungültige JSON-Antwort von /api/metadata: {e}"))?;
    Ok(MetadataCatalog {
        tags: parse_named_items(parsed.get("tags").and_then(Value::as_array)),
        correspondents: parse_named_items(parsed.get("correspondents").and_then(Value::as_array)),
        document_types: parse_named_items(parsed.get("documentTypes").and_then(Value::as_array)),
    })
}

pub fn parse_document_list_response(raw: &str) -> Result<DocumentPage, String> {
    let parsed = rune_json::parse_owned(raw)
        .map_err(|e| format!("Ungültige JSON-Antwort von /api/documents: {e}"))?;
    let count = parsed.get("count").and_then(Value::as_u64);
    let next_cursor = parse_str_opt(&parsed, "nextCursor");
    let results = parsed
        .get("results")
        .and_then(Value::as_array)
        .map(|arr| arr.iter().filter_map(parse_document_item).collect())
        .unwrap_or_default();
    Ok(DocumentPage {
        count,
        results,
        next_cursor,
    })
}

pub fn parse_document_detail_response(raw: &str) -> Result<DocumentDetail, String> {
    let parsed = rune_json::parse_owned(raw)
        .map_err(|e| format!("Ungültige JSON-Antwort von /api/documents/:id: {e}"))?;
    parse_document_detail_value(&parsed)
}

/// Fetches tag, correspondent, and document-type catalogs (`GET /api/metadata`).
pub fn fetch_metadata(cfg: &ServerConfig) -> Result<MetadataCatalog, String> {
    let base = cfg.normalized_base_url()?;
    let key = require_api_key(cfg)?;
    let url = format!("{base}/api/metadata");
    let agent = build_agent(&base, 20);
    let mut res = agent
        .get(&url)
        .header("x-api-key", key)
        .header("Accept", "application/json")
        .call()
        .map_err(|e| format!("Metadaten konnten nicht geladen werden: {e}"))?;

    let status = res.status().as_u16();
    let body = res.body_mut().read_to_string().unwrap_or_default();
    if status == 401 || status == 403 {
        return Err("API-Key abgelehnt (HTTP 401/403).".to_string());
    }
    if !(200..300).contains(&status) {
        return Err(format!("Metadaten-Fehler (HTTP {status}): {body}"));
    }
    parse_metadata_response(&body)
}

/// Lists documents from Paperless-AI (`GET /api/documents`).
pub fn list_documents(
    cfg: &ServerConfig,
    query: &str,
    sort: &str,
    cursor: Option<&str>,
    limit: usize,
) -> Result<DocumentPage, String> {
    let base = cfg.normalized_base_url()?;
    let key = require_api_key(cfg)?;

    let mut params = vec![
        format!("limit={}", limit.clamp(1, 100)),
        format!("sort={}", encode_query_component(sort)),
        "count=true".to_string(),
    ];
    let q = query.trim();
    if !q.is_empty() {
        params.push(format!("q={}", encode_query_component(q)));
    }
    if let Some(c) = cursor.map(str::trim).filter(|s| !s.is_empty()) {
        params.push(format!("cursor={}", encode_query_component(c)));
    }

    let url = format!("{base}/api/documents?{}", params.join("&"));
    let agent = build_agent(&base, 25);
    let mut res = agent
        .get(&url)
        .header("x-api-key", key)
        .header("Accept", "application/json")
        .call()
        .map_err(|e| format!("Dokumentenliste konnte nicht geladen werden: {e}"))?;

    let status = res.status().as_u16();
    let body = res.body_mut().read_to_string().unwrap_or_default();
    if status == 401 || status == 403 {
        return Err("Zugriff verweigert (HTTP 401/403). Bitte API-Key prüfen.".to_string());
    }
    if status == 404 {
        return Err(format!(
            "Route /api/documents nicht gefunden (HTTP 404 auf {base})."
        ));
    }
    if !(200..300).contains(&status) {
        let msg = parse_json_str(&body, "message")
            .or_else(|| parse_json_str(&body, "error"))
            .unwrap_or(body);
        return Err(format!("Server-Fehler (HTTP {status}): {msg}"));
    }
    parse_document_list_response(&body)
}

/// Fetches full metadata and OCR text of a single document (`GET /api/documents/:id`).
pub fn fetch_document_detail(cfg: &ServerConfig, id: u64) -> Result<DocumentDetail, String> {
    let base = cfg.normalized_base_url()?;
    let key = require_api_key(cfg)?;
    let url = format!("{base}/api/documents/{id}");
    let agent = build_agent(&base, 25);
    let mut res = agent
        .get(&url)
        .header("x-api-key", key)
        .header("Accept", "application/json")
        .call()
        .map_err(|e| format!("Dokument #{id} konnte nicht geladen werden: {e}"))?;

    let status = res.status().as_u16();
    let body = res.body_mut().read_to_string().unwrap_or_default();
    if status == 401 || status == 403 {
        return Err("Zugriff verweigert (HTTP 401/403).".to_string());
    }
    if !(200..300).contains(&status) {
        let msg = parse_json_str(&body, "message")
            .or_else(|| parse_json_str(&body, "error"))
            .unwrap_or(body);
        return Err(format!("Dokument-Fehler (HTTP {status}): {msg}"));
    }
    parse_document_detail_response(&body)
}

/// Fetches a document's rendered thumbnail image (`GET /api/documents/:id/thumb`).
pub fn fetch_thumbnail(cfg: &ServerConfig, id: u64) -> Result<Vec<u8>, String> {
    let base = cfg.normalized_base_url()?;
    let key = require_api_key(cfg)?;
    let url = format!("{base}/api/documents/{id}/thumb");
    let agent = build_agent(&base, 20);
    let mut res = agent
        .get(&url)
        .header("x-api-key", key)
        .call()
        .map_err(|e| format!("Vorschau konnte nicht geladen werden: {e}"))?;

    let status = res.status().as_u16();
    if !(200..300).contains(&status) {
        return Err(format!("Thumbnail nicht verfügbar (HTTP {status})."));
    }
    res.body_mut()
        .with_config()
        .limit(12 * 1024 * 1024)
        .read_to_vec()
        .map_err(|e| format!("Vorschaubild konnte nicht gelesen werden: {e}"))
}

/// Downloads the document's PDF or original file (`GET /api/documents/:id/file`).
pub fn download_document_file(
    cfg: &ServerConfig,
    id: u64,
    original: bool,
    fallback_filename: Option<&str>,
) -> Result<DownloadedFile, String> {
    let base = cfg.normalized_base_url()?;
    let key = require_api_key(cfg)?;
    let url = if original {
        format!("{base}/api/documents/{id}/file?original=true&inline=true")
    } else {
        format!("{base}/api/documents/{id}/file?inline=true")
    };

    let agent = build_agent(&base, 90);
    let mut res = agent
        .get(&url)
        .header("x-api-key", key)
        .call()
        .map_err(|e| format!("Datei-Download fehlgeschlagen: {e}"))?;

    let status = res.status().as_u16();
    if status == 401 || status == 403 {
        return Err("Zugriff verweigert (HTTP 401/403).".to_string());
    }
    if !(200..300).contains(&status) {
        let body = res.body_mut().read_to_string().unwrap_or_default();
        return Err(format!("Download fehlgeschlagen (HTTP {status}): {body}"));
    }

    let mime_type = res
        .headers()
        .get("content-type")
        .and_then(|h| h.to_str().ok())
        .map(|s| s.split(';').next().unwrap_or(s).trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "application/pdf".to_string());

    let header_filename = res
        .headers()
        .get("content-disposition")
        .and_then(|h| h.to_str().ok())
        .and_then(parse_content_disposition_filename);

    let mut filename = header_filename
        .or_else(|| fallback_filename.map(str::trim).filter(|s| !s.is_empty()).map(str::to_string))
        .unwrap_or_else(|| format!("document-{id}"));
    if mime_type.eq_ignore_ascii_case("application/pdf")
        && !filename.to_ascii_lowercase().ends_with(".pdf")
    {
        filename.push_str(".pdf");
    }

    let bytes = res
        .body_mut()
        .with_config()
        .limit(100 * 1024 * 1024)
        .read_to_vec()
        .map_err(|e| format!("Datei konnte nicht gelesen werden: {e}"))?;

    Ok(DownloadedFile {
        filename,
        mime_type,
        bytes,
    })
}

/// Updates a document's metadata via `PATCH /api/documents/:id`.
/// Missing tag, correspondent, and documentType names are created automatically by Paperless-AI.
pub fn update_document_metadata(
    cfg: &ServerConfig,
    id: u64,
    update: &DocumentUpdate,
) -> Result<DocumentDetail, String> {
    let base = cfg.normalized_base_url()?;
    let key = require_api_key(cfg)?;
    let url = format!("{base}/api/documents/{id}");

    let payload = build_patch_payload(update);
    let agent = build_agent(&base, 25);
    let mut res = agent
        .patch(&url)
        .header("x-api-key", key)
        .header("Accept", "application/json")
        .header("Content-Type", "application/json")
        .send(payload.as_bytes())
        .map_err(|e| format!("Speichern fehlgeschlagen: {e}"))?;

    let status = res.status().as_u16();
    let body = res.body_mut().read_to_string().unwrap_or_default();
    if status == 401 || status == 403 {
        return Err("Keine Berechtigung zum Bearbeiten (HTTP 401/403).".to_string());
    }
    if !(200..300).contains(&status) {
        let msg = parse_json_str(&body, "message")
            .or_else(|| parse_json_str(&body, "error"))
            .unwrap_or(body);
        return Err(format!("Speichern fehlgeschlagen (HTTP {status}): {msg}"));
    }

    let parsed = rune_json::parse_owned(&body)
        .map_err(|e| format!("Ungültige JSON-Antwort von PATCH /api/documents/{id}: {e}"))?;
    let doc_val = parsed.get("document").unwrap_or(&parsed);
    parse_document_detail_value(doc_val)
}

pub fn build_patch_payload(update: &DocumentUpdate) -> String {
    let mut fields: Vec<String> = Vec::new();
    if let Some(title) = update.title.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        fields.push(format!("\"title\":{}", json_string(title)));
    }
    match update.created.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        Some(c) => fields.push(format!("\"created\":{}", json_string(c))),
        None => fields.push("\"created\":null".to_string()),
    }
    match update
        .correspondent
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        Some(c) => fields.push(format!("\"correspondent\":{}", json_string(c))),
        None => fields.push("\"correspondent\":null".to_string()),
    }
    match update
        .document_type
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        Some(dt) => fields.push(format!("\"documentType\":{}", json_string(dt))),
        None => fields.push("\"documentType\":null".to_string()),
    }
    let tags_json: Vec<String> = update
        .tags
        .iter()
        .map(|t| t.trim())
        .filter(|t| !t.is_empty())
        .map(json_string)
        .collect();
    fields.push(format!("\"tags\":[{}]", tags_json.join(",")));
    format!("{{{}}}", fields.join(","))
}

fn json_string(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn parse_document_detail_value(parsed: &Value) -> Result<DocumentDetail, String> {
    let item = parse_document_item(parsed)
        .ok_or_else(|| "Dokument-Antwort enthält keine gültige Dokument-ID.".to_string())?;
    let content = parsed
        .get("content")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let url = parse_str_opt(parsed, "url").unwrap_or_else(|| format!("/documents/{}", item.id));
    let has_archive = matches!(parsed.get("has_archive"), Some(Value::Bool(true)));
    let note_count = parsed.get("note_count").and_then(Value::as_u64);
    Ok(DocumentDetail {
        item,
        content,
        url,
        has_archive,
        note_count,
    })
}

fn serialize_chat_history(history: &[ChatTurn]) -> String {
    let items: Vec<String> = history
        .iter()
        .rev()
        .take(24)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .map(|turn| {
            format!(
                "{{\"role\":{},\"content\":{}}}",
                json_string(turn.role.as_str()),
                json_string(&turn.content)
            )
        })
        .collect();
    format!("[{}]", items.join(","))
}

fn parse_rag_source(v: &Value) -> Option<RagSource> {
    let document_id = v
        .get("documentId")
        .or_else(|| v.get("doc_id"))
        .and_then(Value::as_u64)?;
    let n = v.get("n").and_then(Value::as_u64).unwrap_or(1);
    let title = parse_str_opt(v, "title").unwrap_or_else(|| format!("Dokument #{document_id}"));
    let correspondent = parse_str_opt(v, "correspondent");
    let created = parse_str_opt(v, "created").or_else(|| parse_str_opt(v, "date"));
    let snippet = parse_str_opt(v, "snippet").unwrap_or_default();
    let url = parse_str_opt(v, "url").unwrap_or_else(|| format!("/documents/{document_id}"));
    Some(RagSource {
        n,
        document_id,
        title,
        correspondent,
        created,
        snippet,
        url,
    })
}

pub fn parse_chat_sse_data(data: &str) -> Option<ChatStreamEvent> {
    let trimmed = data.trim();
    if trimmed.is_empty() {
        return None;
    }
    if trimmed == "[DONE]" {
        return Some(ChatStreamEvent::Done { model: None });
    }
    let val = rune_json::parse_owned(trimmed).ok()?;
    match val.get("type").and_then(Value::as_str) {
        Some("delta") => {
            let text = val.get("text").and_then(Value::as_str).unwrap_or("");
            if text.is_empty() {
                None
            } else {
                Some(ChatStreamEvent::Delta(text.to_string()))
            }
        }
        Some("sources") => {
            let sources = val
                .get("sources")
                .and_then(Value::as_array)
                .map(|arr| arr.iter().filter_map(parse_rag_source).collect())
                .unwrap_or_default();
            Some(ChatStreamEvent::Sources(sources))
        }
        Some("status") => parse_str_opt(&val, "message").map(ChatStreamEvent::Status),
        Some("done") => Some(ChatStreamEvent::Done {
            model: parse_str_opt(&val, "model"),
        }),
        Some("error") => Some(ChatStreamEvent::Error(
            parse_str_opt(&val, "message").unwrap_or_else(|| "Unbekannter KI-Fehler.".to_string()),
        )),
        _ => {
            if let Some(content) = val.get("content").and_then(Value::as_str) {
                Some(ChatStreamEvent::Delta(content.to_string()))
            } else {
                parse_str_opt(&val, "error").map(ChatStreamEvent::Error)
            }
        }
    }
}

fn stream_chat_sse(
    cfg: &ServerConfig,
    endpoint_path: &str,
    json_body: &str,
    mut on_event: impl FnMut(ChatStreamEvent),
) -> Result<(), String> {
    let base = cfg.normalized_base_url()?;
    let key = require_api_key(cfg)?;
    let url = format!("{base}{endpoint_path}");

    let agent = build_agent(&base, 180);
    let mut res = agent
        .post(&url)
        .header("x-api-key", key)
        .header("Accept", "text/event-stream, application/json")
        .header("Content-Type", "application/json")
        .send(json_body.as_bytes())
        .map_err(|e| format!("Chat-Anfrage fehlgeschlagen: {e}"))?;

    let status = res.status().as_u16();
    if status == 401 || status == 403 {
        return Err("Zugriff verweigert (HTTP 401/403). Bitte API-Key prüfen.".to_string());
    }
    if status == 409 {
        let body = res.body_mut().read_to_string().unwrap_or_default();
        let detail = parse_json_str(&body, "message")
            .or_else(|| parse_json_str(&body, "error"))
            .unwrap_or_else(|| "Der Dokumenten-Chat (RAG) ist in Paperless-AI deaktiviert.".into());
        return Err(detail);
    }
    if !(200..300).contains(&status) {
        let body = res.body_mut().read_to_string().unwrap_or_default();
        let msg = parse_json_str(&body, "message")
            .or_else(|| parse_json_str(&body, "error"))
            .unwrap_or(body);
        return Err(format!("Chat-Fehler (HTTP {status}): {msg}"));
    }

    let reader = BufReader::new(res.body_mut().as_reader());
    let mut saw_done = false;
    for line_res in reader.lines() {
        let line = line_res.map_err(|e| format!("Stream unterbrochen: {e}"))?;
        let trimmed = line.trim();
        if let Some(data) = trimmed.strip_prefix("data:")
            && let Some(ev) = parse_chat_sse_data(data)
        {
            match &ev {
                ChatStreamEvent::Done { .. } => {
                    saw_done = true;
                    on_event(ev);
                }
                ChatStreamEvent::Error(msg) => {
                    return Err(msg.clone());
                }
                _ => on_event(ev),
            }
        }
    }

    if !saw_done {
        on_event(ChatStreamEvent::Done { model: None });
    }
    Ok(())
}

/// Streams a whole-archive RAG chat response (`POST /api/rag/chat`).
pub fn stream_rag_chat(
    cfg: &ServerConfig,
    question: &str,
    history: &[ChatTurn],
    on_event: impl FnMut(ChatStreamEvent),
) -> Result<(), String> {
    let body = format!(
        "{{\"question\":{},\"history\":{}}}",
        json_string(question.trim()),
        serialize_chat_history(history)
    );
    stream_chat_sse(cfg, "/api/rag/chat", &body, on_event)
}

/// Streams a single-document chat response (`POST /api/chat/document/:id`).
pub fn stream_document_chat(
    cfg: &ServerConfig,
    document_id: u64,
    message: &str,
    history: &[ChatTurn],
    on_event: impl FnMut(ChatStreamEvent),
) -> Result<(), String> {
    let body = format!(
        "{{\"message\":{},\"history\":{}}}",
        json_string(message.trim()),
        serialize_chat_history(history)
    );
    let path = format!("/api/chat/document/{document_id}");
    stream_chat_sse(cfg, &path, &body, on_event)
}

/// Builds a browser-openable URL for a document from its detail `url` field.
pub fn document_web_url(cfg: &ServerConfig, detail_url: &str, id: u64) -> Result<String, String> {
    let trimmed = detail_url.trim();
    if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
        return Ok(trimmed.to_string());
    }
    let base = cfg.normalized_base_url()?;
    if trimmed.is_empty() {
        Ok(format!("{base}/documents/{id}"))
    } else if trimmed.starts_with('/') {
        Ok(format!("{base}{trimmed}"))
    } else {
        Ok(format!("{base}/{trimmed}"))
    }
}

fn parse_content_disposition_filename(header: &str) -> Option<String> {
    for part in header.split(';').map(str::trim) {
        if let Some(rest) = part.strip_prefix("filename=") {
            let unquoted = rest.trim().trim_matches('"').trim_matches('\'');
            if !unquoted.is_empty() {
                return Some(unquoted.to_string());
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::thread;

    #[test]
    fn multipart_body_includes_file_and_metadata_fields() {
        let file = UploadFile {
            filename: "rechnung.pdf".into(),
            mime: "application/pdf".into(),
            bytes: b"%PDF-1.4 test".to_vec(),
        };
        let opts = UploadOptions {
            title: Some("Stromrechnung".into()),
            tags: Some("Steuer, Energie".into()),
            correspondent: Some("Stadtwerke".into()),
            library: Some("Privat".into()),
            prompt: Some("Betrag und Fälligkeit erkennen".into()),
            run_ai_analysis: true,
            background: false,
            document_type: None,
        };

        let raw = build_multipart_body("BOUNDARY123", &[file], &opts);
        let text = String::from_utf8_lossy(&raw);
        assert!(text.contains("name=\"title\"\r\n\r\nStromrechnung\r\n"));
        assert!(text.contains("name=\"tags\"\r\n\r\nSteuer, Energie\r\n"));
        assert!(text.contains("name=\"correspondent\"\r\n\r\nStadtwerke\r\n"));
        assert!(text.contains("name=\"library\"\r\n\r\nPrivat\r\n"));
        assert!(text.contains("name=\"prompt\"\r\n\r\nBetrag und Fälligkeit erkennen\r\n"));
        assert!(!text.contains("skipAnalysis"));
        assert!(text.contains("name=\"file\"; filename=\"rechnung.pdf\""));
        assert!(text.contains("Content-Type: application/pdf"));
        assert!(text.contains("%PDF-1.4 test"));
        assert!(text.ends_with("--BOUNDARY123--\r\n"));
    }

    #[test]
    fn upload_document_talks_to_paperless_ai_mock_server() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();

        let server = thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut req_buf = Vec::new();
            let mut chunk = [0u8; 4096];
            loop {
                let n = stream.read(&mut chunk).unwrap();
                if n == 0 {
                    break;
                }
                req_buf.extend_from_slice(&chunk[..n]);
                if req_buf.windows(4).any(|w| w == b"--\r\n") {
                    break;
                }
            }
            let req_str = String::from_utf8_lossy(&req_buf).to_string();
            assert!(req_str.starts_with("POST /api/documents/upload HTTP/1.1"));
            assert!(req_str.to_ascii_lowercase().contains("x-api-key: secret-key-123"));
            assert!(req_str.to_ascii_lowercase().contains("idempotency-key: idem-1"));
            assert!(req_str.contains("filename=\"scan.jpg\""));

            let resp_body = r#"{"results":[{"filename":"scan.jpg","status":"stored","documentId":42}]}"#;
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                resp_body.len(),
                resp_body
            );
            stream.write_all(resp.as_bytes()).unwrap();
        });

        let cfg = ServerConfig {
            base_url: format!("http://{addr}"),
            api_key: "secret-key-123".into(),
        };
        let file = UploadFile {
            filename: "scan.jpg".into(),
            mime: "image/jpeg".into(),
            bytes: vec![0xFF, 0xD8, 0xFF, 0xD9],
        };
        let opts = UploadOptions {
            run_ai_analysis: true,
            ..UploadOptions::default()
        };

        let result = upload_document(&cfg, file, &opts, "idem-1").unwrap();
        server.join().unwrap();

        assert_eq!(result.filename, "scan.jpg");
        assert_eq!(result.status, "stored");
        assert_eq!(result.document_id, Some(42));
    }

    #[test]
    fn normalized_base_url_strips_pasted_api_subpaths() {
        let cfg = ServerConfig {
            base_url: "http://192.168.178.67:30226/api/webhook/document".into(),
            api_key: String::new(),
        };
        assert_eq!(
            cfg.normalized_base_url().unwrap(),
            "http://192.168.178.67:30226"
        );
    }

    #[test]
    fn document_list_detail_metadata_and_download_work_against_mock_server() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();

        let server = thread::spawn(move || {
            for _ in 0..5 {
                let (mut stream, _) = listener.accept().unwrap();
                let mut req_buf = [0u8; 4096];
                let n = stream.read(&mut req_buf).unwrap();
                let req_str = String::from_utf8_lossy(&req_buf[..n]).to_string();
                let first_line = req_str.lines().next().unwrap_or("");
                assert!(req_str.to_ascii_lowercase().contains("x-api-key: key-99"));

                let (content_type, extra_header, body): (&str, &str, Vec<u8>) = if first_line
                    .starts_with("GET /api/metadata ")
                {
                    (
                        "application/json",
                        "",
                        br##"{"tags":[{"id":7,"name":"Steuer","color":"#2ea043"}],"correspondents":[{"id":3,"name":"Stadtwerke"}],"documentTypes":[{"id":2,"name":"Rechnung"}]}"##.to_vec(),
                    )
                } else if first_line.starts_with("GET /api/documents?") {
                    assert!(first_line.contains("q=Strom%202026"));
                    (
                        "application/json",
                        "",
                        br#"{"count":1,"nextCursor":null,"results":[{"id":128,"title":"Stromrechnung 2026","created":"2026-03-14","added":"2026-03-15","correspondent":3,"document_type":2,"tags":[7],"original_file_name":"strom.pdf","mime_type":"application/pdf","page_count":2,"status":"processed"}]}"#.to_vec(),
                    )
                } else if first_line.starts_with("GET /api/documents/128 ") {
                    (
                        "application/json",
                        "",
                        br#"{"id":128,"title":"Stromrechnung 2026","created":"2026-03-14","added":"2026-03-15","correspondent":3,"document_type":2,"tags":[7],"original_file_name":"strom.pdf","mime_type":"application/pdf","page_count":2,"status":"processed","content":"Jahresabrechnung 2026: 142,80 EUR","url":"/documents/128","has_archive":true,"note_count":1}"#.to_vec(),
                    )
                } else if first_line.starts_with("GET /api/documents/128/thumb ") {
                    ("image/png", "", vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A])
                } else if first_line.starts_with("GET /api/documents/128/file") {
                    (
                        "application/pdf",
                        "Content-Disposition: inline; filename=\"stromrechnung-2026.pdf\"\r\n",
                        b"%PDF-1.7 sample".to_vec(),
                    )
                } else {
                    panic!("Unexpected request: {first_line}");
                };

                let head = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: {content_type}\r\n{extra_header}Content-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                );
                stream.write_all(head.as_bytes()).unwrap();
                stream.write_all(&body).unwrap();
            }
        });

        let cfg = ServerConfig {
            base_url: format!("http://{addr}"),
            api_key: "key-99".into(),
        };

        let meta = fetch_metadata(&cfg).unwrap();
        assert_eq!(meta.tag_name(7), "Steuer");
        assert_eq!(meta.correspondent_name(3), "Stadtwerke");
        assert_eq!(meta.document_type_name(2), "Rechnung");

        let page = list_documents(&cfg, "Strom 2026", "-added", None, 25).unwrap();
        assert_eq!(page.count, Some(1));
        assert_eq!(page.results.len(), 1);
        assert_eq!(page.results[0].id, 128);

        let detail = fetch_document_detail(&cfg, 128).unwrap();
        assert_eq!(detail.content, "Jahresabrechnung 2026: 142,80 EUR");
        assert!(detail.has_archive);
        assert_eq!(
            document_web_url(&cfg, &detail.url, 128).unwrap(),
            format!("http://{addr}/documents/128")
        );

        let thumb = fetch_thumbnail(&cfg, 128).unwrap();
        assert_eq!(&thumb[..4], &[0x89, b'P', b'N', b'G']);

        let file = download_document_file(&cfg, 128, false, None).unwrap();
        assert_eq!(file.filename, "stromrechnung-2026.pdf");
        assert_eq!(file.mime_type, "application/pdf");
        assert_eq!(file.bytes, b"%PDF-1.7 sample");

        server.join().unwrap();
    }

    #[test]
    fn patch_document_metadata_updates_via_mock_server() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();

        let server = thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut req_buf = Vec::new();
            let mut chunk = [0u8; 4096];
            loop {
                let n = stream.read(&mut chunk).unwrap();
                if n == 0 {
                    break;
                }
                req_buf.extend_from_slice(&chunk[..n]);
                if req_buf.ends_with(b"}") {
                    break;
                }
            }
            let req_str = String::from_utf8_lossy(&req_buf).to_string();
            assert!(req_str.starts_with("PATCH /api/documents/128 HTTP/1.1"));
            assert!(req_str.to_ascii_lowercase().contains("x-api-key: key-99"));
            assert!(req_str.contains("\"title\":\"Strom 2026 neu\""));
            assert!(req_str.contains("\"correspondent\":\"Stadtwerke\""));
            assert!(req_str.contains("\"documentType\":\"Rechnung\""));
            assert!(req_str.contains("\"tags\":[\"Steuer\",\"Energie\"]"));

            let body = r#"{"document":{"id":128,"title":"Strom 2026 neu","created":"2026-03-14","added":"2026-03-15","correspondent":3,"document_type":2,"tags":[7,8],"original_file_name":"strom.pdf","mime_type":"application/pdf","page_count":2,"status":"processed","content":"OCR","url":"/documents/128","has_archive":true},"notes":[],"changed":["title","tags"]}"#;
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                body.len(),
                body
            );
            stream.write_all(resp.as_bytes()).unwrap();
        });

        let cfg = ServerConfig {
            base_url: format!("http://{addr}"),
            api_key: "key-99".into(),
        };
        let updated = update_document_metadata(
            &cfg,
            128,
            &DocumentUpdate {
                title: Some("Strom 2026 neu".into()),
                created: Some("2026-03-14".into()),
                correspondent: Some("Stadtwerke".into()),
                document_type: Some("Rechnung".into()),
                tags: vec!["Steuer".into(), "Energie".into()],
            },
        )
        .unwrap();
        server.join().unwrap();

        assert_eq!(updated.item.title, "Strom 2026 neu");
        assert_eq!(updated.item.tags, vec![7, 8]);
    }

    #[test]
    fn stream_rag_and_document_chat_parse_sse_events_from_mock_server() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();

        let server = thread::spawn(move || {
            for _ in 0..2 {
                let (mut stream, _) = listener.accept().unwrap();
                let mut req_buf = Vec::new();
                let mut chunk = [0u8; 4096];
                loop {
                    let n = stream.read(&mut chunk).unwrap();
                    if n == 0 {
                        break;
                    }
                    req_buf.extend_from_slice(&chunk[..n]);
                    if req_buf.ends_with(b"}") {
                        break;
                    }
                }
                let req_str = String::from_utf8_lossy(&req_buf).to_string();
                assert!(req_str.to_ascii_lowercase().contains("x-api-key: key-99"));

                let sse = if req_str.starts_with("POST /api/rag/chat ") {
                    concat!(
                        "data: {\"type\":\"sources\",\"sources\":[{\"n\":1,\"documentId\":128,\"title\":\"Stromrechnung 2026\",\"correspondent\":\"Stadtwerke\",\"created\":\"2026-03-14\",\"snippet\":\"Guthaben 42,80 EUR\",\"url\":\"/documents/128\"}]}\n\n",
                        "data: {\"type\":\"delta\",\"text\":\"Du hast ein Guthaben \"}\n\n",
                        "data: {\"type\":\"delta\",\"text\":\"von 42,80 EUR [1].\"}\n\n",
                        "data: {\"type\":\"done\",\"model\":\"gpt-4o-mini\"}\n\n"
                    )
                } else if req_str.starts_with("POST /api/chat/document/128 ") {
                    concat!(
                        "data: {\"type\":\"delta\",\"text\":\"Verbrauch: 2.840 kWh.\"}\n\n",
                        "data: {\"type\":\"done\",\"model\":\"gpt-4o-mini\"}\n\n"
                    )
                } else {
                    panic!("Unexpected chat request: {req_str}");
                };

                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    sse.len(),
                    sse
                );
                stream.write_all(resp.as_bytes()).unwrap();
            }
        });

        let cfg = ServerConfig {
            base_url: format!("http://{addr}"),
            api_key: "key-99".into(),
        };

        let mut rag_text = String::new();
        let mut rag_sources = Vec::new();
        let mut rag_model = None;
        stream_rag_chat(&cfg, "Wie hoch ist mein Guthaben?", &[], |ev| match ev {
            ChatStreamEvent::Sources(s) => rag_sources = s,
            ChatStreamEvent::Delta(t) => rag_text.push_str(&t),
            ChatStreamEvent::Done { model } => rag_model = model,
            _ => {}
        })
        .unwrap();
        assert_eq!(rag_text, "Du hast ein Guthaben von 42,80 EUR [1].");
        assert_eq!(rag_sources.len(), 1);
        assert_eq!(rag_sources[0].document_id, 128);
        assert_eq!(rag_model.as_deref(), Some("gpt-4o-mini"));

        let mut doc_text = String::new();
        stream_document_chat(&cfg, 128, "Wie hoch war der Verbrauch?", &[], |ev| {
            if let ChatStreamEvent::Delta(t) = ev {
                doc_text.push_str(&t);
            }
        })
        .unwrap();
        assert_eq!(doc_text, "Verbrauch: 2.840 kWh.");

        server.join().unwrap();
    }
}
