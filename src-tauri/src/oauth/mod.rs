//! OAuth Desktop Gmail (flux « installed app ») + compte connecté. Propriétaire : LOT-12
//! (M0), rebranché sur le client OAuth unique V2 par LOT-V2-00 (REQ-034).
//!
//! - Navigateur système (`/usr/bin/open`, sans plugin Tauri), redirection
//!   loopback `127.0.0.1:<port aléatoire>` éphémère ([`loopback`]), PKCE S256
//!   et `state` anti-CSRF ([`pkce`]), `access_type=offline` + `prompt=consent`
//!   (refresh token garanti).
//! - Scopes V2 : `openid`, `email`, `gmail.readonly`, `gmail.compose`
//!   (REQ-034, [`SCOPES`]). **Jamais** `https://mail.google.com/` ni
//!   `gmail.send`, à toutes les phases ([`FORBIDDEN_SCOPES`]).
//! - Identifiant/secret OAuth lus **uniquement** via
//!   [`client_config::current`] — un seul client « External » publié pour
//!   toute l'app (REQ-034), plus de config tenant importée (REQ-007 retiré).
//! - Aucune garde de domaine (REQ-009 retiré) : tout compte Gmail valide est
//!   accepté, personnel ou Workspace. Le « jamais d'envoi » se garantit au
//!   niveau code (liste blanche, REQ-035), pas au niveau du scope OAuth.
//! - Tokens (refresh + access) au Trousseau ([`TOKENS_ITEM`]) par défaut ; la
//!   base ne reçoit que l'adresse et le statut (table `account`). Jamais en
//!   clair ailleurs — y compris après la bascule de repli LOT-V2-04b
//!   (`crate::store::system_secrets`), qui les range dans un fichier protégé
//!   0600 plutôt qu'au Trousseau, mais jamais en clair sur disque.
//! - `invalid_grant` au refresh → `ConnectionStatus::NeedsReconnect`, tokens purgés.
//! - Aucun token, code, verifier ni secret dans les logs ou les `AppError`.
//!
//! Les variantes `*_in` reçoivent un [`OAuthEnv`] injectable (Trousseau
//! mémoire, endpoints mock LOT-02, horloge, navigateur simulé) ; les trois
//! fonctions du contrat LOT-01 construisent l'environnement de production.

pub mod client_config;
pub mod loopback;
pub mod pkce;

use std::fmt;
use std::path::PathBuf;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use zeroize::{Zeroize, Zeroizing};

use crate::error::{AppError, AppResult};
use crate::ipc::types::{AccountInfo, ConnectionStatus};
use crate::keychain::SecretStore;
use crate::store::{self, Store};

use client_config::OAuthClient;
use loopback::LoopbackListener;
use pkce::Pkce;

/// Scope Gmail lecture seule.
pub const GMAIL_READONLY_SCOPE: &str = "https://www.googleapis.com/auth/gmail.readonly";
/// Scope Gmail brouillons (REQ-034/037) — ne permet pas d'envoyer : la liste
/// blanche de code (REQ-035, `whitelist.rs`) interdit tout appel d'envoi quel
/// que soit le scope accordé par Google.
pub const GMAIL_COMPOSE_SCOPE: &str = "https://www.googleapis.com/auth/gmail.compose";
/// Scopes demandés en V2 (REQ-034) : fermés, aucun autre n'est atteignable.
pub const SCOPES: [&str; 4] = ["openid", "email", GMAIL_READONLY_SCOPE, GMAIL_COMPOSE_SCOPE];
/// Scopes interdits à toutes les phases (suppression définitive, envoi direct).
pub const FORBIDDEN_SCOPES: [&str; 2] = [
    "https://mail.google.com/",
    "https://www.googleapis.com/auth/gmail.send",
];
/// Item Trousseau des tokens OAuth (JSON refresh + access + échéance).
pub const TOKENS_ITEM: &str = "fr.locamail.app.oauth.tokens";
/// Délai laissé à l'utilisateur pour consentir dans le navigateur.
pub const CALLBACK_TIMEOUT: Duration = Duration::from_secs(300);
/// Marge avant expiration de l'access token pour déclencher le refresh.
const EXPIRY_MARGIN_SECS: u64 = 60;
const HTTP_TIMEOUT: Duration = Duration::from_secs(30);

const MSG_RECONNECT: &str =
    "Accès Gmail expiré ou révoqué (invalid_grant) : reconnectez votre boîte.";
const MSG_NETWORK: &str = "Impossible de joindre Google. Vérifiez la connexion Internet.";
const MSG_TOKEN: &str = "Google n'a pas délivré l'autorisation attendue.";
const MSG_SCOPE: &str =
    "L'accès en lecture à Gmail n'a pas été accordé : relancez la connexion et cochez l'accès demandé.";
const MSG_PROFILE: &str = "Impossible d'identifier le compte Google connecté.";
const MSG_DB: &str = "Impossible d'enregistrer le compte connecté.";

fn oauth_err(msg: &str) -> AppError {
    AppError::OAuth(msg.to_owned())
}

fn db_err() -> AppError {
    AppError::Store(MSG_DB.to_owned())
}

// ---------------------------------------------------------------------------
// Environnement injectable
// ---------------------------------------------------------------------------

/// Endpoints Google (injectables : mock LOT-02 en test).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GoogleEndpoints {
    pub auth: String,
    pub token: String,
    pub userinfo: String,
    pub revoke: String,
}

impl GoogleEndpoints {
    /// Endpoints de production (HTTPS Google, seule sortie réseau avec HF — §6.2).
    pub fn google() -> Self {
        Self {
            auth: "https://accounts.google.com/o/oauth2/v2/auth".to_owned(),
            token: "https://oauth2.googleapis.com/token".to_owned(),
            userinfo: "https://openidconnect.googleapis.com/v1/userinfo".to_owned(),
            revoke: "https://oauth2.googleapis.com/revoke".to_owned(),
        }
    }

    /// Endpoints sous une base commune (`/auth`, `/token`, `/userinfo`, `/revoke`),
    /// convention du mock `MockOAuthServer` (LOT-02).
    pub fn with_base(base: &str) -> Self {
        let base = base.trim_end_matches('/');
        Self {
            auth: format!("{base}/auth"),
            token: format!("{base}/token"),
            userinfo: format!("{base}/userinfo"),
            revoke: format!("{base}/revoke"),
        }
    }

    /// Production ; en test (`cfg(test)` / feature `testkit`),
    /// `LOCAMAIL_TEST_OAUTH_BASE_URL` redirige vers le mock loopback.
    pub fn from_env() -> Self {
        #[cfg(any(test, feature = "testkit"))]
        if let Ok(base) = std::env::var(crate::testkit::OAUTH_TOKEN_BASE_URL_ENV_VAR) {
            return Self::with_base(&base);
        }
        Self::google()
    }
}

/// Horloge (injectable : test de durabilité ≥ 8 jours).
pub trait Clock: Send + Sync {
    /// Secondes depuis l'epoch Unix.
    fn now_unix(&self) -> u64;
}

/// Horloge système.
#[derive(Debug, Clone, Copy, Default)]
pub struct SystemClock;

impl Clock for SystemClock {
    fn now_unix(&self) -> u64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0)
    }
}

/// Ouverture de l'URL d'autorisation (navigateur système en production).
pub type BrowserOpener<'a> = dyn Fn(&str) -> AppResult<()> + Send + Sync + 'a;

static SYSTEM_BROWSER: fn(&str) -> AppResult<()> = loopback::open_system_browser;
static SYSTEM_CLOCK: SystemClock = SystemClock;

/// Tout ce dont le flux a besoin, injectable en test.
pub struct OAuthEnv<'a> {
    /// Base SQLCipher (table `account`).
    pub db_path: PathBuf,
    /// Trousseau (tokens).
    pub secrets: &'a dyn SecretStore,
    pub endpoints: GoogleEndpoints,
    pub clock: &'a dyn Clock,
    pub open_browser: &'a BrowserOpener<'a>,
    pub callback_timeout: Duration,
    pub http: reqwest::Client,
}

impl fmt::Debug for OAuthEnv<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("OAuthEnv")
            .field("db_path", &self.db_path)
            .field("endpoints", &self.endpoints)
            .field("callback_timeout", &self.callback_timeout)
            .finish_non_exhaustive()
    }
}

impl<'a> OAuthEnv<'a> {
    /// Environnement avec les dépendances de production par défaut
    /// (horloge système, navigateur système, délai [`CALLBACK_TIMEOUT`]).
    pub fn new(
        db_path: PathBuf,
        secrets: &'a dyn SecretStore,
        endpoints: GoogleEndpoints,
    ) -> AppResult<Self> {
        Ok(Self {
            db_path,
            secrets,
            endpoints,
            clock: &SYSTEM_CLOCK,
            open_browser: &SYSTEM_BROWSER,
            callback_timeout: CALLBACK_TIMEOUT,
            http: http_client()?,
        })
    }

    fn open_store(&self) -> AppResult<Store> {
        Store::open_with(&self.db_path, self.secrets)
    }
}

/// Client HTTP des appels Google (sans suivi de redirection).
pub fn http_client() -> AppResult<reqwest::Client> {
    reqwest::Client::builder()
        .timeout(HTTP_TIMEOUT)
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .map_err(|_| oauth_err("Impossible de préparer la connexion à Google."))
}

// ---------------------------------------------------------------------------
// Contrat LOT-01 (appelé par `ipc`)
// ---------------------------------------------------------------------------

/// Une seule tentative de connexion à la fois (un seul listener loopback).
static CONNECT_LOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

fn production_env(secrets: &dyn SecretStore) -> AppResult<OAuthEnv<'_>> {
    OAuthEnv::new(store::db_path()?, secrets, GoogleEndpoints::from_env())
}

pub async fn connect_gmail() -> AppResult<AccountInfo> {
    let _guard = CONNECT_LOCK
        .try_lock()
        .map_err(|_| oauth_err("Une connexion Google est déjà en cours."))?;
    // Garde anti-placeholder : sans vrai client injecté (LOT-V2-02), on échoue
    // tout de suite au lieu d'ouvrir le navigateur vers Google pour rien.
    if !client_config::is_configured(&client_config::current()) {
        return Err(oauth_err(
            "La connexion Google n'est pas encore configurée dans cette version de l'app.",
        ));
    }
    let secrets = store::system_secrets()?;
    connect_in(&production_env(&secrets)?).await
}

pub async fn disconnect_gmail() -> AppResult<()> {
    let secrets = store::system_secrets()?;
    disconnect_in(&production_env(&secrets)?).await
}

pub async fn get_account() -> AppResult<AccountInfo> {
    let secrets = store::system_secrets()?;
    get_account_in(&production_env(&secrets)?).await
}

/// Access token valide (rafraîchi si besoin) pour le client Gmail (LOT-17).
/// `invalid_grant` → compte marqué `needs_reconnect` et `AppError::OAuth`
/// contenant `invalid_grant`.
pub async fn access_token() -> AppResult<Zeroizing<String>> {
    let secrets = store::system_secrets()?;
    access_token_in(&production_env(&secrets)?).await
}

// ---------------------------------------------------------------------------
// URL d'autorisation
// ---------------------------------------------------------------------------

/// URL d'autorisation Google : PKCE S256, `state`, `access_type=offline`,
/// `prompt=consent`, scopes [`SCOPES`] uniquement. Pas de paramètre `hd` :
/// aucune garde de domaine en V2 (REQ-009 retiré), tout compte est accepté.
pub fn authorization_url(
    endpoints: &GoogleEndpoints,
    client_id: &str,
    redirect_uri: &str,
    code_challenge: &str,
    state: &str,
) -> AppResult<String> {
    let scope = SCOPES.join(" ");
    let url = reqwest::Url::parse_with_params(
        &endpoints.auth,
        &[
            ("client_id", client_id),
            ("redirect_uri", redirect_uri),
            ("response_type", "code"),
            ("scope", scope.as_str()),
            ("code_challenge", code_challenge),
            ("code_challenge_method", pkce::CODE_CHALLENGE_METHOD),
            ("state", state),
            ("access_type", "offline"),
            ("prompt", "consent"),
        ],
    )
    .map_err(|_| oauth_err("Adresse de connexion Google invalide."))?;
    Ok(url.into())
}

// ---------------------------------------------------------------------------
// Tokens
// ---------------------------------------------------------------------------

/// Tokens rangés au Trousseau (jamais sur disque).
#[derive(Serialize, Deserialize)]
struct StoredTokens {
    refresh_token: String,
    access_token: String,
    /// Échéance de l'access token (secondes Unix, marge déduite).
    access_expires_at: u64,
}

impl Drop for StoredTokens {
    fn drop(&mut self) {
        self.refresh_token.zeroize();
        self.access_token.zeroize();
    }
}

#[derive(Deserialize, Default)]
struct TokenResponse {
    access_token: Option<String>,
    refresh_token: Option<String>,
    expires_in: Option<u64>,
    scope: Option<String>,
    error: Option<String>,
}

impl Drop for TokenResponse {
    fn drop(&mut self) {
        self.access_token.zeroize();
        self.refresh_token.zeroize();
    }
}

/// Échec d'obtention d'un access token.
enum TokenError {
    /// `invalid_grant` (révocation, mot de passe changé, compte suspendu).
    Reconnect,
    Other(AppError),
}

impl From<AppError> for TokenError {
    fn from(e: AppError) -> Self {
        Self::Other(e)
    }
}

fn expires_at(now: u64, expires_in: Option<u64>) -> u64 {
    now.saturating_add(expires_in.unwrap_or(3600))
        .saturating_sub(EXPIRY_MARGIN_SECS)
}

/// POST form au token endpoint. `invalid_grant` → [`TokenError::Reconnect`].
async fn post_token(
    env: &OAuthEnv<'_>,
    form: &[(&str, &str)],
) -> Result<TokenResponse, TokenError> {
    let resp = env
        .http
        .post(&env.endpoints.token)
        .form(form)
        .send()
        .await
        .map_err(|_| oauth_err(MSG_NETWORK))?;
    let status = resp.status();
    let body = Zeroizing::new(
        resp.bytes()
            .await
            .map_err(|_| oauth_err(MSG_NETWORK))?
            .to_vec(),
    );
    let parsed: TokenResponse = serde_json::from_slice(&body).unwrap_or_default();
    if parsed.error.as_deref() == Some("invalid_grant") {
        return Err(TokenError::Reconnect);
    }
    if !status.is_success() || parsed.access_token.as_deref().unwrap_or("").is_empty() {
        tracing::warn!(
            http_status = status.as_u16(),
            "oauth: réponse du token endpoint refusée"
        );
        return Err(oauth_err(MSG_TOKEN).into());
    }
    Ok(parsed)
}

async fn exchange_code(
    env: &OAuthEnv<'_>,
    client: &OAuthClient,
    code: &str,
    verifier: &str,
    redirect_uri: &str,
) -> AppResult<StoredTokens> {
    let resp = post_token(
        env,
        &[
            ("grant_type", "authorization_code"),
            ("code", code),
            ("code_verifier", verifier),
            ("redirect_uri", redirect_uri),
            ("client_id", &client.client_id),
            ("client_secret", &client.client_secret),
        ],
    )
    .await
    .map_err(|e| match e {
        TokenError::Reconnect => oauth_err(MSG_TOKEN),
        TokenError::Other(e) => e,
    })?;

    let access = resp.access_token.clone().unwrap_or_default();
    let refresh = resp.refresh_token.clone().unwrap_or_default();
    let tokens = StoredTokens {
        refresh_token: refresh,
        access_token: access,
        access_expires_at: expires_at(env.clock.now_unix(), resp.expires_in),
    };
    // Fail-closed (SEC-003) : une réponse sans `scope` est refusée, la garde ne
    // dépend pas de la forme de la réponse du fournisseur.
    let granted: Vec<&str> = resp
        .scope
        .as_deref()
        .unwrap_or_default()
        .split_whitespace()
        .collect();
    if granted.iter().any(|s| FORBIDDEN_SCOPES.contains(s))
        || !granted.contains(&GMAIL_READONLY_SCOPE)
    {
        revoke_best_effort(env, &tokens.access_token).await;
        return Err(oauth_err(MSG_SCOPE));
    }
    if tokens.refresh_token.is_empty() {
        // Sans refresh token la session ne tiendrait pas (REQ-008 crit. 1).
        revoke_best_effort(env, &tokens.access_token).await;
        return Err(oauth_err(MSG_TOKEN));
    }
    Ok(tokens)
}

async fn revoke_best_effort(env: &OAuthEnv<'_>, token: &str) {
    let ok = env
        .http
        .post(&env.endpoints.revoke)
        .form(&[("token", token)])
        .send()
        .await
        .map(|r| r.status().is_success())
        .unwrap_or(false);
    if !ok {
        tracing::warn!("oauth: révocation Google non confirmée (purge locale effectuée)");
    }
}

// ---------------------------------------------------------------------------
// Profil
// ---------------------------------------------------------------------------

#[derive(Deserialize)]
struct UserInfo {
    email: Option<String>,
    email_verified: Option<bool>,
    verified_email: Option<bool>,
}

async fn fetch_userinfo(env: &OAuthEnv<'_>, access_token: &str) -> AppResult<UserInfo> {
    let resp = env
        .http
        .get(&env.endpoints.userinfo)
        .bearer_auth(access_token)
        .send()
        .await
        .map_err(|_| oauth_err(MSG_NETWORK))?;
    if !resp.status().is_success() {
        return Err(oauth_err(MSG_PROFILE));
    }
    let info: UserInfo = resp.json().await.map_err(|_| oauth_err(MSG_PROFILE))?;
    let verified = info.email_verified.or(info.verified_email).unwrap_or(true);
    if !verified || info.email.as_deref().is_none_or(|e| !e.contains('@')) {
        return Err(oauth_err(MSG_PROFILE));
    }
    Ok(info)
}

// ---------------------------------------------------------------------------
// Persistance (base : compte ; Trousseau : tokens)
// ---------------------------------------------------------------------------

fn read_tokens(env: &OAuthEnv<'_>) -> AppResult<Option<StoredTokens>> {
    let Some(raw) = env.secrets.get(TOKENS_ITEM)? else {
        return Ok(None);
    };
    // Item illisible = inutilisable : traité comme absent (reconnexion).
    Ok(serde_json::from_slice(&raw).ok())
}

fn write_tokens(env: &OAuthEnv<'_>, tokens: &StoredTokens) -> AppResult<()> {
    let raw = Zeroizing::new(
        serde_json::to_vec(tokens)
            .map_err(|_| AppError::Keychain("Impossible de préparer les jetons.".to_owned()))?,
    );
    env.secrets.store(TOKENS_ITEM, &raw)
}

struct AccountRow {
    email: String,
    status: String,
}

fn read_account(env: &OAuthEnv<'_>) -> AppResult<Option<AccountRow>> {
    use rusqlite::OptionalExtension;
    let store = env.open_store()?;
    store
        .conn()
        .query_row("SELECT email, status FROM account WHERE id = 1", [], |r| {
            Ok(AccountRow {
                email: r.get(0)?,
                status: r.get(1)?,
            })
        })
        .optional()
        .map_err(|_| AppError::Store("Impossible de lire le compte connecté.".to_owned()))
}

/// Compte unique (id = 1). Un autre compte remplace le précédent : ses données
/// locales (métadonnées, exclusions) sont purgées par `ON DELETE CASCADE`.
fn upsert_connected(env: &OAuthEnv<'_>, email: &str) -> AppResult<()> {
    let mut store = env.open_store()?;
    let tx = store.conn_mut().transaction().map_err(|_| db_err())?;
    tx.execute("DELETE FROM account WHERE id = 1 AND email <> ?1", [email])
        .map_err(|_| db_err())?;
    tx.execute(
        "INSERT INTO account (id, email, status, created_at, updated_at)
         VALUES (1, ?1, 'connected', strftime('%Y-%m-%dT%H:%M:%SZ', 'now'),
                 strftime('%Y-%m-%dT%H:%M:%SZ', 'now'))
         ON CONFLICT(id) DO UPDATE SET
             status = 'connected',
             updated_at = excluded.updated_at",
        [email],
    )
    .map_err(|_| db_err())?;
    tx.commit().map_err(|_| db_err())
}

fn set_status(env: &OAuthEnv<'_>, status: &str) -> AppResult<()> {
    let store = env.open_store()?;
    store
        .conn()
        .execute(
            "UPDATE account SET status = ?1, updated_at = strftime('%Y-%m-%dT%H:%M:%SZ', 'now')
             WHERE id = 1",
            [status],
        )
        .map(|_| ())
        .map_err(|_| db_err())
}

/// `invalid_grant` : tokens purgés, compte en attente de reconnexion.
fn mark_needs_reconnect(env: &OAuthEnv<'_>) -> AppResult<()> {
    env.secrets.delete(TOKENS_ITEM)?;
    set_status(env, "needs_reconnect")
}

// ---------------------------------------------------------------------------
// Flux
// ---------------------------------------------------------------------------

/// Flux complet : client OAuth unique (REQ-034) → PKCE/state → navigateur →
/// callback loopback → échange du code → profil → persistance (Trousseau +
/// base). Aucune garde de domaine : tout compte Google valide est accepté.
pub async fn connect_in(env: &OAuthEnv<'_>) -> AppResult<AccountInfo> {
    let client = client_config::current();
    let pkce = Pkce::generate()?;
    let state = pkce::random_state()?;
    let listener = LoopbackListener::bind().await?;
    let redirect_uri = listener.redirect_uri();
    let url = authorization_url(
        &env.endpoints,
        &client.client_id,
        &redirect_uri,
        pkce.challenge(),
        &state,
    )?;

    (env.open_browser)(&url)?;
    let code = listener.wait_for_code(&state, env.callback_timeout).await?;
    let tokens = exchange_code(env, &client, &code, pkce.verifier(), &redirect_uri).await?;

    let info = match fetch_userinfo(env, &tokens.access_token).await {
        Ok(info) => info,
        Err(e) => {
            revoke_best_effort(env, &tokens.refresh_token).await;
            return Err(e);
        }
    };
    let email = info.email.clone().unwrap_or_default().to_lowercase();

    write_tokens(env, &tokens)?;
    if let Err(e) = upsert_connected(env, &email) {
        let _ = env.secrets.delete(TOKENS_ITEM);
        return Err(e);
    }
    tracing::info!("oauth: compte Gmail connecté");
    Ok(AccountInfo {
        email: Some(email),
        status: ConnectionStatus::Connected,
    })
}

/// Access token encore valide, sinon refresh (refresh token conservé si Google
/// n'en renvoie pas de nouveau).
async fn fresh_access_token(env: &OAuthEnv<'_>) -> Result<Zeroizing<String>, TokenError> {
    let Some(mut tokens) = read_tokens(env)? else {
        return Err(TokenError::Reconnect);
    };
    let now = env.clock.now_unix();
    if now < tokens.access_expires_at {
        return Ok(Zeroizing::new(tokens.access_token.clone()));
    }
    let client = client_config::current();
    let resp = post_token(
        env,
        &[
            ("grant_type", "refresh_token"),
            ("refresh_token", &tokens.refresh_token),
            ("client_id", &client.client_id),
            ("client_secret", &client.client_secret),
        ],
    )
    .await?;
    tokens.access_token = resp.access_token.clone().unwrap_or_default();
    tokens.access_expires_at = expires_at(now, resp.expires_in);
    if let Some(rt) = resp.refresh_token.as_deref().filter(|r| !r.is_empty()) {
        tokens.refresh_token = rt.to_owned();
    }
    write_tokens(env, &tokens)?;
    Ok(Zeroizing::new(tokens.access_token.clone()))
}

/// Access token valide pour Gmail (LOT-17) ; `invalid_grant` → reconnexion.
pub async fn access_token_in(env: &OAuthEnv<'_>) -> AppResult<Zeroizing<String>> {
    match read_account(env)? {
        Some(row) if row.status == "connected" => {}
        _ => return Err(oauth_err(MSG_RECONNECT)),
    }
    match fresh_access_token(env).await {
        Ok(t) => Ok(t),
        Err(TokenError::Reconnect) => {
            mark_needs_reconnect(env)?;
            Err(oauth_err(MSG_RECONNECT))
        }
        Err(TokenError::Other(e)) => Err(e),
    }
}

/// Compte courant. Un compte `connected` est revalidé (refresh si l'access
/// token a expiré) : `invalid_grant` → `NeedsReconnect`. Une panne réseau ne
/// change pas le statut (hors ligne ≠ déconnecté).
pub async fn get_account_in(env: &OAuthEnv<'_>) -> AppResult<AccountInfo> {
    let Some(row) = read_account(env)? else {
        return Ok(disconnected());
    };
    let status = match row.status.as_str() {
        "connected" => match fresh_access_token(env).await {
            Ok(_) => ConnectionStatus::Connected,
            Err(TokenError::Reconnect) => {
                mark_needs_reconnect(env)?;
                ConnectionStatus::NeedsReconnect
            }
            Err(TokenError::Other(_)) => {
                tracing::warn!("oauth: revalidation du compte impossible (hors ligne ?)");
                ConnectionStatus::Connected
            }
        },
        "needs_reconnect" => ConnectionStatus::NeedsReconnect,
        _ => return Ok(disconnected()),
    };
    Ok(AccountInfo {
        email: Some(row.email),
        status,
    })
}

/// Révoque le refresh token chez Google (meilleur effort), puis purge les
/// tokens du Trousseau et passe le compte à `disconnected`.
///
/// `purge` (et non `delete`) : sur [`crate::keychain::FallbackSecretStore`],
/// tente aussi, en best-effort et sans jamais afficher d'invite, de
/// supprimer l'entrée Trousseau réelle même si la bascule de repli a déjà eu
/// lieu — H1, revue LOT-V2-04b. Sans ceci, un token créé *avant* la panne du
/// Trousseau survivrait indéfiniment à une déconnexion/désinstallation.
pub async fn disconnect_in(env: &OAuthEnv<'_>) -> AppResult<()> {
    if let Some(tokens) = read_tokens(env)? {
        revoke_best_effort(env, &tokens.refresh_token).await;
    }
    env.secrets.purge(TOKENS_ITEM)?;
    set_status(env, "disconnected")?;
    tracing::info!("oauth: compte Gmail déconnecté");
    Ok(())
}

fn disconnected() -> AccountInfo {
    AccountInfo {
        email: None,
        status: ConnectionStatus::Disconnected,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn url() -> reqwest::Url {
        let s = authorization_url(
            &GoogleEndpoints::google(),
            "cid.apps.googleusercontent.com",
            "http://127.0.0.1:53123",
            "CHALLENGE",
            "STATE",
        )
        .unwrap();
        reqwest::Url::parse(&s).unwrap()
    }

    fn param(u: &reqwest::Url, k: &str) -> Option<String> {
        u.query_pairs()
            .find(|(key, _)| key == k)
            .map(|(_, v)| v.into_owned())
    }

    #[test]
    fn url_autorisation_scopes_v2_et_pkce() {
        let u = url();
        assert_eq!(u.host_str(), Some("accounts.google.com"));
        let scope = param(&u, "scope").unwrap();
        let scopes: Vec<&str> = scope.split(' ').collect();
        assert_eq!(scopes, SCOPES);
        assert!(scopes.contains(&GMAIL_COMPOSE_SCOPE), "REQ-034 : 4 scopes");
        for forbidden in FORBIDDEN_SCOPES {
            assert!(!u.as_str().contains(&forbidden.replace(':', "%3A")));
            assert!(!scope.contains(forbidden));
        }
        assert!(!scope.contains("gmail.send"));
        assert!(!scope.contains("mail.google.com"));
        assert_eq!(param(&u, "code_challenge_method").as_deref(), Some("S256"));
        assert_eq!(param(&u, "code_challenge").as_deref(), Some("CHALLENGE"));
        assert_eq!(param(&u, "state").as_deref(), Some("STATE"));
        assert_eq!(param(&u, "access_type").as_deref(), Some("offline"));
        assert_eq!(param(&u, "prompt").as_deref(), Some("consent"));
        assert_eq!(param(&u, "response_type").as_deref(), Some("code"));
        assert_eq!(
            param(&u, "redirect_uri").as_deref(),
            Some("http://127.0.0.1:53123")
        );
        // REQ-009 retiré : plus jamais de paramètre `hd` (aucune garde de domaine).
        assert_eq!(param(&u, "hd"), None);
    }

    #[test]
    fn scopes_interdits_absents_de_la_constante() {
        for s in SCOPES {
            assert!(!FORBIDDEN_SCOPES.contains(&s));
            assert!(!s.contains("gmail.send") && !s.contains("mail.google.com"));
            assert!(
                !s.contains("gmail.modify"),
                "V2 = lecture + brouillons seuls"
            );
        }
    }

    #[test]
    fn endpoints_injectables() {
        let e = GoogleEndpoints::with_base("http://127.0.0.1:9/");
        assert_eq!(e.token, "http://127.0.0.1:9/token");
        assert_eq!(e.userinfo, "http://127.0.0.1:9/userinfo");
        assert!(GoogleEndpoints::google().token.starts_with("https://"));
    }

    #[test]
    fn echeance_avec_marge() {
        assert_eq!(
            expires_at(1_000, Some(3600)),
            1_000 + 3600 - EXPIRY_MARGIN_SECS
        );
        assert_eq!(expires_at(0, Some(10)), 0);
    }
}
