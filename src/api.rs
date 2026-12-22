//! Paperless-AI Standalone REST API client (`POST /api/documents/upload`,
//! `GET /health`, `GET /api/session`).
//!
//! Uses pure-Rust `ureq` + `rustls` so HTTP and HTTPS uploads work identically
//! on Linux, Windows, macOS, and Android without native OpenSSL dependencies.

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

fn build_agent(timeout_secs: u64) -> ureq::Agent {
    #[allow(deprecated)]
    let _ = rustls::crypto::ring::default_provider().install_default();
    ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(timeout_secs)))
        .http_status_as_error(false)
        .build()
        .into()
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
    let agent = build_agent(15);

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

    let agent = build_agent(120);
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
}
