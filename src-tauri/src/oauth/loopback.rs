//! Listener loopback éphémère + ouverture du navigateur système. Propriétaire : LOT-12.
//!
//! REQ-027 : ce listener n'est **pas** une surface de pilotage de l'app. Il
//! écoute sur `127.0.0.1` (jamais `0.0.0.0`), sur un port choisi par l'OS,
//! uniquement pendant l'attente de la redirection OAuth : il s'arrête dès la
//! première requête de callback (code, erreur ou `state` invalide) ou à
//! l'expiration du délai, puis le socket est fermé (`Drop`). Aucune autre
//! route n'est servie (404 sans contenu).
//!
//! Le `code` reçu n'est jamais journalisé ni placé dans un message d'erreur.

use std::time::Duration;

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::time::{timeout, Instant};
use zeroize::Zeroizing;

use super::pkce::constant_time_eq;
use crate::error::{AppError, AppResult};

/// Taille maximale d'une requête de callback acceptée.
const MAX_REQUEST_BYTES: usize = 8 * 1024;
/// Délai maximal de lecture d'une connexion (connexions « préchauffées » muettes).
const PER_CONNECTION_READ: Duration = Duration::from_secs(10);

const PAGE_OK: &str =
    "<!doctype html><html lang=\"fr\"><meta charset=\"utf-8\"><title>LocaMail</title>\
<body><p>Connexion reçue. Vous pouvez fermer cet onglet et revenir à LocaMail.</p></body></html>";
const PAGE_ERR: &str =
    "<!doctype html><html lang=\"fr\"><meta charset=\"utf-8\"><title>LocaMail</title>\
<body><p>La connexion n'a pas abouti. Revenez à LocaMail pour réessayer.</p></body></html>";

fn oauth_err(msg: &str) -> AppError {
    AppError::OAuth(msg.to_owned())
}

/// Listener de redirection, lié à `127.0.0.1:<port aléatoire>`.
#[derive(Debug)]
pub struct LoopbackListener {
    listener: TcpListener,
    port: u16,
}

impl LoopbackListener {
    /// Réserve un port loopback libre choisi par l'OS.
    pub async fn bind() -> AppResult<Self> {
        let listener = TcpListener::bind(("127.0.0.1", 0))
            .await
            .map_err(|_| oauth_err("Impossible de préparer la connexion locale."))?;
        let port = listener
            .local_addr()
            .map_err(|_| oauth_err("Impossible de préparer la connexion locale."))?
            .port();
        Ok(Self { listener, port })
    }

    pub fn port(&self) -> u16 {
        self.port
    }

    /// `redirect_uri` à déclarer dans l'URL d'autorisation et au token endpoint.
    pub fn redirect_uri(&self) -> String {
        format!("http://127.0.0.1:{}", self.port)
    }

    /// Attend l'unique callback OAuth, vérifie `state`, renvoie le `code`.
    /// Consomme le listener : le port est fermé au retour, quel que soit le résultat.
    pub async fn wait_for_code(
        self,
        expected_state: &str,
        max_wait: Duration,
    ) -> AppResult<Zeroizing<String>> {
        let deadline = Instant::now() + max_wait;
        loop {
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                return Err(timeout_err());
            }
            let (stream, _) = match timeout(remaining, self.listener.accept()).await {
                Err(_) => return Err(timeout_err()),
                Ok(Err(_)) => continue,
                Ok(Ok(conn)) => conn,
            };
            let read_budget = remaining.min(PER_CONNECTION_READ);
            if let Some(result) = handle_connection(stream, expected_state, read_budget).await {
                return result;
            }
        }
    }
}

fn timeout_err() -> AppError {
    oauth_err("Délai dépassé : la connexion Google n'a pas été finalisée dans le navigateur.")
}

/// `None` = connexion ignorée (muette, autre route) ; `Some` = callback traité.
async fn handle_connection(
    mut stream: TcpStream,
    expected_state: &str,
    read_budget: Duration,
) -> Option<AppResult<Zeroizing<String>>> {
    let target = match timeout(read_budget, read_request_target(&mut stream)).await {
        Ok(Some(t)) => t,
        _ => return None,
    };
    let url = match reqwest::Url::parse(&format!("http://127.0.0.1{}", target.as_str())) {
        Ok(u) if u.path() == "/" => u,
        _ => {
            respond(&mut stream, "404 Not Found", "").await;
            return None;
        }
    };

    let mut code: Option<Zeroizing<String>> = None;
    let mut state: Option<String> = None;
    let mut error: Option<String> = None;
    for (k, v) in url.query_pairs() {
        match k.as_ref() {
            "code" => code = Some(Zeroizing::new(v.into_owned())),
            "state" => state = Some(v.into_owned()),
            "error" => error = Some(v.into_owned()),
            _ => {}
        }
    }

    let result = match (state, error, code) {
        (Some(s), _, _) if !constant_time_eq(&s, expected_state) => Err(oauth_err(
            "Réponse de connexion invalide (contrôle anti-falsification échoué).",
        )),
        (None, _, _) => Err(oauth_err(
            "Réponse de connexion invalide (contrôle anti-falsification échoué).",
        )),
        (Some(_), Some(e), _) if e == "access_denied" => Err(oauth_err(
            "Connexion annulée : l'autorisation Google n'a pas été accordée.",
        )),
        (Some(_), Some(_), _) => Err(oauth_err("Google a refusé la connexion.")),
        (Some(_), None, Some(c)) if !c.is_empty() => Ok(c),
        (Some(_), None, _) => Err(oauth_err("Réponse de connexion incomplète.")),
    };
    let page = if result.is_ok() { PAGE_OK } else { PAGE_ERR };
    respond(&mut stream, "200 OK", page).await;
    Some(result)
}

/// Lit la ligne de requête `GET <target> HTTP/1.x` ; `None` si absente/invalide.
async fn read_request_target(stream: &mut TcpStream) -> Option<Zeroizing<String>> {
    let mut buf = Zeroizing::new(Vec::with_capacity(1024));
    let mut chunk = [0u8; 1024];
    while !buf.windows(4).any(|w| w == b"\r\n\r\n") {
        let n = stream.read(&mut chunk).await.ok()?;
        if n == 0 {
            break;
        }
        buf.extend_from_slice(&chunk[..n]);
        if buf.len() > MAX_REQUEST_BYTES {
            return None;
        }
    }
    let line_end = buf.windows(2).position(|w| w == b"\r\n")?;
    let line = std::str::from_utf8(&buf[..line_end]).ok()?;
    let mut parts = line.split(' ');
    let (method, target, version) = (parts.next()?, parts.next()?, parts.next()?);
    if method != "GET" || !target.starts_with('/') || !version.starts_with("HTTP/1.") {
        return None;
    }
    Some(Zeroizing::new(target.to_owned()))
}

async fn respond(stream: &mut TcpStream, status: &str, body: &str) {
    let resp = format!(
        "HTTP/1.1 {status}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\n\
Cache-Control: no-store\r\nReferrer-Policy: no-referrer\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    let _ = stream.write_all(resp.as_bytes()).await;
    let _ = stream.shutdown().await;
}

/// Ouvre `url` dans le navigateur par défaut via `/usr/bin/open` (argument
/// unique, sans shell). Aucun plugin Tauri. Refuse tout schéma non HTTP(S).
pub fn open_system_browser(url: &str) -> AppResult<()> {
    let parsed =
        reqwest::Url::parse(url).map_err(|_| oauth_err("Adresse de connexion Google invalide."))?;
    if parsed.scheme() != "https" && parsed.scheme() != "http" {
        return Err(oauth_err("Adresse de connexion Google invalide."));
    }
    let status = std::process::Command::new("/usr/bin/open")
        .arg(parsed.as_str())
        .status()
        .map_err(|_| oauth_err("Impossible d'ouvrir le navigateur."))?;
    if status.success() {
        Ok(())
    } else {
        Err(oauth_err("Impossible d'ouvrir le navigateur."))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    async fn send(port: u16, raw: &str) -> String {
        let mut s = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
        s.write_all(raw.as_bytes()).await.unwrap();
        let mut out = String::new();
        let _ = s.read_to_string(&mut out).await;
        out
    }

    #[tokio::test]
    async fn loopback_uniquement_et_port_aleatoire() {
        let a = LoopbackListener::bind().await.unwrap();
        let b = LoopbackListener::bind().await.unwrap();
        assert!(a.listener.local_addr().unwrap().ip().is_loopback());
        assert_ne!(a.port(), 0);
        assert_ne!(a.port(), b.port());
        assert!(a.redirect_uri().starts_with("http://127.0.0.1:"));
    }

    #[tokio::test]
    async fn code_recu_puis_port_ferme() {
        let l = LoopbackListener::bind().await.unwrap();
        let port = l.port();
        let client = tokio::spawn(async move {
            // Route parasite ignorée (404), puis callback valide.
            let r = send(port, "GET /favicon.ico HTTP/1.1\r\nHost: x\r\n\r\n").await;
            assert!(r.starts_with("HTTP/1.1 404"));
            send(port, "GET /?state=S1&code=abc HTTP/1.1\r\nHost: x\r\n\r\n").await
        });
        let code = l.wait_for_code("S1", Duration::from_secs(5)).await.unwrap();
        assert_eq!(code.as_str(), "abc");
        assert!(client.await.unwrap().starts_with("HTTP/1.1 200"));
        assert!(TcpStream::connect(("127.0.0.1", port)).await.is_err());
    }

    #[tokio::test]
    async fn state_invalide_refuse() {
        let l = LoopbackListener::bind().await.unwrap();
        let port = l.port();
        tokio::spawn(async move {
            send(port, "GET /?state=AUTRE&code=abc HTTP/1.1\r\n\r\n").await;
        });
        let err = l.wait_for_code("S1", Duration::from_secs(5)).await;
        let msg = err.unwrap_err().to_string();
        assert!(msg.contains("anti-falsification"));
        assert!(!msg.contains("abc"));
    }

    #[tokio::test]
    async fn refus_utilisateur_et_delai() {
        let l = LoopbackListener::bind().await.unwrap();
        let port = l.port();
        tokio::spawn(async move {
            send(port, "GET /?state=S&error=access_denied HTTP/1.1\r\n\r\n").await;
        });
        let e = l
            .wait_for_code("S", Duration::from_secs(5))
            .await
            .unwrap_err();
        assert!(e.to_string().contains("annulée"));

        let l = LoopbackListener::bind().await.unwrap();
        let port = l.port();
        let e = l
            .wait_for_code("S", Duration::from_millis(100))
            .await
            .unwrap_err();
        assert!(e.to_string().contains("Délai"));
        assert!(TcpStream::connect(("127.0.0.1", port)).await.is_err());
    }

    #[test]
    fn navigateur_refuse_schema_non_http() {
        assert!(open_system_browser("file:///etc/passwd").is_err());
        assert!(open_system_browser("javascript:alert(1)").is_err());
    }
}
