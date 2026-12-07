//! Synchronisation incrémentale Gmail (REQ-012) + arrêt sur reconnexion
//! (REQ-010) — M1. Propriétaire : LOT-22.1.
//!
//! Chaîne (miroir de `crate::simulation`, lecture seule stricte — aucun
//! `gmail.modify`) :
//! 1. **Garde reconnexion (AC-021)** : si le compte n'est pas `connected`
//!    (statut lu en base, ou `oauth::access_token` qui échoue par
//!    `invalid_grant`), aucun appel Gmail n'est émis — [`run_sync_with`]
//!    renvoie immédiatement `account_status: NeedsReconnect` avant même
//!    d'utiliser `gmail`/`ollama`.
//! 2. **Garde pause globale (AC-043, Review M1 H-02)** : `controls::is_paused`
//!    est vérifiée **une seule fois, avant tout appel Gmail** — comme la
//!    garde reconnexion ci-dessus. Si le tri est en pause, la passe renvoie
//!    `idle_outcome` **sans jamais avancer `history_id`** et sans contacter
//!    Gmail. C'est délibéré et nécessaire : si `history_id` avançait pendant
//!    la pause (ancien comportement, vérifié par mail *après* avoir déjà
//!    calculé le nouveau point via `history.list`/`resync_30_days`), les
//!    mails reçus pendant la pause deviendraient antérieurs au nouveau point
//!    de départ et ne seraient **plus jamais** renvoyés par `history.list` à
//!    la reprise — perdus définitivement. En gardant `history_id` immobile
//!    pendant la pause, la passe suivant la reprise repart du même point et
//!    les classe normalement.
//! 3. **Historique connu (AC-024)** : `history_id` présent et non expiré →
//!    [`crate::gmail_client::GmailClient::list_history`] ; seuls les
//!    `messagesAdded` **postérieurs** à ce point sont candidats (Gmail filtre
//!    déjà côté serveur par `startHistoryId` — aucun filtrage client
//!    supplémentaire n'est nécessaire ni fait).
//! 4. **Historique absent ou expiré, HTTP 404 (AC-025)** : repli sur
//!    [`crate::gmail_client::GmailClient::list_message_ids_newer_than_days`]
//!    (`q=newer_than:30d`) — jamais un listing complet de la boîte. Le
//!    nouveau `historyId` de référence est relu via `users.getProfile` (seule
//!    route qui l'expose ; `users.messages.list` n'en renvoie aucun).
//! 5. Pour chaque candidat : un mail déjà classé pour ce compte est **sauté**
//!    sans appel réseau (idempotence, Review M1 M-01 — voir plus bas) ; sinon
//!    `controls::is_excluded(sender)` (AC-044, vérifiée *par mail*, après
//!    lecture du message : seule façon de connaître l'expéditeur réel) →
//!    sinon normalise (LOT-15) → classifie (LOT-16) avec le
//!    `ClassifierConfig` assemblé une fois par passe via
//!    [`crate::classify::ClassifierConfig::from_store`] (REQ-019/024,
//!    partagé avec `simulation::run_mini_simulation`) → persiste (même
//!    upsert `email_meta`/`classification` qu'en simulation) →
//!    `journal::record("classer", …)` (AC-041).
//!
//! `controls::is_paused`/`is_excluded`, `corrections::load_few_shot`,
//! `rules::load_rules` et `journal::record` ont toutes une implémentation
//! réelle (LOT-23.2 à 23.5) et sont couvertes de bout en bout par
//! `tests/m1_sync_controls.rs` et `tests/m1_sync_rules_fewshot_wiring.rs`
//! (QA, LOT-23.13) — elles n'ont plus rien de stub depuis la fusion de ces
//! lots.
//!
//! ## Idempotence (Review M1, M-01)
//! Un échec en cours de boucle (`?` sur `gmail.get_message`/`classify::classify`)
//! renvoie `Err` **avant** `update_history_id` : `history_id` reste à
//! l'ancienne valeur. À la passe suivante, `list_history`/`resync_30_days`
//! renverra donc à nouveau les candidats déjà persistés **et journalisés**
//! avant l'échec. Pour ne jamais dupliquer une entrée de journal ni relancer
//! inutilement l'inférence sur un mail déjà classé, chaque candidat déjà
//! présent dans `classification` pour ce compte est sauté en tout début de
//! boucle, avant tout appel Gmail ou Ollama — voir
//! [`already_classified`]/`tests::sync_mail_deja_classe_n_est_pas_reclasse_ni_rejournalise`.
//!
//! **Passes concurrentes (Review LOT-V2-03e, M-01).** `already_classified`
//! est une lecture faite avant traitement : seule, elle ne protège pas deux
//! passes qui se recouperaient (« Actualiser » + boucle de fond, même
//! `history_id` lu, même candidat vu « non classé » par les deux). Deux
//! gardes complémentaires ferment cette fenêtre : [`SYNC_LOCK`] sérialise
//! les passes d'un même processus (la seconde attend la première), et
//! l'entrée de journal `classer` est écrite par [`journal::record_once`]
//! (insertion atomique « si absente ») — le journal n'est donc jamais
//! dupliqué pour un même mail, même si les deux passes arrivaient à
//! persister le même candidat (l'upsert `email_meta`/`classification` est
//! déjà idempotent).
//!
//! Cadence : cette passe est **idempotente**, pas une boucle temporelle. La
//! cadence 2–5 min « app ouverte » est pilotée côté appelant (l'UI invoque
//! `run_sync` périodiquement) ; ce module ne porte aucune horloge ni minuteur.
//!
//! ## Progression visible pour une passe déclenchée manuellement (hotfix LOT-V2-03e)
//! Constat utilisateur (recette 2026-10-21) : le bouton « Actualiser » du
//! tableau de bord appelait jusqu'ici `simulation::run_mini_simulation`
//! (reclassement complet des 50 derniers mails), car `run_sync` n'émettait
//! aucun événement de progression — rien n'aurait été visible pendant une
//! passe incrémentale silencieuse. [`run_sync_with`] accepte désormais un
//! rappel `on_progress`, appelé une fois avant la boucle
//! (`{processed: 0, total}`, `total` = nombre de candidats de CETTE passe,
//! connu après `history.list`/`resync_30_days`) puis une fois après chaque
//! candidat entièrement traité (persisté, sauté car déjà classé, ou sauté
//! car expéditeur exclu — les trois comptent comme « traité », contrairement
//! à `simulation::run_mini_simulation_with` qui ne compte que les mails
//! persistés : ici le but est de faire avancer la barre à travers tous les
//! candidats examinés, dont la plupart sont des sauts quasi instantanés).
//! Réutilise délibérément le type [`crate::ipc::types::SimulationProgress`]
//! et l'événement `simulation://progress` déjà existants (LOT-22.0, F19)
//! plutôt que d'introduire un nouveau type/événement — voir
//! `outputs/lots-v2/LOT-V2-03e/HANDOFF.md` pour l'exception documentée sur
//! `ipc::run_sync` (signature de commande étendue d'un `AppHandle`, contrat
//! JS inchangé). `run_sync()` (appelée par la boucle silencieuse de fond,
//! `useSyncLoop.ts`) reste un simple appel à [`run_sync_with_progress`] avec
//! un rappel vide — comportement inchangé pour ce chemin.

use rusqlite::OptionalExtension;
use serde_json::Value;

use crate::classify::{self, ClassifierConfig};
use crate::controls;
use crate::engine::{self, OllamaClient};
use crate::error::{AppError, AppResult};
use crate::gmail_client::{GmailClient, HistoryOutcome};
use crate::ipc::types::{Classification, ConnectionStatus, SimulationProgress, SyncOutcome};
use crate::journal;
use crate::logging;
use crate::normalize::{self, NormalizedEmail};
use crate::oauth;
use crate::store::Store;

/// V1 : un seul compte Gmail par poste, toujours `id = 1` (même convention
/// que `simulation::SINGLE_ACCOUNT_ID` / `oauth::upsert_connected`).
const SINGLE_ACCOUNT_ID: i64 = 1;

/// Fenêtre de la resynchronisation de repli (AC-025) : jamais un
/// re-téléchargement complet de la boîte.
const RESYNC_WINDOW_DAYS: u32 = 30;
/// Borne technique Gmail (maximum par page de `users.messages.list`) — la
/// vraie borne produit est la fenêtre temporelle ci-dessus, pas un nombre de
/// mails.
const RESYNC_MAX_RESULTS: u32 = 500;

fn store_err(msg: &str) -> AppError {
    AppError::Store(msg.to_owned())
}

/// Vrai si l'erreur signale `invalid_grant` au refresh (`oauth::access_token`,
/// message contenant littéralement « invalid_grant », cf. `oauth::MSG_RECONNECT`) :
/// reconnexion nécessaire, distincte d'une panne réseau/config.
fn is_reconnect_error(e: &AppError) -> bool {
    matches!(e, AppError::OAuth(_)) && e.to_string().contains("invalid_grant")
}

// ---------------------------------------------------------------------------
// Compte (lecture/mise à jour, table LOT-04 : `status`, `history_id`)
// ---------------------------------------------------------------------------

struct AccountRow {
    status: String,
    history_id: Option<String>,
}

fn status_from_db(raw: &str) -> ConnectionStatus {
    match raw {
        "connected" => ConnectionStatus::Connected,
        "needs_reconnect" => ConnectionStatus::NeedsReconnect,
        _ => ConnectionStatus::Disconnected,
    }
}

fn read_account_row(store: &Store) -> AppResult<Option<AccountRow>> {
    store
        .conn()
        .query_row(
            "SELECT status, history_id FROM account WHERE id = ?1",
            rusqlite::params![SINGLE_ACCOUNT_ID],
            |r| {
                Ok(AccountRow {
                    status: r.get(0)?,
                    history_id: r.get(1)?,
                })
            },
        )
        .optional()
        .map_err(|_| store_err("Impossible de lire le compte connecté."))
}

fn update_history_id(store: &Store, history_id: &str) -> AppResult<()> {
    store
        .conn()
        .execute(
            "UPDATE account SET history_id = ?1, updated_at = strftime('%Y-%m-%dT%H:%M:%SZ', 'now')
             WHERE id = ?2",
            rusqlite::params![history_id, SINGLE_ACCOUNT_ID],
        )
        .map(|_| ())
        .map_err(|_| store_err("Impossible de mettre à jour l'historique Gmail."))
}

/// Résultat « rien à faire » (compte pas prêt, ou absent) : jamais d'appel
/// Gmail dans ce cas (AC-021).
fn idle_outcome(status: ConnectionStatus, history_id: Option<String>) -> SyncOutcome {
    SyncOutcome {
        new_count: 0,
        history_id: history_id.unwrap_or_default(),
        resynced_30d: false,
        account_status: status,
    }
}

// ---------------------------------------------------------------------------
// Contrat LOT-01 (appelé par `ipc`)
// ---------------------------------------------------------------------------

/// Lance une passe de synchronisation incrémentale (`history.list`), avec
/// repli sur une resynchronisation 30 jours si l'historique Gmail a expiré
/// (REQ-012 crit. 2). Assemble les dépendances de production (token LOT-12,
/// client Gmail, moteur LOT-07, `ClassifierConfig` chargé depuis la base) et
/// délègue à [`run_sync_with`] (testable sans Trousseau ni Gmail réels,
/// miroir de `simulation::run_mini_simulation`/`run_mini_simulation_with`).
///
/// Garde reconnexion (AC-021) : `oauth::access_token` échoue déjà par
/// construction si le compte n'est pas `connected` (il exige ce statut avant
/// toute tentative de refresh) ; un `invalid_grant` au refresh est traité
/// comme reconnexion plutôt que propagé. Dans les deux cas, **aucun** appel
/// Gmail n'a lieu : la résolution du token échoue avant que ce module ne
/// touche `gmail_client`.
/// Review LOT-V2-03e, M-01 : « Actualiser » (`refresh()` côté UI) et la
/// boucle de fond (`useSyncLoop.ts`) appellent la même commande `run_sync`,
/// sans coordination côté webview. Ce verrou de processus sérialise les
/// passes : un second appel **attend** la fin du premier (`lock().await`,
/// pas `try_lock`) puis s'exécute normalement — il relit alors le
/// `history_id` déjà avancé et ne trouve plus que les mails réellement
/// nouveaux (souvent aucun). Attendre plutôt qu'échouer évite d'introduire
/// une nouvelle variante d'erreur dans le contrat IPC figé et d'afficher une
/// erreur à l'utilisateur pour un simple recoupement avec le minuteur.
/// Même motif que `oauth::CONNECT_LOCK`.
static SYNC_LOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

/// Exécute `fut` sous [`SYNC_LOCK`] — point d'entrée testable de la garde
/// d'exclusion, sans Trousseau ni Gmail réels.
#[cfg(test)]
async fn with_sync_lock<T>(fut: impl std::future::Future<Output = T>) -> T {
    let _guard = SYNC_LOCK.lock().await;
    fut.await
}

pub async fn run_sync() -> AppResult<SyncOutcome> {
    run_sync_with_progress(|_| {}).await
}

/// Variante de [`run_sync`] avec rappel de progression (hotfix LOT-V2-03e) —
/// voir la doc de module. Utilisée par `ipc::run_sync` pour émettre
/// `SIMULATION_PROGRESS_EVENT` ; `run_sync()` ci-dessus lui délègue avec un
/// rappel vide (chemin silencieux de `useSyncLoop.ts`, inchangé).
pub async fn run_sync_with_progress(
    on_progress: impl Fn(SimulationProgress) + Send + Sync + 'static,
) -> AppResult<SyncOutcome> {
    // Review LOT-V2-03e, M-01 : une seule passe à la fois, quel que soit
    // l'appelant — voir [`SYNC_LOCK`].
    let _guard = SYNC_LOCK.lock().await;
    let mut store = Store::open_default()?;

    let token = match oauth::access_token().await {
        Ok(t) => t,
        Err(e) if is_reconnect_error(&e) => {
            let history_id = read_account_row(&store)?.and_then(|a| a.history_id);
            return Ok(idle_outcome(ConnectionStatus::NeedsReconnect, history_id));
        }
        Err(e) => return Err(e),
    };

    let gmail = GmailClient::from_env()?;
    let ollama = engine::start_default().await?;
    let cfg = ClassifierConfig::from_store(&store)?;

    run_sync_with(&token, &gmail, &ollama, &cfg, &mut store, &on_progress).await
}

// ---------------------------------------------------------------------------
// Cœur testable (dépendances injectées — mocks LOT-02 en test)
// ---------------------------------------------------------------------------

/// Cœur de la passe de synchronisation, dépendances déjà résolues. Relit le
/// compte en base (statut + `history_id`) **avant** tout appel Gmail : un
/// compte qui n'est pas `connected` renvoie `NeedsReconnect` sans toucher
/// `gmail`/`ollama` (AC-021 — testable en posant directement le statut en
/// base, sans flux OAuth réel).
pub async fn run_sync_with(
    access_token: &str,
    gmail: &GmailClient,
    ollama: &OllamaClient,
    cfg: &ClassifierConfig,
    store: &mut Store,
    on_progress: &(dyn Fn(SimulationProgress) + Send + Sync),
) -> AppResult<SyncOutcome> {
    let Some(account) = read_account_row(store)? else {
        return Ok(idle_outcome(ConnectionStatus::Disconnected, None));
    };
    let status = status_from_db(&account.status);
    if status != ConnectionStatus::Connected {
        return Ok(idle_outcome(status, account.history_id));
    }

    // AC-043 (Review M1, H-02) : pause globale, vérifiée **une seule fois,
    // avant tout appel Gmail** — jamais par mail à l'intérieur de la boucle.
    // Renvoyer `idle_outcome` ici, avant de calculer `new_history_id`, est ce
    // qui garantit que `history_id` ne bouge pas pendant la pause : voir la
    // doc de module pour le scénario de perte que ce correctif évite.
    if controls::is_paused(store)? {
        return Ok(idle_outcome(status, account.history_id));
    }

    let (candidate_ids, new_history_id, resynced_30d) =
        match account.history_id.filter(|h| !h.is_empty()) {
            Some(history_id) => match gmail.list_history(access_token, &history_id).await? {
                HistoryOutcome::Page(page) => (page.new_message_ids, page.history_id, false),
                HistoryOutcome::Expired => resync_30_days(access_token, gmail).await?,
            },
            None => resync_30_days(access_token, gmail).await?,
        };

    // Hotfix LOT-V2-03e : progression 0/total avant tout traitement — voir
    // la doc de module. `total` = nombre de candidats de CETTE passe (presque
    // toujours petit, souvent 0 : « Aucun nouveau mail » côté UI).
    let total = candidate_ids.len() as u32;
    on_progress(SimulationProgress {
        processed: 0,
        total,
    });

    let mut new_count = 0u32;
    for (index, gmail_id) in candidate_ids.into_iter().enumerate() {
        // Review M1, M-01 : un candidat déjà classé pour ce compte (retry
        // après un échec en cours de boucle précédente, `history_id` pas
        // encore avancé) est sauté avant tout appel réseau — ni reclassifié,
        // ni rejournalisé. Compte quand même comme « traité » pour la
        // progression (hotfix LOT-V2-03e) : ce candidat a bien été examiné.
        if already_classified(store, &gmail_id)? {
            on_progress(SimulationProgress {
                processed: index as u32 + 1,
                total,
            });
            continue;
        }

        let message = gmail.get_message(access_token, &gmail_id).await?;
        let raw = normalize::from_gmail_message(&message);

        // AC-044 : expéditeur exclu — vérifiée par mail (après lecture du
        // message, seule façon de connaître l'expéditeur réel).
        if controls::is_excluded(store, &raw.from)? {
            on_progress(SimulationProgress {
                processed: index as u32 + 1,
                total,
            });
            continue;
        }

        let normalized = normalize::normalize(&raw);
        let block = normalized.to_prompt_block();

        let outcome = classify::classify(ollama, cfg, &gmail_id, &block).await?;

        persist_new_mail(
            store,
            &gmail_id,
            &message,
            &normalized,
            &outcome.classification,
        )?;
        // AC-041 : journal des actions internes de tri. `target` est
        // l'identifiant **opaque** du mail (`logging::opaque_id`), jamais
        // l'id Gmail brut — contrat documenté par `crate::journal` et
        // couvert par `tests/m1_journal_opaque_target.rs` (QA, LOT-23.13) :
        // avant ce correctif, l'id Gmail brut fuitait dans le journal
        // (persisté et réaffiché tel quel par l'écran Journal).
        //
        // Review LOT-V2-03e, M-01 : `record_once` (insertion atomique « si
        // absente ») plutôt que `record` — filet contre le TOCTOU de
        // `already_classified` si deux passes se recoupaient malgré
        // `SYNC_LOCK` (ex. deux processus sur la même base).
        journal::record_once(store, "classer", &logging::opaque_id(&gmail_id).to_string())?;

        new_count += 1;
        on_progress(SimulationProgress {
            processed: index as u32 + 1,
            total,
        });
    }

    update_history_id(store, &new_history_id)?;

    Ok(SyncOutcome {
        new_count,
        history_id: new_history_id,
        resynced_30d,
        account_status: ConnectionStatus::Connected,
    })
}

/// Repli AC-025 : historique absent ou expiré (HTTP 404) → resynchronisation
/// bornée à [`RESYNC_WINDOW_DAYS`] jours, jamais un re-téléchargement complet
/// de la boîte. Le `historyId` de référence pour la prochaine passe
/// incrémentale est relu via `users.getProfile` (seule route qui l'expose ;
/// `users.messages.list` n'en renvoie aucun).
async fn resync_30_days(
    access_token: &str,
    gmail: &GmailClient,
) -> AppResult<(Vec<String>, String, bool)> {
    let ids = gmail
        .list_message_ids_newer_than_days(access_token, RESYNC_MAX_RESULTS, RESYNC_WINDOW_DAYS)
        .await?;
    let profile = gmail.get_profile(access_token).await?;
    let history_id = profile.history_id.ok_or_else(|| {
        AppError::Gmail("Gmail n'a pas renvoyé d'historique de référence.".into())
    })?;
    Ok((ids, history_id, true))
}

/// Review M1, M-01 : vrai si `gmail_id` a déjà une ligne `classification`
/// pour ce compte — preuve qu'une passe précédente l'a déjà traité avec
/// succès (persisté **et** journalisé). Vérifié avant tout appel réseau pour
/// qu'un retry après échec partiel (voir doc de module) ne reclassifie ni ne
/// rejournalise un mail déjà classé.
fn already_classified(store: &Store, gmail_id: &str) -> AppResult<bool> {
    let count: i64 = store
        .conn()
        .query_row(
            "SELECT COUNT(*) FROM classification c
             JOIN email_meta em ON em.id = c.email_meta_id
             WHERE em.account_id = ?1 AND em.gmail_id = ?2",
            rusqlite::params![SINGLE_ACCOUNT_ID, gmail_id],
            |r| r.get(0),
        )
        .map_err(|_| store_err("Impossible de vérifier si le mail est déjà classé."))?;
    Ok(count > 0)
}

// ---------------------------------------------------------------------------
// Persistance (LOT-04) — même upsert qu'en simulation (une transaction par
// mail, jamais de ligne orpheline). Dupliqué plutôt que partagé : la
// fonction équivalente de `simulation.rs` est privée et ce fichier est figé.
// ---------------------------------------------------------------------------

fn internal_date_epoch_secs(message: &Value) -> i64 {
    message
        .get("internalDate")
        .and_then(Value::as_str)
        .and_then(|s| s.parse::<i64>().ok())
        .map(|ms| ms / 1000)
        .unwrap_or(0)
}

fn size_estimate_bytes(message: &Value) -> i64 {
    message
        .get("sizeEstimate")
        .and_then(Value::as_i64)
        .filter(|n| *n >= 0)
        .unwrap_or(0)
}

fn attachments_json(normalized: &NormalizedEmail) -> String {
    let list: Vec<Value> = normalized
        .attachments
        .iter()
        .map(|a| serde_json::json!({ "name": a.filename, "mime": a.mime_type }))
        .collect();
    serde_json::to_string(&list).unwrap_or_else(|_| "[]".to_owned())
}

fn persist_err() -> AppError {
    AppError::Store("Impossible d'enregistrer les résultats de la synchronisation.".into())
}

/// Insère ou met à jour (`account_id, gmail_id` déjà vu ⇒ rafraîchi, pas
/// dupliqué) `email_meta` **et** `classification` dans une unique
/// transaction.
fn persist_new_mail(
    store: &mut Store,
    gmail_id: &str,
    message: &Value,
    normalized: &NormalizedEmail,
    classification: &Classification,
) -> AppResult<()> {
    let received_epoch = internal_date_epoch_secs(message);
    let size_bytes = size_estimate_bytes(message);
    let attachments = attachments_json(normalized);
    let actions_json =
        serde_json::to_string(&classification.actions).unwrap_or_else(|_| "[]".to_owned());
    let category = classify::category_str(classification.category);

    let tx = store.conn_mut().transaction().map_err(|_| persist_err())?;

    tx.execute(
        "INSERT INTO email_meta
             (account_id, gmail_id, sender, subject, received_at, size_bytes, attachments, processed_at)
         VALUES (?1, ?2, ?3, ?4, strftime('%Y-%m-%dT%H:%M:%SZ', ?5, 'unixepoch'), ?6, ?7,
                 strftime('%Y-%m-%dT%H:%M:%SZ', 'now'))
         ON CONFLICT(account_id, gmail_id) DO UPDATE SET
             sender = excluded.sender,
             subject = excluded.subject,
             received_at = excluded.received_at,
             size_bytes = excluded.size_bytes,
             attachments = excluded.attachments,
             processed_at = excluded.processed_at",
        rusqlite::params![
            SINGLE_ACCOUNT_ID,
            gmail_id,
            normalized.from,
            normalized.subject,
            received_epoch,
            size_bytes,
            attachments,
        ],
    )
    .map_err(|_| persist_err())?;

    let email_meta_id: i64 = tx
        .query_row(
            "SELECT id FROM email_meta WHERE account_id = ?1 AND gmail_id = ?2",
            rusqlite::params![SINGLE_ACCOUNT_ID, gmail_id],
            |r| r.get(0),
        )
        .map_err(|_| persist_err())?;

    tx.execute(
        "INSERT INTO classification
             (email_meta_id, category, confidence, summary, actions, needs_reply, classified_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, strftime('%Y-%m-%dT%H:%M:%SZ', 'now'))
         ON CONFLICT(email_meta_id) DO UPDATE SET
             category = excluded.category,
             confidence = excluded.confidence,
             summary = excluded.summary,
             actions = excluded.actions,
             needs_reply = excluded.needs_reply,
             classified_at = excluded.classified_at",
        rusqlite::params![
            email_meta_id,
            category,
            f64::from(classification.confidence),
            classification.summary,
            actions_json,
            classification.needs_reply,
        ],
    )
    .map_err(|_| persist_err())?;

    tx.commit().map_err(|_| persist_err())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::keychain::MemorySecretStore;

    fn open_store() -> (tempfile::TempDir, Store) {
        let dir = tempfile::TempDir::new().unwrap();
        let path = dir.path().join("data").join("sync-test.db");
        let secrets = MemorySecretStore::new();
        let store = Store::open_with(&path, &secrets).unwrap();
        (dir, store)
    }

    fn seed_account(store: &Store, status: &str, history_id: Option<&str>) {
        store
            .conn()
            .execute(
                "INSERT INTO account (id, email, status, history_id, created_at, updated_at)
                 VALUES (1, 'a@b.fr', ?1, ?2, '2026-10-05T00:00:00Z', '2026-10-05T00:00:00Z')",
                rusqlite::params![status, history_id],
            )
            .unwrap();
    }

    fn ollama_at(base: &str) -> OllamaClient {
        OllamaClient::new(base).unwrap()
    }

    #[test]
    fn is_reconnect_error_detecte_invalid_grant_pas_les_autres_erreurs_oauth() {
        assert!(is_reconnect_error(&AppError::OAuth(
            "Accès Gmail expiré ou révoqué (invalid_grant) : reconnectez votre boîte.".into()
        )));
        assert!(!is_reconnect_error(&AppError::OAuth(
            "Impossible de joindre Google. Vérifiez la connexion Internet.".into()
        )));
        assert!(!is_reconnect_error(&AppError::Gmail(
            "invalid_grant".into()
        )));
    }

    #[test]
    fn status_from_db_mappe_les_trois_valeurs_du_schema() {
        assert_eq!(status_from_db("connected"), ConnectionStatus::Connected);
        assert_eq!(
            status_from_db("needs_reconnect"),
            ConnectionStatus::NeedsReconnect
        );
        assert_eq!(
            status_from_db("disconnected"),
            ConnectionStatus::Disconnected
        );
    }

    // -------------------------------------------------------------------
    // Mock HTTP minimal, auto-contenu (même contrainte que
    // `simulation.rs::tests::f19_progress_mock` : les mocks LOT-02 de
    // `tests/support/` sont inatteignables depuis un test unitaire de
    // `src/`). Les réponses sont fixes par scénario, jamais calculées à
    // partir de la requête reçue : ce fichier ne modifie pas
    // `tests/support/mock_gmail.rs` (partagé par les 17 sous-lots M1 en
    // parallèle) et n'a donc pas besoin d'y faire correspondre un
    // comportement — seul le résultat observable côté `run_sync_with`
    // compte ici.
    // -------------------------------------------------------------------
    mod sync_mock {
        use std::collections::HashMap;
        use std::io::{Read, Write};
        use std::net::{SocketAddr, TcpListener, TcpStream};
        use std::sync::{Arc, Mutex};
        use std::time::Duration;

        #[derive(Clone, Default)]
        pub struct Scenario {
            pub history_expired: bool,
            pub history_added_ids: Vec<String>,
            pub history_id_after: String,
            pub resync_ids: Vec<String>,
            pub profile_history_id: String,
            pub senders: HashMap<String, String>,
        }

        fn read_request(stream: &mut TcpStream) -> (String, String) {
            let mut buf = Vec::with_capacity(1024);
            let mut chunk = [0u8; 1024];
            let header_end = loop {
                let n = stream.read(&mut chunk).unwrap_or(0);
                if n == 0 {
                    break buf.len();
                }
                buf.extend_from_slice(&chunk[..n]);
                if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                    break pos;
                }
            };
            let head = String::from_utf8_lossy(&buf[..header_end.min(buf.len())]).to_string();
            let mut lines = head.split("\r\n");
            let request_line = lines.next().unwrap_or_default();
            let mut parts = request_line.split_whitespace();
            let method = parts.next().unwrap_or_default().to_string();
            let path = parts.next().unwrap_or_default().to_string();
            let mut content_length = 0usize;
            for line in lines {
                if let Some((name, value)) = line.split_once(':') {
                    if name.trim().eq_ignore_ascii_case("content-length") {
                        content_length = value.trim().parse().unwrap_or(0);
                    }
                }
            }
            let already_read = buf.len().saturating_sub(header_end + 4);
            if already_read < content_length {
                let remaining = content_length - already_read;
                let mut rest = vec![0u8; remaining];
                let _ = stream.read_exact(&mut rest);
            }
            (method, path)
        }

        fn write_json(stream: &mut TcpStream, status: u16, body: &serde_json::Value) {
            let bytes = serde_json::to_vec(body).unwrap_or_default();
            let mut head = format!("HTTP/1.1 {status} x\r\n").into_bytes();
            head.extend_from_slice(
                format!(
                    "Content-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    bytes.len()
                )
                .as_bytes(),
            );
            let _ = stream.write_all(&head);
            let _ = stream.write_all(&bytes);
            let _ = stream.flush();
            let _ = stream.shutdown(std::net::Shutdown::Both);
        }

        fn valid_classification_content() -> String {
            serde_json::json!({
                "category": "info",
                "confidence": 0.9,
                "summary": "Résumé de test.",
                "actions": [],
                "needs_reply": false,
            })
            .to_string()
        }

        fn respond(stream: &mut TcpStream, method: &str, raw_path: &str, scenario: &Scenario) {
            let path = raw_path.split('?').next().unwrap_or(raw_path);
            match (method, path) {
                ("GET", "/gmail/v1/users/me/profile") => {
                    write_json(
                        stream,
                        200,
                        &serde_json::json!({
                            "emailAddress": "alice@example.com",
                            "historyId": scenario.profile_history_id,
                        }),
                    );
                }
                ("GET", "/gmail/v1/users/me/history") => {
                    if scenario.history_expired {
                        write_json(stream, 404, &serde_json::json!({ "error": "not found" }));
                    } else {
                        let messages_added: Vec<serde_json::Value> = scenario
                            .history_added_ids
                            .iter()
                            .map(|id| serde_json::json!({ "message": { "id": id } }))
                            .collect();
                        write_json(
                            stream,
                            200,
                            &serde_json::json!({
                                "history": [{ "messagesAdded": messages_added }],
                                "historyId": scenario.history_id_after,
                            }),
                        );
                    }
                }
                ("GET", "/gmail/v1/users/me/messages") => {
                    let messages: Vec<serde_json::Value> = scenario
                        .resync_ids
                        .iter()
                        .map(|id| serde_json::json!({ "id": id }))
                        .collect();
                    write_json(stream, 200, &serde_json::json!({ "messages": messages }));
                }
                ("POST", "/api/chat") => {
                    write_json(
                        stream,
                        200,
                        &serde_json::json!({
                            "model": "locamail",
                            "message": { "role": "assistant", "content": valid_classification_content() },
                            "done": true,
                        }),
                    );
                }
                ("GET", p) if p.starts_with("/gmail/v1/users/me/messages/") => {
                    let id = p.trim_start_matches("/gmail/v1/users/me/messages/");
                    let from = scenario
                        .senders
                        .get(id)
                        .cloned()
                        .unwrap_or_else(|| "a@b.fr".to_string());
                    write_json(
                        stream,
                        200,
                        &serde_json::json!({
                            "payload": {
                                "headers": [
                                    { "name": "Subject", "value": "Test" },
                                    { "name": "From", "value": from }
                                ]
                            }
                        }),
                    );
                }
                _ => write_json(stream, 404, &serde_json::json!({ "error": "not found" })),
            }
        }

        pub struct SyncMock {
            addr: SocketAddr,
            requests: Arc<Mutex<Vec<(String, String)>>>,
        }

        impl SyncMock {
            /// Démarre le mock et traite jusqu'à `max_requests` requêtes
            /// (borne large plutôt qu'un compte exact : chaque scénario
            /// n'utilise pas toutes les routes), puis le thread s'arrête
            /// (ou reste bloqué sur `accept()` si moins de requêtes
            /// arrivent — inoffensif, réclamé à la fin du process de test).
            pub fn start(scenario: Scenario, max_requests: usize) -> Self {
                let listener = TcpListener::bind("127.0.0.1:0").expect("bind mock sync");
                let addr = listener.local_addr().expect("adresse mock sync");
                let requests = Arc::new(Mutex::new(Vec::new()));
                let requests_handler = Arc::clone(&requests);
                std::thread::spawn(move || {
                    for _ in 0..max_requests {
                        let Ok((mut stream, _)) = listener.accept() else {
                            break;
                        };
                        let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
                        let (method, path) = read_request(&mut stream);
                        requests_handler
                            .lock()
                            .unwrap()
                            .push((method.clone(), path.clone()));
                        respond(&mut stream, &method, &path, &scenario);
                    }
                });
                Self { addr, requests }
            }

            pub fn base_url(&self) -> String {
                format!("http://{}", self.addr)
            }

            pub fn requests(&self) -> Vec<(String, String)> {
                self.requests.lock().unwrap().clone()
            }
        }
    }

    use sync_mock::{Scenario, SyncMock};

    /// AC-024 : `history_id` connu, non expiré → seuls les `messagesAdded`
    /// renvoyés par `history.list` sont classés/persistés, et le listing
    /// complet (`users.messages.list`) n'est **jamais** appelé (pas de
    /// re-téléchargement complet).
    #[tokio::test]
    async fn sync_classe_uniquement_les_messages_du_history_list_ac024() {
        let scenario = Scenario {
            history_added_ids: vec!["m2".into()],
            history_id_after: "20002".into(),
            senders: std::collections::HashMap::from([(
                "m2".into(),
                "nouveau@expediteur.fr".into(),
            )]),
            ..Default::default()
        };
        // history.list + messages.get(m2) + chat(m2) = 3 requêtes.
        let mock = SyncMock::start(scenario, 3);
        let base = mock.base_url();
        let gmail = GmailClient::new(base.clone()).unwrap();
        let ollama = ollama_at(&base);
        let cfg = ClassifierConfig::default();

        let (_dir, mut store) = open_store();
        seed_account(&store, "connected", Some("10001"));

        let outcome = run_sync_with("token", &gmail, &ollama, &cfg, &mut store, &|_| ())
            .await
            .unwrap();

        assert_eq!(outcome.new_count, 1);
        assert_eq!(outcome.history_id, "20002");
        assert!(!outcome.resynced_30d);
        assert_eq!(outcome.account_status, ConnectionStatus::Connected);
        assert!(
            mock.requests()
                .iter()
                .all(|(_, p)| !p.starts_with("/gmail/v1/users/me/messages?")
                    && p != "/gmail/v1/users/me/messages"),
            "aucun listing complet ne doit être appelé quand l'historique est connu : {:?}",
            mock.requests()
        );

        let persisted: i64 = store
            .conn()
            .query_row(
                "SELECT count(*) FROM email_meta WHERE gmail_id = 'm2'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(persisted, 1, "le mail du history.list doit être persisté");

        let sender: String = store
            .conn()
            .query_row(
                "SELECT sender FROM email_meta WHERE gmail_id = 'm2'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(
            sender, "nouveau@expediteur.fr",
            "preuve que `controls::is_excluded` reçoit bien l'expéditeur du mail (aucune \
             exclusion n'est seedée ici, donc le mail n'est pas sauté ; la preuve positive du \
             saut vit dans `tests/m1_sync_controls.rs::sync_expediteur_exclu_n_est_pas_traite_ac044`)"
        );

        let new_history_id: Option<String> = store
            .conn()
            .query_row("SELECT history_id FROM account WHERE id = 1", [], |r| {
                r.get(0)
            })
            .unwrap();
        assert_eq!(new_history_id, Some("20002".to_string()));
    }

    /// AC-025 : historique expiré (404) → resynchronisation bornée à 30
    /// jours (`messages.list`), jamais `history.list` à nouveau ni un
    /// listing sans filtre temporel. Le nouveau `historyId` de référence
    /// vient de `users.getProfile`.
    #[tokio::test]
    async fn sync_resynchronise_30_jours_si_historique_expire_ac025() {
        let scenario = Scenario {
            history_expired: true,
            resync_ids: vec!["r1".into()],
            profile_history_id: "30003".into(),
            ..Default::default()
        };
        // history.list(404) + messages.list + profile + messages.get(r1) + chat = 5.
        let mock = SyncMock::start(scenario, 5);
        let base = mock.base_url();
        let gmail = GmailClient::new(base.clone()).unwrap();
        let ollama = ollama_at(&base);
        let cfg = ClassifierConfig::default();

        let (_dir, mut store) = open_store();
        seed_account(&store, "connected", Some("expired-ref"));

        let outcome = run_sync_with("token", &gmail, &ollama, &cfg, &mut store, &|_| ())
            .await
            .unwrap();

        assert!(outcome.resynced_30d);
        assert_eq!(outcome.new_count, 1);
        assert_eq!(outcome.history_id, "30003");
        assert_eq!(outcome.account_status, ConnectionStatus::Connected);
    }

    /// `history_id` jamais encore renseigné (première passe) : même repli
    /// que l'historique expiré, mais `history.list` n'est **pas** appelé du
    /// tout (rien à passer en `startHistoryId`).
    #[tokio::test]
    async fn sync_sans_history_id_declenche_directement_une_resynchronisation_30j() {
        let scenario = Scenario {
            resync_ids: vec!["r9".into()],
            profile_history_id: "40004".into(),
            ..Default::default()
        };
        // messages.list + profile + messages.get(r9) + chat = 4 (pas de history.list).
        let mock = SyncMock::start(scenario, 4);
        let base = mock.base_url();
        let gmail = GmailClient::new(base.clone()).unwrap();
        let ollama = ollama_at(&base);
        let cfg = ClassifierConfig::default();

        let (_dir, mut store) = open_store();
        seed_account(&store, "connected", None);

        let outcome = run_sync_with("token", &gmail, &ollama, &cfg, &mut store, &|_| ())
            .await
            .unwrap();

        assert!(outcome.resynced_30d);
        assert_eq!(outcome.history_id, "40004");
        assert!(
            mock.requests()
                .iter()
                .all(|(_, p)| p != "/gmail/v1/users/me/history"),
            "history.list ne doit pas être appelé sans history_id de départ : {:?}",
            mock.requests()
        );
    }

    /// AC-021 : compte qui n'est pas `connected` → aucun appel Gmail, quel
    /// que soit le mock pointé (lu directement en base, sans flux OAuth réel
    /// — le cas « `invalid_grant` au refresh » est, lui, entièrement délégué
    /// à `oauth::access_token`/`access_token_in`, déjà éprouvé de bout en
    /// bout par `tests/oauth.rs` et `tests/simulation.rs`
    /// `refresh_invalid_grant_marque_needs_reconnect_avant_tout_appel_gmail` ;
    /// `run_sync()` appelle `oauth::access_token()` avant tout, exactement
    /// comme `simulation::run_mini_simulation()`).
    #[tokio::test]
    async fn sync_needs_reconnect_aucun_appel_gmail_ac021() {
        let mock = SyncMock::start(Scenario::default(), 1);
        let base = mock.base_url();
        let gmail = GmailClient::new(base.clone()).unwrap();
        let ollama = ollama_at(&base);
        let cfg = ClassifierConfig::default();

        let (_dir, mut store) = open_store();
        seed_account(&store, "needs_reconnect", Some("9999"));

        let outcome = run_sync_with("token", &gmail, &ollama, &cfg, &mut store, &|_| ())
            .await
            .unwrap();

        assert_eq!(outcome.new_count, 0);
        assert_eq!(outcome.account_status, ConnectionStatus::NeedsReconnect);
        assert_eq!(outcome.history_id, "9999");
        assert!(
            mock.requests().is_empty(),
            "aucun appel Gmail ne doit avoir lieu quand le compte exige une reconnexion : {:?}",
            mock.requests()
        );
    }

    /// Compte absent de la base (jamais connecté) : même garantie, sans
    /// panique sur l'absence de ligne `account`.
    #[tokio::test]
    async fn sync_sans_compte_renvoie_disconnected_sans_appel_gmail() {
        let mock = SyncMock::start(Scenario::default(), 1);
        let base = mock.base_url();
        let gmail = GmailClient::new(base.clone()).unwrap();
        let ollama = ollama_at(&base);
        let cfg = ClassifierConfig::default();

        let (_dir, mut store) = open_store();

        let outcome = run_sync_with("token", &gmail, &ollama, &cfg, &mut store, &|_| ())
            .await
            .unwrap();

        assert_eq!(outcome.account_status, ConnectionStatus::Disconnected);
        assert_eq!(outcome.new_count, 0);
        assert!(mock.requests().is_empty());
    }

    /// Review M1, H-01 : une passe de sync qui classe 50 mails (tâche de
    /// fond, jamais déclenchée explicitement par l'utilisateur) ne doit
    /// **jamais** faire progresser le compteur consulté par
    /// `write_gate::confirm_simulation` — seul
    /// `simulation::run_mini_simulation_with` l'écrit, à la fin d'un run
    /// réussi. Avant ce correctif, `write_gate::current_simulation_count`
    /// recomptait `classification` sans distinguer l'origine des lignes :
    /// cette même table que `persist_new_mail` alimente ici.
    #[tokio::test]
    async fn sync_de_50_mails_ne_fait_jamais_progresser_le_compteur_de_simulation_h01() {
        let ids: Vec<String> = (1..=50).map(|i| format!("sg{i}")).collect();
        let scenario = Scenario {
            resync_ids: ids.clone(),
            profile_history_id: "99999".into(),
            ..Default::default()
        };
        // messages.list + profile + 50 × (messages.get + chat).
        let mock = SyncMock::start(scenario, 2 + 2 * ids.len());
        let base = mock.base_url();
        let gmail = GmailClient::new(base.clone()).unwrap();
        let ollama = ollama_at(&base);
        let cfg = ClassifierConfig::default();

        let (_dir, mut store) = open_store();
        seed_account(&store, "connected", None);

        let outcome = run_sync_with("token", &gmail, &ollama, &cfg, &mut store, &|_| ())
            .await
            .unwrap();
        assert_eq!(
            outcome.new_count, 50,
            "précondition : la sync a bien classé 50 mails"
        );

        let count = crate::write_gate::simulation_run_count(&store).unwrap();
        assert_eq!(
            count, 0,
            "le compteur de simulation ne doit jamais progresser via la synchronisation de \
             fond (Review M1, H-01)"
        );
        assert!(
            crate::write_gate::confirm_simulation_with(&store, count).is_err(),
            "50 mails classés par la sync ne doivent jamais suffire à valider confirm_simulation"
        );
    }

    fn seed_classified_mail(store: &Store, gmail_id: &str) {
        store
            .conn()
            .execute_batch(&format!(
                "INSERT INTO email_meta
                     (account_id, gmail_id, sender, subject, received_at, size_bytes, processed_at)
                   VALUES (1, '{gmail_id}', 'a@b.fr', 'Test', '2026-10-01T00:00:00Z', 10,
                           '2026-10-01T00:00:00Z');
                 INSERT INTO classification
                     (email_meta_id, category, confidence, summary, needs_reply, classified_at)
                   VALUES ((SELECT id FROM email_meta WHERE gmail_id = '{gmail_id}'), 'info', 0.9,
                           'r', 0, '2026-10-01T00:00:00Z');"
            ))
            .unwrap();
    }

    /// Review M1, M-01 : un mail déjà classé pour ce compte (simulant une
    /// passe précédente interrompue après l'avoir persisté/journalisé, mais
    /// avant `update_history_id` — `history_id` repart donc du même point et
    /// `history.list` le renvoie à nouveau) n'est ni reclassifié ni
    /// rejournalisé ; seul le mail réellement nouveau l'est.
    #[tokio::test]
    async fn sync_mail_deja_classe_n_est_pas_reclasse_ni_rejournalise() {
        let scenario = Scenario {
            history_added_ids: vec!["m10".into(), "m11".into()],
            history_id_after: "60002".into(),
            ..Default::default()
        };
        // history.list + messages.get(m11) + chat(m11) = 3 : m10 est sauté
        // avant tout appel réseau, jamais relu.
        let mock = SyncMock::start(scenario, 3);
        let base = mock.base_url();
        let gmail = GmailClient::new(base.clone()).unwrap();
        let ollama = ollama_at(&base);
        let cfg = ClassifierConfig::default();

        let (_dir, mut store) = open_store();
        seed_account(&store, "connected", Some("60001"));
        seed_classified_mail(&store, "m10");
        journal::record(
            &mut store,
            "classer",
            &logging::opaque_id("m10").to_string(),
        )
        .unwrap();

        let outcome = run_sync_with("token", &gmail, &ollama, &cfg, &mut store, &|_| ())
            .await
            .unwrap();

        assert_eq!(
            outcome.new_count, 1,
            "seul m11 doit être compté comme nouveau, m10 est déjà classé"
        );
        assert!(
            mock.requests()
                .iter()
                .all(|(_, p)| p != "/gmail/v1/users/me/messages/m10"),
            "m10 déjà classé ne doit jamais être relu : {:?}",
            mock.requests()
        );

        let classer_entries_m10 = journal::list_from(&store)
            .unwrap()
            .into_iter()
            .filter(|e| e.action == "classer" && e.target == logging::opaque_id("m10").to_string())
            .count();
        assert_eq!(
            classer_entries_m10, 1,
            "aucune entrée dupliquée pour m10 malgré le nouveau passage sur la boucle"
        );
    }

    /// Review LOT-V2-03e, M-01 : TOCTOU simulé — une passe concurrente a
    /// déjà journalisé `classer` pour m11 sans que la classification soit
    /// encore visible ici (`already_classified` lu « non classé »). Cette
    /// passe classe m11 mais ne rejournalise pas : une seule entrée.
    #[tokio::test]
    async fn sync_concurrente_ne_rejournalise_pas_un_mail_deja_journalise() {
        let scenario = Scenario {
            history_added_ids: vec!["m11".into()],
            history_id_after: "60002".into(),
            ..Default::default()
        };
        // history.list + messages.get(m11) + chat(m11) = 3.
        let mock = SyncMock::start(scenario, 3);
        let base = mock.base_url();
        let gmail = GmailClient::new(base.clone()).unwrap();
        let ollama = ollama_at(&base);
        let cfg = ClassifierConfig::default();

        let (_dir, mut store) = open_store();
        seed_account(&store, "connected", Some("60001"));
        let target = logging::opaque_id("m11").to_string();
        journal::record(&mut store, "classer", &target).unwrap();

        let outcome = run_sync_with("token", &gmail, &ollama, &cfg, &mut store, &|_| ())
            .await
            .unwrap();
        assert_eq!(outcome.new_count, 1);

        let classer_m11 = journal::list_from(&store)
            .unwrap()
            .into_iter()
            .filter(|e| e.action == "classer" && e.target == target)
            .count();
        assert_eq!(
            classer_m11, 1,
            "le journal ne doit jamais être dupliqué pour m11"
        );
    }

    /// Review LOT-V2-03e, M-01 : deux passes lancées en même temps sous
    /// [`SYNC_LOCK`] ne se recoupent jamais — la seconde attend la fin de la
    /// première (aucune n'échoue).
    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn sync_lock_serialise_deux_passes_concurrentes() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        use std::sync::Arc;

        let running = Arc::new(AtomicUsize::new(0));
        let max_seen = Arc::new(AtomicUsize::new(0));
        let pass = |running: Arc<AtomicUsize>, max_seen: Arc<AtomicUsize>| async move {
            with_sync_lock(async {
                let now = running.fetch_add(1, Ordering::SeqCst) + 1;
                max_seen.fetch_max(now, Ordering::SeqCst);
                tokio::time::sleep(std::time::Duration::from_millis(50)).await;
                running.fetch_sub(1, Ordering::SeqCst);
            })
            .await
        };

        let a = tokio::spawn(pass(running.clone(), max_seen.clone()));
        let b = tokio::spawn(pass(running.clone(), max_seen.clone()));
        a.await.unwrap();
        b.await.unwrap();

        assert_eq!(
            max_seen.load(Ordering::SeqCst),
            1,
            "deux passes run_sync ne doivent jamais s'exécuter en même temps"
        );
    }

    /// Hotfix LOT-V2-03e : `on_progress` est appelé une fois 0/total avant
    /// tout traitement, puis une fois par candidat après traitement complet
    /// (persisté ou sauté), jusqu'à total/total — même contrat que
    /// `simulation::run_mini_simulation_with` (F19), réutilisé ici pour que
    /// le bouton « Actualiser » affiche une progression réelle.
    #[tokio::test]
    async fn sync_emet_une_progression_croissante_de_0_a_total() {
        let scenario = Scenario {
            history_added_ids: vec!["p1".into(), "p2".into()],
            history_id_after: "70002".into(),
            ..Default::default()
        };
        // history.list + 2 × (messages.get + chat) = 5.
        let mock = SyncMock::start(scenario, 5);
        let base = mock.base_url();
        let gmail = GmailClient::new(base.clone()).unwrap();
        let ollama = ollama_at(&base);
        let cfg = ClassifierConfig::default();

        let (_dir, mut store) = open_store();
        seed_account(&store, "connected", Some("70001"));

        let seen = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let seen_clone = std::sync::Arc::clone(&seen);
        let on_progress = move |p: SimulationProgress| seen_clone.lock().unwrap().push(p);

        let outcome = run_sync_with("token", &gmail, &ollama, &cfg, &mut store, &on_progress)
            .await
            .unwrap();
        assert_eq!(outcome.new_count, 2);

        let seen = seen.lock().unwrap();
        let expected: Vec<SimulationProgress> = (0..=2u32)
            .map(|processed| SimulationProgress {
                processed,
                total: 2,
            })
            .collect();
        assert_eq!(
            *seen, expected,
            "la progression doit croître de 0 à total, un pas par candidat traité"
        );
    }

    /// Hotfix LOT-V2-03e : aucun candidat (cas le plus fréquent d'un clic
    /// « Actualiser » — rien de nouveau depuis la dernière passe) → un seul
    /// événement 0/0, jamais d'appel Gmail au-delà de `history.list` ni de
    /// blocage en attente d'un événement qui ne viendrait jamais.
    #[tokio::test]
    async fn sync_sans_candidat_emet_une_seule_progression_0_0() {
        let scenario = Scenario {
            history_added_ids: vec![],
            history_id_after: "80002".into(),
            ..Default::default()
        };
        // history.list seul.
        let mock = SyncMock::start(scenario, 1);
        let base = mock.base_url();
        let gmail = GmailClient::new(base.clone()).unwrap();
        let ollama = ollama_at(&base);
        let cfg = ClassifierConfig::default();

        let (_dir, mut store) = open_store();
        seed_account(&store, "connected", Some("80001"));

        let seen = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let seen_clone = std::sync::Arc::clone(&seen);
        let on_progress = move |p: SimulationProgress| seen_clone.lock().unwrap().push(p);

        let outcome = run_sync_with("token", &gmail, &ollama, &cfg, &mut store, &on_progress)
            .await
            .unwrap();
        assert_eq!(outcome.new_count, 0);

        let seen = seen.lock().unwrap();
        assert_eq!(
            *seen,
            vec![SimulationProgress {
                processed: 0,
                total: 0
            }]
        );
    }
}
