//! Client Gmail (LOT-17 — REQ-011, REQ-013 ; `history.list` ajouté par
//! LOT-22.1 — REQ-012 ; `drafts.create` + listing ENVOYÉS + lecture du corps
//! complet ajoutés par LOT-V2-05 — REQ-036, REQ-037, REQ-050).
//!
//! Six routes, et seulement six : `users.getProfile`, `users.messages.list`
//! (listing général et listing ENVOYÉS — même méthode Gmail, filtre
//! `labelIds` différent), `users.messages.get` (`format=full`, consommé par
//! [`Self::get_message`] pour la classification et par [`Self::
//! get_message_full`] pour la lecture à la demande), `users.history.list`,
//! et **`users.drafts.create`** — **seule** écriture autorisée (REQ-037,
//! ADR-V2-07 ; `gmail.compose` accorde techniquement l'envoi, donc « jamais
//! d'envoi » est désormais retenu au niveau code, pas au niveau scope).
//! **Aucune** autre route d'écriture (`modify`, `send`, `trash`,
//! `batchModify`, `labels.*`…) n'existe dans ce module — ni comme méthode
//! publique, ni comme chemin construit en interne, ni *a fortiori* le
//! pendant « send » de `drafts` ou de `messages` : ajouter une route
//! d'envoi ici serait une décision de code revue, jamais un ajout incident
//! (voir le test de ce module qui échoue si l'une d'elles apparaît).
//!
//! **Liste blanche (LOT-V2-01, REQ-035 crit. 2)** : chaque méthode publique
//! de ce client appelle [`crate::whitelist::assert_allowed`] avec
//! l'identifiant [`crate::whitelist::GmailMethod`] correspondant **avant**
//! toute construction de requête réseau — y compris les méthodes de
//! lecture, pas seulement `drafts.create`. La retenue « jamais d'envoi »
//! est ainsi appliquée ici, en code, quel que soit le scope OAuth accordé
//! (voir le test `chaque_methode_de_la_liste_blanche_est_effectivement_cablee`).
//!
//! Réseau : HTTPS direct vers `https://gmail.googleapis.com` (seule sortie
//! réseau avec Google OAuth et le fallback Hugging Face, SPEC §6.2),
//! authentification `Bearer` avec l'access token LOT-12
//! ([`crate::oauth::access_token`]). URL injectable pour le mock LOT-02
//! (`LOCAMAIL_TEST_GMAIL_BASE_URL`, voir [`Self::from_env`]).
//!
//! **REQ-029** : les messages d'erreur sont génériques (route + statut HTTP,
//! comme le client moteur LOT-07) ; le corps d'une réponse Gmail — qui
//! contient du contenu de mail — n'est jamais recopié dans un message
//! d'erreur ni un log. Les corps décodés par [`Self::list_sent`] /
//! [`Self::get_message_full`] ne sont eux non plus jamais journalisés : ce
//! module ne contient aucun appel `tracing::*!`.
//!
//! Résilience, routes de **lecture** : chaque appel est borné par un délai
//! total ([`REQUEST_TIMEOUT`]), jamais un appel réseau non borné. Une unique
//! tentative supplémentaire est faite après un échec de **transport** (délai
//! dépassé, connexion refusée) — jamais après une réponse HTTP reçue (une
//! erreur 4xx/5xx est un signal net, pas une panne transitoire à masquer) :
//! ces routes sont des lectures idempotentes, un doublon de requête est sans
//! risque.
//!
//! Résilience, [`Self::create_draft`] (**écriture**, LOT-V2-05) : borné par le
//! même délai total, mais **jamais retenté**, même après un échec de
//! transport — une écriture n'est pas idempotente côté Gmail (un succès
//! serveur avec réponse perdue serait indiscernable d'un échec, et retenter
//! créerait un second brouillon, ce que REQ-037 interdit explicitement).
//!
//! Reconnexion (REQ-010) : ce client ne décide jamais lui-même d'un
//! `invalid_grant` — il reçoit un access token déjà valide. C'est
//! [`crate::oauth::access_token`] qui, en amont de tout appel à ce client,
//! détecte `invalid_grant` au refresh et renvoie une erreur de reconnexion
//! (comme V1, `sync::run_sync_with_progress` / `simulation::
//! run_mini_simulation`) : le `?` sur `oauth::access_token().await` propage
//! cette erreur avant même la construction d'un [`GmailClient`], donc avant
//! tout appel Gmail — voir [`crate::mail_body::get_full_message_body`].

use std::time::Duration;

use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use serde::Deserialize;
use serde_json::Value;

use crate::error::{AppError, AppResult};
use crate::normalize;
use crate::whitelist::{self, GmailMethod};

/// Délai de connexion TCP.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
/// Délai total par requête (métadonnées + corps d'un mail, pas de pièce jointe
/// téléchargée : reste modeste même pour un gros mail HTML).
const REQUEST_TIMEOUT: Duration = Duration::from_secs(30);
/// Délai avant l'unique nouvelle tentative après un échec de transport.
const RETRY_BACKOFF: Duration = Duration::from_millis(500);
/// Tentatives totales par appel de **lecture** (1 essai + 1 reprise, jamais
/// plus). [`GmailClient::create_draft`] (écriture) n'utilise pas cette
/// constante : une seule tentative, jamais de reprise (voir la doc de module).
const MAX_ATTEMPTS: u8 = 2;
/// Taille de page maximale acceptée par `users.messages.list` (doc Gmail) —
/// borne la valeur de `maxResults` envoyée par [`GmailClient::list_sent`],
/// jamais la taille des pages individuelles au-delà de ce que Gmail autorise.
const MAX_LIST_PAGE_SIZE: u32 = 500;

fn transport_err(route: &'static str) -> AppError {
    AppError::Gmail(format!("Impossible de joindre Gmail ({route})."))
}

fn http_err(route: &'static str, status: u16) -> AppError {
    AppError::Gmail(format!(
        "Gmail a renvoyé une erreur ({route}, HTTP {status})."
    ))
}

fn body_err(route: &'static str) -> AppError {
    AppError::Gmail(format!("Réponse Gmail illisible ({route})."))
}

#[derive(Debug, Clone, Default, Deserialize)]
struct MessageRef {
    id: String,
}

#[derive(Debug, Clone, Default, Deserialize)]
struct ListMessagesResponse {
    #[serde(default)]
    messages: Vec<MessageRef>,
    /// Présent si Gmail a d'autres résultats à offrir au-delà de cette page
    /// (LOT-V2-05, [`GmailClient::list_sent`]) — ignoré par les appelants qui
    /// ne paginent pas ([`GmailClient::list_message_ids`] et consorts, qui
    /// bornent déjà leur lecture à un `maxResults` modeste, LOT-17/22.1).
    #[serde(default, rename = "nextPageToken")]
    next_page_token: Option<String>,
}

/// `GET users.getProfile` — adresse du compte et `historyId` courant
/// (REQ-029 : rien d'autre n'est utile, et Gmail ne renvoie de toute façon
/// aucun contenu de mail sur cette route). `history_id` sert de nouvelle
/// référence après une resynchronisation 30 jours (LOT-22.1, REQ-012 crit. 2) :
/// `users.messages.list` ne renvoie lui-même aucun `historyId`.
#[derive(Debug, Clone, Deserialize)]
pub struct GmailProfile {
    #[serde(rename = "emailAddress")]
    pub email_address: String,
    #[serde(default, rename = "historyId")]
    pub history_id: Option<String>,
}

/// Un message ajouté (`history[].messagesAdded[].message`) — seul le champ
/// utilisé est conservé (`id`), même type que [`MessageRef`].
#[derive(Debug, Clone, Default, Deserialize)]
struct HistoryMessageAdded {
    message: MessageRef,
}

#[derive(Debug, Clone, Default, Deserialize)]
struct HistoryRecord {
    #[serde(default, rename = "messagesAdded")]
    messages_added: Vec<HistoryMessageAdded>,
}

#[derive(Debug, Clone, Default, Deserialize)]
struct HistoryListResponse {
    #[serde(default)]
    history: Vec<HistoryRecord>,
    #[serde(rename = "historyId")]
    history_id: Option<String>,
}

/// Page `history.list` : identifiants des mails ajoutés depuis le
/// `startHistoryId` demandé, et le `historyId` final à retenir comme
/// prochaine référence (REQ-012 crit. 1).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct HistoryPage {
    pub new_message_ids: Vec<String>,
    pub history_id: String,
}

/// Résultat de `history.list` : page normale, ou historique expiré (HTTP
/// 404 — doc Gmail). Variante **typée**, distincte d'une panne de transport
/// ou d'une vraie erreur serveur : c'est à `crate::sync` (REQ-012 crit. 2) de
/// décider la resynchronisation 30 jours sur cette seule base, jamais ce
/// client.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HistoryOutcome {
    Page(HistoryPage),
    Expired,
}

/// Identifiants du brouillon créé par [`GmailClient::create_draft`]
/// (`users.drafts.create`, seule écriture autorisée — REQ-037, ADR-V2-07).
/// Le brouillon lui-même vit dans Gmail ; l'app n'en garde que ces
/// identifiants (état local, `draft_record`, propriété de LOT-V2-07).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DraftId {
    /// `Draft.id` Gmail (visible dans les Brouillons Gmail).
    pub draft_id: String,
    /// `Draft.message.id` — le message associé au brouillon.
    pub message_id: String,
}

/// Mail envoyé (boîte `SENT`), pour l'analyse de style ponctuelle (LOT-V2-06,
/// REQ-036). `body` est le corps **normalisé** — même pipeline que la
/// classification ([`normalize::normalize`], cantonné à
/// [`normalize::MAX_BODY_CHARS`], citations coupées) : suffisant pour en
/// dériver ton/longueur/formules/signature, et jamais le JSON brut Gmail,
/// qui n'est jamais conservé après l'analyse (REQ-036 crit. 1).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SentMessage {
    pub id: String,
    pub body: String,
}

/// Corps complet d'un mail lu à la demande (REQ-050, [`GmailClient::
/// get_message_full`]). Texte **jamais tronqué** — à la différence de
/// [`normalize::normalize`] (cantonné à [`normalize::MAX_BODY_CHARS`] pour
/// le prompt de classification) : ici l'utilisateur lit le mail entier.
/// Valeur de retour transitoire : ni ce type ni [`crate::mail_body`] ne la
/// persistent jamais (SPEC-V2 §7.3, RV-11).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MailBody {
    pub text: String,
}

/// Client REST d'une instance Gmail (production ou mock loopback). Clonable
/// à bas coût.
#[derive(Debug, Clone)]
pub struct GmailClient {
    http: reqwest::Client,
    base_url: String,
}

impl GmailClient {
    /// `base_url` : `https://gmail.googleapis.com` (production) ou URL du mock.
    pub fn new(base_url: impl Into<String>) -> AppResult<Self> {
        // Contrairement au client moteur (loopback strict), Gmail est un
        // service Internet réel : le proxy système, s'il existe, doit
        // s'appliquer normalement (pas de `.no_proxy()` ici).
        let http = reqwest::Client::builder()
            .connect_timeout(CONNECT_TIMEOUT)
            .timeout(REQUEST_TIMEOUT)
            .build()
            .map_err(|_| AppError::Gmail("Client Gmail indisponible.".into()))?;
        Ok(Self {
            http,
            base_url: base_url.into().trim_end_matches('/').to_string(),
        })
    }

    /// Client de production (`https://gmail.googleapis.com`).
    pub fn production() -> AppResult<Self> {
        Self::new("https://gmail.googleapis.com")
    }

    /// Production ; en test (`cfg(test)` / feature `testkit`),
    /// `LOCAMAIL_TEST_GMAIL_BASE_URL` redirige vers le mock loopback (LOT-02).
    pub fn from_env() -> AppResult<Self> {
        #[cfg(any(test, feature = "testkit"))]
        if let Ok(base) = std::env::var(crate::testkit::GMAIL_BASE_URL_ENV_VAR) {
            return Self::new(base);
        }
        Self::production()
    }

    pub fn base_url(&self) -> &str {
        &self.base_url
    }

    fn url(&self, path: &str) -> String {
        format!("{}{}", self.base_url, path)
    }

    /// `GET` avec une unique reprise sur échec de **transport** uniquement
    /// (jamais sur une réponse HTTP reçue, y compris une erreur serveur).
    ///
    /// M-02 (revue LOT-V2-05) : la garde de liste blanche est posée **ici**,
    /// avant toute construction de requête — pas seulement par discipline
    /// chez chaque appelant. [`Self::get_profile`], [`Self::list_messages`],
    /// [`Self::get_message`] et [`Self::list_sent_page`] continuent d'appeler
    /// [`whitelist::assert_allowed`] eux-mêmes en tête de fonction (défense
    /// en profondeur, comme [`Self::get_message_full`] le fait déjà pour
    /// [`Self::get_message`]) ; `method` rend en plus ce choke point
    /// structurellement incapable d'atteindre le réseau sans le garde, même
    /// si un futur appelant l'oubliait.
    async fn get_json<T: serde::de::DeserializeOwned>(
        &self,
        method: GmailMethod,
        access_token: &str,
        path: &str,
        route: &'static str,
        query: &[(&str, &str)],
    ) -> AppResult<T> {
        whitelist::assert_allowed(method.as_str())?;
        for attempt in 1..=MAX_ATTEMPTS {
            let sent = self
                .http
                .get(self.url(path))
                .bearer_auth(access_token)
                .query(query)
                .send()
                .await;
            match sent {
                Ok(resp) => {
                    if !resp.status().is_success() {
                        return Err(http_err(route, resp.status().as_u16()));
                    }
                    return resp.json::<T>().await.map_err(|_| body_err(route));
                }
                Err(_) if attempt < MAX_ATTEMPTS => {
                    tokio::time::sleep(RETRY_BACKOFF).await;
                }
                Err(_) => return Err(transport_err(route)),
            }
        }
        Err(transport_err(route))
    }

    /// Point d'envoi `POST` partagé pour toute future écriture Gmail
    /// (LOT-V2-05, revue M-02) — même esprit que [`Self::get_json`] : la
    /// garde de liste blanche est posée **ici**, avant toute construction de
    /// requête, pour qu'une future route d'écriture ne puisse pas l'oublier.
    /// Aujourd'hui seul [`Self::create_draft`] (qui garde en plus
    /// explicitement en tête de fonction, défense en profondeur) y passe.
    /// **Jamais de reprise**, même après un échec de transport (voir la doc
    /// de module : une écriture Gmail n'est pas idempotente).
    async fn post_once(
        &self,
        method: GmailMethod,
        access_token: &str,
        path: &str,
        route: &'static str,
        body: &Value,
    ) -> AppResult<reqwest::Response> {
        whitelist::assert_allowed(method.as_str())?;
        let sent = self
            .http
            .post(self.url(path))
            .bearer_auth(access_token)
            .json(body)
            .send()
            .await;
        sent.map_err(|_| transport_err(route))
    }

    /// `GET /gmail/v1/users/me/profile` — adresse du compte connecté.
    pub async fn get_profile(&self, access_token: &str) -> AppResult<GmailProfile> {
        whitelist::assert_allowed(GmailMethod::GetProfile.as_str())?;
        self.get_json(
            GmailMethod::GetProfile,
            access_token,
            "/gmail/v1/users/me/profile",
            "users.getProfile",
            &[],
        )
        .await
    }

    /// `GET /gmail/v1/users/me/messages`, filtré par `q` le cas échéant
    /// (même route que [`Self::list_message_ids`] / [`Self::
    /// list_message_ids_newer_than_days`], juste paramétrée différemment).
    async fn list_messages(
        &self,
        access_token: &str,
        max_results: u32,
        query: Option<&str>,
    ) -> AppResult<Vec<String>> {
        whitelist::assert_allowed(GmailMethod::MessagesList.as_str())?;
        let max = max_results.to_string();
        let mut params: Vec<(&str, &str)> = vec![("maxResults", max.as_str())];
        if let Some(q) = query {
            params.push(("q", q));
        }
        let resp: ListMessagesResponse = self
            .get_json(
                GmailMethod::MessagesList,
                access_token,
                "/gmail/v1/users/me/messages",
                "users.messages.list",
                &params,
            )
            .await?;
        Ok(resp.messages.into_iter().map(|m| m.id).collect())
    }

    /// `GET /gmail/v1/users/me/messages` — jusqu'à `max_results` identifiants
    /// (ordre Gmail par défaut : les plus récents en tête).
    pub async fn list_message_ids(
        &self,
        access_token: &str,
        max_results: u32,
    ) -> AppResult<Vec<String>> {
        self.list_messages(access_token, max_results, None).await
    }

    /// `GET /gmail/v1/users/me/messages?q=newer_than:{days}d` — resynchronisation
    /// bornée dans le temps (LOT-22.1, REQ-012 crit. 2, AC-025), jamais un
    /// listing complet de la boîte. Repli utilisé quand l'historique
    /// incrémental ([`Self::list_history`]) est absent ou a expiré.
    pub async fn list_message_ids_newer_than_days(
        &self,
        access_token: &str,
        max_results: u32,
        days: u32,
    ) -> AppResult<Vec<String>> {
        let query = format!("newer_than:{days}d");
        self.list_messages(access_token, max_results, Some(&query))
            .await
    }

    /// `GET /gmail/v1/users/me/history` — changements (`messagesAdded`)
    /// depuis `start_history_id` (LOT-22.1, REQ-012 crit. 1). Un historique
    /// expiré est une réponse HTTP 404 normale côté Gmail, renvoyée ici comme
    /// [`HistoryOutcome::Expired`] plutôt que comme une erreur (voir la doc
    /// de ce type).
    pub async fn list_history(
        &self,
        access_token: &str,
        start_history_id: &str,
    ) -> AppResult<HistoryOutcome> {
        whitelist::assert_allowed(GmailMethod::HistoryList.as_str())?;
        const ROUTE: &str = "history.list";
        for attempt in 1..=MAX_ATTEMPTS {
            let sent = self
                .http
                .get(self.url("/gmail/v1/users/me/history"))
                .bearer_auth(access_token)
                .query(&[("startHistoryId", start_history_id)])
                .send()
                .await;
            match sent {
                Ok(resp) => {
                    let status = resp.status();
                    if status.as_u16() == 404 {
                        // Historique expiré (doc Gmail) : jamais confondu
                        // avec une panne de transport ou un statut serveur.
                        return Ok(HistoryOutcome::Expired);
                    }
                    if !status.is_success() {
                        return Err(http_err(ROUTE, status.as_u16()));
                    }
                    let parsed: HistoryListResponse =
                        resp.json().await.map_err(|_| body_err(ROUTE))?;
                    let history_id = parsed.history_id.ok_or_else(|| body_err(ROUTE))?;
                    let new_message_ids = parsed
                        .history
                        .into_iter()
                        .flat_map(|h| h.messages_added.into_iter().map(|m| m.message.id))
                        .collect();
                    return Ok(HistoryOutcome::Page(HistoryPage {
                        new_message_ids,
                        history_id,
                    }));
                }
                Err(_) if attempt < MAX_ATTEMPTS => {
                    tokio::time::sleep(RETRY_BACKOFF).await;
                }
                Err(_) => return Err(transport_err(ROUTE)),
            }
        }
        Err(transport_err(ROUTE))
    }

    /// `GET /gmail/v1/users/me/messages/{id}?format=full` — message complet
    /// (en-têtes + corps), tel que consommé par
    /// [`crate::normalize::from_gmail_message`] pour la classification
    /// (corps ensuite cantonné par [`normalize::normalize`]). Ne décode ni
    /// n'interprète le contenu : le JSON brut est renvoyé tel quel. Pour la
    /// lecture du mail complet à la demande (REQ-050), voir plutôt
    /// [`Self::get_message_full`], qui ne tronque jamais le corps.
    pub async fn get_message(&self, access_token: &str, id: &str) -> AppResult<Value> {
        whitelist::assert_allowed(GmailMethod::MessagesGet.as_str())?;
        self.get_json(
            GmailMethod::MessagesGet,
            access_token,
            &format!("/gmail/v1/users/me/messages/{id}"),
            "users.messages.get",
            &[("format", "full")],
        )
        .await
    }

    /// `GET /gmail/v1/users/me/messages/{id}?format=full` — corps complet à
    /// la demande (REQ-050), décodé en texte **sans troncature** (à la
    /// différence de [`Self::get_message`] suivi de [`normalize::normalize`],
    /// cantonné à [`normalize::MAX_BODY_CHARS`] pour le prompt de
    /// classification) : ici l'utilisateur lit le mail entier. Valeur de
    /// retour transitoire ; [`crate::mail_body`] ne la persiste jamais
    /// (SPEC-V2 §7.3). Garde de liste blanche posée ici-même, en plus de
    /// celle de [`Self::get_message`] (défense en profondeur, pas un
    /// contournement).
    pub async fn get_message_full(&self, access_token: &str, id: &str) -> AppResult<MailBody> {
        whitelist::assert_allowed(GmailMethod::MessagesGet.as_str())?;
        let message = self.get_message(access_token, id).await?;
        Ok(MailBody {
            text: decode_full_body(&message),
        })
    }

    /// `POST /gmail/v1/users/me/drafts` — crée un brouillon Gmail à partir de
    /// `raw_mime` (message RFC 2822 déjà construit par l'appelant, LOT-V2-07),
    /// encodé ici en base64url sans padding (format attendu par `Message.raw`).
    /// `thread_id` rattache le brouillon à un fil existant (cas nominal
    /// REQ-037 : réponse à un mail reçu) ; `None` crée un nouveau fil.
    /// **Seule écriture autorisée** (REQ-037, ADR-V2-07) : jamais le pendant
    /// « send » de `drafts` ou de `messages`, et jamais retentée après un
    /// échec de transport (voir la doc de module).
    pub async fn create_draft(
        &self,
        access_token: &str,
        thread_id: Option<&str>,
        raw_mime: &str,
    ) -> AppResult<DraftId> {
        whitelist::assert_allowed(GmailMethod::DraftsCreate.as_str())?;
        const ROUTE: &str = "users.drafts.create";
        let encoded = URL_SAFE_NO_PAD.encode(raw_mime.as_bytes());
        let mut message = serde_json::json!({ "raw": encoded });
        if let Some(tid) = thread_id {
            message["threadId"] = Value::String(tid.to_owned());
        }
        let body = serde_json::json!({ "message": message });

        let resp = self
            .post_once(
                GmailMethod::DraftsCreate,
                access_token,
                "/gmail/v1/users/me/drafts",
                ROUTE,
                &body,
            )
            .await?;
        if !resp.status().is_success() {
            return Err(http_err(ROUTE, resp.status().as_u16()));
        }
        let parsed: DraftCreateResponse = resp.json().await.map_err(|_| body_err(ROUTE))?;
        Ok(DraftId {
            draft_id: parsed.id,
            message_id: parsed.message.id,
        })
    }

    /// Page `users.messages.list?labelIds=SENT` : ids retenus + jeton de
    /// page suivante éventuel. Fonction privée, partagée par [`Self::
    /// list_sent`] (qui pagine jusqu'à épuiser `limit` ou les pages Gmail).
    async fn list_sent_page(
        &self,
        access_token: &str,
        max_results: u32,
        page_token: Option<&str>,
    ) -> AppResult<(Vec<String>, Option<String>)> {
        whitelist::assert_allowed(GmailMethod::MessagesList.as_str())?;
        let max = max_results.to_string();
        let mut params: Vec<(&str, &str)> = vec![("labelIds", "SENT"), ("maxResults", &max)];
        if let Some(token) = page_token {
            params.push(("pageToken", token));
        }
        let resp: ListMessagesResponse = self
            .get_json(
                GmailMethod::MessagesList,
                access_token,
                "/gmail/v1/users/me/messages",
                "users.messages.list",
                &params,
            )
            .await?;
        let ids = resp.messages.into_iter().map(|m| m.id).collect();
        Ok((ids, resp.next_page_token))
    }

    /// Identifiants des mails envoyés (`labelIds=SENT`), **paginés** jusqu'à
    /// `limit` ou jusqu'à épuisement des pages Gmail (`nextPageToken`
    /// absent) — jamais un listing complet de la boîte d'envoi. Chaque page
    /// repasse par la garde de liste blanche ([`Self::list_sent_page`]).
    async fn list_sent_ids(&self, access_token: &str, limit: u32) -> AppResult<Vec<String>> {
        let mut ids: Vec<String> = Vec::new();
        let mut page_token: Option<String> = None;
        loop {
            if ids.len() as u32 >= limit {
                break;
            }
            let remaining = limit - ids.len() as u32;
            let page_size = remaining.min(MAX_LIST_PAGE_SIZE);
            let (page_ids, next) = self
                .list_sent_page(access_token, page_size, page_token.as_deref())
                .await?;
            let got_any = !page_ids.is_empty();
            ids.extend(page_ids);
            match next {
                Some(token) if got_any => page_token = Some(token),
                // Pas de jeton suivant, ou page vide malgré un jeton
                // (défensif) : plus rien à lire, même sous la limite.
                _ => break,
            }
        }
        ids.truncate(limit as usize);
        Ok(ids)
    }

    /// Mails envoyés (`gmail.readonly`, lecture seule), pour l'analyse de
    /// style ponctuelle (LOT-V2-06, REQ-036) : jusqu'à `limit` ids
    /// ([`Self::list_sent_ids`], paginé), puis `messages.get` par mail
    /// (réutilise [`Self::get_message`], déjà gardé) et normalisation du
    /// corps ([`normalize::normalize`]) — jamais le JSON brut Gmail, qui
    /// n'est jamais conservé après l'analyse (REQ-036 crit. 1).
    ///
    /// M-01 (revue) : un échec isolé sur un `id` (message supprimé entre le
    /// listing et la lecture, timeout ponctuel…) ne fait pas perdre tout le
    /// lot déjà récupéré — il est compté dans [`SentBatch::skipped`] et
    /// l'itération continue, jamais de contenu de mail dans un log. Un refus
    /// de liste blanche ([`AppError::Forbidden`]) est en revanche structurel
    /// (il s'appliquerait identiquement à chaque `id`) : il interrompt
    /// immédiatement la boucle et remonte tel quel, sans retenter 300 fois
    /// pour rien. De même, si *tous* les appels tentés échouent, masquer
    /// cela derrière un lot vide « réussi » serait pire qu'un échec
    /// explicite (jeton expiré, accès révoqué…) : la dernière erreur
    /// rencontrée remonte dans ce cas au lieu d'un succès trompeur.
    pub async fn list_sent(&self, access_token: &str, limit: u32) -> AppResult<SentBatch> {
        let ids = self.list_sent_ids(access_token, limit).await?;
        let attempted = ids.len();
        let mut messages = Vec::with_capacity(ids.len());
        let mut skipped = 0usize;
        let mut last_err: Option<AppError> = None;
        for id in ids {
            match self.get_message(access_token, &id).await {
                Ok(message) => {
                    let raw = normalize::from_gmail_message(&message);
                    let normalized = normalize::normalize(&raw);
                    messages.push(SentMessage {
                        id,
                        body: normalized.body,
                    });
                }
                Err(err @ AppError::Forbidden(_)) => return Err(err),
                Err(err) => {
                    skipped += 1;
                    last_err = Some(err);
                }
            }
        }
        if attempted > 0 && skipped == attempted {
            return Err(last_err.expect("skipped == attempted implique au moins une erreur"));
        }
        Ok(SentBatch { messages, skipped })
    }
}

/// Résultat de [`GmailClient::list_sent`] (M-01, revue LOT-V2-05) : les
/// mails effectivement récupérés et normalisés, plus le nombre d'ids ignorés
/// après un échec isolé — jamais leur contenu, pour ne rien journaliser de
/// sensible. Permet à l'appelant (LOT-V2-06) de décider d'un seuil
/// acceptable plutôt que de subir un échec total sur un seul mail
/// inaccessible.
#[derive(Debug, Clone, Default)]
pub struct SentBatch {
    pub messages: Vec<SentMessage>,
    pub skipped: usize,
}

/// L-02 (revue LOT-V2-05) : `message` n'a **pas** `#[serde(default)]` —
/// une réponse Gmail "succès" sans ce champ est une anomalie (Gmail le
/// renvoie toujours), pas un cas normal à masquer derrière un `MessageRef`
/// vide. Elle doit échouer explicitement via [`body_err`] (consommé par
/// LOT-V2-07 pour `In-Reply-To`, un `message_id` vide y serait silencieux).
#[derive(Debug, Clone, Deserialize)]
struct DraftCreateResponse {
    id: String,
    message: MessageRef,
}

/// Décode le corps complet d'un message Gmail (`format=full`) en texte,
/// **sans jamais tronquer et sans couper les citations** (REQ-050 veut le
/// mail entier — y compris ce qui est cité/répondu — à la différence de
/// [`normalize::normalize`] cantonné à [`normalize::MAX_BODY_CHARS`] et qui
/// coupe les citations pour le prompt de classification). Réutilise le
/// moteur HTML→texte de `normalize` via [`normalize::html_to_text_full`] (qui
/// applique ses propres bornes de sécurité internes — taille d'entrée/
/// sortie, profondeur d'éléments — et masque toujours le contenu
/// authentiquement invisible, REQ-030, mais conserve `<blockquote>` et les
/// autres marqueurs de citation) ; un corps `text/plain` est simplement
/// débarrassé de ses caractères de contrôle, sans aucune troncature de
/// longueur ni suppression de citation. Même répartition HTML/texte que
/// [`normalize::normalize`] (HTML préféré au texte brut s'il est présent et
/// non vide).
fn decode_full_body(message: &Value) -> String {
    let raw = normalize::from_gmail_message(message);
    match (&raw.html_body, &raw.text_body) {
        (Some(html), text) if !html.trim().is_empty() => {
            let from_html = normalize::html_to_text_full(html);
            // Recette LOT-V2-24 : si le HTML ne rend quasiment rien (mise en
            // page exotique, tout masqué), la version texte du même mail est
            // préférée — jamais un corps vide ou réduit à « - ».
            match text {
                Some(t)
                    if meaningful_len(&from_html) < 40
                        && meaningful_len(t) > meaningful_len(&from_html) =>
                {
                    strip_control_chars(t)
                }
                _ => from_html,
            }
        }
        (_, Some(text)) => strip_control_chars(text),
        // Html absent/vide et texte brut absent : rien à décoder. Couvre
        // aussi `(Some(html vide), None)`, où `html_to_text_full` ne
        // produirait de toute façon qu'une chaîne vide.
        _ => String::new(),
    }
}

/// Nombre de caractères alphanumériques (mesure du contenu réellement lisible).
fn meaningful_len(s: &str) -> usize {
    s.chars().filter(|c| c.is_alphanumeric()).count()
}

/// Retire les caractères de contrôle (hors saut de ligne/retour chariot/
/// tabulation) d'un corps `text/plain` déjà décodé — aucune troncature,
/// aucune interprétation HTML (il n'y en a pas à faire sur du texte brut).
fn strip_control_chars(s: &str) -> String {
    s.chars()
        .filter(|c| !c.is_control() || matches!(c, '\n' | '\r' | '\t'))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::sync::{Arc, Mutex};

    #[test]
    fn base_url_sans_slash_final() {
        let c = GmailClient::new("http://127.0.0.1:1234/").unwrap();
        assert_eq!(c.base_url(), "http://127.0.0.1:1234");
    }

    #[test]
    fn production_pointe_sur_gmail_googleapis() {
        let c = GmailClient::production().unwrap();
        assert_eq!(c.base_url(), "https://gmail.googleapis.com");
    }

    /// Revue de code plutôt qu'un test à l'exécution : aucune route
    /// d'écriture Gmail (`modify`, `send`, `trash`, `batchModify`, `labels`,
    /// `delete`…) n'apparaît nulle part dans le code de production de ce
    /// fichier — ni comme méthode, ni comme chemin construit, à l'exception
    /// explicite de `drafts.create` (seule écriture autorisée, REQ-037),
    /// jamais `drafts.send`. Ce test échoue si quiconque en ajoute une par
    /// erreur. La recherche s'arrête avant le module de test lui-même (qui
    /// doit pouvoir *nommer* ces routes interdites pour les vérifier, sans
    /// que cela déclenche un faux positif ici).
    #[test]
    fn aucune_route_d_ecriture_interdite_dans_le_source() {
        let source = include_str!("gmail_client.rs");
        let production_code = source
            .split("#[cfg(test)]")
            .next()
            .expect("le fichier contient toujours au moins un fragment avant `#[cfg(test)]`");
        // Concaténées à l'exécution pour que ces motifs interdits
        // n'apparaissent, eux non plus, jamais tels quels comme sous-chaîne
        // littérale de ce fichier de test.
        let forbidden: Vec<String> = [
            "modify",
            "send",
            "trash",
            "untrash",
            "batchModify",
            "batchDelete",
            "labels",
            "insert",
            "import",
            "delete",
        ]
        .into_iter()
        .map(|suffix| format!("{}{suffix}", '/'))
        .collect();
        for pattern in &forbidden {
            assert!(
                !production_code.contains(pattern.as_str()),
                "route d'écriture interdite trouvée dans le code de production : {pattern}"
            );
        }
        // `drafts.create` est l'unique écriture autorisée : vérifié présent
        // (sinon REQ-037 serait impossible), `drafts.send`/`messages.send`
        // absents sous toute forme littérale.
        assert!(production_code.contains("/gmail/v1/users/me/drafts"));
        for interdit in ["drafts.send", "messages.send", "mail.google.com"] {
            assert!(
                !production_code.contains(interdit),
                "route d'envoi interdite trouvée : {interdit}"
            );
        }
    }

    /// Review LOT-V2-01 (M1) : chaque méthode Gmail de la liste blanche est
    /// effectivement câblée à `whitelist::assert_allowed` dans le code de
    /// production — preuve structurelle (revue de code exécutable), le
    /// garde ne faisant par lui-même aucune I/O observable à l'exécution.
    #[test]
    fn chaque_methode_de_la_liste_blanche_est_effectivement_cablee() {
        let source = include_str!("gmail_client.rs");
        let production_code = source
            .split("#[cfg(test)]")
            .next()
            .expect("fragment avant #[cfg(test)]");
        for variant in [
            "GmailMethod::GetProfile",
            "GmailMethod::MessagesList",
            "GmailMethod::MessagesGet",
            "GmailMethod::HistoryList",
            "GmailMethod::DraftsCreate",
        ] {
            assert!(
                production_code.contains(&format!("whitelist::assert_allowed({variant}")),
                "{variant} doit être gardé par whitelist::assert_allowed avant tout appel réseau"
            );
        }
    }

    /// M-02 (revue LOT-V2-05) : au-delà de la garde posée par chaque méthode
    /// publique (test ci-dessus), les deux points d'envoi HTTP partagés
    /// (`get_json` pour les lectures, `post_once` pour les écritures)
    /// doivent eux-mêmes appeler `assert_allowed(method.as_str())` comme
    /// **première** instruction de leur corps — avant toute construction de
    /// requête — pour qu'une méthode future utilisant l'un de ces deux
    /// points ne puisse pas l'oublier.
    #[test]
    fn les_points_d_envoi_http_partages_posent_eux_memes_la_garde() {
        let source = include_str!("gmail_client.rs");
        let production_code = source
            .split("#[cfg(test)]")
            .next()
            .expect("fragment avant #[cfg(test)]");
        for (fn_signature, http_marker) in [
            (
                "async fn get_json<T: serde::de::DeserializeOwned>(",
                ".get(self.url(",
            ),
            ("async fn post_once(", ".post(self.url("),
        ] {
            const GUARD: &str = "whitelist::assert_allowed(method.as_str())?;";
            let fn_start = production_code
                .find(fn_signature)
                .unwrap_or_else(|| panic!("fonction introuvable : {fn_signature}"));
            // La garde doit apparaître avant la première requête HTTP de la
            // fonction, pas seulement quelque part dans le fichier.
            let body = &production_code[fn_start..];
            let guard_pos = body.find(GUARD);
            let http_pos = body.find(http_marker);
            assert!(
                guard_pos.is_some() && http_pos.is_some() && guard_pos < http_pos,
                "{fn_signature} doit appeler `{GUARD}` avant la requête HTTP (`{http_marker}`)"
            );
        }
    }

    #[tokio::test]
    async fn moteur_gmail_injoignable_erreur_generique_bornee_dans_le_temps() {
        // Port loopback très probablement fermé : échec de transport immédiat.
        let client = GmailClient::new("http://127.0.0.1:1").unwrap();
        let err = tokio::time::timeout(Duration::from_secs(5), client.get_profile("token-de-test"))
            .await
            .expect("get_profile doit rendre la main")
            .unwrap_err();
        assert!(matches!(err, AppError::Gmail(_)));
        assert!(err.to_string().contains("users.getProfile"));
    }

    // -----------------------------------------------------------------------
    // Mocks HTTP minimaux, auto-contenus : les tests unitaires de `src/`
    // n'atteignent pas le harnais `tests/support/` (crate séparée, même
    // contrainte que `simulation.rs::tests::f19_progress_mock`).
    // -----------------------------------------------------------------------

    fn start_single_response(status: u16, body: Value) -> String {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind mock history");
        let addr = listener.local_addr().expect("adresse mock history");
        std::thread::spawn(move || {
            if let Ok((mut stream, _)) = listener.accept() {
                let mut buf = [0u8; 2048];
                let _ = stream.read(&mut buf); // requête GET sans corps : un seul read suffit.
                let bytes = serde_json::to_vec(&body).unwrap_or_default();
                let head = format!(
                    "HTTP/1.1 {status} x\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    bytes.len()
                );
                let _ = stream.write_all(head.as_bytes());
                let _ = stream.write_all(&bytes);
                let _ = stream.flush();
                let _ = stream.shutdown(std::net::Shutdown::Both);
            }
        });
        format!("http://{addr}")
    }

    /// H-02 (revue LOT-V2-05) : alias nommé pour éviter le
    /// `clippy::type_complexity` relevé par `cargo clippy --all-targets
    /// -- -D warnings` (la commande de CI réelle, `.github/workflows/ci.yml`,
    /// qui inclut le code de test contrairement à `cargo clippy` seul).
    type CapturedRequest = Arc<Mutex<Option<(String, String)>>>;

    /// Variante qui enregistre la méthode + le chemin de l'unique requête
    /// reçue — nécessaire pour prouver, par exemple, que [`GmailClient::
    /// create_draft`] appelle bien `POST /gmail/v1/users/me/drafts` et rien
    /// d'autre (LOT-V2-05, critère de validation « aucun `drafts.send` »).
    fn start_capturing_response(status: u16, body: Value) -> (String, CapturedRequest) {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind mock capture");
        let addr = listener.local_addr().expect("adresse mock capture");
        let captured = Arc::new(Mutex::new(None));
        let captured_for_thread = Arc::clone(&captured);
        std::thread::spawn(move || {
            if let Ok((mut stream, _)) = listener.accept() {
                let mut buf = [0u8; 4096];
                let n = stream.read(&mut buf).unwrap_or(0);
                let head = String::from_utf8_lossy(&buf[..n]);
                if let Some(request_line) = head.split("\r\n").next() {
                    let mut parts = request_line.split_whitespace();
                    let method = parts.next().unwrap_or_default().to_string();
                    let path = parts.next().unwrap_or_default().to_string();
                    *captured_for_thread.lock().unwrap() = Some((method, path));
                }
                let bytes = serde_json::to_vec(&body).unwrap_or_default();
                let resp_head = format!(
                    "HTTP/1.1 {status} x\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    bytes.len()
                );
                let _ = stream.write_all(resp_head.as_bytes());
                let _ = stream.write_all(&bytes);
                let _ = stream.flush();
                let _ = stream.shutdown(std::net::Shutdown::Both);
            }
        });
        (format!("http://{addr}"), captured)
    }

    /// Sert les réponses fournies **dans l'ordre**, une par connexion —
    /// nécessaire pour simuler la pagination de `messages.list` (LOT-V2-05,
    /// [`GmailClient::list_sent`]) : plusieurs requêtes successives, chacune
    /// avec sa propre réponse JSON.
    fn start_sequenced_responses(responses: Vec<(u16, Value)>) -> String {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind mock sequenced");
        let addr = listener.local_addr().expect("adresse mock sequenced");
        std::thread::spawn(move || {
            for (status, body) in responses {
                let Ok((mut stream, _)) = listener.accept() else {
                    break;
                };
                let mut buf = [0u8; 4096];
                let _ = stream.read(&mut buf);
                let bytes = serde_json::to_vec(&body).unwrap_or_default();
                let head = format!(
                    "HTTP/1.1 {status} x\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    bytes.len()
                );
                let _ = stream.write_all(head.as_bytes());
                let _ = stream.write_all(&bytes);
                let _ = stream.flush();
                let _ = stream.shutdown(std::net::Shutdown::Both);
            }
        });
        format!("http://{addr}")
    }

    fn b64url(s: &str) -> String {
        URL_SAFE_NO_PAD.encode(s.as_bytes())
    }

    #[tokio::test]
    async fn list_history_404_est_un_historique_expire_pas_une_erreur() {
        let url = start_single_response(404, serde_json::json!({ "error": "not found" }));
        let client = GmailClient::new(url).unwrap();
        let outcome = client.list_history("token", "123").await.unwrap();
        assert_eq!(outcome, HistoryOutcome::Expired);
    }

    #[tokio::test]
    async fn list_history_200_renvoie_les_ids_ajoutes_et_le_nouveau_history_id() {
        let url = start_single_response(
            200,
            serde_json::json!({
                "history": [{ "id": "1", "messagesAdded": [
                    { "message": { "id": "m1" } },
                    { "message": { "id": "m2" } }
                ]}],
                "historyId": "999",
            }),
        );
        let client = GmailClient::new(url).unwrap();
        let outcome = client.list_history("token", "123").await.unwrap();
        assert_eq!(
            outcome,
            HistoryOutcome::Page(HistoryPage {
                new_message_ids: vec!["m1".to_string(), "m2".to_string()],
                history_id: "999".to_string(),
            })
        );
    }

    #[tokio::test]
    async fn list_message_ids_newer_than_days_filtre_par_q() {
        // Le mock ne vérifie pas la requête reçue (test de contrat côté
        // client uniquement : la route et le paramètre `q` sont construits,
        // pas leur réception serveur — déjà couvert côté intégration par
        // `tests/lot_22_1_sync.rs`).
        let url = start_single_response(
            200,
            serde_json::json!({ "messages": [{ "id": "r1" }, { "id": "r2" }] }),
        );
        let client = GmailClient::new(url).unwrap();
        let ids = client
            .list_message_ids_newer_than_days("token", 500, 30)
            .await
            .unwrap();
        assert_eq!(ids, vec!["r1".to_string(), "r2".to_string()]);
    }

    // -----------------------------------------------------------------------
    // `get_message_full` (LOT-V2-05, REQ-050)
    // -----------------------------------------------------------------------

    #[tokio::test]
    async fn get_message_full_decode_le_html_en_texte_sans_troncature() {
        let long = "Paragraphe de test très long. ".repeat(400); // ≫ MAX_BODY_CHARS (6000)
        let html = format!("<html><body><p>{long}</p><blockquote>cité</blockquote></body></html>");
        let message = serde_json::json!({
            "id": "g1",
            "payload": {
                "mimeType": "text/html",
                "headers": [],
                "body": { "data": b64url(&html) }
            }
        });
        let url = start_single_response(200, message);
        let client = GmailClient::new(url).unwrap();
        let body = client.get_message_full("token", "g1").await.unwrap();
        assert!(
            body.text.chars().count() > normalize::MAX_BODY_CHARS,
            "le corps complet ne doit pas être tronqué à MAX_BODY_CHARS"
        );
        assert!(body.text.contains("Paragraphe de test"));
        assert!(
            body.text.contains("cité"),
            "H-01 (revue) : la citation <blockquote> doit être conservée en \
             lecture intégrale (REQ-050) : {:?}",
            body.text
        );
    }

    /// H-01 (revue LOT-V2-05) : `get_message_full` conserve les citations
    /// HTML (`<blockquote>`, `gmail_quote`…) — contrairement au pipeline de
    /// classification — mais continue de masquer le contenu authentiquement
    /// invisible (`display:none`…), qui est une question de sécurité
    /// (REQ-030) indépendante des citations.
    #[tokio::test]
    async fn get_message_full_conserve_les_citations_mais_masque_l_invisible_reel() {
        let html = "<div>Merci de valider avant vendredi</div>\
            <div class=\"gmail_quote\">Le lundi, X a écrit :\
            <blockquote>Contexte original important</blockquote></div>\
            <p style=\"display:none\">piste invisible injectée</p>";
        let message = serde_json::json!({
            "id": "g3",
            "payload": {
                "mimeType": "text/html",
                "headers": [],
                "body": { "data": b64url(html) }
            }
        });
        let url = start_single_response(200, message);
        let client = GmailClient::new(url).unwrap();
        let body = client.get_message_full("token", "g3").await.unwrap();
        assert!(body.text.contains("Merci de valider avant vendredi"));
        assert!(
            body.text.contains("Contexte original important"),
            "citation conservée : {:?}",
            body.text
        );
        assert!(
            !body.text.contains("piste invisible injectée"),
            "contenu display:none jamais exposé : {:?}",
            body.text
        );
    }

    /// Recette LOT-V2-24 : HTML qui ne rend presque rien → repli sur la
    /// partie text/plain du même mail.
    #[test]
    fn corps_complet_repli_texte_si_le_html_ne_rend_rien() {
        let message = serde_json::json!({
            "id": "g4",
            "payload": {
                "mimeType": "multipart/alternative",
                "headers": [],
                "parts": [
                    { "mimeType": "text/plain", "headers": [],
                      "body": { "data": b64url("Le replay de notre webinaire est disponible.") } },
                    { "mimeType": "text/html", "headers": [],
                      "body": { "data": b64url("<div style=\"display:none\">Le replay</div><p>-</p>") } }
                ]
            }
        });
        assert_eq!(
            decode_full_body(&message),
            "Le replay de notre webinaire est disponible."
        );
    }

    #[tokio::test]
    async fn get_message_full_decode_le_texte_brut_sans_le_tronquer_ni_le_citer() {
        let long = "Ligne. ".repeat(2000); // ≫ MAX_BODY_CHARS (6000)
        let message = serde_json::json!({
            "id": "g2",
            "payload": {
                "mimeType": "text/plain",
                "headers": [],
                "body": { "data": b64url(&long) }
            }
        });
        let url = start_single_response(200, message);
        let client = GmailClient::new(url).unwrap();
        let body = client.get_message_full("token", "g2").await.unwrap();
        assert_eq!(body.text.chars().count(), long.chars().count());
    }

    // -----------------------------------------------------------------------
    // `create_draft` (LOT-V2-05, REQ-037) — seule écriture autorisée
    // -----------------------------------------------------------------------

    #[tokio::test]
    async fn create_draft_appelle_drafts_create_et_rien_d_autre() {
        let (url, captured) = start_capturing_response(
            200,
            serde_json::json!({ "id": "d1", "message": { "id": "m1" } }),
        );
        let client = GmailClient::new(url).unwrap();
        let draft = client
            .create_draft(
                "token",
                Some("thread-1"),
                "From: a@example.com\r\nTo: b@example.com\r\nSubject: s\r\n\r\ncorps",
            )
            .await
            .unwrap();
        assert_eq!(draft.draft_id, "d1");
        assert_eq!(draft.message_id, "m1");

        let (method, path) = captured
            .lock()
            .unwrap()
            .clone()
            .expect("une requête doit avoir été reçue");
        assert_eq!(method, "POST");
        assert_eq!(path, "/gmail/v1/users/me/drafts");
        assert!(!path.contains("send"));
    }

    #[tokio::test]
    async fn create_draft_sans_thread_id_reste_un_appel_unique_a_drafts_create() {
        let (url, captured) = start_capturing_response(
            200,
            serde_json::json!({ "id": "d2", "message": { "id": "m2" } }),
        );
        let client = GmailClient::new(url).unwrap();
        let draft = client
            .create_draft("token", None, "Subject: nouveau fil\r\n\r\ncorps")
            .await
            .unwrap();
        assert_eq!(draft.draft_id, "d2");
        let (method, path) = captured.lock().unwrap().clone().unwrap();
        assert_eq!(
            (method.as_str(), path.as_str()),
            ("POST", "/gmail/v1/users/me/drafts")
        );
    }

    /// L-02 (revue LOT-V2-05) : une réponse Gmail « succès » (200) mais sans
    /// champ `message` est une anomalie — elle doit échouer explicitement
    /// (`AppError::Gmail`, via `body_err`), jamais produire un
    /// `DraftId { message_id: "" }` silencieux que LOT-V2-07 utiliserait
    /// ensuite comme `In-Reply-To`.
    #[tokio::test]
    async fn create_draft_reponse_sans_message_echoue_explicitement() {
        let url = start_single_response(200, serde_json::json!({ "id": "d3" }));
        let client = GmailClient::new(url).unwrap();
        let err = client
            .create_draft("token", None, "Subject: x\r\n\r\ny")
            .await
            .unwrap_err();
        assert!(
            matches!(err, AppError::Gmail(_)),
            "réponse malformée (message absent) doit échouer, pas produire un message_id vide : {err:?}"
        );
    }

    #[tokio::test]
    async fn create_draft_erreur_serveur_jamais_retentee() {
        // Un seul essai pour une écriture : le mock ne sert qu'une réponse,
        // et le client ne doit pas tenter de s'y reconnecter une seconde fois.
        let url = start_single_response(500, serde_json::json!({ "error": "boom" }));
        let client = GmailClient::new(url).unwrap();
        let err = client
            .create_draft("token", None, "Subject: x\r\n\r\ny")
            .await
            .unwrap_err();
        assert!(matches!(err, AppError::Gmail(_)));
    }

    // -----------------------------------------------------------------------
    // `list_sent` (LOT-V2-05, REQ-036) — lecture seule, paginée
    // -----------------------------------------------------------------------

    #[tokio::test]
    async fn list_sent_ids_pagine_sur_plusieurs_pages_jusqu_a_la_limite() {
        let url = start_sequenced_responses(vec![
            (
                200,
                serde_json::json!({
                    "messages": [{ "id": "s1" }, { "id": "s2" }, { "id": "s3" }],
                    "nextPageToken": "page-2",
                }),
            ),
            (
                200,
                serde_json::json!({
                    "messages": [{ "id": "s4" }, { "id": "s5" }, { "id": "s6" }],
                    "nextPageToken": "page-3",
                }),
            ),
            // Une 3ᵉ page existerait côté Gmail, mais la limite (5) est déjà
            // atteinte après la 2ᵉ page : elle ne doit jamais être demandée.
        ]);
        let client = GmailClient::new(url).unwrap();
        let ids = client.list_sent_ids("token", 5).await.unwrap();
        assert_eq!(
            ids,
            vec!["s1", "s2", "s3", "s4", "s5"]
                .into_iter()
                .map(String::from)
                .collect::<Vec<_>>()
        );
    }

    #[tokio::test]
    async fn list_sent_ids_s_arrete_sans_nextpagetoken_meme_sous_la_limite_de_300() {
        // Boîte d'envoi avec seulement 2 mails : une seule page, aucun
        // `nextPageToken`, même en demandant jusqu'à 300 (AC LOT-V2-05).
        let url = start_sequenced_responses(vec![(
            200,
            serde_json::json!({ "messages": [{ "id": "s1" }, { "id": "s2" }] }),
        )]);
        let client = GmailClient::new(url).unwrap();
        let ids = client.list_sent_ids("token", 300).await.unwrap();
        assert_eq!(ids, vec!["s1".to_string(), "s2".to_string()]);
    }

    #[tokio::test]
    async fn list_sent_recupere_et_normalise_le_corps_de_chaque_mail_envoye() {
        let url = start_sequenced_responses(vec![
            (
                200,
                serde_json::json!({ "messages": [{ "id": "s1" }, { "id": "s2" }] }),
            ),
            (
                200,
                serde_json::json!({
                    "id": "s1",
                    "payload": {
                        "mimeType": "text/plain",
                        "headers": [],
                        "body": { "data": b64url("Bonjour,\n\nAmicalement,\nAlice") }
                    }
                }),
            ),
            (
                200,
                serde_json::json!({
                    "id": "s2",
                    "payload": {
                        "mimeType": "text/plain",
                        "headers": [],
                        "body": { "data": b64url("Merci,\n\nBien à vous,\nAlice") }
                    }
                }),
            ),
        ]);
        let client = GmailClient::new(url).unwrap();
        let batch = client.list_sent("token", 300).await.unwrap();
        assert_eq!(batch.skipped, 0);
        assert_eq!(batch.messages.len(), 2);
        assert_eq!(batch.messages[0].id, "s1");
        assert!(batch.messages[0].body.contains("Amicalement"));
        assert_eq!(batch.messages[1].id, "s2");
        assert!(batch.messages[1].body.contains("Bien à vous"));
    }

    /// M-01 (revue LOT-V2-05) : un échec isolé sur **un** mail du lot (ici
    /// `s2`, 500 côté serveur) ne doit pas faire perdre `s1`/`s3` déjà
    /// récupérés — l'appelant (LOT-V2-06) doit recevoir le lot partiel
    /// plutôt qu'une erreur qui jette tout.
    #[tokio::test]
    async fn list_sent_tolere_un_echec_isole_sans_perdre_le_reste_du_lot() {
        let url = start_sequenced_responses(vec![
            (
                200,
                serde_json::json!({ "messages": [{ "id": "s1" }, { "id": "s2" }, { "id": "s3" }] }),
            ),
            (
                200,
                serde_json::json!({
                    "id": "s1",
                    "payload": {
                        "mimeType": "text/plain",
                        "headers": [],
                        "body": { "data": b64url("Premier mail") }
                    }
                }),
            ),
            // s2 : échec isolé (ex. supprimé entre le listing et la lecture).
            (500, serde_json::json!({ "error": "boom" })),
            (
                200,
                serde_json::json!({
                    "id": "s3",
                    "payload": {
                        "mimeType": "text/plain",
                        "headers": [],
                        "body": { "data": b64url("Troisième mail") }
                    }
                }),
            ),
        ]);
        let client = GmailClient::new(url).unwrap();
        let batch = client.list_sent("token", 300).await.unwrap();
        assert_eq!(
            batch.skipped, 1,
            "s2 doit être compté comme ignoré, pas faire échouer le lot"
        );
        assert_eq!(batch.messages.len(), 2);
        assert_eq!(batch.messages[0].id, "s1");
        assert!(batch.messages[0].body.contains("Premier mail"));
        assert_eq!(batch.messages[1].id, "s3");
        assert!(batch.messages[1].body.contains("Troisième mail"));
    }

    /// M-01 : à l'inverse, si **tous** les mails tentés échouent (ex. jeton
    /// expiré après le listing), masquer cela derrière un lot vide « réussi »
    /// serait pire qu'un échec explicite — la dernière erreur doit remonter.
    #[tokio::test]
    async fn list_sent_remonte_une_erreur_explicite_si_tout_le_lot_echoue() {
        let url = start_sequenced_responses(vec![
            (
                200,
                serde_json::json!({ "messages": [{ "id": "s1" }, { "id": "s2" }] }),
            ),
            (500, serde_json::json!({ "error": "boom" })),
            (500, serde_json::json!({ "error": "boom" })),
        ]);
        let client = GmailClient::new(url).unwrap();
        let err = client.list_sent("token", 300).await.unwrap_err();
        assert!(
            matches!(err, AppError::Gmail(_)),
            "échec total du lot doit remonter une erreur explicite, pas un lot vide : {err:?}"
        );
    }
}
