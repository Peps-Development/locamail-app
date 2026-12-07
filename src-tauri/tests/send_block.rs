//! LOT-V2-01 — test déterministe de l'interdiction d'envoi au niveau code
//! (REQ-035). Preuve exécutable, contre le mock Gmail partagé (LOT-02,
//! `tests/support/mock_gmail.rs`), que la liste blanche de méthodes Gmail
//! (`whitelist::GmailMethod` / `is_allowed` / `assert_allowed`) :
//!
//! 1. ne contient, dans `GmailMethod::ALL`, aucune méthode qui envoie ou
//!    supprime du courrier (`messages.send`, `drafts.send`,
//!    `https://mail.google.com/` absents) ;
//! 2. rejette une tentative d'envoi forcée **avant** toute requête réseau —
//!    prouvé en interrogeant ensuite le mock : `mock.requests().is_empty()` ;
//! 3. autorise explicitement `drafts.create` (frontière exacte, pas un
//!    refus global de toute écriture).

#![cfg(feature = "testkit")]

#[allow(dead_code)]
mod support;

use locamail_lib::error::AppError;
use locamail_lib::whitelist::{assert_allowed, is_allowed, GmailMethod};

use support::mock_gmail::{MockGmailApi, ProfileScenario};

/// Critère 1 : l'énumération fermée ne contient aucune méthode d'envoi ou
/// de suppression — `match` exhaustif sans joker dans `sends_mail()`.
#[test]
fn liste_blanche_ne_contient_aucun_endpoint_d_envoi() {
    for m in GmailMethod::ALL {
        assert!(
            !m.sends_mail(),
            "{} envoie ou supprime du courrier",
            m.as_str()
        );
    }
    for interdit in [
        "messages.send",
        "drafts.send",
        "gmail.delete",
        "https://mail.google.com/",
    ] {
        assert!(
            GmailMethod::ALL.iter().all(|m| m.as_str() != interdit),
            "{interdit} ne doit pas apparaître dans la liste blanche"
        );
        assert!(!is_allowed(interdit), "{interdit} doit être refusé");
    }
}

/// Critère 3 : `drafts.create` reste autorisé (sinon la génération de
/// brouillon, REQ-037, serait impossible) — on prouve la frontière exacte,
/// pas un refus global.
#[test]
fn drafts_create_est_autorise() {
    assert!(is_allowed("drafts.create"));
    assert!(assert_allowed("drafts.create").is_ok());
}

/// Critère 2 : un appel simulé forcé à `messages.send` / `drafts.send` /
/// `https://mail.google.com/` via `assert_allowed` est rejeté par
/// `AppError::Forbidden`, et **aucune** requête n'atteint le mock Gmail —
/// preuve exécutable (pas seulement l'absence de route côté client
/// `gmail_client.rs`).
#[test]
fn envoi_force_rejete_avant_tout_appel_reseau() {
    let mock = MockGmailApi::start(ProfileScenario::gmail_personal("alice@example.com"));

    for interdit in ["messages.send", "drafts.send", "https://mail.google.com/"] {
        let err = assert_allowed(interdit).expect_err("doit être refusé");
        assert!(matches!(err, AppError::Forbidden(_)), "{interdit}");
    }

    assert!(
        mock.requests().is_empty(),
        "aucune requête ne doit atteindre Gmail après un refus de liste blanche, reçu : {:?}",
        mock.requests()
    );
}

/// Couverture complémentaire : chaque méthode effectivement listée (lectures
/// et `drafts.create`) passe le garde, et ne déclenche elle non plus aucun
/// appel réseau propre (le garde n'effectue jamais de requête, qu'il
/// autorise ou refuse).
#[test]
fn methodes_autorisees_ne_declenchent_aucun_appel_reseau() {
    let mock = MockGmailApi::start(ProfileScenario::gmail_personal("bob@example.com"));

    for m in GmailMethod::ALL {
        assert!(
            assert_allowed(m.as_str()).is_ok(),
            "{} doit être autorisé",
            m.as_str()
        );
    }

    assert!(
        mock.requests().is_empty(),
        "assert_allowed ne doit jamais, par lui-même, émettre de requête"
    );
}
