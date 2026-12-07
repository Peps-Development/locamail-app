//! Serveur HTTP/1.1 jouet, loopback uniquement. Moteur générique partagé par
//! `mock_ollama.rs` et `mock_gmail.rs` : ce fichier ne connaît ni Ollama ni
//! Gmail, seulement le protocole HTTP. Vit entièrement sous `tests/` (jamais
//! lié à la lib normale) — voir `src/testkit/mod.rs` pour la raison technique
//! de cette séparation (accès aux dev-dependencies).
//!
//! Volontairement minimal : une connexion == une requête (`Connection:
//! close`), pas de keep-alive, pas de `chunked` en entrée. Suffisant, le seul
//! client qui parle à ces mocks est `reqwest::blocking` (dev-dependency) qui
//! envoie du HTTP/1.1 simple avec `Content-Length`.

use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::{Shutdown, SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::Duration;

/// Requête HTTP/1.1 minimale telle que reçue par le mock.
#[derive(Debug, Clone)]
pub struct MockRequest {
    pub method: String,
    pub path: String,
    pub query: HashMap<String, String>,
    /// Clés en minuscules (les en-têtes HTTP sont insensibles à la casse).
    pub headers: HashMap<String, String>,
    pub body: Vec<u8>,
}

impl MockRequest {
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .get(&name.to_ascii_lowercase())
            .map(String::as_str)
    }
}

/// Réponse (ou action) que le handler demande d'écrire sur le socket.
pub enum MockAction {
    /// Réponse JSON complète, connexion fermée après envoi.
    Json {
        status: u16,
        body: serde_json::Value,
    },
    /// Réponse à octets bruts avec en-têtes explicites.
    Raw {
        status: u16,
        headers: Vec<(String, String)>,
        body: Vec<u8>,
    },
    /// Simule une interruption réseau (REQ-003) : le `Content-Length`
    /// annoncé vaut `full_body.len()` mais seuls les `bytes_to_send` premiers
    /// octets sont réellement écrits avant fermeture brutale de la connexion.
    Truncated {
        status: u16,
        headers: Vec<(String, String)>,
        full_body: Vec<u8>,
        bytes_to_send: usize,
    },
    NotFound,
}

pub type Handler = Arc<dyn Fn(&MockRequest) -> MockAction + Send + Sync>;

/// Serveur HTTP/1.1 jouet, loopback uniquement (`127.0.0.1`, port choisi par
/// l'OS — jamais `0.0.0.0`, cohérence REQ-027).
pub struct HttpMock {
    addr: SocketAddr,
    stop: Arc<AtomicBool>,
    handle: Option<JoinHandle<()>>,
}

impl HttpMock {
    /// Démarre le mock dans un thread dédié. Se ferme proprement au `Drop`.
    pub fn start(handler: Handler) -> Self {
        let listener = TcpListener::bind(("127.0.0.1", 0)).expect("bind loopback mock");
        let addr = listener.local_addr().expect("adresse locale du mock");
        listener.set_nonblocking(true).expect("mock non bloquant");
        let stop = Arc::new(AtomicBool::new(false));
        let stop_thread = Arc::clone(&stop);

        let handle = thread::spawn(move || {
            for conn in listener.incoming() {
                if stop_thread.load(Ordering::Relaxed) {
                    break;
                }
                match conn {
                    Ok(stream) => {
                        stream.set_nonblocking(false).ok();
                        let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
                        handle_connection(stream, &handler);
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        thread::sleep(Duration::from_millis(5));
                    }
                    Err(_) => thread::sleep(Duration::from_millis(5)),
                }
            }
        });

        Self {
            addr,
            stop,
            handle: Some(handle),
        }
    }

    /// Base URL du mock, ex. `http://127.0.0.1:54321`.
    pub fn base_url(&self) -> String {
        format!("http://{}", self.addr)
    }

    /// Adresse loopback résolue (permet de vérifier qu'on n'écoute jamais sur
    /// autre chose que `127.0.0.1`).
    pub fn addr(&self) -> SocketAddr {
        self.addr
    }
}

impl Drop for HttpMock {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        // Débloque immédiatement la boucle `accept()` non bloquante plutôt
        // que d'attendre le prochain sondage (5 ms) — négligeable seul, mais
        // s'additionne vite avec les dizaines de mocks démarrés par la suite
        // de tests complète.
        let _ = TcpStream::connect_timeout(&self.addr, Duration::from_millis(50));
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

fn handle_connection(mut stream: TcpStream, handler: &Handler) {
    let req = match read_request(&mut stream) {
        Ok(Some(req)) => req,
        _ => return,
    };
    let action = handler(&req);
    write_response(&mut stream, action);
}

fn read_request(stream: &mut TcpStream) -> std::io::Result<Option<MockRequest>> {
    let mut buf = Vec::with_capacity(4096);
    let mut chunk = [0u8; 4096];
    let header_end = loop {
        let n = stream.read(&mut chunk)?;
        if n == 0 {
            return Ok(None);
        }
        buf.extend_from_slice(&chunk[..n]);
        if let Some(pos) = find_double_crlf(&buf) {
            break pos;
        }
        if buf.len() > 1_000_000 {
            return Ok(None); // garde-fou anti-abus
        }
    };

    let head = String::from_utf8_lossy(&buf[..header_end]).to_string();
    let mut lines = head.split("\r\n");
    let request_line = lines.next().unwrap_or_default();
    let mut parts = request_line.split_whitespace();
    let method = parts.next().unwrap_or_default().to_string();
    let raw_path = parts.next().unwrap_or_default().to_string();
    let (path, query) = split_query(&raw_path);

    let mut headers = HashMap::new();
    for line in lines {
        if let Some((name, value)) = line.split_once(':') {
            headers.insert(name.trim().to_ascii_lowercase(), value.trim().to_string());
        }
    }

    let content_length: usize = headers
        .get("content-length")
        .and_then(|v| v.parse().ok())
        .unwrap_or(0);

    let already_read = buf.len() - (header_end + 4);
    let mut body = buf[header_end + 4..].to_vec();
    if already_read < content_length {
        let remaining = content_length - already_read;
        let mut rest = vec![0u8; remaining];
        stream.read_exact(&mut rest)?;
        body.extend_from_slice(&rest);
    } else {
        body.truncate(content_length);
    }

    Ok(Some(MockRequest {
        method,
        path,
        query,
        headers,
        body,
    }))
}

fn find_double_crlf(buf: &[u8]) -> Option<usize> {
    buf.windows(4).position(|w| w == b"\r\n\r\n")
}

fn split_query(raw_path: &str) -> (String, HashMap<String, String>) {
    let mut query = HashMap::new();
    let (path, qs) = match raw_path.split_once('?') {
        Some((p, q)) => (p.to_string(), q),
        None => return (raw_path.to_string(), query),
    };
    for pair in qs.split('&') {
        if pair.is_empty() {
            continue;
        }
        let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
        query.insert(url_decode(k), url_decode(v));
    }
    (path, query)
}

/// Décodage percent-encoding minimal (suffisant pour les paramètres utilisés
/// par les mocks — pas de garantie sur les octets UTF-8 multi-octets exotiques).
fn url_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'+' => {
                out.push(b' ');
                i += 1;
            }
            b'%' if i + 2 < bytes.len() => {
                if let Ok(byte) = u8::from_str_radix(&s[i + 1..i + 3], 16) {
                    out.push(byte);
                    i += 3;
                } else {
                    out.push(bytes[i]);
                    i += 1;
                }
            }
            b => {
                out.push(b);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).to_string()
}

fn write_response(stream: &mut TcpStream, action: MockAction) {
    match action {
        MockAction::Json { status, body } => {
            let bytes = serde_json::to_vec(&body).unwrap_or_default();
            write_head_and_body(
                stream,
                status,
                &[("Content-Type".to_string(), "application/json".to_string())],
                &bytes,
            );
        }
        MockAction::Raw {
            status,
            headers,
            body,
        } => {
            write_head_and_body(stream, status, &headers, &body);
        }
        MockAction::Truncated {
            status,
            headers,
            full_body,
            bytes_to_send,
        } => {
            let mut all_headers = headers;
            all_headers.push(("Content-Length".to_string(), full_body.len().to_string()));
            let status_line = format!("HTTP/1.1 {} {}\r\n", status, reason_phrase(status));
            let mut head = status_line.into_bytes();
            for (k, v) in &all_headers {
                head.extend_from_slice(format!("{k}: {v}\r\n").as_bytes());
            }
            head.extend_from_slice(b"Connection: close\r\n\r\n");
            if stream.write_all(&head).is_err() {
                return;
            }
            let cut = bytes_to_send.min(full_body.len());
            let _ = stream.write_all(&full_body[..cut]);
            let _ = stream.flush();
            let _ = stream.shutdown(Shutdown::Both);
        }
        MockAction::NotFound => {
            write_head_and_body(
                stream,
                404,
                &[("Content-Type".to_string(), "application/json".to_string())],
                br#"{"error":"not found"}"#,
            );
        }
    }
}

fn write_head_and_body(
    stream: &mut TcpStream,
    status: u16,
    headers: &[(String, String)],
    body: &[u8],
) {
    let status_line = format!("HTTP/1.1 {} {}\r\n", status, reason_phrase(status));
    let mut head = status_line.into_bytes();
    let mut has_content_length = false;
    for (k, v) in headers {
        if k.eq_ignore_ascii_case("content-length") {
            has_content_length = true;
        }
        head.extend_from_slice(format!("{k}: {v}\r\n").as_bytes());
    }
    if !has_content_length {
        head.extend_from_slice(format!("Content-Length: {}\r\n", body.len()).as_bytes());
    }
    head.extend_from_slice(b"Connection: close\r\n\r\n");
    if stream.write_all(&head).is_err() {
        return;
    }
    let _ = stream.write_all(body);
    let _ = stream.flush();
    let _ = stream.shutdown(Shutdown::Both);
}

fn reason_phrase(status: u16) -> &'static str {
    match status {
        200 => "OK",
        201 => "Created",
        206 => "Partial Content",
        400 => "Bad Request",
        403 => "Forbidden",
        404 => "Not Found",
        422 => "Unprocessable Entity",
        500 => "Internal Server Error",
        _ => "Unknown",
    }
}
