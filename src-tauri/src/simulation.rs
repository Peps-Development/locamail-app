//! Mini-simulation M0 (lecture seule) — REQ-013. Propriétaire : LOT-17.
//!
//! `run_mini_simulation` : récupère jusqu'à [`MAX_MESSAGES`] mails via
//! [`crate::gmail_client`] (lecture seule uniquement), normalise (LOT-15),
//! classe (LOT-16), persiste `email_meta` + `classification` (LOT-04) et
//! renvoie `SimulationResult { count, items, gmail_writes: 0 }`.
//! `gmail_writes` vaut **toujours** 0 : c'est une constante du contrat, pas
//! un compteur — aucune route d'écriture n'existe dans `gmail_client`
//! (REQ-013 crit. 2).
//!
//! `get_classifications` relit les classifications déjà persistées (base
//! locale), sans appel réseau.
//!
//! ## Progression F19 (M1, décision utilisateur 2026-10-01)
//! `run_mini_simulation_with` reçoit un rappel `on_progress` appelé une fois
//! avant la boucle (`{processed: 0, total}`) puis une fois après chaque mail
//! **persisté avec succès** (`processed` croissant jusqu'à `total`). Le mail
//! en échec (suivi F12 ci-dessous) n'incrémente pas `processed` : il n'a pas
//! été « traité » au sens du contrat. `run_mini_simulation` (fonction appelée
//! par l'IPC) construit le rappel de production ; `ipc::run_mini_simulation`
//! le relie à l'événement `simulation://progress`.
//!
//! ## Suivi F12 — moteur d'inférence injoignable en cours de simulation
//! **Décision : conserver et rapporter, jamais tout annuler.** Chaque mail
//! est normalisé, classé puis persisté indépendamment des autres, dans sa
//! propre transaction SQLite (`email_meta` + `classification` validées
//! ensemble ou pas du tout — jamais l'un sans l'autre). Si l'appel au moteur
//! échoue pour un mail (moteur non démarré, injoignable, ou panne réseau
//! locale — cf. `classify::classify`, qui propage cette erreur telle quelle
//! et la distingue déjà d'une sortie simplement hors schéma), la simulation
//! s'arrête **immédiatement** : elle ne tente pas les mails suivants dans la
//! liste (un moteur mort ne redevient pas vivant entre deux appels
//! consécutifs séparés de quelques millisecondes). Les mails déjà classés
//! avec succès avant l'échec restent persistés et visibles via
//! `get_classifications` ; le mail en échec, lui, n'est pas persisté du
//! tout. La fonction renvoie une `AppError::Engine` claire, en français,
//! mentionnant le nombre de mails déjà traités — jamais de contenu de mail.
//!
//! Rationale du choix (plutôt qu'un rollback complet) : il n'existe aucune
//! contrainte d'atomicité *inter-mails* dans le schéma (chaque paire
//! `email_meta`/`classification` est autonome, contrainte `UNIQUE(account_id,
//! gmail_id)` — LOT-04) ; annuler le travail déjà fait et validé en base pour
//! un gain de cohérence illusoire jetterait un résultat utile. L'utilisateur
//! relance la simulation une fois le moteur rétabli : les mails déjà classés
//! ne sont pas reclassés à l'identique par hasard, mais **mis à jour en
//! place** (upsert sur `gmail_id`), donc aucun risque de doublon.
//!
//! ## Suivi reconnexion — `invalid_grant` pendant la simulation
//! `oauth::access_token` (LOT-12/13) gère déjà entièrement ce cas : un
//! `invalid_grant` au rafraîchissement marque le compte `needs_reconnect` en
//! base *avant* de renvoyer l'erreur. Cette fonction ne fait que propager
//! cette erreur telle quelle — elle ne retente rien, n'affiche aucun état
//! intermédiaire : le prochain `get_account()` de l'UI verra
//! `ConnectionStatus::NeedsReconnect` et proposera la reconnexion (flux
//! complet M1, REQ-010, hors périmètre de ce lot).
//!
//! ## Amorçage de la synchronisation incrémentale (hotfix LOT-V2-03e)
//! Constat utilisateur (recette 2026-10-21) : avant ce hotfix, cette fonction
//! ne persistait jamais `account.history_id` — seul `sync::run_sync_with`
//! (LOT-22.1) sait AVANCER ce point de référence, mais aucune fonction ne
//! l'amorçait jamais. Résultat : la toute première passe de `sync::run_sync`
//! après une récupération initiale ne trouvait aucun `history_id`, retombait
//! systématiquement sur `resync_30_days` (AC-025) et reclassait tout ce qui
//! était arrivé dans les 30 derniers jours — potentiellement des centaines de
//! mails — au lieu de ne traiter que les mails réellement nouveaux depuis ce
//! run. Corrigé en réutilisant le `historyId` déjà renvoyé par l'appel
//! `users.getProfile` fait ci-dessous (sonde de connectivité) : aucun appel
//! réseau supplémentaire. Persisté uniquement à la fin d'un run **réussi en
//! entier** (après [`write_gate::record_simulation_run`]) — jamais si le
//! moteur devient injoignable en cours de route (suivi F12 ci-dessus, qui
//! renvoie `Err` avant d'atteindre cette ligne), pour rester cohérent avec
//! l'invariant déjà documenté dans `sync.rs` (« `history_id` n'avance qu'après
//! un passage complet »). `historyId` absent (cas improbable, Gmail le renvoie
//! toujours en pratique) : ignoré sans faire échouer la récupération — la
//! première passe de `sync::run_sync` retombera alors sur son propre repli.
//!
//! ## Parité avec `sync` (Review M1, H-03)
//! La mini-simulation doit prévisualiser fidèlement ce que ferait la
//! synchronisation de fond (REQ-018 : « je veux voir ce que l'IA ferait
//! avant de l'activer ») :
//! - **`ClassifierConfig`** est assemblé via
//!   [`crate::classify::ClassifierConfig::from_store`], exactement comme
//!   `sync::run_sync` — règles NL (REQ-024) et exemples few-shot (REQ-019)
//!   inclus. Avant ce correctif, `run_mini_simulation` utilisait
//!   `ClassifierConfig::default()` et ignorait silencieusement les deux :
//!   corriger une catégorie ou saisir une règle n'avait alors aucun effet
//!   visible en relançant la simulation.
//! - **Exclusion (REQ-023 crit. 2)** : `controls::is_excluded(sender)` est
//!   vérifiée par mail, comme dans `sync` — un expéditeur exclu n'est « pas
//!   traité », quel que soit le chemin (simulation ou sync).
//! - **Pause (REQ-023 crit. 1) — décision explicite, PAS alignée sur
//!   `sync`** : la mini-simulation **ignore délibérément** `controls::is_paused`.
//!   REQ-023 crit. 1 porte sur « aucune nouvelle action… appliquée dans
//!   Gmail » ; la simulation n'applique jamais rien dans Gmail
//!   (`gmail_writes` vaut toujours 0, lecture seule par construction) — le
//!   critère qu'elle protège ne s'applique donc pas ici. À l'inverse, REQ-018
//!   définit la simulation comme l'action explicite par laquelle
//!   l'utilisateur demande *« montre-moi ce que tu ferais »* : la bloquer
//!   parce que le tri automatique est en pause irait à l'encontre de son
//!   objet (prévisualiser à la demande, y compris pour vérifier l'effet d'un
//!   réglage avant de reprendre le tri). Documenté ici plutôt que silencieux,
//!   comme demandé par la revue de code M1 (constat H-03).

use serde_json::Value;

use crate::classify::{self, ClassifierConfig};
use crate::controls;
use crate::engine::{self, OllamaClient};
use crate::error::{AppError, AppResult};
use crate::gmail_client::GmailClient;
use crate::ipc::types::{
    Classification, ClassifiedEmail, EmailCategory, SimulationProgress, SimulationResult,
};
use crate::logging::opaque_id;
use crate::normalize::{self, NormalizedEmail};
use crate::oauth;
use crate::store::Store;
use crate::write_gate;

/// Bornes REQ-013 : jusqu'à ce nombre de mails les plus récents par
/// simulation. Un compte avec moins de mails renvoie simplement moins de
/// résultats (pas d'échec) : cette borne est un plafond, pas un minimum
/// imposé à un compte réel.
pub const MAX_MESSAGES: u32 = 50;

/// Un seul compte Gmail par poste, toujours `id = 1` (invariant posé par
/// `oauth::upsert_connected`, LOT-12/13 — même convention que
/// `style_profile.id = 1`, LOT-V2-00).
const SINGLE_ACCOUNT_ID: i64 = 1;

fn persist_err() -> AppError {
    AppError::Store("Impossible d'enregistrer les résultats de la simulation.".into())
}

fn read_err() -> AppError {
    AppError::Store("Impossible de lire les classifications enregistrées.".into())
}

fn history_err() -> AppError {
    AppError::Store("Impossible d'enregistrer le point de référence Gmail.".into())
}

/// Hotfix LOT-V2-03e : amorce `account.history_id` avec le `historyId` déjà
/// obtenu via `users.getProfile` — voir la doc de module. Miroir de
/// `sync::update_history_id` ; dupliqué plutôt que partagé (même rationale
/// déjà documentée dans `sync.rs` : modules domaine indépendants, pas de
/// fichier IPC figé concerné ici).
fn set_reference_history_id(store: &Store, history_id: &str) -> AppResult<()> {
    store
        .conn()
        .execute(
            "UPDATE account SET history_id = ?1, updated_at = strftime('%Y-%m-%dT%H:%M:%SZ', 'now')
             WHERE id = ?2",
            rusqlite::params![history_id, SINGLE_ACCOUNT_ID],
        )
        .map(|_| ())
        .map_err(|_| history_err())
}

/// Erreur F12 : moteur d'inférence devenu injoignable en cours de
/// simulation. `processed` (un nombre, jamais du contenu) permet à
/// l'utilisateur de savoir que le travail déjà fait n'est pas perdu.
fn engine_unreachable_mid_simulation(processed: usize) -> AppError {
    AppError::Engine(format!(
        "Le moteur d'inférence local est devenu injoignable après {processed} mail(s) déjà \
         classé(s). Les mails déjà traités restent disponibles ; relancez la simulation une \
         fois le moteur d'inférence rétabli."
    ))
}

// ---------------------------------------------------------------------------
// Contrat LOT-01 (appelé par `ipc`)
// ---------------------------------------------------------------------------

/// Lit jusqu'à [`MAX_MESSAGES`] mails (`gmail.readonly`), normalise, classe,
/// persiste. Aucune écriture Gmail. Assemble les dépendances de production
/// (token LOT-12, client Gmail, moteur LOT-07 démarré à la demande, base
/// locale) puis délègue à [`run_mini_simulation_with`] (testable sans
/// Trousseau ni Gmail réels). `on_progress` (F19) est un rappel, pas un
/// `AppHandle` : cette fonction reste testable sans Tauri ; c'est
/// `crate::ipc::run_mini_simulation` qui construit le rappel de production
/// (`move |p| app.emit(SIMULATION_PROGRESS_EVENT, &p)`).
pub async fn run_mini_simulation(
    on_progress: impl Fn(SimulationProgress) + Send + Sync + 'static,
) -> AppResult<SimulationResult> {
    let token = oauth::access_token().await?;
    let gmail = GmailClient::from_env()?;
    // Démarrage idempotent : après un relancement de l'app, seul le pipeline
    // d'installation avait démarré le moteur (recette checkpoint 4).
    let ollama = engine::start_default().await?;
    let mut store = Store::open_default()?;
    // Review M1, H-03 : même assemblage que `sync::run_sync` (règles NL +
    // few-shot), jamais `ClassifierConfig::default()` — voir la doc de
    // module.
    let cfg = ClassifierConfig::from_store(&store)?;
    run_mini_simulation_with(&token, &gmail, &ollama, &cfg, &mut store, &on_progress).await
}

/// Classifications persistées (base locale, aucun appel réseau).
pub async fn get_classifications() -> AppResult<Vec<ClassifiedEmail>> {
    let store = Store::open_default()?;
    get_classifications_from(&store)
}

// ---------------------------------------------------------------------------
// Cœur testable (dépendances injectées — mocks LOT-02 en test)
// ---------------------------------------------------------------------------

/// Cœur de la mini-simulation, dépendances déjà résolues (voir le module
/// pour le comportement en cas de moteur injoignable — suivi F12).
pub async fn run_mini_simulation_with(
    access_token: &str,
    gmail: &GmailClient,
    ollama: &OllamaClient,
    cfg: &ClassifierConfig,
    store: &mut Store,
    on_progress: &(dyn Fn(SimulationProgress) + Send + Sync),
) -> AppResult<SimulationResult> {
    let started = std::time::Instant::now();

    // Sonde de connectivité + usage réel des 3 routes déclarées du client
    // lecture seule (`users.getProfile`) : échoue vite si Gmail est
    // injoignable, avant tout traitement. Hotfix LOT-V2-03e : le profil est
    // désormais conservé (`historyId`) pour amorcer `sync::run_sync` — voir
    // la doc de module.
    let profile = gmail.get_profile(access_token).await?;

    let ids = gmail.list_message_ids(access_token, MAX_MESSAGES).await?;

    // F19 : progression 0/total avant tout traitement.
    let total = ids.len() as u32;
    on_progress(SimulationProgress {
        processed: 0,
        total,
    });

    let mut items = Vec::with_capacity(ids.len());
    for gmail_id in ids {
        let message = gmail.get_message(access_token, &gmail_id).await?;
        let raw = normalize::from_gmail_message(&message);

        // Review M1, H-03 (REQ-023 crit. 2) : expéditeur exclu, jamais
        // traité — ni par la sync, ni par la simulation. Voir la doc de
        // module pour la décision symétrique sur la pause (non appliquée
        // ici, délibérément).
        if controls::is_excluded(store, &raw.from)? {
            continue;
        }

        let normalized = normalize::normalize(&raw);
        let block = normalized.to_prompt_block();

        let mail_started = std::time::Instant::now();
        let outcome = match classify::classify(ollama, cfg, &gmail_id, &block).await {
            Ok(outcome) => outcome,
            Err(_) => {
                tracing::warn!(
                    mail = %opaque_id(&gmail_id),
                    processed = items.len(),
                    "simulation interrompue : moteur d'inférence injoignable"
                );
                return Err(engine_unreachable_mid_simulation(items.len()));
            }
        };

        let classified = persist_classified_email(
            store,
            &gmail_id,
            &message,
            &normalized,
            &outcome.classification,
        )?;
        // LOT-V2-11 : mesure de référence (durée seule, aucun contenu).
        tracing::info!(
            classify_ms = mail_started.elapsed().as_millis() as u64,
            "perf : mail classé"
        );
        items.push(classified);
        // F19 : un mail de plus traité (persisté avec succès) — le mail en
        // échec ci-dessus n'incrémente jamais `processed`.
        on_progress(SimulationProgress {
            processed: items.len() as u32,
            total,
        });
    }

    tracing::info!(
        count = items.len() as u64,
        total_ms = started.elapsed().as_millis() as u64,
        "perf : récupération terminée"
    );

    // Review M1, H-01 : enregistre le nombre de mails effectivement classés
    // par CE run, et seulement à la fin d'un run complet et réussi (jamais
    // en cas d'échec mi-parcours, cf. suivi F12 ci-dessus — la fonction
    // retourne déjà avant d'arriver ici). C'est l'unique écrivain du
    // compteur consulté par `write_gate::confirm_simulation` : `sync` ne
    // l'appelle jamais.
    write_gate::record_simulation_run(store, items.len() as u32)?;

    // Hotfix LOT-V2-03e : amorce le point de référence de la synchronisation
    // incrémentale (REQ-012) — voir la doc de module. Volontairement après
    // `record_simulation_run` ci-dessus : si cette écriture venait à échouer,
    // la récupération reste un succès (son résultat est déjà calculé), seule
    // la toute première passe de `sync::run_sync` retombera sur son repli.
    if let Some(history_id) = &profile.history_id {
        set_reference_history_id(store, history_id)?;
    }

    Ok(SimulationResult {
        count: items.len() as u32,
        items,
        // Constante du contrat, jamais un compteur : `gmail_client` n'expose
        // aucune route d'écriture (REQ-013 crit. 2).
        gmail_writes: 0,
    })
}

/// Classifications persistées, les plus récemment classées en tête.
pub fn get_classifications_from(store: &Store) -> AppResult<Vec<ClassifiedEmail>> {
    let mut stmt = store
        .conn()
        .prepare(
            "SELECT em.gmail_id, em.sender, em.subject, em.received_at,
                    c.category, c.confidence, c.summary, c.actions, c.needs_reply, em.id
             FROM classification c
             JOIN email_meta em ON em.id = c.email_meta_id
             WHERE em.account_id = ?1
             ORDER BY c.classified_at DESC, c.id DESC",
        )
        .map_err(|_| read_err())?;

    let rows = stmt
        .query_map(rusqlite::params![SINGLE_ACCOUNT_ID], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, String>(3)?,
                r.get::<_, String>(4)?,
                r.get::<_, f64>(5)?,
                r.get::<_, String>(6)?,
                r.get::<_, String>(7)?,
                r.get::<_, bool>(8)?,
                r.get::<_, u32>(9)?,
            ))
        })
        .map_err(|_| read_err())?;

    let mut items = Vec::new();
    for row in rows {
        let (
            gmail_id,
            sender,
            subject,
            date,
            category_raw,
            confidence,
            summary,
            actions_json,
            needs_reply,
            email_meta_id,
        ) = row.map_err(|_| read_err())?;
        let category: EmailCategory =
            serde_json::from_value(Value::String(category_raw)).map_err(|_| read_err())?;
        let actions: Vec<String> = serde_json::from_str(&actions_json).unwrap_or_default();
        items.push(ClassifiedEmail {
            gmail_id,
            email_meta_id,
            sender,
            subject,
            date,
            classification: Classification {
                category,
                confidence: confidence as f32,
                summary,
                actions,
                needs_reply,
            },
        });
    }
    Ok(items)
}

// ---------------------------------------------------------------------------
// Persistance (LOT-04) — une transaction par mail, jamais de ligne orpheline
// ---------------------------------------------------------------------------

/// Epoch (secondes) déduit de `internalDate` (millisecondes, format Gmail).
/// Absent ou illisible ⇒ `0` (dégradé mais jamais un échec de la simulation
/// pour un simple champ de métadonnée manquant).
fn internal_date_epoch_secs(message: &Value) -> i64 {
    message
        .get("internalDate")
        .and_then(Value::as_str)
        .and_then(|s| s.parse::<i64>().ok())
        .map(|ms| ms / 1000)
        .unwrap_or(0)
}

/// Taille approximative (`sizeEstimate`, champ standard de l'API Gmail en
/// `format=full`) ; absente dans certaines fixtures de test ⇒ `0`.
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

/// Insère ou met à jour (`account_id, gmail_id` déjà vu ⇒ rafraîchi, pas
/// dupliqué) `email_meta` **et** `classification` dans une unique
/// transaction : jamais l'un persisté sans l'autre (suivi F12, pas de ligne
/// orpheline même si l'écriture échoue à mi-chemin).
fn persist_classified_email(
    store: &mut Store,
    gmail_id: &str,
    message: &Value,
    normalized: &NormalizedEmail,
    classification: &Classification,
) -> AppResult<ClassifiedEmail> {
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

    let (email_meta_id, received_at): (i64, String) = tx
        .query_row(
            "SELECT id, received_at FROM email_meta WHERE account_id = ?1 AND gmail_id = ?2",
            rusqlite::params![SINGLE_ACCOUNT_ID, gmail_id],
            |r| Ok((r.get(0)?, r.get(1)?)),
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

    tx.commit().map_err(|_| persist_err())?;

    Ok(ClassifiedEmail {
        gmail_id: gmail_id.to_owned(),
        email_meta_id: u32::try_from(email_meta_id).map_err(|_| persist_err())?,
        sender: normalized.from.clone(),
        subject: normalized.subject.clone(),
        date: received_at,
        classification: classification.clone(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn epoch_depuis_internal_date_ou_replis_zero() {
        assert_eq!(
            internal_date_epoch_secs(&serde_json::json!({ "internalDate": "1732000002000" })),
            1_732_000_002
        );
        assert_eq!(internal_date_epoch_secs(&serde_json::json!({})), 0);
        assert_eq!(
            internal_date_epoch_secs(&serde_json::json!({ "internalDate": "pas-un-nombre" })),
            0
        );
    }

    #[test]
    fn taille_depuis_size_estimate_ou_replis_zero() {
        assert_eq!(
            size_estimate_bytes(&serde_json::json!({ "sizeEstimate": 4096 })),
            4096
        );
        assert_eq!(size_estimate_bytes(&serde_json::json!({})), 0);
        assert_eq!(
            size_estimate_bytes(&serde_json::json!({ "sizeEstimate": -1 })),
            0
        );
    }

    #[test]
    fn erreur_f12_mentionne_le_nombre_traite_sans_contenu() {
        let err = engine_unreachable_mid_simulation(7);
        assert!(matches!(err, AppError::Engine(_)));
        let msg = err.to_string();
        assert!(msg.contains('7'));
        assert!(msg.contains("injoignable"));
    }

    #[test]
    fn attachments_json_serialise_nom_et_type() {
        let normalized = NormalizedEmail {
            subject: "s".into(),
            from: "f".into(),
            body: String::new(),
            truncated: false,
            attachments: vec![crate::normalize::Attachment {
                filename: "devis.pdf".into(),
                mime_type: "application/pdf".into(),
            }],
        };
        let json = attachments_json(&normalized);
        let value: serde_json::Value = serde_json::from_str(&json).unwrap();
        assert_eq!(value[0]["name"], "devis.pdf");
        assert_eq!(value[0]["mime"], "application/pdf");
    }

    // -----------------------------------------------------------------------
    // F19 — progression croissante de 0 à `total`. Mock HTTP minimal, combiné
    // Gmail+Ollama (chemins disjoints), auto-contenu : les mocks réels de
    // LOT-02 vivent sous `tests/support/` (crate séparée, voir
    // `src/testkit/mod.rs`), donc inaccessibles depuis un test unitaire de
    // `src/`. Ce mock ne couvre que les 2 mails nécessaires à vérifier la
    // séquence de progression, pas le harnais complet LOT-02.
    // -----------------------------------------------------------------------
    mod f19_progress_mock {
        use std::io::{Read, Write};
        use std::net::{SocketAddr, TcpListener, TcpStream};
        use std::time::Duration;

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
            // Corps ignoré par ce mock (aucune route gérée ici n'en a besoin) :
            // on le consomme simplement pour laisser la connexion dans un état
            // propre avant d'écrire la réponse.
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

        fn respond(stream: &mut TcpStream, method: &str, raw_path: &str, total: usize) {
            let path = raw_path.split('?').next().unwrap_or(raw_path);
            match (method, path) {
                ("GET", "/gmail/v1/users/me/profile") => {
                    write_json(
                        stream,
                        200,
                        &serde_json::json!({
                            "emailAddress": "alice@example.com",
                            // Hotfix LOT-V2-03e : historyId de référence, amorcé par
                            // `run_mini_simulation_with` pour `sync::run_sync`.
                            "historyId": "77001",
                        }),
                    );
                }
                ("GET", "/gmail/v1/users/me/messages") => {
                    let messages: Vec<serde_json::Value> = (1..=total)
                        .map(|i| serde_json::json!({ "id": format!("m{i}") }))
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
                    write_json(
                        stream,
                        200,
                        &serde_json::json!({
                            "payload": {
                                "headers": [
                                    { "name": "Subject", "value": "Test" },
                                    { "name": "From", "value": "a@b.fr" }
                                ]
                            }
                        }),
                    );
                }
                _ => write_json(stream, 404, &serde_json::json!({ "error": "not found" })),
            }
        }

        /// Démarre le mock sur un port loopback libre et traite exactement les
        /// requêtes attendues pour `total` mails (profil + liste + `total` ×
        /// (lecture + classification)), puis s'arrête.
        pub fn start(total: usize) -> SocketAddr {
            let listener = TcpListener::bind("127.0.0.1:0").expect("bind mock F19");
            let addr = listener.local_addr().expect("adresse mock F19");
            let expected = 2 + 2 * total;
            std::thread::spawn(move || {
                for _ in 0..expected {
                    let Ok((mut stream, _)) = listener.accept() else {
                        break;
                    };
                    let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
                    let (method, path) = read_request(&mut stream);
                    respond(&mut stream, &method, &path, total);
                }
            });
            addr
        }
    }

    #[tokio::test]
    async fn f19_progression_croissante_de_0_a_total() {
        use crate::keychain::MemorySecretStore;
        use std::sync::{Arc, Mutex};

        let total = 2usize;
        let addr = f19_progress_mock::start(total);
        let base = format!("http://{addr}");
        let gmail = GmailClient::new(base.clone()).unwrap();
        let ollama = OllamaClient::new(base).unwrap();
        let cfg = ClassifierConfig::default();

        let dir = tempfile::TempDir::new().unwrap();
        let path = dir.path().join("data").join("f19.db");
        let secrets = MemorySecretStore::new();
        let mut store = Store::open_with(&path, &secrets).unwrap();
        store
            .conn()
            .execute_batch(
                "INSERT INTO account (id, email, status, created_at, updated_at)
                 VALUES (1, 'a@b.fr', 'connected', '2026-10-05T00:00:00Z', '2026-10-05T00:00:00Z');",
            )
            .unwrap();

        let seen = Arc::new(Mutex::new(Vec::new()));
        let seen_clone = Arc::clone(&seen);
        let on_progress = move |p: SimulationProgress| seen_clone.lock().unwrap().push(p);

        let result =
            run_mini_simulation_with("token-f19", &gmail, &ollama, &cfg, &mut store, &on_progress)
                .await
                .unwrap();
        assert_eq!(result.count, total as u32);

        let seen = seen.lock().unwrap();
        let expected: Vec<SimulationProgress> = (0..=total as u32)
            .map(|processed| SimulationProgress {
                processed,
                total: total as u32,
            })
            .collect();
        assert_eq!(
            *seen, expected,
            "la progression doit croître de 0 à total, un pas par mail traité"
        );

        // Hotfix LOT-V2-03e : la toute première récupération amorce
        // `account.history_id` depuis `users.getProfile`, pour que la
        // première passe de `sync::run_sync` ne retombe jamais sur son repli
        // 30 jours (AC-025) juste après.
        let history_id: Option<String> = store
            .conn()
            .query_row("SELECT history_id FROM account WHERE id = 1", [], |r| {
                r.get(0)
            })
            .unwrap();
        assert_eq!(
            history_id,
            Some("77001".to_string()),
            "le point de référence Gmail doit être amorcé après une récupération réussie"
        );
    }
}
